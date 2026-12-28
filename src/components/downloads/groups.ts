import type { DownloadRecord } from '../../types';

export interface SeriesGroup {
  id: number;
  title: string;
  cover: string | null;
  episodes: DownloadRecord[];
  /** Size of its saved files. */
  bytes: number;
}

/** Saved episodes per series, series in the order they first appear (or largest first), episodes in order. */
export function groupBySeries(records: DownloadRecord[], largestFirst = false): SeriesGroup[] {
  const groups = new Map<number, Omit<SeriesGroup, 'bytes'>>();
  for (const record of records) {
    const group = groups.get(record.anilist_id);
    if (group) {
      group.episodes.push(record);
      group.cover ??= record.series_cover;
    } else {
      groups.set(record.anilist_id, {
        id: record.anilist_id,
        title: record.series_title,
        cover: record.series_cover,
        episodes: [record],
      });
    }
  }
  const sized = [...groups.values()].map((group) => ({
    ...group,
    episodes: [...group.episodes].sort((a, b) => a.episode_num - b.episode_num),
    bytes: group.episodes.reduce((sum, r) => sum + (r.file_size ?? 0), 0),
  }));
  return largestFirst ? sized.sort((a, b) => b.bytes - a.bytes) : sized;
}

/** The download ids hidden by removals waiting for Undo: `download:<id>` or `download:<id>,<id>…`. */
export const hiddenDownloads = (keys: string[]) =>
  new Set(keys.filter((key) => key.startsWith('download:')).flatMap((key) => key.slice('download:'.length).split(',')));
