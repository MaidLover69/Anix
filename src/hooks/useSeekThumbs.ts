import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { localSource } from '../lib/seekThumbs';
import type { SeekThumbs } from '../lib/seekThumbs';

const RETRY_MS = 4000;
/** About two minutes of waiting for the background run to finish. */
const MAX_TRIES = 30;

/** Preview sheets for the playing local file; null for streams, while still being made, or without ffmpeg. */
export function useSeekThumbs(src: string): SeekThumbs | null {
  const url = localSource(src);
  const { data } = useQuery<SeekThumbs | null>({
    queryKey: ['seek-thumbs', url],
    enabled: url !== null,
    queryFn: () => invoke<SeekThumbs | null>('seek_thumbnails', { url }),
    refetchInterval: (query) =>
      query.state.data || query.state.dataUpdateCount >= MAX_TRIES ? false : RETRY_MS,
    staleTime: Infinity,
    gcTime: 60_000,
    retry: false,
  });
  return data ?? null;
}
