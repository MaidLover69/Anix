/** Home's "New episodes" row rules; its own file so it loads with the lazy row, not the main chunk. */
/** One belled title with the newest aired and newest watched episode (`list_bell_progress`). */
export interface BellProgress {
  media_id: number;
  title: string;
  cover: string | null;
  aired: number;
  seen: number;
}

/** The "New episodes" row: per belled title with an aired episode not yet watched, the next one to watch. */
export function newEpisodeItems(rows: readonly BellProgress[] | null | undefined) {
  return (rows ?? [])
    .filter((r) => r.aired > r.seen && r.seen >= 0)
    .map((r) => ({ id: r.media_id, title: r.title, cover: r.cover, episode: r.seen + 1, aired: r.aired }));
}

const PLAYLIST_CAP = 50;

/** The row's cards as playlist entries (every aired, unwatched episode); `picked` (select mode) keeps only those ids, in row order. */
export function playlistEntries(items: ReturnType<typeof newEpisodeItems>, picked?: ReadonlySet<number>) {
  return items
    .filter((item) => !picked || picked.has(item.id))
    .flatMap((item) => {
      // shortcut: at most the newest 50 per title (a long show belled late); raise it if users ask for more.
      const from = Math.max(item.episode, item.aired - PLAYLIST_CAP + 1);
      return Array.from({ length: item.aired - from + 1 }, (_, i) => ({
        anilistId: item.id,
        seriesTitle: item.title,
        seriesCover: item.cover,
        episodeNumber: from + i,
      }));
    });
}
