import React, { useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { formatTime } from './format';
import { showResumeToast } from '../../lib/resumeToast';
import { t } from '../../i18n';

const TOAST_MS = 6000;
/** The engine's first position report is waited for this long before the toast is dropped. */
const WAIT_MS = 5000;

interface ResumeToastProps {
  videoRef: RefObject<HTMLVideoElement>;
  /** Seconds the episode was meant to resume from (0 for none). */
  savedSeconds: number;
  /** The stream is loaded and playing from where the engine started it. */
  ready: boolean;
  onStartOver: () => void;
}

/** "Resumed at 12:34 · Start over", once, a few seconds, when playback really began from a saved position. */
export const ResumeToast: React.FC<ResumeToastProps> = ({ videoRef, savedSeconds, ready, onStartOver }) => {
  const [open, setOpen] = useState(false);
  // Once per load, however often the player's state changes after it.
  const decided = useRef(false);

  useEffect(() => {
    const video = videoRef.current;
    if (!ready || !video || savedSeconds <= 0 || decided.current) return;
    const decide = () => {
      if (video.currentTime <= 0) return false;
      video.removeEventListener('timeupdate', decide);
      window.clearTimeout(giveUp);
      decided.current = true;
      if (showResumeToast(savedSeconds, video.currentTime)) setOpen(true);
      return true;
    };
    const giveUp = window.setTimeout(() => video.removeEventListener('timeupdate', decide), WAIT_MS);
    if (!decide()) video.addEventListener('timeupdate', decide);
    return () => {
      video.removeEventListener('timeupdate', decide);
      window.clearTimeout(giveUp);
    };
  }, [videoRef, ready, savedSeconds]);

  useEffect(() => {
    if (!open) return;
    const timer = window.setTimeout(() => setOpen(false), TOAST_MS);
    return () => window.clearTimeout(timer);
  }, [open]);

  if (!open) return null;
  return (
    <div
      role="status"
      dir={document.documentElement.dir || 'ltr'}
      className="absolute bottom-28 left-6 z-20 flex items-center gap-3 rounded-md border border-white/20 bg-black/80 py-1.5 pe-2 ps-3 text-[13px] text-white shadow-pop"
    >
      <span className="tabular-nums">{t('playerEnd.resumedAt', { time: formatTime(savedSeconds) })}</span>
      <button
        type="button"
        onClick={() => {
          setOpen(false);
          onStartOver();
        }}
        onMouseDown={(e) => e.preventDefault()}
        className="h-7 rounded px-2 font-semibold cursor-pointer transition-colors hover:bg-white/15"
      >
        {t('playerEnd.startOver')}
      </button>
    </div>
  );
};
