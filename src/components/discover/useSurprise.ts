import { useCallback, useRef } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { searchInvokeArgs, type SearchArgsInput } from '../../lib/searchArgs';
import { SURPRISE_MIN_SCORE, surpriseDraw, surprisePool, type SurpriseMode } from '../../lib/discoverFilters';
import { PAGE_SIZE } from '../../lib/discoverView';
import { t } from '../../i18n';
import type { Media } from '../../types';

// "Surprise me" tries a page this deep first, then shallower ones when a draw has nothing to show.
const SURPRISE_DEPTHS = [100, 40, 10, 3];

/** One batch of "Surprise me" picks from a random corner of the catalogue. */
export function useSurpriseDraw(watched: ReadonlySet<number> | undefined) {
  const queryClient = useQueryClient();
  // The ref keeps a library change from replacing the card on screen.
  const watchedRef = useRef(watched);
  watchedRef.current = watched;
  return useCallback(
    async (seen: Media[], mode: SurpriseMode, hideAdult: boolean): Promise<Media[]> => {
      let failure: unknown;
      for (const depth of SURPRISE_DEPTHS) {
        const minScore = mode === 'normal' ? SURPRISE_MIN_SCORE : undefined;
        const params: SearchArgsInput = { ...surpriseDraw(depth), perPage: PAGE_SIZE, hideAdult, minScore };
        try {
          const list = await queryClient.fetchQuery<Media[]>({
            queryKey: ['searchAnime', params],
            queryFn: () => invoke<Media[]>('search_anime', searchInvokeArgs(params)),
            staleTime: 30 * 60 * 1000,
          });
          const pool = surprisePool(list, { mode, hideAdult, watched: watchedRef.current ?? new Set(), shown: seen });
          if (pool.length > 0) return pool;
        } catch (err) {
          // A fallback catalogue may not have this order; the next draw tries another.
          failure = err;
        }
      }
      throw failure ?? new Error(t('discover.nothingToPick'));
    },
    [queryClient]
  );
}
