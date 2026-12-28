import { useQuery, useMutation, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { readWithFallback } from '../lib/savedEpisodes';
import type { HistoryEntry, ListStatus, ListStatusValue, WatchedEpisodeRow, WatchlistEntry } from '../types';
import { t } from '../i18n';
import { airedEpisodes } from '../lib/series';
import { useUIStore } from '../stores/uiStore';
import { errorMessage } from '../components/ui/ErrorState';
import { cancelRemoval, removeWithUndo, usePendingRemovals } from './useRemovalUndo';

export const watchlistRemovalKey = (anilistId: number) => `watchlist:${anilistId}`;

/** Takes an anime off the watchlist after the Undo toast closes; it is hidden at once. */
function removeFromWatchlistWithUndo(queryClient: QueryClient, anilistId: number, title: string) {
  const refresh = () => {
    queryClient.invalidateQueries({ queryKey: ['watchlist'] });
    queryClient.invalidateQueries({ queryKey: ['listStatus', anilistId] });
  };
  removeWithUndo({
    key: watchlistRemovalKey(anilistId),
    title: t('undo.removedFromList', { title }),
    errorTitle: t('posterContextMenu.couldNotUpdate'),
    commit: () => invoke('remove_from_watchlist', { anilistId }),
    onCommitted: refresh,
  });
}

export function useWatchlist() {
  const pending = usePendingRemovals();
  return useQuery<WatchlistEntry[]>({
    queryKey: ['watchlist'],
    queryFn: async () => {
      return await invoke<WatchlistEntry[]>('get_watchlist');
    },
    // An anime removed with an Undo toast still waiting is already gone from the lists.
    select: (rows) => (pending.length === 0 ? rows : rows.filter((row) => !pending.includes(watchlistRemovalKey(row.anilist_id)))),
  });
}

export function useWatchedEpisodes(anilistId: number | null) {
  return useQuery<number[]>({
    queryKey: ['watchedEpisodes', anilistId],
    queryFn: async () => {
      if (!anilistId) return [];
      return await invoke<number[]>('get_watched_episodes', { anilistId });
    },
    enabled: !!anilistId,
  });
}

/** `[episode, positionMs, durationMs]` of every episode of an anime with saved progress (the player's episode list). */
export function useEpisodeProgressList(anilistId: number | null) {
  return useQuery<[number, number, number][]>({
    queryKey: ['episodeProgressList', anilistId],
    queryFn: async () => {
      if (!anilistId) return [];
      return await invoke<[number, number, number][]>('get_episode_progress_list', { anilistId });
    },
    enabled: !!anilistId,
    // Read again each time the episode drawer opens; the list is small and local.
    staleTime: 0,
    networkMode: 'always',
  });
}

/**
 * Saved `[positionMs, durationMs]` of one episode, read fresh for each player load.
 * `loadKey` identifies that load, so nothing saved during an earlier one is served from cache.
 */
export function useResumePosition(
  anilistId: number,
  episodeNumber: number,
  loadKey: string | number,
  /** The number the episode was asked for as, when it differs: an older version saved under it. */
  askedNumber?: number | null
) {
  return useQuery<[number, number] | null>({
    queryKey: ['resumePosition', anilistId, episodeNumber, askedNumber ?? null, loadKey],
    queryFn: () =>
      readWithFallback(
        (n) => invoke<[number, number] | null>('get_episode_progress', { anilistId, episodeNumber: n }),
        episodeNumber,
        askedNumber
      ),
    staleTime: Infinity,
    gcTime: 0,
    retry: false,
    // A local database read; it must not wait for a network connection.
    networkMode: 'always',
    refetchOnReconnect: false,
    refetchOnWindowFocus: false,
  });
}

export function useContinueWatching() {
  return useQuery<HistoryEntry[]>({
    queryKey: ['continueWatching'],
    queryFn: async () => {
      return await invoke<HistoryEntry[]>('get_continue_watching');
    },
  });
}

/**
 * Library › History: every watched anime (the Home rail stops at 20). The key sits under
 * `continueWatching` so every save that refreshes the rail refreshes this list too.
 */
export function useWatchHistory() {
  return useQuery<HistoryEntry[]>({
    queryKey: ['continueWatching', 'all'],
    queryFn: () => invoke<HistoryEntry[]>('get_watch_history'),
  });
}

export function useToggleWatchlist() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({
      anilistId,
      title,
      cover,
      format,
      averageScore,
      episodes,
      inWatchlist,
    }: {
      anilistId: number;
      title: string;
      cover?: string | null;
      format?: string | null;
      averageScore?: number | null;
      episodes?: number | null;
      inWatchlist: boolean;
    }) => {
      if (inWatchlist) {
        removeFromWatchlistWithUndo(queryClient, anilistId, title);
      } else {
        cancelRemoval(watchlistRemovalKey(anilistId));
        await invoke('add_to_watchlist', {
          anilistId,
          title,
          cover: cover || null,
          format: format || null,
          averageScore: averageScore !== undefined ? averageScore : null,
          episodes: episodes ?? null,
        });
      }
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['watchlist'] });
    },
  });
}

