/** A wide "Continue watching" card on Home: the cover as an episode still, a progress ring round
 *  the play button, and a thin bar along the bottom. The play button resumes the episode, the picture
 *  and title open the anime page, and right-click (or Shift+F10) opens the poster menu. */
import React, { useRef, useState } from 'react';
import { Link } from 'react-router';
import { Play, X } from 'lucide-react';
import { CoverThumb } from './library/CoverThumb';
import { categoryLabel, episodeLabel, watchedPercent } from './library/format';
import { distinctEpisodeTitle, isHistoryEntryFinished, watchPath } from '../hooks/watchProgress';
import { useWatchlist } from '../hooks/useLibrary';
import { t } from '../i18n';
import { useHighModule } from './meme/Meme';
import type { HistoryEntry } from '../types';

// The poster menu loads on its first right-click, which keeps it out of the start-up file.
const PosterContextMenu = React.lazy(() => import('./PosterContextMenu').then((m) => ({ default: m.PosterContextMenu })));

export const ContinueCard: React.FC<{ entry: HistoryEntry; className?: string; onRemove?: (entry: HistoryEntry) => void }> = ({
  entry,
  className = '',
  onRemove,
}) => {
  const linkRef = useRef<HTMLAnchorElement>(null);
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null);
  const { data: watchlist = [] } = useWatchlist();
  const high = useHighModule();
  const percent = watchedPercent(entry.position_ms, entry.duration_ms) ?? 0;
  const episode = `${episodeLabel(entry.episode_number)} · ${categoryLabel(entry.category)}`;
  const episodeTitle = distinctEpisodeTitle(entry.episode_number, entry.episode_title);
  // A finished episode goes to the anime page, which knows the next released episode (as in Library › History).
  const finished = isHistoryEntryFinished(entry);

  const openMenu = (event: React.MouseEvent | React.KeyboardEvent) => {
    event.preventDefault();
    const rect = linkRef.current?.getBoundingClientRect();
    setMenuAt(
      'clientX' in event && (event.clientX !== 0 || event.clientY !== 0)
        ? { x: event.clientX, y: event.clientY }
        : { x: (rect?.left ?? 0) + 8, y: (rect?.top ?? 0) + 8 }
    );
  };

  return (
    <div className={`ui-continue-card group/card relative flex flex-shrink-0 snap-start flex-col gap-2 ${className}`}
      onContextMenu={openMenu}
      // Shift+F10 and the menu key from whichever part of the card has focus.
      onKeyDown={(e) => {
        if ((e.key === 'F10' && e.shiftKey) || e.key === 'ContextMenu') openMenu(e);
      }}
    >
      <div className="ui-continue-thumb ui-card relative aspect-video overflow-hidden rounded-xl bg-bg-card">
        {/* For the pointer only: keyboard users reach the anime page through the title below. */}
        <Link to={`/detail/${entry.anilist_id}`} draggable={false} tabIndex={-1} aria-hidden="true" className="absolute inset-0 block">
          <CoverThumb src={entry.cover} className="h-full w-full [&_img]:object-[50%_25%]" />
          {/* Text and the ring sit on the picture in every theme, so they use fixed light-on-dark colours. */}
          <span aria-hidden="true" className="absolute inset-0 bg-gradient-to-t from-black/75 via-black/10 to-transparent" />
          <span aria-hidden="true" className="absolute inset-x-3 bottom-2 flex justify-between gap-2 text-xs font-bold text-white">
            <span className="truncate">{episodeLabel(entry.episode_number)}</span>
            {percent > 0 && <span className="flex-shrink-0 tabular-nums">{t('historyTab.watchedPercent', { percent })}</span>}
          </span>
          <span
            aria-hidden="true"
            title={high?.memeText('contBar', t('episodeItem.watchProgress'))}
            className="ui-hp absolute inset-x-0 bottom-0 h-[3px] bg-white/20"
          >
            <span className="ui-hp-fill block h-full bg-accent-500" style={{ width: `${percent}%` }} />
          </span>
        </Link>
        <Link
          ref={linkRef}
          to={
            finished
              ? `/detail/${entry.anilist_id}`
              : // Only a hint: Watch plays a downloaded episode from its file, else tries this server first.
                watchPath(entry.anilist_id, entry.episode_number, entry.category, null, entry.provider?.trim())
          }
          draggable={false}
          aria-haspopup="menu"
          aria-label={
            finished
              ? t('historyTab.finishedLabel', { title: entry.title, episode })
              : t('historyTab.continueLabel', { title: entry.title, episode })
          }
          className="absolute inset-0 m-auto block h-14 w-14 rounded-full text-white"
        >
          <span aria-hidden="true" className="ui-progress-ring absolute inset-0 grid place-items-center">
            <svg viewBox="0 0 36 36" className="absolute inset-0 -rotate-90">
              <circle cx="18" cy="18" r="15.9" pathLength={100} className="fill-none stroke-white/25 [stroke-width:3.5]" />
              <circle
                cx="18"
                cy="18"
                r="15.9"
                pathLength={100}
                strokeDasharray="100"
                style={{ '--ring-offset': 100 - percent } as React.CSSProperties}
                className="ui-progress-ring-fg fill-none stroke-accent-500 [stroke-linecap:round] [stroke-width:3.5]"
              />
            </svg>
            <span className="grid h-10 w-10 place-items-center rounded-full bg-black/55">
              <Play className="ml-0.5 h-4 w-4 fill-current" />
            </span>
          </span>
        </Link>
      </div>
      {onRemove && (
        <button
          type="button"
          aria-label={t('continueCard.remove', { title: entry.title })}
          title={t('continueCard.remove', { title: entry.title })}
          onClick={(e) => {
            // Focus goes to a neighbouring card, so it does not fall back to the page.
            const card = e.currentTarget.closest('.ui-continue-card');
            const next = card?.nextElementSibling ?? card?.previousElementSibling;
            (next?.querySelector('a:not([aria-hidden])') as HTMLElement | null | undefined)?.focus();
            onRemove(entry);
          }}
          className="dark-scope absolute end-2 top-2 flex h-7 w-7 cursor-pointer items-center justify-center rounded-full bg-black/70 text-white opacity-0 transition-opacity hover:bg-black/90 focus-visible:opacity-100 group-hover/card:opacity-100"
        >
          <X aria-hidden="true" className="h-4 w-4" />
        </button>
      )}
      <Link
        to={`/detail/${entry.anilist_id}`}
        draggable={false}
        title={entry.title}
        className="min-w-0 truncate rounded-sm text-[13px] font-semibold text-text-primary hover:underline"
      >
        <bdi>{entry.title}</bdi>
      </Link>
      {episodeTitle && <span className="-mt-1.5 truncate text-xs text-text-muted">{episodeTitle}</span>}

      {menuAt && (
        <React.Suspense fallback={null}>
          <PosterContextMenu
            target={{ id: entry.anilist_id, title: entry.title, cover: entry.cover, format: null, averageScore: null }}
            status={watchlist.find((w) => w.anilist_id === entry.anilist_id)?.status ?? null}
            at={menuAt}
            onClose={() => setMenuAt(null)}
            returnFocusTo={linkRef.current}
          />
        </React.Suspense>
      )}
    </div>
  );
};
