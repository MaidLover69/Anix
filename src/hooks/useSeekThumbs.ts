import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { localSource } from '../lib/seekThumbs';
import { nextPollMs } from '../lib/thumbPoll';
import type { SeekThumbs } from '../lib/seekThumbs';

/**
 * Preview sheets for the playing local file; null for streams, while still being made, or without ffmpeg.
 * The command answers null both while ffmpeg works and after it failed, so the page asks again with a
 * growing wait until the time the run is allowed (from `durationS`) has passed, then stops.
 */
export function useSeekThumbs(src: string, durationS?: number): SeekThumbs | null {
  const url = localSource(src);
  const { data } = useQuery<SeekThumbs | null>({
    queryKey: ['seek-thumbs', url],
    enabled: url !== null,
    queryFn: () => invoke<SeekThumbs | null>('seek_thumbnails', { url }),
    refetchInterval: (query) => (query.state.data ? false : nextPollMs(query.state.dataUpdateCount, durationS)),
    staleTime: Infinity,
    gcTime: 60_000,
    retry: false,
  });
  return data ?? null;
}
