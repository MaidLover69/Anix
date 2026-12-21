import React, { useEffect, useId, useRef, useState } from 'react';
import { Link, useViewTransitionState } from 'react-router';
import { Bookmark } from 'lucide-react';
import clsx from 'clsx';
import { ShimmerImage } from './ShimmerImage';
import type { Media } from '../types';
import { useWatchlist, useToggleWatchlist } from '../hooks/useLibrary';
import { useQuickPeek } from './QuickPeek';
import { hexToChannels } from './AmbientGlow';
import { prefersLessMotion } from '../lib/motion';
import { t } from '../i18n';
import { useFunMode } from '../hooks/useSettings';
import { Meme, useHighModule } from './meme/Meme';

interface AnimeCardProps {
  media: Media;
  className?: string;
  showProgress?: number; // 0..100
  style?: React.CSSProperties;
  /** The quick look on hover and keyboard focus (on by default). */
  peek?: boolean;
}

// The poster menu loads on its first right-click, which keeps it out of the start-up file.
const PosterContextMenu = React.lazy(() => import('./PosterContextMenu').then((m) => ({ default: m.PosterContextMenu })));
// The quick look loads on first use, which keeps it out of the start-up file.
const QuickPeekCard = React.lazy(() => import('./QuickPeekCard').then((m) => ({ default: m.QuickPeekCard })));

const BADGE_CLASS =
  'rounded-sm bg-black/70 px-1.5 py-0.5 text-[11px] font-semibold leading-[14px] text-white';

// One card per anime takes part in the cover transition: two elements with the same transition name
// make the browser skip it, and the same title often sits in two rails. The clicked card claims it;
// otherwise (going back) the first card rendered does.
const coverOwner = new Map<number, string>();

