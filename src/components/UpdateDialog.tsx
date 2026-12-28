import React, { useEffect, useState } from 'react';
import { Download, RotateCw } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Dialog } from './Dialog';
import { Button } from './ui/Button';
import { Spinner } from './ui/Spinner';
import { errorMessage } from './ui/ErrorState';
import { useUIStore } from '../stores/uiStore';
import { useCheckUpdate } from '../hooks/useSettings';
import { useOpenExternal } from '../hooks/useOpenExternal';
import type { UpdateInstallSupport } from '../types';
import { locale, t } from '../i18n';
import { Meme, MemeImage } from './meme/Meme';

type InstallState =
  | { step: 'idle' }
  | { step: 'installing'; fraction: number | null }
  | { step: 'installed' }
  | { step: 'failed'; message: string };

// Long enough to notice the restart button while something else is on screen.
const INSTALLED_TOAST_MS = 15_000;

/** The update window; loaded when it first opens (`useUpdatePrompt` in `router.tsx` opens it by itself). */
export const UpdateDialog: React.FC = () => {
  const updateDialogOpen = useUIStore((s) => s.updateDialogOpen);
  const setUpdateDialogOpen = useUIStore((s) => s.setUpdateDialogOpen);
  const { data: updateInfo } = useCheckUpdate();
  const showToast = useUIStore((s) => s.showToast);
  const openExternal = useOpenExternal();
  const [install, setInstall] = useState<InstallState>({ step: 'idle' });
  // Install shows only for an AppImage Anix may replace; other packages use the download page.
  const support = useQuery<UpdateInstallSupport>({
    queryKey: ['updateInstallSupport'],
    queryFn: () => invoke<UpdateInstallSupport>('get_update_install_support'), // i18n-ignore
    enabled: updateDialogOpen,
    staleTime: Infinity,
    retry: false,
  }).data;

  const installing = install.step === 'installing';
  useEffect(() => {
    if (!installing) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<number>('update-progress', (event) => {
      setInstall((current) => (current.step === 'installing' ? { step: 'installing', fraction: event.payload } : current));
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [installing]);

  if (!updateInfo) return null;

  const published = updateInfo.published_at ? new Date(updateInfo.published_at) : null;
  const publishedLabel =
    published && !Number.isNaN(published.getTime()) ? published.toLocaleDateString(locale()) : null;
  const canInstall = Boolean(updateInfo.appimage && support?.appimage);
  // The installation goes on when the window is closed; the result then comes as a toast.
  const close = () => setUpdateDialogOpen(false);
  const isClosed = () => !useUIStore.getState().updateDialogOpen;

  const runInstall = async () => {
    setInstall({ step: 'installing', fraction: null });
    try {
      await invoke<string>('install_update');
      setInstall({ step: 'installed' });
      if (isClosed()) {
        showToast({
          type: 'success',
          title: t('updateDialog.installed', { version: updateInfo.version }),
          duration: INSTALLED_TOAST_MS,
          action: { label: t('updateDialog.restartNow'), onSelect: () => void restart() },
        });
      }
    } catch (err) {
      const message = errorMessage(err, t('updateDialog.installFailed'));
      setInstall({ step: 'failed', message });
      if (isClosed()) showToast({ type: 'error', title: t('updateDialog.installFailed'), message });
    }
  };

  const restart = async () => {
    try {
      await invoke('restart_after_update');
    } catch (err) {
      setInstall({ step: 'failed', message: errorMessage(err, t('updateDialog.restartFailed')) });
    }
  };

  const openPage = (
    <Button
      variant={canInstall ? 'ghost' : 'primary'}
      data-autofocus={canInstall ? undefined : true}
      disabled={installing}
      onClick={() => {
        openExternal(updateInfo.release_url);
        setUpdateDialogOpen(false);
      }}
    >
      {!canInstall && <Download aria-hidden="true" className="h-4 w-4" />}
      {t('updateDialog.openPage')}
    </Button>
  );

  const percent = install.step === 'installing' && install.fraction !== null ? Math.round(install.fraction * 100) : null;

  return (
    <Dialog
      isOpen={updateDialogOpen}
      onClose={close}
      title={
        updateInfo.switch_build ? (
          t('updateDialog.switchTitle', { version: updateInfo.version })
        ) : installing ? (
          t('updateDialog.title', { version: updateInfo.version })
        ) : (
          <Meme spot="upd" plain={t('updateDialog.title', { version: updateInfo.version })} />
        )
      }
      maxWidth="max-w-md"
      footer={
        install.step === 'installed' ? (
          <>
            <Button variant="ghost" onClick={close}>
              {t('updateDialog.later')}
            </Button>
            <Button variant="primary" data-autofocus onClick={restart}>
              <RotateCw aria-hidden="true" className="h-4 w-4" />
              {t('updateDialog.restartNow')}
            </Button>
          </>
        ) : (
          <>
            <Button variant="ghost" onClick={close}>
              {installing ? t('common.close') : t('updateDialog.later')}
            </Button>
            {openPage}
            {canInstall && (
              <Button variant="primary" data-autofocus onClick={runInstall} disabled={installing}>
                {installing ? <Spinner size="sm" label={t('updateDialog.installingLabel')} /> : <Download aria-hidden="true" className="h-4 w-4" />}
                {installing
                  ? t('updateDialog.installing')
                  : install.step === 'failed'
                    ? t('common.tryAgain')
                    : t('updateDialog.install')}
              </Button>
            )}
          </>
        )
      }
    >
      <div className="flex flex-col gap-2">
        {!installing && !updateInfo.switch_build && <MemeImage name="kirei-rejoice" className="meme-dlg-img" />}
        {publishedLabel && <p className="text-xs text-text-muted">{t('updateDialog.released', { date: publishedLabel })}</p>}
        <h3 className="text-[13px] font-medium text-text-primary">{t('updateDialog.releaseNotes')}</h3>
        <div className="max-h-56 overflow-y-auto whitespace-pre-wrap rounded-md ui-card bg-bg-card p-3 text-[13px] leading-relaxed text-text-secondary select-text">
          {updateInfo.changelog || t('updateDialog.noNotes')}
        </div>
        {updateInfo.switch_build && <p className="text-xs text-text-secondary">{t('updateDialog.switchHint')}</p>}
        {canInstall && install.step === 'idle' && (
          <p className="text-xs text-text-muted">{t('updateDialog.installHint')}</p>
        )}
        {!canInstall && support?.kind === 'appimage' && support.reason && (
          <p className="break-words text-xs text-text-muted select-text">{support.reason}</p>
        )}
        {!canInstall && support?.kind === 'package' && (
          <p className="text-xs text-text-muted">{t('updateDialog.packageHint')}</p>
        )}
        {!canInstall && support?.kind === 'flatpak' && (
          <p className="text-xs text-text-muted">{t('updateDialog.flatpakHint')}</p>
        )}
        {installing && (
          <div aria-live="polite" className="flex flex-col gap-1.5">
            <div
              role="progressbar"
              aria-label={t('updateDialog.downloadingLabel')}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent ?? undefined}
              className="h-1.5 w-full overflow-hidden rounded-full bg-ink/10"
            >
              <div className="h-full rounded-full bg-accent-500" style={{ width: `${percent ?? 5}%` }} />
            </div>
            <p className="flex items-center gap-3 text-xs text-text-muted">
              <MemeImage name="archer-unlimited-blade-works" className="meme-row-md" />
              <span>
                {percent !== null && percent < 100 ? (
                  <Meme spot="updDl" plain={t('updateDialog.downloadingPercent', { percent })} />
                ) : (
                  t('updateDialog.checkingInstalling')
                )}
              </span>
            </p>
          </div>
        )}
        {install.step === 'installed' && (
          <p role="status" className="text-xs text-state-success">
            {t('updateDialog.installed', { version: updateInfo.version })}
          </p>
        )}
        {install.step === 'failed' && (
          <p role="alert" className="break-words text-xs text-state-error select-text">
            {install.message}
          </p>
        )}
      </div>
    </Dialog>
  );
};
