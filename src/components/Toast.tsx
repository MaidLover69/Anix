import React from 'react';
import { createPortal } from 'react-dom';
import { X, CheckCircle, AlertTriangle, AlertCircle, Info } from 'lucide-react';
import clsx from 'clsx';
import { useUIStore } from '../stores/uiStore';
import type { ToastMessage } from '../stores/uiStore';
import { Button } from './ui/Button';
import { t } from '../i18n';
import { useFullscreenElement } from '../hooks/useFullscreen';
import { Sfx } from './Sfx';
import { Meme, MemeImage, useHighModule } from './meme/Meme';

interface ToastContainerProps {
  /**
   * `bottom-right` for ordinary screens; `top-center` on the player, where the bottom
   * edge holds the seek bar and controls.
   */
  placement?: 'bottom-right' | 'top-center';
}

const ICONS: Record<ToastMessage['type'], React.ReactNode> = {
  success: <CheckCircle aria-hidden="true" className="mt-0.5 h-4 w-4 flex-shrink-0 text-state-success" />,
  warning: <AlertTriangle aria-hidden="true" className="mt-0.5 h-4 w-4 flex-shrink-0 text-state-warning" />,
  error: <AlertCircle aria-hidden="true" className="mt-0.5 h-4 w-4 flex-shrink-0 text-state-error" />,
  info: <Info aria-hidden="true" className="mt-0.5 h-4 w-4 flex-shrink-0 text-accent-300" />,
};


export const ToastContainer: React.FC<ToastContainerProps> = ({ placement = 'bottom-right' }) => {
  const toasts = useUIStore((s) => s.toasts);
  const removeToast = useUIStore((s) => s.removeToast);
  const pauseToast = useUIStore((s) => s.pauseToast);
  const resumeToast = useUIStore((s) => s.resumeToast);
  const high = useHighModule();

  // Only the fullscreen element is painted while fullscreen, so toasts follow it.
  const fullscreenElement = useFullscreenElement();

  // The live region stays mounted while empty so that additions are announced. It is the only
  // live region: a role on each toast as well would announce it twice.
  return createPortal(
    <div
      aria-live="polite"
      aria-relevant="additions"
      className={clsx(
        'pointer-events-none fixed z-[80] flex w-full flex-col gap-2 px-4',
        placement === 'top-center'
          ? 'left-1/2 top-24 max-w-[480px] -translate-x-1/2 items-center'
          : 'bottom-6 end-2 max-w-[392px] items-stretch'
      )}
    >
      {toasts.map((toast) => {
        // On High, a toast with a meme spot shows that spot's image instead of its icon (and no sparkle beside it).
        const image = toast.meme && high?.spotImage(toast.meme);
        return (
          <div
            key={toast.id}
            // Paused while the pointer or keyboard focus is on it, so it can't vanish mid-read.
            onPointerEnter={() => pauseToast(toast.id)}
            onPointerLeave={(e) => {
              if (!e.currentTarget.contains(document.activeElement)) resumeToast(toast.id);
            }}
            onFocus={() => pauseToast(toast.id)}
            onBlur={(e) => {
              const toastEl = e.currentTarget;
              if (!toastEl.contains(e.relatedTarget as Node | null) && !toastEl.matches(':hover')) {
                resumeToast(toast.id);
              }
            }}
            // Springs in on ordinary screens; over the player it just appears, so nothing moves over the picture.
            className={clsx(
              'ui-toast pointer-events-auto relative flex max-w-full items-start gap-3 rounded-xl border border-border-strong bg-bg-elevated py-3 ps-4 pe-2 shadow-pop',
              placement === 'bottom-right' && 'ui-toast-in'
            )}
          >
            {image ? <MemeImage name={image} /> : ICONS[toast.type]}
            <div className="flex min-w-0 flex-1 flex-col">
              <span className="break-words text-[13px] font-medium leading-5 text-text-primary select-text">
                {toast.meme ? <Meme spot={toast.meme} plain={toast.title} /> : toast.title}
              </span>
              {toast.message && (
                <p className="mt-0.5 break-words text-xs leading-[18px] text-text-secondary select-text">
                  {toast.message}
                </p>
              )}
            </div>
            {toast.action && (
              <Button
                variant="secondary"
                size="sm"
                className="flex-shrink-0 self-center"
                onClick={() => {
                  toast.action?.onSelect();
                  removeToast(toast.id);
                }}
              >
                {toast.action.label}
              </Button>
            )}
            {toast.art === 'levelUp' && !image && <Sfx text={t('fun.sfxSparkle')} className="fun-sfx-toast" />}
            <Button
              icon
              variant="ghost"
              size="sm"
              aria-label={t('toast.dismiss')}
              onClick={() => removeToast(toast.id)}
              className="-my-1"
            >
              <X aria-hidden="true" className="h-3.5 w-3.5" />
            </Button>
          </div>
        );
      })}
    </div>,
    fullscreenElement ?? document.body
  );
};
