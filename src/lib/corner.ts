/**
 * Corner player geometry (pure; tested by scripts/corner-test.mjs).
 * Corners are logical: "end" is the right edge in left-to-right and the left edge in right-to-left.
 * The area is the page content box (`<main>`), which already excludes the title bar and the sidebar.
 */
export type Corner = 'bottom-end' | 'bottom-start' | 'top-end' | 'top-start';
export interface Area { left: number; top: number; right: number; bottom: number }
export interface Box { x: number; y: number; width: number; height: number }

/** The start corner: the bottom end (bottom-right left to right, bottom-left right to left). */
export const START_CORNER: Corner = 'bottom-end';
export const CORNER_WIDTH = 320;
export const CORNER_HEIGHT = 180;
/** Gap between the box and the edges of the area. */
export const CORNER_MARGIN = 16;
/** Below this window width the box shrinks in step (0.75 at the 960 px minimum), never under that. */
const FULL_SIZE_WINDOW = 1280;
const MIN_SCALE = 0.75;
/** mpv's sub-scale while in the corner, relative to the user's own size (subtitles shrink with the box). */
export const CORNER_SUB_SCALE = 0.5;

const ORDER: Corner[] = ['bottom-end', 'bottom-start', 'top-start', 'top-end'];

/** Box scale for a window width: 1 from 1280 px, 0.75 at 960 px. */
export function cornerScale(windowWidth: number): number {
  return Math.min(1, Math.max(MIN_SCALE, windowWidth / FULL_SIZE_WINDOW));
}

export function cornerSize(windowWidth: number): { width: number; height: number } {
  const s = cornerScale(windowWidth);
  return { width: Math.round(CORNER_WIDTH * s), height: Math.round(CORNER_HEIGHT * s) };
}

/** The box in a corner of the area, kept inside it when the area is smaller than the box plus margins. */
export function cornerBox(corner: Corner, area: Area, windowWidth: number, rtl: boolean): Box {
  const { width, height } = cornerSize(windowWidth);
  const right = corner.endsWith('end') !== rtl;
  const bottom = corner.startsWith('bottom');
  const rawX = right ? area.right - CORNER_MARGIN - width : area.left + CORNER_MARGIN;
  const rawY = bottom ? area.bottom - CORNER_MARGIN - height : area.top + CORNER_MARGIN;
  return clampBox({ x: rawX, y: rawY, width, height }, area);
}

/** Clamp a box into the area (the window shrank); the top-left wins when it cannot fit. */
export function clampBox(box: Box, area: Area): Box {
  const x = Math.max(area.left, Math.min(box.x, area.right - box.width));
  const y = Math.max(area.top, Math.min(box.y, area.bottom - box.height));
  return { ...box, x, y };
}

/** The corner nearest to where a drag ended (the box centre). */
export function snapCorner(centre: { x: number; y: number }, area: Area, rtl: boolean): Corner {
  const right = centre.x >= (area.left + area.right) / 2;
  const bottom = centre.y >= (area.top + area.bottom) / 2;
  const end = right !== rtl;
  return `${bottom ? 'bottom' : 'top'}-${end ? 'end' : 'start'}`;
}

/** The corner after this one (the keyboard button): bottom end, bottom start, top start, top end, around. */
export function nextCorner(corner: Corner): Corner {
  return ORDER[(ORDER.indexOf(corner) + 1) % ORDER.length];
}

/**
 * The subtitle size to hand to both players while the video is in the corner: the web player's
 * `cueRule` fontSize and, divided by 20, mpv's `set_sub_scale`. Outside the corner it is unchanged.
 */
export function subtitleSizeFor(size: number, inCorner: boolean): number {
  return inCorner ? Math.max(1, Math.round(size * CORNER_SUB_SCALE)) : size;
}