export function useUpdateWatchProgress() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({
      anilistId,
      title,
      cover,
      episodeNumber,
      episodeTitle,
      provider,
      category,
      positionMs,
      durationMs,
    }: {
      anilistId: number;
      title: string;
      cover?: string | null;
      episodeNumber: number;
      episodeTitle?: string | null;
      provider: string;
      category: string;
      positionMs: number;
      durationMs: number;
    }) => {
      await invoke('update_watch_progress', {
        anilistId,
        title,
        cover: cover || null,
        episodeNumber,
        episodeTitle: episodeTitle || null,
        provider,
        category,
        positionMs,
        durationMs,
      });
    },
    onSuccess: (_, variables) => {
      // Everything that shows progress: the Library history, Home's Continue Watching rail
      // (part of `homeData`) and the watched ticks on the detail page.
      queryClient.invalidateQueries({ queryKey: ['continueWatching'] });
      queryClient.invalidateQueries({ queryKey: ['homeData'] });
      queryClient.invalidateQueries({ queryKey: ['watchedEpisodes', variables.anilistId] });
      queryClient.invalidateQueries({ queryKey: ['watchedHistory'] });
      queryClient.invalidateQueries({ queryKey: ['watchTimes'] });
    },
  });
}

/**
 * Marks episodes as watched (or unmarks them) in the local history. Marking queues the list
 * progress of the connected trackers once, for the highest episode.
 */
export function useSetEpisodesWatched() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      anilistId,
      title,
      cover,
      episodes,
      watched,
    }: {
      anilistId: number;
      title: string;
      cover?: string | null;
      episodes: number[];
      watched: boolean;
    }) =>
      invoke<number>('set_episodes_watched', {
        anilistId,
        title,
        cover: cover || null,
        episodes,
        watched,
      }),
    onSuccess: (_, variables) => {
      queryClient.invalidateQueries({ queryKey: ['watchedEpisodes', variables.anilistId] });
      queryClient.invalidateQueries({ queryKey: ['continueWatching'] });
      queryClient.invalidateQueries({ queryKey: ['homeData'] });
      queryClient.invalidateQueries({ queryKey: ['watchedHistory'] });
      queryClient.invalidateQueries({ queryKey: ['watchTimes'] });
    },
  });
}

/** Every watched episode (Library › Stats). */
export function useWatchedHistory(enabled = true) {
  return useQuery<WatchedEpisodeRow[]>({
    queryKey: ['watchedHistory'],
    queryFn: () => invoke<WatchedEpisodeRow[]>('get_watched_history'),
    enabled,
  });
}

/** The watchlist statuses in display order. Labels are getters so they follow the interface language. */
export const LIST_STATUS_OPTIONS: { value: ListStatusValue; label: string }[] = [
  { value: 'CURRENT', get label() { return t('useLibrary.watching'); } },
  { value: 'PLANNING', get label() { return t('useLibrary.planToWatch'); } },
  { value: 'COMPLETED', get label() { return t('useLibrary.completed'); } },
  { value: 'PAUSED', get label() { return t('useLibrary.onHold'); } },
  { value: 'DROPPED', get label() { return t('useLibrary.dropped'); } },
];

/**
 * The statuses of an AniList entry: the watchlist's statuses plus Rewatching (REPEATING), which AniList
 * filters separately from Watching. The watchlist keeps five; a rewatch is "Watching" there.
 */
