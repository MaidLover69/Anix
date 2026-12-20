import type { HistoryEntry } from '../types';

/**
 * Continue watching, tidied: an entry the user removed stays away until that anime is played
 * again (the history itself is never touched), and a finished anime (the last episode seen to
 * the end, marked Completed in the list) is not offered. Pure; `scripts/continue-test.mjs` checks it.
 */
export type HiddenEntries = Record<number, number>;

export function visibleContinue(
  entries: readonly HistoryEntry[],
  hidden: HiddenEntries,
  statusOf: (anilistId: number) => string | null,
  isFinished: (entry: HistoryEntry) => boolean,
  /** The last episode number of the anime, when known: a rewatch of an early episode keeps its card. */
  lastEpisodeOf: (anilistId: number) => number | null = () => null
): HistoryEntry[] {
  const done = (e: HistoryEntry) => {
    const last = lastEpisodeOf(e.anilist_id);
    return isFinished(e) && statusOf(e.anilist_id) === 'COMPLETED' && (last === null || e.episode_number >= last);
  };
  return entries.filter((e) => !(hidden[e.anilist_id] >= e.updated_at) && !done(e));
}

const KEY = 'anix-continue-hidden';

export function readHidden(): HiddenEntries {
  try {
    const parsed = JSON.parse(window.localStorage.getItem(KEY) ?? '{}');
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {};
  } catch {
    return {};
  }
}

export function writeHidden(hidden: HiddenEntries): void {
  try {
    window.localStorage.setItem(KEY, JSON.stringify(hidden));
  } catch {
    // Storage can be unavailable; the entry then stays hidden for this session only.
  }
}
