/**
 * What Home, Discover, the palette and "Surprise me" leave out of a catalogue list.
 * Kept free of React so a node script can check it.
 */
import { buildSeriesIndex, seriesLinks, type SeriesSource } from './series.ts';

/** A catalogue search result: `relations` as the backend sends them (absent from fallbacks). */
export interface ListedTitle {
  id: number;
  relations?: { relation_type: string | null; node: { id: number; format?: string | null } | null }[] | null;
}

const sourceOf = (title: ListedTitle): SeriesSource => ({
  id: title.id,
  relations: { edges: (title.relations ?? []).map((r) => ({ relationType: r.relation_type, node: r.node })) },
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

/**
 * Reads catalogue pages until `keep` leaves more than `want` titles, the catalogue ends (an
 * empty page: fallbacks have short ones) or `maxPages` were read.
 */
export async function collectPages<T>(
  fetchPage: (page: number) => Promise<T[]>,
  keep: (all: T[]) => T[],
  want: number,
  maxPages: number
): Promise<{ items: T[]; ended: boolean; read: number }> {
  const all: T[] = [];
  let items: T[] = [];
  for (let page = 1; page <= maxPages; page++) {
    let next: T[];
    try {
      next = await fetchPage(page);
    } catch (error) {
      if (page === 1) throw error;
      break;
    }
    if (next.length === 0) return { items, ended: true, read: all.length };
    all.push(...next);
    items = keep(all);
    if (items.length > want) break;
  }
  return { items, ended: false, read: all.length };
}

export type SurpriseMode = 'normal' | 'random';
export const SURPRISE_MODES: readonly SurpriseMode[] = ['normal', 'random'];
/** Normal mode leaves out titles scored below this; unscored ones stay. */
const SURPRISE_MIN_SCORE = 70;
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
      (mode === 'random' || (!isIn(title, watched) && (title.average_score ?? SURPRISE_MIN_SCORE) >= SURPRISE_MIN_SCORE))
  );
  return index.collapseToOnePerSeries(eligible);
}
