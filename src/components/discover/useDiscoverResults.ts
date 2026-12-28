import { useCallback, useMemo } from 'react';
import { keepPreviousData, useInfiniteQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { useWatchedSeries } from '../../hooks/useWatchedSeries';
import { useWatchlist } from '../../hooks/useLibrary';
import { useSettings } from '../../hooks/useSettings';
import { useOfflineStatus } from '../../hooks/useSystem';
import { searchInvokeArgs, type SearchArgsInput } from '../../lib/searchArgs';
import { visibleTitles } from '../../lib/discoverFilters';
import { MAX_HIDDEN_PAGES, nextPage, PAGE_SIZE } from '../../lib/discoverView';
import type { Media } from '../../types';

interface Options {
  hideWatched: boolean;
  notInList: boolean;
  /** Also read the watched series though nothing is hidden ("Surprise me"). */
  needWatched: boolean;
  enabled: boolean;
}

/**
 * The results of a search, read a catalogue page at a time as the list is scrolled. Watched and
 * listed titles are left out here, so switching them costs no request.
 */
export function useDiscoverResults(search: SearchArgsInput, { hideWatched, notInList, needWatched, enabled }: Options) {
  const onePerSeries = useSettings().data?.one_entry_per_series !== false;
  const { fallback } = useOfflineStatus();
  const { data: watched, ready: watchedReady } = useWatchedSeries({ enabled: hideWatched || needWatched });
  const { data: watchlist, isError: noList } = useWatchlist();

  const hiding = hideWatched || notInList;
  // Waits for the linked ids, so watched sequels do not flash up first.
  const ready = (!hideWatched || watchedReady) && (!notInList || !!watchlist || noList);
  const hidden = useMemo(() => {
    const ids = new Set(hideWatched ? watched : []);
    if (notInList) watchlist?.forEach((entry) => ids.add(entry.anilist_id));
    return ids;
  }, [hideWatched, notInList, watched, watchlist]);

  const query = useInfiniteQuery({
    queryKey: ['searchAnime', 'discover', search],
    queryFn: ({ pageParam }) => invoke<Media[]>('search_anime', searchInvokeArgs({ ...search, page: pageParam, perPage: PAGE_SIZE })),
    initialPageParam: 1,
    getNextPageParam: (_last, pages) =>
      nextPage(pages, {
        perPage: PAGE_SIZE,
        loose: !!search.studio || !!fallback,
        // A studio page is cut down after AniList answers, so an empty one may still have a next one.
        emptyEnds: !(search.studio && hiding),
        cap: hiding ? MAX_HIDDEN_PAGES : undefined,
      }),
    enabled,
    placeholderData: keepPreviousData,
    // Kept while an anime is open, so Back finds the same list and scroll position.
    // Never refetched while kept: that would read every loaded page again.
    staleTime: Infinity,
    gcTime: 30 * 60 * 1000,
  });

  const { data, fetchNextPage } = query;
  const found = useMemo(() => data?.pages.flat() ?? [], [data]);
  const shown = useMemo(() => visibleTitles(found, { hidden, onePerSeries }), [found, hidden, onePerSeries]);
  const loadMore = useCallback(() => void fetchNextPage(), [fetchNextPage]);

  return { ...query, found, shown: ready ? shown : [], waiting: !ready || query.isPending, loadMore, watched, watchedReady };
}
