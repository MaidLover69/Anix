import React, { useId, useState } from 'react';
import { BrowseAnimeButton } from '../components/library/BrowseAnimeButton';
import { AlertTriangle, Clock, Download, FolderOpen, Pause, Play, RotateCw, Trash2, X } from 'lucide-react';
import clsx from 'clsx';
import { useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { Button, EmptyState, ErrorState, Modal, Spinner, Switch, errorMessage } from '../components/ui';
import {
  useAllDownloads,
  useDownloadSpeeds,
  useCheckStorage,
  useDeleteDownload,
  useDownloadFolder,
  useDownloadsPaused,
  useRetryDownload,
} from '../hooks/useDownloads';
import { useMemeLevel, usePlayful, useSettings } from '../hooks/useSettings';
import { Meme, MemeFrame, MemeImage, useHighModule, useMemeText } from '../components/meme/Meme';
import { useDesktopStatus } from '../hooks/useSystem';
import { useUIStore } from '../stores/uiStore';
import { downloadLanguageLabel } from '../lib/downloadPicks';
import type { DownloadRecord, DownloadSpeed } from '../types';
import { CoverThumb } from '../components/library/CoverThumb';
import { episodeLabel, externalPlayerFor, formatBytes, playerLabel } from '../components/library/format';
import { t, tn } from '../i18n';
import { SavedSection } from '../components/downloads/SavedSection';
import { BatchDeleteDialog } from '../components/downloads/BatchDeleteDialog';
import { hiddenDownloads } from '../components/downloads/groups';
import { useStreamHold } from '../hooks/useDownloadAhead';
import { removeWithUndo, usePendingRemovals } from '../hooks/useRemovalUndo';

const fractionOf = (record: DownloadRecord) =>
  Number.isFinite(record.progress) ? Math.min(1, Math.max(0, record.progress)) : 0;

const rowName = (record: DownloadRecord) =>
  t('downloads.rowName', { title: record.series_title, episode: episodeLabel(record.episode_num) });

/** `3:05` or `1:02:03`. */
const clock = (seconds: number) => {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = String(seconds % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
};

const speedText = (speed?: DownloadSpeed) => {
  if (!speed || speed.speed_bps <= 0) return '';
  const size = formatBytes(speed.speed_bps);
  return speed.eta_s == null
    ? t('downloads.speed', { speed: size })
    : t('downloads.speedLeft', { speed: size, time: clock(speed.eta_s) });
};

const sizeOrZero = (bytes: number) => formatBytes(bytes) || t('downloads.zeroSize');

/** The stored quality: the words Anix saves ("best", "auto") in the interface language, a
 * resolution or a site's own label as it is. */
const qualityLabel = (quality: string) => {
  const word = quality.trim().toLowerCase();
  return word === 'best' ? t('bulkDownloadDialog.best') : word === 'auto' ? t('common.auto') : quality;
};

/** Rows Anix queued by itself carry an `auto-` id. */
const isAuto = (record: DownloadRecord) => record.id.startsWith('auto-');

const details = (record: DownloadRecord) =>
  [
    episodeLabel(record.episode_num),
    qualityLabel(record.quality),
    downloadLanguageLabel(record),
    ...(isAuto(record) ? [t('downloads.downloadedAhead')] : []),
  ].join(' · ');

/** A poster with a progress ring over it while the episode is queued or downloading. */
const PosterWithRing: React.FC<{ record: DownloadRecord; size?: 'sm' | 'lg' }> = ({ record, size = 'sm' }) => {
  const status = record.status.toUpperCase();
  const active = status === 'DOWNLOADING' || status === 'QUEUED';
  const percent = Math.round(fractionOf(record) * 100);
  const radius = 15;
  const circumference = 2 * Math.PI * radius;
  return (
    <div className={clsx('relative flex-shrink-0', size === 'lg' ? 'w-16 h-24' : 'w-12 h-16')}>
      <CoverThumb src={record.series_cover} className="h-full w-full rounded-md" />
      {active && (
        <div aria-hidden="true" className="absolute inset-0 flex items-center justify-center rounded-md bg-bg-deepest/60">
          <svg viewBox="0 0 36 36" className="h-9 w-9 -rotate-90">
            <circle cx="18" cy="18" r={radius} fill="none" strokeWidth="3" className="stroke-ink/20" />
            <circle
              cx="18"
              cy="18"
              r={radius}
              fill="none"
              strokeWidth="3"
              strokeLinecap="round"
              strokeDasharray={circumference}
              strokeDashoffset={circumference * (1 - percent / 100)}
              className="stroke-accent-500 motion-safe:transition-[stroke-dashoffset]"
            />
          </svg>
          <span className="absolute text-[10px] font-semibold tabular-nums text-text-primary">
            {status === 'QUEUED' ? '…' : `${percent}%`}
          </span>
        </div>
      )}
    </div>
  );
};

/** Disk usage of the download folder's disk, with Change folder. */
const DiskUsage: React.FC<{ savedBytes: number }> = ({ savedBytes }) => {
  const showToast = useUIStore((s) => s.showToast);
  const storage = useCheckStorage('720p').data;
  const { change } = useDownloadFolder();
  const total = storage?.total_bytes ?? 0;
  const free = storage?.free_bytes ?? 0;
  const used = Math.max(0, total - free);
  const ours = Math.min(savedBytes, used);
  const pct = (bytes: number) => (total > 0 ? (bytes / total) * 100 : 0);

  return (
    <section aria-label={t('downloads.diskUsage')} className="flex flex-col gap-3 rounded-xl ui-card bg-bg-card p-4">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <p className="text-[13px] font-medium text-text-primary">{t('downloads.downloadFolder')}</p>
          <p className="mt-0.5 truncate text-xs text-text-muted select-text" title={storage?.dir}>
            <bdi>{storage?.dir ?? t('downloads.reading')}</bdi>
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          disabled={change.isPending}
          onClick={() =>
            change.mutate(undefined, {
              onSuccess: (picked) =>
                picked && showToast({ type: 'success', title: t('downloads.newDownloadsGoHere'), message: picked }),
              onError: (err) =>
                showToast({ type: 'error', title: t('downloads.couldNotUseFolder'), message: errorMessage(err) }),
            })
          }
        >
          <FolderOpen aria-hidden="true" className="h-3.5 w-3.5" />
          {t('downloads.changeFolder')}
        </Button>
      </div>
      {total > 0 && (
        <>
          <div
            role="meter"
            aria-label={t('downloads.diskUsage')}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(pct(used))}
            aria-valuetext={t('downloads.freeOf', { free: sizeOrZero(free), total: formatBytes(total) })}
            className="flex h-3 w-full overflow-hidden rounded-full bg-ink/10"
          >
            <div className="h-full bg-accent-500" style={{ width: `${pct(ours)}%` }} />
            <div className="h-full bg-ink/30" style={{ width: `${pct(used - ours)}%` }} />
          </div>
          <p className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-text-muted">
            <span className="flex items-center gap-1.5">
              <span aria-hidden="true" className="h-2 w-2 rounded-full bg-accent-500" />
              {t('downloads.ofDownloads', { size: sizeOrZero(savedBytes) })}
            </span>
            <span className="flex items-center gap-1.5">
              <span aria-hidden="true" className="h-2 w-2 rounded-full bg-ink/30" />
              {t('downloads.otherFiles', { size: sizeOrZero(used - ours) })}
            </span>
            <span className="flex items-center gap-1.5">
              <span aria-hidden="true" className="h-2 w-2 rounded-full bg-ink/10 ring-1 ring-inset ring-ink/20" />
              {t('downloads.freeOf', { free: sizeOrZero(free), total: formatBytes(total) })}
            </span>
          </p>
        </>
      )}
    </section>
  );
};

/** The download running now, larger, at the top; `children` are its buttons. */
const CurrentBanner: React.FC<{ record: DownloadRecord; speed?: DownloadSpeed; children?: React.ReactNode }> = ({ record, speed, children }) => {
  const percent = Math.round(fractionOf(record) * 100);
  const high = useHighModule();
  const memeText = useMemeText();
  return (
    <section aria-label={t('downloads.downloadingNow')} className="flex items-center gap-4 rounded-xl ui-card bg-accent-tint p-4">
      <PosterWithRing record={record} size="lg" />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <p className="text-[11px] font-semibold uppercase tracking-wider text-accent-300">
          <Meme spot="dlNow" plain={t('downloads.downloadingNow')} />
        </p>
        <p className="truncate text-sm font-semibold text-text-primary">{record.series_title}</p>
        <p className="truncate text-xs text-text-secondary">{details(record)}</p>
        <div
          role="progressbar"
          aria-label={t('downloads.progressFor', { name: rowName(record) })}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent}
          className="mt-1 h-2 w-full max-w-md overflow-hidden rounded-full bg-ink/10"
        >
          <div className="ui-stripes h-full rounded-full bg-accent-500" style={{ width: `${percent}%` }} />
        </div>
        <p className="text-xs tabular-nums text-text-muted">
          {percent > 0 && high ? (
            <span className="meme-mob" title={memeText('dlPct', `${percent}%`)}>{`${percent}%`}</span>
          ) : percent > 0 ? (
            `${percent}%`
          ) : (
            t('downloads.starting')
          )}
          {record.file_size ? ` · ${formatBytes(record.file_size)}` : ''}
          {speedText(speed) ? ` · ${speedText(speed)}` : ''}
        </p>
      </div>
      <div className="flex flex-shrink-0 items-center gap-1">{children}</div>
    </section>
  );
};

