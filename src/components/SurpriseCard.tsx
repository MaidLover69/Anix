import React, { useCallback, useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { ArrowLeft, ArrowRight } from 'lucide-react';
import clsx from 'clsx';
import { Modal } from './ui/Modal';
import { Button } from './ui/Button';
import { Chip } from './ui/Chip';
import { Spinner } from './ui/Spinner';
import { Switch } from './ui/Switch';
import { useSettings } from '../hooks/useSettings';
import { useStoredChoice } from '../hooks/useStoredChoice';
import { SURPRISE_MODES, type SurpriseMode } from '../lib/discoverFilters';
import { ShimmerImage } from './ShimmerImage';
import { errorMessage } from './ui/ErrorState';
import { mediaFormatLabel } from './library/format';
import { useReducedMotion } from '../hooks/useMediaQuery';
import { t } from '../i18n';
import { Meme } from './meme/Meme';
import type { Media } from '../types';

interface SurpriseCardProps {
  isOpen: boolean;
  onClose: () => void;
  /** A fresh batch of picks to draw from, without any series in `seen`. */
  draw: (seen: Media[], mode: SurpriseMode, hideAdult: boolean) => Promise<Media[]>; // i18n-ignore
  /** Whether the whole set of watched series is known; Normal mode waits for it. */
  watchedReady: boolean;
}

/** How far the card is dragged before letting go skips (left) or opens (right) it. */
const SWIPE_PX = 110;
const FLING_MS = 180;

function plainText(html: string | null): string {
  return (html ?? '').replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();
}

const CardBody: React.FC<Omit<SurpriseCardProps, 'isOpen'>> = ({ onClose, draw, watchedReady }) => {
  const navigate = useNavigate();
  const reducedMotion = useReducedMotion();
  const [pick, setPick] = useState<Media | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [mode, setMode] = useStoredChoice<SurpriseMode>('surprise-mode', SURPRISE_MODES, 'normal');
  const hideAdultSetting = useSettings().data?.hide_adult_content !== false;
  const [adultChoice, setHideAdult] = useState<boolean | null>(null);
  const hideAdult = adultChoice ?? hideAdultSetting;
  const [dx, setDx] = useState(0);
  const [flinging, setFlinging] = useState<'left' | 'right' | null>(null);
  const queue = useRef<Media[]>([]);
  const seen = useRef<Media[]>([]);
  // Only the latest draw may answer: a switch can change while one is loading.
  const latest = useRef(0);
  // Latched: a later library change does not replace the card on screen.
  const known = useRef(false);
  known.current ||= watchedReady;
  const waiting = mode === 'normal' && !known.current;
  const drag = useRef<{ x: number; id: number } | null>(null);

  const next = useCallback(async () => {
    const run = ++latest.current;
    setError(null);
    try {
      if (queue.current.length === 0) {
        const fresh = await draw(seen.current, mode, hideAdult);
        if (run !== latest.current) return;
        queue.current = fresh.sort(() => Math.random() - 0.5);
      }
      const nextPick = queue.current.shift();
      if (!nextPick) throw new Error(t('surpriseCard.seenEverything'));
      seen.current.push(nextPick);
      setPick(nextPick);
    } catch (err) {
      if (run !== latest.current) return;
      setError(err);
    }
    // Reset together with the new pick, so the flung card does not snap back while the batch loads.
    setDx(0);
    setFlinging(null);
  }, [draw, mode, hideAdult]);

  useEffect(() => {
    // A new mode or 18+ choice starts a new batch.
    queue.current = [];
    if (!waiting) return void next();
    latest.current++;
    setPick(null);
    setError(null);
  }, [next, waiting]);

  const open = useCallback(() => {
    if (!pick) return;
    navigate(`/detail/${pick.id}`);
    onClose();
  }, [pick, navigate, onClose]);

  const leave = (direction: 'left' | 'right') => {
    if (!pick || flinging) return;
    const done = direction === 'left' ? () => void next() : open;
    if (reducedMotion) return done();
    setFlinging(direction);
    window.setTimeout(done, FLING_MS);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowLeft') {
      e.preventDefault();
      leave('left');
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      leave('right');
    }
  };

  const offset = flinging === 'left' ? -480 : flinging === 'right' ? 480 : dx;
  const caption = pick
    ? [mediaFormatLabel(pick.format), pick.season_year, pick.average_score ? `${pick.average_score}%` : null]
        .filter(Boolean)
        .join(' · ')
    : '';

  return (
    <div onKeyDown={onKeyDown} className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div role="group" aria-label={t('surpriseCard.mode')} className="flex gap-2">
          {SURPRISE_MODES.map((value) => (
            <Chip key={value} selected={mode === value} onClick={() => setMode(value)}>
              {t(value === 'normal' ? 'surpriseCard.modeNormal' : 'surpriseCard.modeRandom')}
            </Chip>
          ))}
        </div>
        <label className="flex cursor-pointer items-center gap-2 text-[13px] text-text-secondary">
          <Switch checked={hideAdult} onChange={setHideAdult} />
          {t('surpriseCard.hideAdult')}
        </label>
      </div>
      <div className="relative flex min-h-[320px] items-center justify-center overflow-hidden p-2">
        {error ? (
          <p role="alert" className="text-center text-[13px] text-state-error">
            {t('surpriseCard.couldNotPick', { error: errorMessage(error) })}
          </p>
        ) : !pick ? (
          <Spinner label={t('surpriseCard.picking')} />
        ) : (
          <div
            key={pick.id}
            aria-live="polite"
            onPointerDown={(e) => {
              if (e.button !== 0 || flinging) return;
              drag.current = { x: e.clientX, id: e.pointerId };
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => {
              if (drag.current?.id === e.pointerId) setDx(e.clientX - drag.current.x);
            }}
            onPointerUp={(e) => {
              if (drag.current?.id !== e.pointerId) return;
              drag.current = null;
              if (dx <= -SWIPE_PX) leave('left');
              else if (dx >= SWIPE_PX) leave('right');
              else setDx(0);
            }}
            onPointerCancel={() => {
              drag.current = null;
              setDx(0);
            }}
            style={{
              transform: `translateX(${offset}px) rotate(${offset / 30}deg)`,
              opacity: flinging ? 0 : 1,
            }}
            className={clsx(
              'ui-card grid w-full cursor-grab touch-none select-none grid-cols-[minmax(8rem,12rem)_1fr] items-center gap-6 rounded-2xl border border-border bg-bg-card p-5 active:cursor-grabbing',
              // Following the pointer has no delay; letting go eases back or away.
              drag.current === null && !reducedMotion && 'transition-[transform,opacity] duration-200 ease-out'
            )}
          >
            <ShimmerImage
              src={pick.cover_image.large || pick.cover_image.extra_large}
              alt=""
              className="ui-surprise-poster pointer-events-none aspect-[2/3] w-full rounded-lg shadow-pop"
            />
            <div className="flex min-w-0 flex-col gap-2">
              <h3 className="text-2xl font-black leading-tight text-text-primary line-clamp-3">
                {pick.title.english || pick.title.user_preferred || pick.title.romaji || t('surpriseCard.untitled')}
              </h3>
              {(caption || pick.genres.length > 0) && (
                <div className="flex flex-wrap gap-1.5">
                  {caption && <Chip>{caption}</Chip>}
                  {pick.genres.slice(0, 3).map((genre) => (
                    <Chip key={genre}>{genre}</Chip>
                  ))}
                </div>
              )}
              <p className="text-[13px] leading-5 text-text-muted line-clamp-5">{plainText(pick.description)}</p>
            </div>
          </div>
        )}
      </div>
      {/* Left to right in every language: skip flings left (←), open flings right (→). */}
      <div dir="ltr" className="flex items-center justify-between gap-3">
        <Button variant="neutral" onClick={() => (error ? void next() : leave('left'))} disabled={!pick && !error}>
          <ArrowLeft aria-hidden="true" className="h-4 w-4" />
          {error ? t('common.tryAgain') : t('surpriseCard.skip')}
        </Button>
        <span dir="auto" className="text-xs text-text-muted">
          {t('surpriseCard.dragHint')}
        </span>
        <Button variant="primary" onClick={() => leave('right')} disabled={!pick}>
          {t('surpriseCard.open')}
          <ArrowRight aria-hidden="true" className="h-4 w-4" />
        </Button>
      </div>
    </div>
  );
};

/** "Surprise me": one random pick at a time; skip it (←, drag left) or open it (→, drag right). */
export const SurpriseCard: React.FC<SurpriseCardProps> = ({ isOpen, onClose, draw, watchedReady }) => (
  <Modal isOpen={isOpen} onClose={onClose} title={<Meme spot="surprise" plain={t('surpriseCard.title')} />} size="xl">
    {/* Mounted only while open, so each visit starts with a new pick. */}
    {isOpen && <CardBody onClose={onClose} draw={draw} watchedReady={watchedReady} />}
  </Modal>
);
