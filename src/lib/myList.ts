/**
 * Library › My List: the watchlist, the AniList list and the Comick list as one. Pure;
 * `scripts/my-list-test.mjs` checks it.
 */
import type { ComickLibraryEntry, HistoryEntry, ListStatusValue, MediaListEntry, WatchlistEntry } from '../types';

export type StatusFilter = ListStatusValue | 'ALL';
export type MyListSort = 'added' | 'watched' | 'title' | 'score';

export interface MyListEntry {
  key: string;
  /** AniList id; null for a title only Comick has. */
  id: number | null;
  title: string;
  cover: string | null;
  format: string | null;
  averageScore: number | null;
  status: ListStatusValue;
  /** Last episode reached, or null when nothing knows. */
  progress: number | null;
  total: number | null;
  /** The user's own score, 0 when there is none. */
  score: number;
  addedAt: number;
  watchedAt: number;
  /** False while a status chosen here waits to be sent. */
  synced: boolean;
  history: HistoryEntry | null;
  /** The AniList entry to edit, when there is one. */
  tracker: MediaListEntry | null;
  /** The Comick page, for a Comick-only title. */
  url: string | null;
}

const COMICK_STATUS: Record<number, ListStatusValue> = { 1: 'CURRENT', 2: 'COMPLETED', 3: 'PAUSED', 4: 'DROPPED', 5: 'PLANNING' };

const normalTitle = (title: string) => title.normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{M}\p{N}]+/gu, '') || title;

export function mergeMyList(
  watchlist: readonly WatchlistEntry[],
  anilist: readonly MediaListEntry[],
  comick: readonly ComickLibraryEntry[],
  history: readonly HistoryEntry[]
): MyListEntry[] {
  const locals = new Map(watchlist.map((w) => [w.anilist_id, w]));
  const trackers = new Map(anilist.map((a) => [a.id, a]));
  const played = new Map(history.map((h) => [h.anilist_id, h]));
  const ids = new Set([...locals.keys(), ...trackers.keys()]);

  const entries = [...ids].map((id): MyListEntry => {
    const local = locals.get(id);
    const tracker = trackers.get(id);
    const seen = played.get(id) ?? null;
    const remote = tracker?.status === 'REPEATING' ? 'CURRENT' : (tracker?.status as ListStatusValue | null | undefined);
    return {
      key: String(id),
      id,
      title: tracker?.title || local?.title || '',
      cover: tracker?.cover || local?.cover || null,
      format: tracker?.format_str || local?.format || null,
      averageScore: tracker?.average_score ?? local?.average_score ?? null,
      // The tracker wins, except over a change made here that is still waiting to be sent.
      status: (local?.synced === false ? local.status : remote) || local?.status || 'PLANNING',
      progress: tracker ? tracker.progress || null : (seen?.episode_number ?? null),
      total: tracker?.total_episodes || local?.episodes || null,
      score: tracker?.score ?? 0,
      addedAt: local?.added_at ?? 0,
      watchedAt: seen?.updated_at ?? 0,
      synced: local?.synced ?? true,
      history: seen,
      tracker: tracker ?? null,
      url: null,
    };
  });

  const titles = new Set(entries.map((e) => normalTitle(e.title)));
  for (const c of comick) {
    const status = COMICK_STATUS[c.status];
    if (!status || titles.has(normalTitle(c.title))) continue;
    entries.push({
      key: `comick-${c.hid}`,
      id: null,
      title: c.title,
      cover: c.cover_url,
      format: null,
      averageScore: null,
      status,
      progress: Number(c.progress?.number) || null,
      total: c.total_units,
      score: c.rating ?? 0,
      addedAt: 0,
      watchedAt: 0,
      synced: true,
      history: null,
      tracker: null,
      url: c.url,
    });
  }
  return entries;
}

export function filterMyList(
  entries: readonly MyListEntry[],
  { status, query, sort }: { status: StatusFilter; query: string; sort: MyListSort },
  locale?: string
): MyListEntry[] {
  const needle = query.trim().toLocaleLowerCase(locale);
  const shown = entries.filter(
    (e) => (status === 'ALL' || e.status === status) && e.title.toLocaleLowerCase(locale).includes(needle)
  );
  const byAdded = (a: MyListEntry, b: MyListEntry) => b.addedAt - a.addedAt;
  const compare: Record<MyListSort, (a: MyListEntry, b: MyListEntry) => number> = {
    added: byAdded,
    watched: (a, b) => b.watchedAt - a.watchedAt || byAdded(a, b),
    title: (a, b) => a.title.localeCompare(b.title, locale),
    score: (a, b) => b.score - a.score || (b.averageScore ?? 0) - (a.averageScore ?? 0),
  };
  return shown.sort(compare[sort]);
}

/**
 * What the play button resumes: the history entry, by the Continue card's rule. Null sends it to
 * the anime page, which knows the next released episode: nothing watched here, the episode is
 * finished, or the tracker is already past it.
 */
export function resumeEntry(entry: MyListEntry, isFinished: (h: HistoryEntry) => boolean): HistoryEntry | null {
  const h = entry.history;
  return h && !isFinished(h) && !((entry.progress ?? 0) > h.episode_number) ? h : null;
}

const STATUSES: readonly StatusFilter[] = ['CURRENT', 'PLANNING', 'COMPLETED', 'PAUSED', 'DROPPED', 'ALL'];
const SORTS: readonly MyListSort[] = ['added', 'watched', 'title', 'score'];
export const parseStatus = (value: string | null): StatusFilter => STATUSES.find((s) => s === value) ?? 'CURRENT';
export const parseSort = (value: string | null): MyListSort => SORTS.find((s) => s === value) ?? 'added';

export type LibraryView = 'list' | 'playlists' | 'history' | 'stats' | 'local' | 'downloads';

/** What `?tab=` shows, old links included (`watchlist`, `anilist` and `comick` are all My List). */
export function libraryView(params: URLSearchParams): LibraryView {
  const tab = params.get('tab');
  if (tab === 'history') return params.get('view') === 'stats' ? 'stats' : 'history';
  return tab === 'playlists' || tab === 'stats' || tab === 'local' || tab === 'downloads' ? tab : 'list';
}