export const AnimeCard: React.FC<AnimeCardProps> = ({
  media,
  className = '',
  showProgress,
  style,
  peek = true,
}) => {
  const rootRef = useRef<HTMLDivElement>(null);
  const linkRef = useRef<HTMLAnchorElement>(null);
  const detailPath = `/detail/${media.id}`;
  // True while a view transition to or from this card's anime page runs.
  const opening = useViewTransitionState(detailPath);
  const peekId = useId();
  if (opening && !coverOwner.has(media.id)) coverOwner.set(media.id, peekId);
  const ownsCover = opening && coverOwner.get(media.id) === peekId;
  useEffect(() => {
    if (!opening && coverOwner.get(media.id) === peekId) coverOwner.delete(media.id);
  }, [opening, media.id, peekId]);
  useEffect(
    () => () => {
      if (coverOwner.get(media.id) === peekId) coverOwner.delete(media.id);
    },
    [media.id, peekId]
  );
  const quickPeek = useQuickPeek();
  const peekOpen = peek && quickPeek.isOpen;
  // One shared query for every card on screen instead of a lookup per card.
  const { data: watchlist = [] } = useWatchlist();
  const listEntry = watchlist.find((entry) => entry.anilist_id === media.id);
  const inWatchlist = listEntry !== undefined;
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null);
  const toggleWatchlistMutation = useToggleWatchlist();
  const fun = useFunMode();
  const high = useHighModule();

  const title =
    media.title.english ||
    media.title.user_preferred ||
    media.title.romaji ||
    t('animeCard.untitled');

  const coverUrl =
    media.cover_image.extra_large ||
    media.cover_image.large ||
    null;

  const handleWatchlistClick = () => {
    toggleWatchlistMutation.mutate({
      anilistId: media.id,
      title,
      cover: coverUrl,
      format: media.format,
      averageScore: media.average_score,
      episodes: media.episodes,
      inWatchlist,
    });
  };

  // Right-click opens the menu at the pointer; Shift+F10 and the menu key open it on the poster.
  const openMenu = (event: React.MouseEvent | React.KeyboardEvent) => {
    event.preventDefault();
    quickPeek.closeNow();
    const fromKeyboard = !('clientX' in event) || (event.clientX === 0 && event.clientY === 0);
    if (fromKeyboard) {
      const rect = linkRef.current?.getBoundingClientRect();
      setMenuAt({ x: (rect?.left ?? 0) + 8, y: (rect?.top ?? 0) + 8 });
    } else {
      setMenuAt({ x: event.clientX, y: event.clientY });
    }
  };

  // Hover tilts the card a little toward the pointer (themes.css › .ui-anime-card).
  const tilt = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.pointerType === 'touch' || prefersLessMotion()) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const x = (event.clientX - rect.left) / rect.width - 0.5;
    const y = (event.clientY - rect.top) / rect.height - 0.5;
    event.currentTarget.style.setProperty('--ry', `${(x * 8).toFixed(2)}deg`);
    event.currentTarget.style.setProperty('--rx', `${(-y * 6).toFixed(2)}deg`);
  };
  const untilt = (event: React.PointerEvent<HTMLDivElement>) => {
    event.currentTarget.style.removeProperty('--rx');
    event.currentTarget.style.removeProperty('--ry');
    if (peek) quickPeek.requestClose();
  };
  const coverRgb = hexToChannels(media.cover_image.color);

  const caption = [media.season_year, media.genres?.[0]].filter(Boolean).join(' · ');
  const format = media.format && media.format !== 'TV' ? media.format.replace(/_/g, ' ') : null;
  const score = media.average_score;
  // High: an S-rank badge for the best scores.
  const sRank = !!high && score !== null && score !== undefined && score >= 85;
  const watchlistLabel = t(
    inWatchlist ? 'animeCard.removeFromWatchlist' : fun ? 'fun.addToParty' : 'animeCard.addToWatchlist',
    { title }
  );

  return (
    <div
      ref={rootRef}
      className={`ui-anime-card group relative flex flex-col flex-shrink-0 select-none ${className}`}
      style={coverRgb ? ({ ...style, '--cover-rgb': coverRgb } as React.CSSProperties) : style}
      onContextMenu={openMenu}
      onPointerEnter={peek ? (e) => e.pointerType !== 'touch' && quickPeek.requestOpen() : undefined}
      onPointerMove={tilt}
      onPointerLeave={untilt}
      onPointerDown={
        peek
          ? (e) => {
              // Opening the card closes its quick look; a press inside the quick look does not.
              if (linkRef.current?.contains(e.target as Node)) quickPeek.closeNow();
            }
          : undefined
      }
      onFocus={
        peek
          ? (e) => {
              // Keyboard focus only; a click focuses the link too and must not open it.
              if (e.target instanceof HTMLElement && e.target.matches(':focus-visible')) quickPeek.requestOpen();
            }
          : undefined
      }
      onBlur={
        peek
          ? (e) => {
              if (!rootRef.current?.contains(e.relatedTarget as Node | null)) quickPeek.closeNow();
            }
          : undefined
      }
      onKeyDown={
        peekOpen
          ? (e) => {
              if (e.key !== 'Escape') return;
              e.stopPropagation();
              const inside = document.activeElement !== linkRef.current;
              quickPeek.closeNow();
              if (inside) linkRef.current?.focus();
            }
          : undefined
      }
    >
      {/* What lifts and tilts on hover: the poster, its bookmark button and its quick look together. */}
      <div className="ui-card-tilt relative flex flex-col">
        <Link
          ref={linkRef}
          to={detailPath}
          // The cover moves over into the anime page where the browser can (detail.css); a plain fade otherwise.
          viewTransition={!prefersLessMotion()}
          draggable={false}
          aria-describedby={peekOpen ? peekId : undefined}
          aria-haspopup="menu"
          onClick={() => coverOwner.set(media.id, peekId)}
          onKeyDown={(e) => {
            if ((e.key === 'F10' && e.shiftKey) || e.key === 'ContextMenu') openMenu(e);
          }}
          className="flex flex-col rounded-xl"
        >
          <div className={clsx('relative w-full aspect-[2/3] rounded-xl overflow-hidden ui-card bg-bg-card', ownsCover && 'ui-vt-cover')}>
            <ShimmerImage
              src={coverUrl}
              alt=""
              className="w-full h-full transition-transform duration-150 group-hover:scale-[1.04]"
            />

            {format && <span className={clsx(BADGE_CLASS, 'absolute start-2 top-2')}>{format}</span>}

            {score !== null && score !== undefined && (
              <span className={clsx(BADGE_CLASS, 'absolute end-2 top-2 tabular-nums', sRank && 'meme-srank')}>
                {sRank ? <Meme spot="sRank" plain={`${score}%`} vars={{ sc: score }} /> : `${score}%`}
              </span>
            )}

            {showProgress !== undefined && showProgress > 0 && (
              <div className="absolute bottom-0 start-0 end-0 h-1 bg-white/20">
                <div
                  className="h-full bg-accent-500"
                  style={{ width: `${Math.min(100, Math.max(0, showProgress))}%` }}
                />
              </div>
            )}
          </div>

          <h3 title={title} className="mt-2 text-[13px] font-medium leading-[18px] text-text-primary line-clamp-2">
            <bdi>{title}</bdi>
          </h3>
          {caption && <span className="mt-0.5 truncate text-xs text-text-muted">{caption}</span>}
        </Link>

        {/* A sibling of the link, not a child: a button inside a link is invalid and unreachable by keyboard. */}
        <button
          type="button"
          onClick={handleWatchlistClick}
          aria-label={watchlistLabel}
          title={high?.memeText(inWatchlist ? 'bmRemove' : 'bmAdd', watchlistLabel)}
          aria-pressed={inWatchlist}
          className={clsx(
            'absolute start-2 flex h-8 w-8 items-center justify-center rounded-md bg-black/70 cursor-pointer transition-[opacity,background-color] hover:bg-black/90',
            format ? 'top-9' : 'top-2',
            // The chip is always black, so the saved state uses a fixed light colour in every theme.
            inWatchlist
              ? 'text-white'
              : 'tv-reveal text-white opacity-0 focus-visible:opacity-100 group-hover:opacity-100'
          )}
        >
          <Bookmark aria-hidden="true" className={clsx('h-4 w-4', inWatchlist && 'fill-current')} />
        </button>

        {peekOpen && (
          <React.Suspense fallback={null}>
            <QuickPeekCard id={peekId} media={media} title={title} />
          </React.Suspense>
        )}
      </div>

      {menuAt && (
        <React.Suspense fallback={null}>
          <PosterContextMenu
            target={{
              id: media.id,
              title,
              cover: coverUrl,
              format: media.format,
              averageScore: media.average_score,
            }}
            status={listEntry?.status ?? null}
            at={menuAt}
            onClose={() => setMenuAt(null)}
            returnFocusTo={linkRef.current}
          />
        </React.Suspense>
      )}
    </div>
  );
};
