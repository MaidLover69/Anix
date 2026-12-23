/**
 * "Same series": the seasons, OVAs, movies and specials a catalogue links through relations.
 * Kept free of React so a node script can check it.
 */
import type { OrderDetails, OrderNode } from './watchOrder';

export interface SeriesSource {
  id: number;
  relations?: { edges: { relationType: string | null; node: { id: number; format?: string | null } | null }[] } | null;
}

/**
 * Relations that mean the same story. Spin-offs, shared characters and "other" are left out:
 * through crossovers they would join unrelated series into one.
 */
const SERIES_RELATIONS = ['PREQUEL', 'SEQUEL', 'SIDE_STORY', 'PARENT', 'ALTERNATIVE', 'SUMMARY', 'COMPILATION', 'CONTAINS'];
const PRINT_FORMATS = ['MANGA', 'NOVEL', 'ONE_SHOT'];

function linked<N extends { id: number; format?: string | null }>(source: {
  relations?: { edges: { relationType: string | null; node: N | null }[] } | null;
}): N[] {
  return (source.relations?.edges ?? []).flatMap(({ relationType, node }) =>
    SERIES_RELATIONS.includes(relationType ?? '') && node && node.id !== 0 && !PRINT_FORMATS.includes(node.format ?? '')
      ? [node]
      : []
  );
}

/** The ids of the watchable entries `source` links to as the same series. */
export const seriesLinks = (source: SeriesSource): number[] => linked(source).map((node) => node.id);

export interface SeriesIndex {
  /** One id standing for the whole series of `id` (`id` itself when nothing links it). */
  seriesKeyOf(id: number): number;
  sameSeries(a: number, b: number): boolean;
  /** The first of each series, so pass the list best first. */
  collapseToOnePerSeries<T extends { id: number }>(list: readonly T[]): T[];
}

export function buildSeriesIndex(entries: Iterable<SeriesSource>): SeriesIndex {
  const parent = new Map<number, number>();
  const seriesKeyOf = (id: number): number => {
    let at = id;
    while (parent.has(at)) at = parent.get(at)!;
    if (at !== id) parent.set(id, at);
    return at;
  };
  for (const entry of entries) {
    for (const other of seriesLinks(entry)) {
      const a = seriesKeyOf(entry.id);
      const b = seriesKeyOf(other);
      if (a !== b) parent.set(Math.max(a, b), Math.min(a, b));
    }
  }
  return {
    seriesKeyOf,
    sameSeries: (a, b) => seriesKeyOf(a) === seriesKeyOf(b),
    collapseToOnePerSeries: (list) => {
      const seen = new Set<number>();
      return list.filter((item) => {
        const key = seriesKeyOf(item.id);
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
    },
  };
}

/** `ordered` (the watch order) followed by whatever else the fetched details link to it. */
export function seriesMembers(ordered: OrderNode[], known: Map<number, OrderDetails>): OrderNode[] {
  const members = new Map(ordered.map((node) => [node.id, node]));
  for (const details of known.values()) {
    for (const node of linked<OrderNode>(details)) if (!members.has(node.id)) members.set(node.id, node);
  }
  return [...members.values()];
}

/** The episode numbers known to have aired; none when that cannot be told. */
export function airedEpisodes(
  details:
    | { status?: string | null; episodes?: number | null; nextAiringEpisode?: { episode: number } | null }
    | null
    | undefined
): number[] {
  if (!details || details.status === 'NOT_YET_RELEASED') return [];
  const next = details.nextAiringEpisode?.episode;
  // The total of a show that is not over says nothing about what has aired.
  const open = ['RELEASING', 'HIATUS', 'CANCELLED'].includes(details.status ?? '');
  const count = next ? next - 1 : open ? 0 : (details.episodes ?? 0);
  return Array.from({ length: Math.max(0, count) }, (_, i) => i + 1);
}