const Group: React.FC<{
  title: React.ReactNode;
  count: number;
  icon: React.ReactNode;
  tone?: 'error';
  action?: React.ReactNode;
  children: React.ReactNode;
}> = ({ title, count, icon, tone, action, children }) => {
  const id = useId();
  return (
    <section aria-labelledby={id} className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-4">
        <h2
          id={id}
          className={clsx(
            'flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider [&>svg]:h-3.5 [&>svg]:w-3.5',
            tone === 'error' ? 'text-state-error' : 'text-text-muted'
          )}
        >
          {icon}
          <span>
            {title} <span className="tabular-nums">({count})</span>
          </span>
        </h2>
        {action}
      </div>
      <ul className="flex flex-col gap-2">{children}</ul>
    </section>
  );
};

const Row: React.FC<{
  record: DownloadRecord;
  speed?: DownloadSpeed;
  children?: React.ReactNode;
  tone?: 'error';
  lead?: React.ReactNode;
}> = ({
  lead,
  record,
  speed,
  children,
  tone,
}) => {
  const status = record.status.toUpperCase();
  const size = formatBytes(record.file_size);
  const held = useStreamHold((s) => s.loading);
  return (
    <li
      className={clsx(
        'flex items-center gap-3 rounded-md ui-card bg-bg-card p-3 [content-visibility:auto] [contain-intrinsic-size:auto_88px]',
        tone === 'error' && 'border-s-4 border-s-state-error'
      )}
    >
      {lead}
      <PosterWithRing record={record} />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <span className="truncate text-[13px] font-medium text-text-primary">{record.series_title}</span>
        <span className="truncate text-xs text-text-muted">{details(record)}</span>
        {tone === 'error' ? (
          <p className="line-clamp-2 text-xs text-state-error select-text" title={record.error_msg ?? undefined}>
            {record.error_msg || t('downloads.failedFallback')}
          </p>
        ) : status === 'COMPLETED' ? (
          <span className="text-xs text-state-success">{t('downloads.saved')}{size ? <span className="text-text-muted"> · {size}</span> : null}</span>
        ) : status === 'QUEUED' || record.error_msg ? (
          // A queued or waiting row with a message is between two tries ("Trying another stream").
          <span className="text-xs text-text-muted">{record.error_msg || (held ? t('downloads.waitingForStream') : t('downloads.waiting'))}</span>
        ) : (
          <>
            <span aria-hidden="true" className="h-1.5 w-full max-w-md overflow-hidden rounded-full bg-ink/10">
              <span className="ui-stripes block h-full rounded-full bg-accent-500" style={{ width: `${Math.round(fractionOf(record) * 100)}%` }} />
            </span>
            <span className="text-xs tabular-nums text-text-secondary">
              {t('downloads.downloadingPercent', { percent: Math.round(fractionOf(record) * 100) })}
              {speedText(speed) ? ` · ${speedText(speed)}` : ''}
            </span>
          </>
        )}
      </div>
      <div className="flex flex-shrink-0 items-center gap-1">{children}</div>
    </li>
  );
};