export const ANILIST_STATUS_OPTIONS: { value: string; label: string }[] = [
  LIST_STATUS_OPTIONS[0],
  { value: 'REPEATING', get label() { return t('useLibrary.rewatching'); } },
  ...LIST_STATUS_OPTIONS.slice(1),
];

export function listStatusLabel(status: string | null | undefined): string {
  return LIST_STATUS_OPTIONS.find((option) => option.value === status)?.label ?? t('useLibrary.notOnList');
}

/**
 * The status of one anime: the connected AniList/MyAnimeList entry when there is one,
 * otherwise the watchlist's (also while the tracker cannot be reached).
 */
export function useListStatus(anilistId: number | null) {
  const queryClient = useQueryClient();
  const removing = usePendingRemovals().includes(watchlistRemovalKey(anilistId ?? 0));
  return useQuery<ListStatus>({
    queryKey: ['listStatus', anilistId],
    queryFn: async () => {
      const found = await invoke<ListStatus>('get_list_status', { anilistId });
      // The backend copied the tracker's status into the watchlist.
      if (found.source !== 'local') queryClient.invalidateQueries({ queryKey: ['watchlist'] });
      return found;
    },
    enabled: anilistId !== null && anilistId !== 0,
    networkMode: 'always',
    select: (found) => (removing && found.source === 'local' ? { ...found, status: null } : found),
  });
}

/**
 * Marks every aired episode of a completed anime through the manual mark. Nothing is marked
 * when the details do not say how many have aired.
 */
export function useMarkAiredWatched() {
  const queryClient = useQueryClient();
  const { mutateAsync } = useSetEpisodesWatched();
  return async (anilistId: number, title: string, cover?: string | null) => {
    try {
      const details = await queryClient.ensureQueryData<Parameters<typeof airedEpisodes>[0]>({
        queryKey: ['animeDetails', anilistId],
        queryFn: () => invoke('fetch_anime_details', { id: anilistId }), // i18n-ignore
      });
      const episodes = airedEpisodes(details);
      if (episodes.length > 0) await mutateAsync({ anilistId, title, cover, episodes, watched: true });
    } catch (err) {
      // The status is saved either way; say that the episodes were not.
      useUIStore.getState().showToast({ type: 'warning', title: t('useLibrary.couldNotMarkWatched', { title }), message: errorMessage(err) });
    }
  };
}

/**
 * Sets the status of an anime (adding it to the watchlist when needed), or `null` to remove it.
 * Completed also marks its aired episodes watched.
 */
export function useSetListStatus() {
  const queryClient = useQueryClient();
  const markAired = useMarkAiredWatched();
  return useMutation({
    mutationFn: async ({
      anilistId,
      title,
      cover,
      format,
      averageScore,
      status,
    }: {
      anilistId: number;
      title: string;
      cover?: string | null;
      format?: string | null;
      averageScore?: number | null;
      status: ListStatusValue | null;
    }) => {
      if (status === null) {
        removeFromWatchlistWithUndo(queryClient, anilistId, title);
        return;
      }
      cancelRemoval(watchlistRemovalKey(anilistId));
      await invoke('set_list_status', {
        anilistId,
        title,
        cover: cover || null,
        format: format || null,
        averageScore: averageScore ?? null,
        status,
      });
    },
    onSuccess: (_, variables) => {
      queryClient.invalidateQueries({ queryKey: ['watchlist'] });
      queryClient.invalidateQueries({ queryKey: ['listStatus', variables.anilistId] });
      // Not awaited: the status control is free again while the episodes are marked.
      if (variables.status === 'COMPLETED') void markAired(variables.anilistId, variables.title, variables.cover);
    },
  });
}

/**
 * Reads the connected AniList list's statuses into the watchlist and sends the statuses
 * waiting to be sent; the watchlist is refetched when something changed.
 */
export function useSyncListStatuses(enabled: boolean) {
  const queryClient = useQueryClient();
  return useQuery<number>({
    queryKey: ['syncListStatuses'],
    queryFn: async () => {
      const changed = await invoke<number>('sync_list_statuses');
      queryClient.invalidateQueries({ queryKey: ['watchlist'] });
      return changed;
    },
    enabled,
    staleTime: 5 * 60_000,
    retry: false,
  });
}
