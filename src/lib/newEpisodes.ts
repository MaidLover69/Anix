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
    .map((r) => ({ id: r.media_id, title: r.title, cover: r.cover, episode: r.seen + 1 }));
}

/** The row's cards as playlist entries; `picked` (select mode) keeps only those ids, in row order. */
export function playlistEntries(items: ReturnType<typeof newEpisodeItems>, picked?: ReadonlySet<number>) {
  return items
    .filter((item) => !picked || picked.has(item.id))
    .map((item) => ({ anilistId: item.id, seriesTitle: item.title, seriesCover: item.cover, episodeNumber: item.episode }));
}
