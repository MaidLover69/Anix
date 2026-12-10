/** Seek-bar preview tiles: pure math over the sprite-sheet index from `seek_thumbnails`. */

export interface SeekThumbs {
  interval_s: number;
  tile_width: number;
  tile_height: number;
  columns: number;
  rows: number;
  count: number;
  sheets: string[];
}

export interface ThumbTile {
  sheet: string;
  column: number;
  row: number;
}

/** Only local files (served under `/local/`) get previews. */
export const isLocalStream = (url: string): boolean => url.includes('/local/');

/**
 * The bare `<base>/local/<key>` behind a player src: players load `<base>/proxy?url=<encoded local url>`,
 * so unwrap that; a bare local URL passes as is. Anything else (streams, junk) gives null.
 */
export function localSource(src: string): string | null {
  let url: URL;
  try {
    url = new URL(src);
  } catch {
    return null;
  }
  const inner = url.pathname.endsWith('/proxy') ? url.searchParams.get('url') : src;
  return inner && isLocalStream(inner) && !inner.includes('/proxy') ? inner : null;
}

/** Frame shown for a time, clamped to the frames that exist. */
export function thumbFrame(thumbs: SeekThumbs, time: number): number {
  if (!Number.isFinite(time) || thumbs.count <= 0) return 0;
  return Math.min(thumbs.count - 1, Math.max(0, Math.floor(time / thumbs.interval_s)));
}

/** Sheet, column and row of the frame for a time; null when that sheet is not listed. */
export function thumbTile(thumbs: SeekThumbs, time: number): ThumbTile | null {
  const frame = thumbFrame(thumbs, time);
  const perSheet = thumbs.columns * thumbs.rows;
  const sheet = thumbs.sheets[Math.floor(frame / perSheet)];
  if (sheet === undefined) return null;
  const inSheet = frame % perSheet;
  return { sheet, column: inSheet % thumbs.columns, row: Math.floor(inSheet / thumbs.columns) };
}

/** Inline style that shows one tile of its sheet in a box of `tile_width` x `tile_height`. */
export function tileCss(thumbs: SeekThumbs, tile: ThumbTile) {
  return {
    backgroundImage: `url("${tile.sheet}")`,
    backgroundSize: `${thumbs.columns * thumbs.tile_width}px ${thumbs.rows * thumbs.tile_height}px`,
    backgroundPosition: `${-tile.column * thumbs.tile_width}px ${-tile.row * thumbs.tile_height}px`,
  };
}
