/** An episode of a list, with the site's own number when the list was renumbered to the season's. */
export interface ListedEpisode {
  number: number;
  raw_number?: number | null;
}

const same = (a: number, b: number) => Math.abs(a - b) < 0.01;

/**
 * An episode number saved earlier (history, watched marks, Continue), as this list's number.
 * Season numbers win; a number equal to an entry's site number maps to that entry; anything
 * else is returned as it is. Stored history is never rewritten, only read through this.
 * shortcut: an offset smaller than the season's length makes old site numbers inside the
 * season's range read as season numbers; upgrade with prequel episode counts.
 */
export function seasonNumber(saved: number, list: readonly ListedEpisode[]): number {
  if (list.some((ep) => same(ep.number, saved))) return saved;
  const hit = list.find((ep) => ep.raw_number != null && same(ep.raw_number, saved));
  return hit ? hit.number : saved;
}

/** `seasonNumber` for every saved number, without repeats. */
export function seasonNumbers(saved: readonly number[], list: readonly ListedEpisode[]): number[] {
  const mapped = saved.map((n) => seasonNumber(n, list));
  return mapped.filter((n, i) => mapped.findIndex((m) => same(m, n)) === i);
}

/**
 * A list (a catalogue, or one provider's) with the site numbers that renumbered provider lists
 * know for the same season numbers. An entry keeps a site number it already has.
 */
export function withRawNumbers<T extends ListedEpisode>(list: readonly T[], providerLists: readonly (readonly ListedEpisode[])[]): T[] {
  const raw = new Map<number, number>();
  for (const ep of providerLists.flat()) {
    if (ep.raw_number != null && !raw.has(ep.number)) raw.set(ep.number, ep.raw_number);
  }
  if (raw.size === 0) return list as T[];
  const needs = (ep: T) => ep.raw_number == null && raw.has(ep.number);
  if (!list.some(needs)) return list as T[];
  return list.map((ep) => (needs(ep) ? { ...ep, raw_number: raw.get(ep.number) } : ep));
}
