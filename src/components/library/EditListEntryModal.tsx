import React, { useId, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { Button, Modal, errorMessage } from '../ui';
import { CustomSelect } from '../CustomSelect';
import { useSaveAniListEntry } from '../../hooks/useAniList';
import { useAccountStatus } from '../../hooks/useAccounts';
import { useUIStore } from '../../stores/uiStore';
import type { MediaListEntry } from '../../types';
import { ANILIST_STATUS_OPTIONS, useMarkAiredWatched } from '../../hooks/useLibrary';
import { INPUT_CLASS, LABEL_CLASS } from './format';
import { t } from '../../i18n';

interface EditListEntryModalProps {
  entry: MediaListEntry;
  onClose: () => void;
}

function clampProgress(value: number, total: number | null): number {
  if (!Number.isFinite(value)) return 0;
  const whole = Math.max(0, Math.floor(value));
  return total !== null ? Math.min(whole, total) : whole;
}

/** 0-10 with one decimal; an empty field is 0, "no score". */
function clampScore(text: string): number {
  const value = Number(text);
  return Number.isFinite(value) ? Math.round(Math.min(10, Math.max(0, value)) * 10) / 10 : 0;
}

/** Status, progress and score of one AniList entry. Mount it to open it. */
export const EditListEntryModal: React.FC<EditListEntryModalProps> = ({ entry, onClose }) => {
  const formId = useId();
  const saveEntry = useSaveAniListEntry();
  const markAired = useMarkAiredWatched();
  const showToast = useUIStore((s) => s.showToast);
  const { data: accounts } = useAccountStatus();
  const malOn = accounts?.mal.connected ?? false;
  const comickOn = accounts?.comick.connected ?? false;
  const savesHintKey = malOn
    ? comickOn
      ? 'editListEntryModal.savesToAll'
      : 'editListEntryModal.savesToBoth'
    : comickOn
      ? 'editListEntryModal.savesToAniListComick'
      : 'editListEntryModal.savesToAniList';
  const queryClient = useQueryClient();

  const total = entry.total_episodes !== null && entry.total_episodes > 0 ? entry.total_episodes : null;
  const [status, setStatus] = useState<string>(entry.status ?? ANILIST_STATUS_OPTIONS[0].value);
  const [progress, setProgress] = useState(String(clampProgress(entry.progress, total)));
  const initialScore = entry.score > 0 ? String(entry.score) : '';
  const [score, setScore] = useState(initialScore);
  const [error, setError] = useState<string | null>(null);

  const pending = saveEntry.isPending;
  // `isPending` only changes on the next render, so a ref is what stops a fast double submit.
  const submittingRef = useRef(false);

  const handleClose = () => {
    if (!pending) onClose();
  };

  const handleStatusChange = (next: string) => {
    setStatus(next);
    // A completed anime has every episode watched.
    if (next === 'COMPLETED' && total !== null) setProgress(String(total));
  };

  const handleSubmit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (pending || submittingRef.current) return;
    submittingRef.current = true;
    setError(null);
    try {
      const saved = await saveEntry.mutateAsync({
        mediaId: entry.id,
        status,
        progress: clampProgress(Number(progress), total),
        // Only a changed score is sent, so saving never rewrites it.
        score: score === initialScore ? undefined : clampScore(score),
      });
      if (status === 'COMPLETED' && entry.status !== 'COMPLETED') void markAired(entry.id, entry.title ?? '', entry.cover);
      // The backend copied the new status to the watchlist row of this anime, if it has one.
      queryClient.invalidateQueries({ queryKey: ['watchlist'] });
      queryClient.invalidateQueries({ queryKey: ['listStatus', entry.id] });
      const comickFailed = saved.comick.state === 'failed' || saved.comick.state === 'no_write_access';
      const malSaved = saved.mal.state === 'saved';
      if (saved.mal.state === 'failed') {
        showToast({
          type: 'warning',
          title: t('editListEntryModal.savedNotMal'),
          message: saved.mal.message,
        });
      } else if (!comickFailed) {
        const both = saved.comick.state === 'saved';
        showToast({
          type: 'success',
          title: t(
            malSaved
              ? both
                ? 'editListEntryModal.savedAll'
                : 'editListEntryModal.savedBoth'
              : both
                ? 'editListEntryModal.savedAniListComick'
                : 'editListEntryModal.savedAniList',
          ),
        });
      }
      if (comickFailed) {
        showToast({
          type: 'warning',
          // The title says what was saved, so a saved MyAnimeList copy is not hidden.
          title: t(malSaved ? 'editListEntryModal.savedMalNotComick' : 'editListEntryModal.savedNotComick'),
          message:
            saved.comick.state === 'failed' ? saved.comick.message : t('editListEntryModal.comickReadOnly'),
        });
      }
      onClose();
    } catch (err) {
      const message = errorMessage(err, t('editListEntryModal.saveError'));
      // shortcut: matched on the text; the error codes in lib/errorCodes.ts are prefix-based and a
      // new one would need a new AppError variant. Upgrade if more such answers appear.
      // The backend answers "sync_busy" when a sync run is still going.
      setError(message.includes('sync_busy') ? t('editListEntryModal.syncBusy') : message);
    } finally {
      submittingRef.current = false;
    }
  };

  return (
    <Modal
      isOpen
      onClose={handleClose}
      title={entry.title ?? t('editListEntryModal.title')}
      size="sm"
      header={
        <p className="mt-0.5 text-xs text-text-muted">
          {t(savesHintKey)}
        </p>
      }
      footer={
        <>
          <Button variant="ghost" onClick={handleClose} disabled={pending}>
            {t('common.cancel')}
          </Button>
          <Button type="submit" form={formId} variant="primary" disabled={pending}>
            {pending ? t('editListEntryModal.saving') : t('common.save')}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="flex flex-col gap-4">
        <div>
          <span id={`${formId}-status`} className={LABEL_CLASS}>
            {t('editListEntryModal.status')}
          </span>
          <CustomSelect
            aria-labelledby={`${formId}-status`}
            className="w-full"
            value={status}
            onChange={handleStatusChange}
            options={ANILIST_STATUS_OPTIONS}
            disabled={pending}
          />
        </div>

        <div>
          <label htmlFor={`${formId}-progress`} className={LABEL_CLASS}>
            {t('editListEntryModal.episodesWatched')}
          </label>
          <div className="flex items-center gap-2">
            <input
              id={`${formId}-progress`}
              data-autofocus
              type="number"
              inputMode="numeric"
              min={0}
              max={total ?? undefined}
              step={1}
              value={progress}
              onChange={(event) => setProgress(event.target.value)}
              onBlur={() => setProgress(String(clampProgress(Number(progress), total)))}
              disabled={pending}
              className={`${INPUT_CLASS} w-24 tabular-nums`}
            />
            <span className="text-[13px] text-text-muted tabular-nums">{t('editListEntryModal.ofTotal', { total: total ?? '?' })}</span>
          </div>
        </div>

        <div>
          <label htmlFor={`${formId}-score`} className={LABEL_CLASS}>
            {t('editListEntryModal.score')}
          </label>
          <div className="flex items-center gap-2">
            <input
              id={`${formId}-score`}
              type="number"
              inputMode="decimal"
              min={0}
              max={10}
              step={0.1}
              value={score}
              onChange={(event) => setScore(event.target.value)}
              onBlur={() => setScore(clampScore(score) > 0 ? String(clampScore(score)) : '')}
              disabled={pending}
              aria-describedby={comickOn ? `${formId}-score-hint` : undefined}
              className={`${INPUT_CLASS} w-24 tabular-nums`}
            />
            <span className="text-[13px] text-text-muted tabular-nums">{t('editListEntryModal.ofTotal', { total: 10 })}</span>
          </div>
          {comickOn && (
            <p id={`${formId}-score-hint`} className="mt-1 text-xs text-text-muted">
              {t('editListEntryModal.scoreNotComick')}
            </p>
          )}
        </div>

        {error && (
          <p role="alert" className="text-xs text-state-error select-text">
            {error}
          </p>
        )}
      </form>
    </Modal>
  );
};
