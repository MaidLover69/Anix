import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import type { Bookmark } from '../lib/bookmarks';

/** The bookmarks of one episode, kept by the backend. */
export function useBookmarks(anilistId: number, episodeNumber: number) {
  const queryClient = useQueryClient();
  const key = ['bookmarks', anilistId, episodeNumber];
  const list = useQuery<Bookmark[]>({
    queryKey: key,
    queryFn: () => invoke<Bookmark[]>('list_bookmarks', { anilistId, episodeNumber }),
    staleTime: Infinity,
  });
  const changed = () => queryClient.invalidateQueries({ queryKey: key });
  const add = useMutation({
    mutationFn: ({ seconds, label }: { seconds: number; label: string }) =>
      invoke<Bookmark>('add_bookmark', { anilistId, episodeNumber, seconds, label }),
    onSuccess: changed,
  });
  const remove = useMutation({
    mutationFn: (id: number) => invoke<boolean>('delete_bookmark', { id }),
    onSuccess: changed,
  });
  return { bookmarks: list.data ?? [], add, remove };
}
