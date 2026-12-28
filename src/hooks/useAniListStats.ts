/** The connected AniList account's list, for Library › History (stats) and the yearly recap. */
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import type { AniListStats } from '../types';

/** One list request plus two voice-actor batches, cached for an hour. */
export function useAniListStats(connected: boolean) {
  return useQuery<AniListStats>({
    queryKey: ['aniListStats'],
    queryFn: () => invoke<AniListStats>('fetch_anilist_stats'),
    enabled: connected,
    staleTime: 60 * 60 * 1000,
    gcTime: 6 * 60 * 60 * 1000,
    retry: 1,
  });
}
