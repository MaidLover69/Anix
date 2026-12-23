import { useMemo } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { linkedSeries } from '../lib/discoverFilters';
import type { SeriesSource } from '../lib/series';
import { useWatchedHistory, useWatchlist } from './useLibrary';

// shortcut: at most this many details are fetched per run (AniList allows 30 requests a minute);
// cached and saved ones cost nothing, so a large library fills in over later runs.
const MAX_FETCHES = 10;

/**
 * The ids of every series the user has watched or completed: library entries that are
 * Watching or Completed and anything with a watched episode, plus what their relations link.
 *
 * The library's own ids are there at once; linked ids follow, unless `enabled` is off. `completedOnly` starts from
 * Completed entries alone.
 */
export function useWatchedSeries({ completedOnly = false, enabled = true } = {}) {
  const queryClient = useQueryClient();
  const watchlist = useWatchlist();
  const history = useWatchedHistory();
  const seeds = [
    ...new Set([
      ...(watchlist.data ?? [])
        .filter((e) => e.status === 'COMPLETED' || (!completedOnly && e.status === 'CURRENT'))
        .map((e) => e.anilist_id),
      ...(completedOnly ? [] : (history.data ?? []).map((row) => row.anilist_id)),
    ]),
  ].sort((a, b) => a - b);
  const seedKey = seeds.join();
  const own = useMemo(() => new Set(seedKey.split(',').filter(Boolean).map(Number)), [seedKey]);

  const query = useQuery<Set<number>>({
    queryKey: ['watchedSeries', seeds],
    queryFn: () =>
      linkedSeries(seeds, {
        local: async (id) =>
          queryClient.getQueryData<SeriesSource>(['animeDetails', id]) ??
          // i18n-ignore
          (await invoke<SeriesSource | null>('saved_anime_details', { id }).catch(() => null)),
        fetch: (id) =>
          queryClient.fetchQuery({
            queryKey: ['animeDetails', id],
            queryFn: () => invoke<SeriesSource>('fetch_anime_details', { id }), // i18n-ignore
            gcTime: 24 * 60 * 60 * 1000,
            retry: false,
          }),
        maxFetches: MAX_FETCHES,
      }),
    enabled: enabled && watchlist.isSuccess && history.isSuccess,
    placeholderData: own,
    staleTime: 60 * 60 * 1000,
  });
  // False while `data` is only the library's own ids. A library that cannot be read never will be more.
  return { ...query, ready: !query.isPlaceholderData || watchlist.isError || history.isError };
}