export const Downloads: React.FC = () => {
  const playful = usePlayful();
  const memeLevel = useMemeLevel();
  const high = useHighModule();
  const memeText = useMemeText();
  const { data: settings } = useSettings();
  const showToast = useUIStore((s) => s.showToast);
  const query = useAllDownloads({ watch: true });
  const speeds = useDownloadSpeeds((query.data ?? []).some((d) => d.status.toUpperCase() === 'DOWNLOADING')).data ?? {};
  const deleteDownload = useDeleteDownload();
  const queryClient = useQueryClient();
  const retryDownload = useRetryDownload();
  const { paused, setPaused } = useDownloadsPaused();
  const [pendingDelete, setPendingDelete] = useState<DownloadRecord | null>(null);
  const [pendingBatch, setPendingBatch] = useState<DownloadRecord[] | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [deleteFile, setDeleteFile] = useState(true);
  const deleteFileLabel = useId();
  const canDeleteFile = !!pendingDelete?.file_path && pendingDelete.status.toUpperCase() === 'COMPLETED';
  const player = externalPlayerFor(settings);
  // The Flatpak cannot start mpv or VLC on the host.
  const flatpak = useDesktopStatus().data?.flatpak === true;

  const removing = usePendingRemovals();
  const hidden = hiddenDownloads(removing);
  const downloads = (query.data ?? []).filter((d) => !hidden.has(d.id));
  const byStatus = (status: string) => downloads.filter((d) => d.status.toUpperCase() === status);
  const running = byStatus('DOWNLOADING');
  const queued = byStatus('QUEUED').sort((a, b) => a.created_at - b.created_at);
  const failed = byStatus('FAILED');
  const saved = byStatus('COMPLETED');
  const savedBytes = saved.reduce((sum, d) => sum + (d.file_size ?? 0), 0);

  const play = async (record: DownloadRecord) => {
    if (!record.file_path) return;
    try {
      await invoke('open_file_in_player', { filePath: record.file_path, player });
    } catch (err) {
      showToast({
        type: 'error',
        title: t('downloads.couldNotOpenIn', { player: playerLabel(player) }),
        message: errorMessage(err),
      });
    }
  };

  const openFolder = (record: DownloadRecord) =>
    invoke('open_download_folder', { id: record.id }).catch((err) =>
      showToast({ type: 'error', title: t('downloads.couldNotOpenFolder'), message: errorMessage(err) })
    );

  const retry = (record: DownloadRecord) =>
    retryDownload.mutate(record.id, {
      onError: (err) => showToast({ type: 'error', title: t('downloads.couldNotTryAgain'), message: errorMessage(err) }),
    });

  // A finished or failed download goes away from the list at once; the real removal (and the file) waits for the Undo toast.
  const removeWithUndoToast = (record: DownloadRecord, deleteFile: boolean) =>
    removeWithUndo({
      key: `download:${record.id}`,
      title: t('undo.removedDownload', { name: rowName(record) }),
      errorTitle: t('downloads.couldNotRemove'),
      commit: () => deleteDownload.mutateAsync({ id: record.id, deleteFile }),
    });
  const forget = (record: DownloadRecord) => removeWithUndoToast(record, false);

  // One Undo toast for the whole selection; rows whose removal fails come back.
  const removeManyWithUndo = (records: DownloadRecord[], deleteFiles: boolean) =>
    removeWithUndo({
      key: `download:${records.map((r) => r.id).join(',')}`,
      title: t('undo.removedDownloads', { count: records.length }),
      errorTitle: t('downloads.couldNotRemove'),
      commit: async () => {
        let failed = 0;
        let reason = '';
        for (const { id } of records) {
          try {
            // Not the mutation: it would refetch after every row.
            await invoke('delete_download', { id, deleteFile: deleteFiles });
          } catch (err) {
            failed += 1;
            reason = errorMessage(err);
          }
        }
        await queryClient.invalidateQueries({ queryKey: ['allDownloads'] });
        if (failed > 0) throw new Error(`${t('downloads.someNotRemoved', { count: failed })} ${reason}`);
      },
    });

  const closeDeleteDialog = () => {
    if (deleteDownload.isPending) return;
    setPendingDelete(null);
    setDeleteError(null);
  };

  const confirmDelete = () => {
    if (!pendingDelete || deleteDownload.isPending) return;
    setDeleteError(null);
    // Only a finished download can wait for Undo; cancelling a running one stops it for good.
    if (pendingDelete.status.toUpperCase() === 'COMPLETED') {
      removeWithUndoToast(pendingDelete, canDeleteFile && deleteFile);
      setPendingDelete(null);
      return;
    }
    deleteDownload.mutate({ id: pendingDelete.id, deleteFile: canDeleteFile && deleteFile }, {
      onSuccess: () => setPendingDelete(null),
      onError: (err) => setDeleteError(errorMessage(err)),
    });
  };

  const removeButton = (record: DownloadRecord) => (
    <Button
      icon
      variant="ghost"
      size="sm"
      aria-label={t('downloads.removeFor', { name: rowName(record) })}
      title={
        high
          ? memeText(
              record.status.toUpperCase() === 'COMPLETED' ? 'dlDelete' : 'dlCancel',
              t('downloads.removeFor', { name: rowName(record) })
            )
          : undefined
      }
      onClick={() => {
        setDeleteError(null);
        setDeleteFile(true);
        setPendingDelete(record);
      }}
    >
      <Trash2 className="h-4 w-4" aria-hidden="true" />
    </Button>
  );

  return (
    <div className="flex flex-col gap-6 pb-16 animate-fade-in">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
        <h1 className="meme-title text-xl font-semibold text-text-primary">
          <Meme spot="dlTitle" plain={t('downloads.title')} />
        </h1>
        {downloads.length > 0 && (
          <p className="mt-1 text-xs text-text-muted">
            {[
              running.length + queued.length > 0
                ? t('downloads.inQueue', { count: running.length + queued.length })
                : null,
              saved.length > 0 ? t('downloads.savedCount', { count: saved.length }) : null,
              failed.length > 0 ? t('downloads.failedCount', { count: failed.length }) : null,
            ]
              .filter(Boolean)
              .join(' · ')}
            {paused ? ` · ${t('downloads.pausedNote')}` : ''}
          </p>
        )}
        </div>
        {(running.length + queued.length > 0 || paused) && (
          <Button variant="secondary" size="sm" disabled={setPaused.isPending} onClick={() => setPaused.mutate(!paused)}>
            {paused ? <Play aria-hidden="true" className="h-3.5 w-3.5 fill-current" /> : <Pause aria-hidden="true" className="h-3.5 w-3.5" />}
            {paused ? t('downloads.resumeAll') : t('downloads.pauseAll')}
          </Button>
        )}
      </div>

      <DiskUsage savedBytes={savedBytes} />

      {query.isLoading ? (
        <div className="flex justify-center py-20">
          <Spinner size="lg" label={t('downloads.loading')} className="text-text-muted" />
        </div>
      ) : query.isError ? (
        <ErrorState title={t('downloads.couldNotLoad')} error={query.error} onRetry={() => query.refetch()} />
      ) : downloads.length === 0 ? (
        <EmptyState
          icon={<Download aria-hidden="true" />}
          title={playful && memeLevel !== 'high' ? t('downloads.nothingDownloadedYet') : t('downloads.noDownloadsYet')}
          meme="dlEmpty"
          description={playful ? t('downloads.playfulEmpty') : t('downloads.emptyDescription')}
          mood="sleepy"
          kaomoji="(=^_^=)" /* i18n-ignore */
          action={<BrowseAnimeButton />}
        />
      ) : (
        <>
          {running[0] && <CurrentBanner record={running[0]} speed={speeds[running[0].id]}>{removeButton(running[0])}</CurrentBanner>}

          {running.length > 1 && (
            <Group title={t('downloads.alsoDownloading')} count={running.length - 1} icon={<Download aria-hidden="true" />}>
              {running.slice(1).map((record) => (
                <Row key={record.id} record={record} speed={speeds[record.id]}>
                  {removeButton(record)}
                </Row>
              ))}
            </Group>
          )}

          {queued.length > 0 && (
            <Group
              title={<Meme spot="dlNext" plain={t('downloads.upNext')} />}
              count={queued.length}
              icon={high ? <MemeImage name="lancer-i-can-wait" className="meme-dl-head" /> : <Clock aria-hidden="true" />}
            >
              {queued.map((record) => (
                <Row key={record.id} record={record}>
                  {removeButton(record)}
                </Row>
              ))}
            </Group>
          )}

          {failed.length > 0 && (
            <Group
              title={<Meme spot="dlFailH" plain={t('downloads.failed')} />}
              count={failed.length}
              icon={<AlertTriangle aria-hidden="true" />}
              tone="error"
            >
              {failed.map((record) => (
                <Row key={record.id} record={record} tone="error">
                  {high && <high.MemeVein />}
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={retryDownload.isPending}
                    onClick={() => retry(record)}
                    aria-label={t('downloads.tryAgainFor', { name: rowName(record) })}
                  >
                    <RotateCw className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>{t('common.tryAgain')}</span>
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={deleteDownload.isPending}
                    onClick={() => forget(record)}
                    aria-label={t('downloads.forgetFor', { name: rowName(record) })}
                  >
                    <X className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>{t('downloads.forget')}</span>
                  </Button>
                </Row>
              ))}
            </Group>
          )}

          {saved.length > 0 && (
            <SavedSection
              records={saved}
              onDelete={setPendingBatch}
              row={(record, lead) => (
                <Row record={record} lead={lead}>
                  {record.file_path && !flatpak && (
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => play(record)}
                      title={t('downloads.openIn', { player: playerLabel(player) })}
                      aria-label={t('downloads.playIn', { name: rowName(record), player: playerLabel(player) })}
                    >
                      <Play className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
                      <span>{t('common.play')}</span>
                    </Button>
                  )}
                  {record.file_path && !flatpak && (
                    <Button
                      icon
                      variant="ghost"
                      size="sm"
                      onClick={() => openFolder(record)}
                      title={t('downloads.openFolder')}
                      aria-label={t('downloads.openFolderFor', { name: rowName(record) })}
                    >
                      <FolderOpen className="h-4 w-4" aria-hidden="true" />
                    </Button>
                  )}
                  {removeButton(record)}
                </Row>
              )}
            />
          )}
        </>
      )}

      {pendingBatch && (
        <BatchDeleteDialog
          records={pendingBatch}
          onClose={() => setPendingBatch(null)}
          onConfirm={(deleteFiles) => {
            removeManyWithUndo(pendingBatch, deleteFiles);
            setPendingBatch(null);
          }}
        />
      )}

      <Modal
        isOpen={pendingDelete !== null}
        onClose={closeDeleteDialog}
        title={t('downloads.removeTitle')}
        size="md"
        footer={
          <>
            <Button variant="ghost" onClick={closeDeleteDialog} disabled={deleteDownload.isPending}>
              {t('common.cancel')}
            </Button>
            <Button variant="danger" onClick={confirmDelete} disabled={deleteDownload.isPending}>
              {deleteDownload.isPending
                ? t('downloads.removing')
                : canDeleteFile && deleteFile
                  ? t('common.delete')
                  : t('common.remove')}
            </Button>
          </>
        }
      >
        {pendingDelete && (
          <div className="flex flex-col gap-3 text-sm text-text-secondary">
            <p>
              {tn(
                pendingDelete.status.toUpperCase() === 'COMPLETED'
                  ? 'downloads.willBeRemoved'
                  : 'downloads.willBeRemovedAndStopped',
                { name: <span className="text-text-primary">{rowName(pendingDelete)}</span> }
              )}
            </p>
            {canDeleteFile && (
              <label className="flex items-center justify-between gap-3 text-text-primary">
                <span id={deleteFileLabel}>{t('downloads.deleteFileToo')}</span>
                <Switch aria-labelledby={deleteFileLabel} checked={deleteFile} onChange={setDeleteFile} />
              </label>
            )}
            {pendingDelete.file_path && (
              <p className="text-xs text-text-muted">
                {canDeleteFile && deleteFile ? t('downloads.fileWillBeDeleted') : t('downloads.fileStaysOnDisk')}
                <span className="mt-1 block break-all select-text">{pendingDelete.file_path}</span>
              </p>
            )}
            {canDeleteFile && deleteFile && (
              <>
                <MemeFrame spot="cantUndo" className="meme-cant-undo" />
                <p className="text-xs font-medium text-state-error">{t('downloads.cannotBeUndone')}</p>
              </>
            )}
            {deleteError && (
              <p role="alert" className="text-xs text-state-error select-text">
                {deleteError}
              </p>
            )}
          </div>
        )}
      </Modal>
    </div>
  );
};
