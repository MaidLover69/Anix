import React, { useEffect, useMemo, useState } from 'react';
import type { RefObject } from 'react';
import { Slider } from './Slider';
import { formatTime } from './format';
import { rangeAt } from '../../lib/timelineRanges';
import { chapterAt, chapterTicks } from '../../lib/timelineRanges';
import type { Chapter, TimelineRange } from '../../lib/timelineRanges';
import { useSeekThumbs } from '../../hooks/useSeekThumbs';
import { thumbTile, tileCss } from '../../lib/seekThumbs';
import { usePlayerStore } from '../../stores/playerStore';
import { t } from '../../i18n';

const partName = (range: TimelineRange | null) =>
  range ? t(range.kind === 'intro' ? 'playerInput.opening' : range.kind === 'outro' ? 'playerInput.ending' : 'playerEnd.partRecap') : null;

interface PlayerTimelineProps {
  videoRef: RefObject<HTMLVideoElement>;
  /** Seconds; 0 while unknown. */
  duration: number;
  onSeek: (time: number) => void;
  /** Opening and ending, tinted on the bar and named when the pointer is over them. */
  ranges?: TimelineRange[];
  /** Chapter starts (embedded mpv, local files), drawn as ticks and named when the pointer is over them. */
  chapters?: Chapter[];
  /** Shown but not movable (a watch party guest follows the host). */
  locked?: boolean;
  /** Ticks for the episode's bookmarks (fractions of the duration). */
  bookmarkTicks?: { id: number; fraction: number }[];
}

const NO_RANGES: TimelineRange[] = [];
const NO_CHAPTERS: Chapter[] = [];
const NO_TICKS: { id: number; fraction: number }[] = [];
const TIME_EVENTS = ['timeupdate', 'seeking', 'seeked', 'progress', 'loadedmetadata', 'emptied'] as const;

/**
 * Timecodes and seek bar. This is the only component that follows the playhead, so the
 * several `timeupdate` events per second re-render nothing else.
 */
export const PlayerTimeline: React.FC<PlayerTimelineProps> = React.memo(({ videoRef, duration, onSeek, ranges = NO_RANGES, chapters = NO_CHAPTERS, locked = false, bookmarkTicks = NO_TICKS }) => {
  const [time, setTime] = useState(0);
  const [buffered, setBuffered] = useState(0);
  // Position under the pointer while dragging; the seek happens on release.
  const [scrub, setScrub] = useState<number | null>(null);
  // The file the player has open (the stream address for the web player and for embedded mpv alike).
  const [src, setSrc] = useState('');
  const thumbs = useSeekThumbs(src, duration);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;

    const sync = () => {
      setSrc(video.src ?? '');
      const current = video.currentTime;
      setTime(current);
      let end = 0;
      for (let i = 0; i < video.buffered.length; i++) {
        if (video.buffered.start(i) <= current + 0.5 && video.buffered.end(i) >= current) {
          end = video.buffered.end(i);
          break;
        }
      }
      setBuffered(end);
    };

    sync();
    TIME_EVENTS.forEach((name) => video.addEventListener(name, sync));
    return () => TIME_EVENTS.forEach((name) => video.removeEventListener(name, sync));
  }, [videoRef]);

  const shown = scrub ?? time;
  const showRemaining = usePlayerStore((state) => state.showRemaining);
  const setShowRemaining = usePlayerStore((state) => state.setShowRemaining);
  const here = partName(rangeAt(ranges, shown));
  const ticks = useMemo(() => chapterTicks(chapters, duration), [chapters, duration]);
  const chapterName = (at: number) => {
    const index = chapterAt(chapters, at);
    return index < 0 ? null : chapters[index].title || t('playerPicture.chapterNumber', { number: index + 1 });
  };
  const position = { time: formatTime(shown), duration: formatTime(duration) };

  return (
    <div className="flex items-center gap-3 [text-shadow:0_1px_2px_rgb(0_0_0/0.6)]">
      <span className="w-14 text-xs tabular-nums text-white">{formatTime(shown)}</span>
      <div className="relative flex-1">
      <Slider
        className="w-full"
        label={t('playerTimeline.seek')}
        value={Math.min(shown, duration)}
        max={duration}
        keyStep={5}
        buffered={buffered}
        ranges={ranges}
        ticks={ticks}
        hoverLabel={(value) => {
          const part = partName(rangeAt(ranges, value)) ?? chapterName(value);
          const tile = thumbs ? thumbTile(thumbs, value) : null;
          return (
            <>
              {thumbs && tile && (
                // A decorative frame; the time below and the slider's value text are what is read out.
                <span
                  aria-hidden="true"
                  className="mx-auto mb-1 block rounded-sm border border-border bg-no-repeat"
                  style={{ width: thumbs.tile_width, height: thumbs.tile_height, ...tileCss(thumbs, tile) }}
                />
              )}
              {part && <span className="block text-[11px] font-medium text-white/80">{part}</span>}
              {formatTime(value)}
            </>
          );
        }}
        valueText={here ? t('playerInput.positionIn', { ...position, part: here }) : t('playerTimeline.position', position)}
        disabled={duration <= 0 || locked}
        onChange={setScrub}
        onCommit={(value) => {
          onSeek(value);
          setTime(value);
          setScrub(null);
        }}
      />
      <BookmarkTicks ticks={bookmarkTicks} />
      </div>
      <button
        type="button"
        onClick={() => setShowRemaining(!showRemaining)}
        aria-label={t('playerInput.timeToggle')}
        title={t('playerInput.timeToggle')}
        className="w-16 cursor-pointer rounded-sm text-right text-xs tabular-nums text-white/80 transition-colors hover:text-white"
      >
        {showRemaining ? `-${formatTime(Math.max(0, duration - shown))}` : formatTime(duration)}
      </button>
    </div>
  );
});

PlayerTimeline.displayName = 'PlayerTimeline';

/** Small marks over the seek bar where the viewer saved a bookmark; they take no clicks. */
const BookmarkTicks: React.FC<{ ticks: { id: number; fraction: number }[] }> = ({ ticks }) =>
  ticks.length === 0 ? null : (
    <div aria-hidden="true" className="pointer-events-none absolute inset-x-0 top-1/2 h-3 -translate-y-1/2">
      {ticks.map((tick) => (
        <span
          key={tick.id}
          className="absolute top-0 h-full w-[3px] -translate-x-1/2 rounded-sm bg-white ring-1 ring-black/50"
          style={{ left: `${tick.fraction * 100}%` }}
        />
      ))}
    </div>
  );

/** A 2 px line along the bottom edge while the controls are hidden (a player setting, off by default). */
export const PlayerProgressLine: React.FC<{ videoRef: RefObject<HTMLVideoElement> }> = ({ videoRef }) => {
  const [fraction, setFraction] = useState(0);
  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    const sync = () => setFraction(video.duration > 0 ? Math.min(1, video.currentTime / video.duration) : 0);
    sync();
    TIME_EVENTS.forEach((name) => video.addEventListener(name, sync));
    return () => TIME_EVENTS.forEach((name) => video.removeEventListener(name, sync));
  }, [videoRef]);
  return (
    <div aria-hidden="true" className="pointer-events-none absolute inset-x-0 bottom-0 z-10 h-0.5 bg-white/20">
      <div className="h-full bg-accent-500" style={{ width: `${fraction * 100}%` }} />
    </div>
  );
};
