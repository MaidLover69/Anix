/** When the "up next" card shows at the end of an episode, and what it offers at a finale. Free of React. */

/** With no ending times the card comes for the last seconds. */
export const UP_NEXT_TAIL_SECONDS = 20;
/** An ending that stops this long before the end leaves a scene after the credits. */
export const POST_CREDITS_SECONDS = 30;
/** A longer "ending" is a wrong match, not credits. */
const MAX_CREDITS_SECONDS = 300;
/** The card never comes before this share of the episode, which the tracker counts as watched (85 %). */
const MIN_START_FRACTION = 0.9;
/** Shorter videos (clips) get no end card. */
const MIN_EPISODE_SECONDS = 60;

export const UP_NEXT_SECONDS_OPTIONS = [5, 10, 15] as const;
export const DEFAULT_UP_NEXT_SECONDS = 10;

export function normalizeUpNextSeconds(value: unknown): number {
  return UP_NEXT_SECONDS_OPTIONS.find((n) => n === value) ?? DEFAULT_UP_NEXT_SECONDS;
}

/** The ending stops well before the video does: something plays after the credits. */
export function hasPostCredits(duration: number, edEnd: number | null | undefined): boolean {
  return edEnd != null && duration - edEnd > POST_CREDITS_SECONDS;
}

/**
 * Second at which the card appears: the ending's start, or the last seconds when there is no
 * trustworthy ending (none known, far from the end, or followed by a post-credits scene, which
 * the card must not cut). `mixedEdEnd` is where an ending that plays over story content stops.
 * Null when the card should not show at all (length unknown, or a clip).
 */
export function upNextStart(input: {
  duration: number;
  edStart?: number | null;
  edEnd?: number | null;
  mixedEdEnd?: number | null;
}): number | null {
  const { duration, edStart, edEnd, mixedEdEnd } = input;
  if (!Number.isFinite(duration) || duration < MIN_EPISODE_SECONDS) return null;
  const tail = duration - UP_NEXT_TAIL_SECONDS;
  const trusted =
    edStart != null && edStart >= 0 && duration - edStart <= MAX_CREDITS_SECONDS && !hasPostCredits(duration, edEnd);
  const start = Math.max(trusted ? edStart : tail, duration * MIN_START_FRACTION);
  return mixedEdEnd != null && mixedEdEnd > start && mixedEdEnd < duration ? mixedEdEnd : start;
}

/** Seconds left of a countdown of `total` seconds that began at `startedAt` (ms). */
export function upNextLeft(startedAt: number, now: number, total: number): number {
  return Math.max(0, total - (now - startedAt) / 1000);
}

/** The first non-side entry after the one being watched, from a franchise order. */
export function sequelEntry<E extends { side: boolean; current: boolean }>(entries: E[]): E | null {
  const at = entries.findIndex((entry) => entry.current);
  if (at === -1) return null;
  return entries.slice(at + 1).find((entry) => !entry.side) ?? null;
}
