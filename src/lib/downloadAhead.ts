/** The decisions of "Download ahead" and "Delete after watching". No side effects. */

export const DOWNLOAD_AHEAD_CHOICES = [0, 1, 2, 3, 5];
export const KEEP_FREE_GB_CHOICES = [5, 10, 20, 50];

/** How far short of the end the buffer may stop and still count as entirely loaded, in s. */
const END_SLACK_S = 1.5;

/** The `count` episodes after `after`, up to the last one that has aired. */
export function episodesAhead(after: number, count: number, released: number | null): number[] {
  const first = Math.floor(after) + 1;
  const last = Math.min(Math.floor(after) + count, released ?? 0);
  return Array.from({ length: Math.max(0, last - first + 1) }, (_, i) => first + i);
}

/** Whether downloads wait: an episode is being streamed and something still loads it. */
export function holdsDownloads(player: { open: boolean; local: boolean; loaded: boolean; idle: number }): boolean {
  return player.open && !player.local && !player.loaded && player.idle === 0;
}

/** Only series in the list; the check at app start only takes the ones being watched. */
export function mayDownloadAhead(trigger: 'watching' | 'start', status: string | null): boolean {
  return trigger === 'start' ? status === 'CURRENT' : status !== null;
}

/** Whether the buffered range holding `position` reaches the end of the media. */
export function isEntirelyLoaded(
  buffered: { length: number; start: (i: number) => number; end: (i: number) => number },
  position: number,
  duration: number
): boolean {
  if (!(duration > 0) || !Number.isFinite(duration)) return false;
  for (let i = 0; i < buffered.length; i++) {
    if (buffered.start(i) <= position + 0.5 && buffered.end(i) >= position) return buffered.end(i) >= duration - END_SLACK_S;
  }
  return false;
}

/**
 * The finished downloads of an episode that was just watched: the file it played from, or, when
 * it was streamed, those of the same audio. A file the user added has no row, so none.
 */
export function watchedDownloads(
  rows: { id: string; anilist_id: number; episode_num: number; category: string; status: string; file_path: string | null }[],
  watched: { anilistId: number; episodeNumber: number; category: string; localFile?: string | null }
): string[] {
  return rows
    .filter(
      (row) =>
        row.status === 'COMPLETED' &&
        (watched.localFile
          ? row.file_path === watched.localFile
          : row.anilist_id === watched.anilistId &&
            row.episode_num === watched.episodeNumber &&
            row.category.toLowerCase() === watched.category)
    )
    .map((row) => row.id);
}

/** Marked downloads that may be deleted now: all but those of the episode that is open. */
export function dueDeletions(marks: { id: string; episode: string }[], openEpisode: string | null): string[] {
  return marks.filter((mark) => mark.episode !== openEpisode).map((mark) => mark.id);
}
