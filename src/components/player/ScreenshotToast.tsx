import React, { useEffect } from 'react';
import { t } from '../../i18n';

const SHOW_MS = 6000;

interface ScreenshotToastProps {
  /** When the last screenshot was saved; a new value shows the toast again. */
  savedAt: number | null;
  onOpenFolder: () => void;
  onDismiss: () => void;
}

/** "Screenshot saved · Open folder", in the player so it also shows in fullscreen. */
export const ScreenshotToast: React.FC<ScreenshotToastProps> = ({ savedAt, onOpenFolder, onDismiss }) => {
  useEffect(() => {
    if (savedAt === null) return;
    const timer = window.setTimeout(onDismiss, SHOW_MS);
    return () => window.clearTimeout(timer);
  }, [savedAt, onDismiss]);

  if (savedAt === null) return null;
  return (
    <div
      role="status"
      // The player root is left to right; the text in this card follows the page.
      dir={document.documentElement.dir || 'ltr'}
      className="absolute bottom-28 left-4 z-30 flex items-center gap-3 rounded-md bg-black/80 px-3 py-2 text-[13px] text-white"
    >
      <span>{t('playerPicture.shotSaved')}</span>
      <button
        type="button"
        onClick={() => {
          onOpenFolder();
          onDismiss();
        }}
        className="cursor-pointer rounded-sm font-medium text-accent-300 underline-offset-2 transition-colors hover:underline"
      >
        {t('playerPicture.shotOpenFolder')}
      </button>
    </div>
  );
};
