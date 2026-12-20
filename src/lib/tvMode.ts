/**
 * TV mode (Settings › Appearance, or `--tv` for one start): the pure rules. It is the UI zoom
 * (lib/zoom.ts) turned up as far as the window allows, plus arrow-key focus movement
 * (lib/tvNavigation.ts, which uses `pickSpatial` below).
 */
import { MIN_LAYOUT_WIDTH, ZOOM_STEPS } from './zoom.ts';

/** Steps above the desktop range, only used by TV mode (Ctrl+= stays within 80–150 %). */
export const TV_ZOOM_STEPS = [175, 200, 250, 300, 350] as const;

/**
 * The layout never gets shorter than this in TV mode: the 600 px window minimum, less room for a
 * desktop panel on a maximised 1080p window (1040 / 1.75 = 594).
 */
export const MIN_TV_LAYOUT_HEIGHT = 580;

/** `--tv` turns it on for one start whatever the setting says; otherwise the setting decides. */
export const tvModeActive = (setting: unknown, startFlag: unknown): boolean => startFlag === true || setting === true;

/**
 * The zoom in TV mode for a window of `width` × `height` (CSS px at 100 %): the largest step that
 * still leaves a 960 × 580 layout. That is 175 % on a 1080p screen (14 px text becomes 24.5 px,
 * the size couch-distance guides ask for at 1080p) and 350 % on a 4K one (the same picture). A
 * smaller window gets less, down to the desktop range (125 % at the default 1280 × 780).
 */
export function tvZoomFor(width: number, height: number): number {
  const limit = Math.min(width / MIN_LAYOUT_WIDTH, height / MIN_TV_LAYOUT_HEIGHT) * 100;
  const fits = [...ZOOM_STEPS, ...TV_ZOOM_STEPS].filter((s) => s <= limit);
  return fits.length ? fits[fits.length - 1] : ZOOM_STEPS[0];
}

export type Direction = 'up' | 'down' | 'left' | 'right';

/** A screen rectangle (what `getBoundingClientRect` returns). */
export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Sideways distance counts this much more than distance ahead: the item straight below wins over a nearer diagonal one. */
const CROSS_GAP_WEIGHT = 2;
/** Among items in line, the one whose centre is closest to the current one's wins. */
const CROSS_CENTRE_WEIGHT = 0.25;

/** Candidates this close to the nearest one ahead (or half the current control's size, if more) form the next row. */
const ROW_BAND_MIN_PX = 8;

/** How far apart two ranges are (0 when they overlap). */
const rangeGap = (a1: number, a2: number, b1: number, b2: number) => Math.max(0, b1 - a2, a1 - b2);

/**
 * The candidate the focus moves to from `from` for an arrow key, or -1 when none lies that way.
 * Geometry only (screen left is left, also in RTL): a candidate counts when its centre lies beyond
 * `from`'s centre in that direction. The nearest row (or column) ahead wins, and in it the control
 * most in line with `from`, so Down in Settings reaches the next row's switch even when it sits
 * further right; when that row's best is far off to the side (a rail's scroll button above the
 * first poster), the best match overall wins instead. Candidates are in reading (DOM) order: from a
 * control spanning several of the next row's items, the focus goes to the first of them.
 * `inLineOnly` drops candidates entirely above or below (left of or right of) `from`.
 */
export function pickSpatial(from: Box, candidates: readonly Box[], direction: Direction, inLineOnly = false): number {
  const horizontal = direction === 'left' || direction === 'right';
  const forward = direction === 'right' || direction === 'down';
  const centre = (b: Box) => (horizontal ? (b.left + b.right) / 2 : (b.top + b.bottom) / 2);
  const cross = (b: Box) => (horizontal ? (b.top + b.bottom) / 2 : (b.left + b.right) / 2);
  const ahead = candidates.flatMap((c, index) => {
    if ((forward ? centre(c) - centre(from) : centre(from) - centre(c)) <= 0) return [];
    const rawGap = horizontal
      ? forward ? c.left - from.right : from.left - c.right
      : forward ? c.top - from.bottom : from.top - c.bottom;
    const crossGap = horizontal ? rangeGap(from.top, from.bottom, c.top, c.bottom) : rangeGap(from.left, from.right, c.left, c.right);
    if (inLineOnly && crossGap > 0) return [];
    // A control on top of `from` (a poster's watchlist button, its quick look) is reached going up or
    // down, at no distance; left and right go past it to the next item of the row.
    if (horizontal && rawGap < 0 && crossGap === 0) return [];
    const gap = Math.max(0, rawGap);
    const score = gap + CROSS_GAP_WEIGHT * crossGap + CROSS_CENTRE_WEIGHT * Math.abs(cross(c) - cross(from));
    return [{ index, gap, crossGap, score }];
  });
  if (ahead.length === 0) return -1;
  const bestOf = (list: typeof ahead) => list.reduce((a, b) => (b.score < a.score ? b : a));
  const overall = bestOf(ahead);
  const band = Math.max(ROW_BAND_MIN_PX, (horizontal ? from.right - from.left : from.bottom - from.top) / 2);
  const nearest = Math.min(...ahead.map((c) => c.gap));
  const rowItems = ahead.filter((c) => c.gap <= nearest + band);
  // A wide control over several of the row's items (a seek bar, a row's title) goes to the row's first one.
  const crossSize = (b: Box) => (horizontal ? b.bottom - b.top : b.right - b.left);
  const under = rowItems.filter((c) => c.crossGap === 0 && crossSize(candidates[c.index]) < crossSize(from));
  if (under.length >= 2) return Math.min(...under.map((c) => c.index));
  const row = bestOf(rowItems);
  return row.crossGap <= 2 * Math.max(band, overall.gap) ? row.index : overall.index;
}
