/** The watch events of one year, for the yearly recap and its entries. */
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { yearRange, type RecapData } from '../lib/recap';

export function useRecap(year: number, enabled = true) {
  const [fromMs, toMs] = yearRange(year);
  return useQuery<RecapData>({
    queryKey: ['recap', year],
    queryFn: () => invoke<RecapData>('get_recap_events', { fromMs, toMs }),
    enabled,
    staleTime: 0,
  });
}
