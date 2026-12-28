/**
 * What Discover's URL means: the search it stands for, the active-filter chips and each change to
 * it. Parsing is `searchFromRule`, so a link and a saved collection give the same results.
 * Kept free of React; `scripts/discover-test.mjs` checks it.
 */
import { MAX_GENRES, searchFromRule, type RuleSearch } from './smartRule.ts';

export const DEFAULT_SORT = 'POPULARITY_DESC';
export const SORT_VALUES = [DEFAULT_SORT, 'TRENDING_DESC', 'SCORE_DESC', 'START_DATE_DESC', 'FAVOURITES_DESC', 'TITLE_ROMAJI'];

export function searchFromParams(params: URLSearchParams): RuleSearch & { sort: string } {
  const search = searchFromRule(params.toString());
  return { ...search, sort: search.sort && SORT_VALUES.includes(search.sort) ? search.sort : DEFAULT_SORT };
}

export type ChipKind =
  | 'genre' | 'xgenre' | 'tag' | 'xtag' | 'format' | 'status' | 'season' | 'year' | 'years' | 'episodes'
  | 'score' | 'studio' | 'popularity' | 'unwatched' | 'mine';

export interface FilterChip {
  kind: ChipKind;
  value: string;
}

/** One chip per active filter, in the order they are shown. */
export function activeChips(params: URLSearchParams): FilterChip[] {
  const s = searchFromRule(params.toString());
  const chips: FilterChip[] = [];
  const add = (kind: ChipKind, value: string | number | undefined) => {
    if (value !== undefined) chips.push({ kind, value: String(value) });
  };
  s.genres?.forEach((v) => add('genre', v));
  s.excludeGenres?.forEach((v) => add('xgenre', v));
  s.tags?.forEach((v) => add('tag', v));
  s.excludeTags?.forEach((v) => add('xtag', v));
  (s.formats ?? (s.format ? [s.format] : [])).forEach((v) => add('format', v));
  add('status', s.status);
  add('season', s.season);
  add('year', s.year);
  if (s.yearFrom || s.yearTo) add('years', `${s.yearFrom ?? ''}-${s.yearTo ?? ''}`);
  if (s.minEpisodes || s.maxEpisodes) add('episodes', `${s.minEpisodes ?? ''}-${s.maxEpisodes ?? ''}`);
  add('score', s.minScore);
  add('studio', s.studio);
  add('popularity', s.maxPopularity);
  const unwatched = params.get('unwatched');
  if (unwatched === '1' || unwatched === '0') add('unwatched', unwatched);
  if (params.get('mine') === '0') add('mine', '');
  return chips;
}

/** A copy of `params` with `changes`; an empty value removes the key. */
export function withParams(params: URLSearchParams, changes: Record<string, string | string[]>): URLSearchParams {
  const next = new URLSearchParams(params);
  for (const [key, value] of Object.entries(changes)) {
    next.delete(key);
    for (const one of [value].flat()) if (one) next.append(key, one);
  }
  return next;
}

/** Adds or removes one value of a repeated key (formats). */
export function toggleValue(params: URLSearchParams, key: string, value: string): URLSearchParams {
  const values = params.getAll(key);
  return withParams(params, { [key]: values.includes(value) ? values.filter((v) => v !== value) : [...values, value] });
}

/** A genre or theme goes off → wanted → left out → off. */
export function cycleValue(params: URLSearchParams, wanted: string, leftOut: string, value: string): URLSearchParams {
  const include = params.getAll(wanted);
  const exclude = params.getAll(leftOut);
  // A full list takes no more: the URL would drop the extra one when read, so change nothing.
  const target = include.includes(value) ? exclude : exclude.includes(value) ? null : include;
  if (target && target.length >= MAX_GENRES) return params;
  return withParams(params, {
    [wanted]: include.includes(value) || exclude.includes(value) ? include.filter((v) => v !== value) : [...include, value],
    [leftOut]: include.includes(value) ? [...exclude, value] : exclude.filter((v) => v !== value),
  });
}

/** The chip to focus after the one at `index` was removed and `remaining` are left; -1: none. */
export const chipToFocus = (index: number, remaining: number): number => Math.min(index, remaining - 1);

export function removeChip(params: URLSearchParams, { kind, value }: FilterChip): URLSearchParams {
  if (kind === 'genre' || kind === 'xgenre' || kind === 'tag' || kind === 'xtag' || kind === 'format') {
    return withParams(params, { [kind]: params.getAll(kind).filter((v) => v.trim() !== value) });
  }
  if (kind === 'years') return withParams(params, { yfrom: '', yto: '' });
  if (kind === 'episodes') return withParams(params, { epmin: '', epmax: '' });
  return withParams(params, { [kind === 'popularity' ? 'maxpop' : kind]: '' });
}

export const EPISODE_BUCKETS = [
  { id: 'short', min: 1, max: 6 },
  { id: 'one', min: 7, max: 13 },
  { id: 'two', min: 14, max: 26 },
  { id: 'long', min: 27, max: undefined },
] as const;

export const bucketOf = (min?: number, max?: number): string =>
  EPISODE_BUCKETS.find((b) => b.min === min && b.max === max)?.id ?? '';

export function setEpisodes(params: URLSearchParams, id: string): URLSearchParams {
  const bucket = EPISODE_BUCKETS.find((b) => b.id === id);
  return withParams(params, { epmin: String(bucket?.min ?? ''), epmax: String(bucket?.max ?? '') });
}

export function setYears(params: URLSearchParams, from: string, to: string): URLSearchParams {
  // One year stays the `year` filter, which every catalogue can search.
  if (from && from === to) return withParams(params, { year: from, yfrom: '', yto: '' });
  const [first, last] = from && to && Number(from) > Number(to) ? [to, from] : [from, to];
  return withParams(params, { year: '', yfrom: first, yto: last });
}

/** Nothing typed, filtered or ordered: the screen shows its browse rows. */
export const isBrowsing = (params: URLSearchParams): boolean =>
  !params.get('q')?.trim() && !params.has('sort') && activeChips(params).length === 0;

export const PAGE_SIZE = 50; // AniList's largest page.
/** With titles hidden, never read more catalogue pages than this: AniList allows 30 requests a minute. */
export const MAX_HIDDEN_PAGES = 16;

/**
 * The catalogue page to read after `pages`, or undefined at the end. `loose`: pages can be short
 * (fallback catalogues, the studio filter), so only an empty one ends. `emptyEnds` is off when
 * pages are filtered after the catalogue answered, so one empty page proves nothing; two in a row end it.
 */
export function nextPage(
  pages: readonly (readonly unknown[])[],
  { perPage, loose = false, emptyEnds = true, cap = Infinity }: { perPage: number; loose?: boolean; emptyEnds?: boolean; cap?: number }
): number | undefined {
  const last = pages[pages.length - 1];
  const more = last.length >= perPage || (loose && (last.length > 0 || (!emptyEnds && pages[pages.length - 2]?.length !== 0)));
  // An unfiltered-empty run still needs an end.
  const limit = emptyEnds ? cap : Math.min(cap, MAX_HIDDEN_PAGES);
  return more && pages.length < limit ? pages.length + 1 : undefined;
}
