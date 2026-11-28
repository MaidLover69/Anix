/** Bookmarks inside an episode (stored by the backend, see `bookmarks.rs`). */

export interface Bookmark {
  id: number;
  position_ms: number;
  label: string;
}

/** The longest label the backend accepts. */
export const MAX_LABEL = 60;
/** "At a bookmark" for the key that adds another one. */
const NEAR_S = 1;

export const bookmarkSeconds = (bookmark: Bookmark): number => bookmark.position_ms / 1000;

/** Where to draw a tick on the seek bar (0 to 1); a bookmark beyond the length has none. */
export function bookmarkTicks(bookmarks: Bookmark[], duration: number): { id: number; fraction: number }[] {
  if (!(duration > 0)) return [];
  return bookmarks
    .map((b) => ({ id: b.id, fraction: bookmarkSeconds(b) / duration }))
    .filter((tick) => tick.fraction >= 0 && tick.fraction <= 1);
}

/** The label, or the time when it has none. */
export function bookmarkTitle(bookmark: Bookmark, time: string): string {
  return bookmark.label || time;
}

/** The bookmark within a second of `seconds`, if any. */
export function nearBookmark(bookmarks: Bookmark[], seconds: number): Bookmark | null {
  return bookmarks.find((b) => Math.abs(bookmarkSeconds(b) - seconds) <= NEAR_S) ?? null;
}
