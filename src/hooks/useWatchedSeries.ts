import { useQuery, useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { seriesLinks, type SeriesSource } from '../lib/series';
import { useWatchedHistory, useWatchlist } from './useLibrary';

// shortcut: at most this many details are fetched per run; what is cached costs nothing, so a
// large library fills in over later runs. Persist the series links if that is too slow.
const MAX_FETCHES = 30;

/**
 * The ids of every series the user has watched or completed: library entries that are
 * Watching or Completed and anything with a watched episode, plus what their relations link.
 */
export function useWatchedSeries() {
  const queryClient = useQueryClient();
  const watchlist = useWatchlist();
  const history = useWatchedHistory();
  const seeds = [
    ...new Set([
      ...(watchlist.data ?? []).filter((e) => e.status === 'CURRENT' || e.status === 'COMPLETED').map((e) => e.anilist_id),
      ...(history.data ?? []).map((row) => row.anilist_id),
    ]),
  ].sort((a, b) => a - b);

  return useQuery<Set<number>>({
    queryKey: ['watchedSeries', seeds],
    queryFn: async () => {
      const ids = new Set(seeds);
      // Seeds come first, then what they link, so the budget goes to the library itself.
      const queue = [...seeds];
      let fetches = 0;
      for (let i = 0; i < queue.length; i++) {
        const id = queue[i];
        const queryKey = ['animeDetails', id];
        let details = queryClient.getQueryData<SeriesSource>(queryKey);
        if (!details && fetches < MAX_FETCHES) {
          fetches++;
          details = await queryClient
            .fetchQuery({
              queryKey,
              queryFn: () => invoke<SeriesSource>('fetch_anime_details', { id }), // i18n-ignore
              gcTime: 24 * 60 * 60 * 1000,
              retry: false,
            })
            // Unreachable or unknown: the anime stays a series of its own.
            .catch(() => undefined);
        }
        for (const other of details ? seriesLinks(details) : []) {
          if (!ids.has(other)) {
            ids.add(other);
            queue.push(other);
          }
        }
      }
      return ids;
    },
    enabled: watchlist.isSuccess && history.isSuccess,
    staleTime: 60 * 60 * 1000,
  });
}

