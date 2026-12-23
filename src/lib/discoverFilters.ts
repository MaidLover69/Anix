/**
 * What Home, Discover, the palette and "Surprise me" leave out of a catalogue list.
 * Kept free of React so a node script can check it.
 */
import { buildSeriesIndex, seriesLinks, type SeriesSource } from './series.ts';

/** A catalogue search result: `relations` as the backend sends them (absent from fallbacks). */
export interface ListedTitle {
  id: number;
  relations?: { relation_type: string | null; id: number; format?: string | null }[] | null;
}

const sourceOf = (title: ListedTitle): SeriesSource => ({
  id: title.id,
  relations: { edges: (title.relations ?? []).map((r) => ({ relationType: r.relation_type, node: r })) },
});

const isIn = (title: ListedTitle, ids: ReadonlySet<number>) =>
  ids.has(title.id) || seriesLinks(sourceOf(title)).some((id) => ids.has(id));

/** `list` without hidden series; with `onePerSeries`, only the first (best) entry of each. */
export function visibleTitles<T extends ListedTitle>(
  list: readonly T[],
  { hidden, onePerSeries = false, limit = Infinity }: { hidden?: ReadonlySet<number>; onePerSeries?: boolean; limit?: number }
): T[] {
  const kept = hidden?.size ? list.filter((title) => !isIn(title, hidden)) : list;
  // With no relations the index only removes repeated ids, which catalogue pages can have.
  const index = buildSeriesIndex(onePerSeries ? list.map(sourceOf) : []);
  return index.collapseToOnePerSeries(kept).slice(0, limit);
}

/** Browsing hides watched series, a typed search shows them; the switch (`unwatched`) overrides. */
export const hidesWatched = (param: string | null, query: string): boolean =>
  param === '1' || (param !== '0' && !query.trim());

/**
 * `seeds` plus every id their series link. Details already at hand (`local`) are free; at most
 * `maxFetches` come from the network, and none after a rate limit.
 */
export async function linkedSeries(
  seeds: readonly number[],
  {
    local,
    fetch,
    maxFetches,
  }: {
    local: (id: number) => Promise<SeriesSource | null | undefined>;
    fetch: (id: number) => Promise<SeriesSource>;
    maxFetches: number;
  }
): Promise<Set<number>> {
  const ids = new Set(seeds);
  // Seeds come first, then what they link, so the budget goes to the library itself.
  const queue = [...seeds];
  let left = maxFetches;
  for (let i = 0; i < queue.length; i++) {
    let details = await local(queue[i]);
    if (!details && left > 0) {
      left--;
      try {
        details = await fetch(queue[i]);
      } catch (error) {
        // Unreachable or unknown: the anime stays a series of its own.
        if (/rate.?limit|NET-429/i.test(String(error))) left = 0;
      }
    }
    for (const other of details ? seriesLinks(details) : []) {
      if (!ids.has(other)) {
        ids.add(other);
        queue.push(other);
      }
    }
  }
  return ids;
}

/**
 * Reads catalogue pages until `keep` leaves more than `want` titles, the catalogue ends (an
 * empty page: fallbacks have short ones) or `maxPages` were read. `emptyEnds` is off when pages
 * are filtered after the catalogue answered, so an empty one proves nothing. A later page that fails
 * keeps what was read, marked `partial` so the caller retries soon (offline it still shows something);
 * with nothing kept the failure is the answer.
 */
export async function collectPages<T>(
  fetchPage: (page: number) => Promise<T[]>,
  keep: (all: T[]) => T[],
  want: number,
  maxPages: number,
  { emptyEnds = true } = {}
): Promise<{ items: T[]; ended: boolean; read: number; partial: boolean }> {
  const all: T[] = [];
  let items: T[] = [];
  for (let page = 1; page <= maxPages; page++) {
    let next: T[];
    try {
      next = await fetchPage(page);
    } catch (err) {
      if (items.length === 0) throw err;
      return { items, ended: false, read: all.length, partial: true };
    }
    if (next.length === 0 && emptyEnds) return { items, ended: true, read: all.length, partial: false };
    all.push(...next);
    items = keep(all);
    if (items.length > want) break;
  }
  return { items, ended: false, read: all.length, partial: false };
}

export type SurpriseMode = 'normal' | 'random';
export const SURPRISE_MODES: readonly SurpriseMode[] = ['normal', 'random'];
/** Normal mode draws only titles scored this or higher. */
export const SURPRISE_MIN_SCORE = 70;
/** Different orders reach different corners of the catalogue. */
export const SURPRISE_SORTS = [
  'POPULARITY_DESC',
  'SCORE_DESC',
  'TRENDING_DESC',
  'FAVOURITES_DESC',
  'START_DATE_DESC',
  'TITLE_ROMAJI',
] as const;

/** A random order and page (1 to `maxPage`) to draw from. */
export function surpriseDraw(maxPage: number, random: () => number = Math.random) {
  return {
    sort: SURPRISE_SORTS[Math.floor(random() * SURPRISE_SORTS.length)],
    page: 1 + Math.floor(random() * maxPage),
  };
}

/** What "Surprise me" may show from `batch`: one per series, none of a series already `shown`. */
export function surprisePool<T extends ListedTitle & { status?: string | null; average_score?: number | null; is_adult?: boolean }>(
  batch: readonly T[],
  { mode, hideAdult, watched, shown }: { mode: SurpriseMode; hideAdult: boolean; watched: ReadonlySet<number>; shown: readonly ListedTitle[] }
): T[] {
  const index = buildSeriesIndex([...shown, ...batch].map(sourceOf));
  const seen = new Set(shown.map((title) => index.seriesKeyOf(title.id)));
  const eligible = batch.filter(
    (title) =>
      title.status !== 'NOT_YET_RELEASED' &&
      !(hideAdult && title.is_adult) &&
      !seen.has(index.seriesKeyOf(title.id)) &&
      (mode === 'random' || (!isIn(title, watched) && (title.average_score ?? 0) >= SURPRISE_MIN_SCORE))
  );
  return index.collapseToOnePerSeries(eligible);
}
