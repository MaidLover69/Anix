import React from 'react';
import { Play } from 'lucide-react';
import { ShimmerImage } from '../ShimmerImage';
import { prefersLessMotion } from '../../lib/motion';
import { t } from '../../i18n';

/** What follows this episode: the next one, or at a finale the first of the sequel. */
export interface UpNextInfo {
  kind: 'episode' | 'sequel';
  /** "Episode 5", or the sequel's title. */
  label: string;
  title: string | null;
  image: string | null;
  /** A countdown runs and ends in the next episode (autoplay on, or an episode queued). */
  auto: boolean;
  play: () => void;
}

interface UpNextCardProps {
  info: UpNextInfo;
  /** Seconds left of the countdown; null while the card waits. */
  left: number | null;
  total: number;
  /** Stacked above the skip button. */
  onPlay: () => void;
  onCancel: () => void;
  onWatchCredits: () => void;
}

const RING = 2 * Math.PI * 14;

/**
 * The corner card of the last seconds: what is next, a countdown, Play now / Cancel / Watch
 * credits. It is a region, not a dialog: it never takes focus and the player's keys keep working
 * (Enter plays now and Esc cancels while it shows, handled by the player).
 */
export const UpNextCard: React.FC<UpNextCardProps> = ({ info, left, total, onPlay, onCancel, onWatchCredits }) => {
  const counting = left !== null;
  const seconds = counting ? Math.max(1, Math.ceil(left)) : 0;
  const still = prefersLessMotion();
  const heading = info.kind === 'sequel' ? t('playerEnd.nextSeason') : t('playerEnd.upNext');
  const button =
    'h-8 rounded-md px-3 text-[13px] font-medium cursor-pointer transition-colors';
  return (
    <section
      aria-label={heading}
      dir={document.documentElement.dir || 'ltr'}
      className={`${still ? '' : 'player-slide-in '}absolute bottom-28 right-6 z-20 flex w-72 flex-col gap-2 rounded-lg border border-white/25 bg-black/80 p-3 text-white shadow-pop`}
    >
      <p className="text-xs font-semibold uppercase tracking-wide text-white/70">{heading}</p>
      <div className="flex items-center gap-3">
        {info.image && (
          <ShimmerImage src={info.image} alt="" className="aspect-video w-24 flex-shrink-0 overflow-hidden rounded-md" />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate text-[13px] font-semibold">{info.label}</p>
          {info.title && <p className="line-clamp-2 text-xs text-white/70">{info.title}</p>}
        </div>
        {counting && (
          <span className="relative flex h-9 w-9 flex-shrink-0 items-center justify-center text-sm font-semibold tabular-nums" aria-hidden="true">
            {!still && (
              <svg viewBox="0 0 32 32" className="absolute inset-0 h-full w-full -rotate-90">
                <circle cx="16" cy="16" r="14" fill="none" stroke="currentColor" strokeOpacity="0.25" strokeWidth="2" />
                <circle
                  cx="16"
                  cy="16"
                  r="14"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2"
                  strokeDasharray={RING}
                  strokeDashoffset={RING * (1 - Math.min(1, Math.max(0, left / total)))}
                />
              </svg>
            )}
            {seconds}
          </span>
        )}
      </div>
      <div className="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onClick={onPlay}
          onMouseDown={(e) => e.preventDefault()}
          title={t('playerEnd.playNowWithKey')}
          className={`${button} inline-flex items-center gap-1.5 bg-white text-black hover:bg-white/85`}
        >
          <Play aria-hidden="true" className="h-3.5 w-3.5 fill-current" />
          {t('playerEnd.playNow')}
        </button>
        {counting && (
          <button
            type="button"
            onClick={onCancel}
            onMouseDown={(e) => e.preventDefault()}
            title={t('playerEnd.cancelWithKey')}
            className={`${button} border border-white/30 hover:bg-white/15`}
          >
            {t('common.cancel')}
          </button>
        )}
        <button
          type="button"
          onClick={onWatchCredits}
          onMouseDown={(e) => e.preventDefault()}
          title={counting ? undefined : t('playerEnd.dismissWithKey')}
          className={`${button} hover:bg-white/15`}
        >
          {t('playerEnd.watchCredits')}
        </button>
      </div>
      <span className="sr-only" aria-live="polite">
        {counting ? t('playerEnd.startsIn', { label: info.label, seconds: total }) : ''}
      </span>
    </section>
  );
};
