/** The player's stall watchdog: when playback that should be moving counts as stuck (S4). */

/** Playback that wants to run but has not moved this long counts as stuck. */
export const STALL_MS = 10_000;
/** A stream still loading gets longer: the first frame takes 8–11 s on slow sites. */
export const LOAD_STALL_MS = 20_000;
/** Sitting this long within END_SLACK_S of the end counts as the end of the episode. */
export const END_STALL_MS = 1_500;
/** How close to the end a stopped position must be to count as the end, seconds. */
export const END_SLACK_S = 1;
export interface StallSample {
  now: number;
  /** Current position, seconds. */
  time: number;
  phase: 'loading' | 'ready' | 'error';
  /** The user (or autoplay) asked to play and has not paused since. */
  wantsPlay: boolean;
  paused: boolean;
  /** The player paused itself to refill its buffer. */
  rebuffering: boolean;
  /** Length of the episode, seconds (NaN or 0 while unknown). */
  duration?: number;
  /** The engine can stop at its end without reporting `ended` (the web element); mpv reports its own. */
  mayMissEnd?: boolean;
}
export interface StallWatch {
  phase: StallSample['phase'];
  time: number;
  since: number;
}
/**
 * One tick of the stall watchdog: the next watch state, whether playback is stuck, and whether it
 * has stopped at the end without the media reporting `ended` (a web stream seeked into its last
 * segment can do that). Only loading, or playing that the user wants, counts; a pause by the user
 * never does. A position change or a new phase starts the clock again.
 */
export function watchStall(prev: StallWatch | null, s: StallSample): { watch: StallWatch; stuck: boolean; ended: boolean } {
  const expecting = s.phase === 'loading' || (s.phase === 'ready' && s.wantsPlay && (!s.paused || s.rebuffering));
  const fresh = { phase: s.phase, time: s.time, since: s.now };
  if (!prev || !expecting || prev.phase !== s.phase || Math.abs(s.time - prev.time) > 0.05) {
    return { watch: fresh, stuck: false, ended: false };
  }
  const duration = s.duration ?? NaN;
  const atEnd = !!s.mayMissEnd && s.phase === 'ready' && Number.isFinite(duration) && duration > 0 && s.time >= duration - END_SLACK_S;
  const still = s.now - prev.since;
  if (atEnd) return { watch: prev, stuck: false, ended: still >= END_STALL_MS };
  return { watch: prev, stuck: still >= (s.phase === 'loading' ? LOAD_STALL_MS : STALL_MS), ended: false };
}
