/** The "Still watching?" check after several episodes that played on by themselves. */

/** 0 is Off. */
export const STILL_WATCHING_OPTIONS = [0, 2, 3, 5] as const;
export const DEFAULT_STILL_WATCHING = 3;

export function normalizeStillWatching(value: unknown): number {
  return STILL_WATCHING_OPTIONS.find((n) => n === value) ?? DEFAULT_STILL_WATCHING;
}

/** True when `count` episodes already advanced without any input, so the next one asks first. */
export function askStillWatching(count: number, limit: number): boolean {
  return limit > 0 && count >= limit;
}

/** The count after an auto-advance; an episode the user queued does not count. */
export function afterAutoAdvance(count: number, queued: boolean): number {
  return queued ? count : count + 1;
}
