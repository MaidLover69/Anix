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

/** How far apart two ranges are (0 when they overlap). */
const rangeGap = (a1: number, a2: number, b1: number, b2: number) => Math.max(0, b1 - a2, a1 - b2);

/**
 * The candidate the focus moves to from `from` for an arrow key, or -1 when none lies that way.
 * Geometry only (screen left is left, also in RTL): a candidate counts when its centre lies beyond
 * `from`'s centre in that direction; the nearest one ahead wins, favouring those in line with `from`.
 */
export function pickSpatial(from: Box, candidates: readonly Box[], direction: Direction): number {
  const horizontal = direction === 'left' || direction === 'right';
  const forward = direction === 'right' || direction === 'down';
  const centre = (b: Box) => (horizontal ? (b.left + b.right) / 2 : (b.top + b.bottom) / 2);
  const cross = (b: Box) => (horizontal ? (b.top + b.bottom) / 2 : (b.left + b.right) / 2);
  let best = -1;
  let bestScore = Infinity;
  candidates.forEach((c, index) => {
    const ahead = forward ? centre(c) - centre(from) : centre(from) - centre(c);
    if (ahead <= 0) return;
    const gap = horizontal
      ? forward ? c.left - from.right : from.left - c.right
      : forward ? c.top - from.bottom : from.top - c.bottom;
    const crossGap = horizontal ? rangeGap(from.top, from.bottom, c.top, c.bottom) : rangeGap(from.left, from.right, c.left, c.right);
    const score = Math.max(0, gap) + CROSS_GAP_WEIGHT * crossGap + CROSS_CENTRE_WEIGHT * Math.abs(cross(c) - cross(from));
    if (score < bestScore) {
      bestScore = score;
      best = index;
    }
  });
  return best;
}
