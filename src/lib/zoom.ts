/** UI zoom: the steps of Ctrl+= / Ctrl+- and what a stored value becomes. */
export const ZOOM_STEPS = [80, 90, 100, 110, 125, 150] as const;
export const DEFAULT_ZOOM = 100;

/** The step nearest to a stored value; 100 for anything that is not a number. */
export function parseZoom(value: unknown): number {
  const n = typeof value === 'string' ? Number(value) : value;
  if (typeof n !== 'number' || !Number.isFinite(n)) return DEFAULT_ZOOM;
  return ZOOM_STEPS.reduce((best, s) => (Math.abs(s - n) < Math.abs(best - n) ? s : best));
}

/** The layout never gets narrower than this many CSS pixels (the window's minimum width). */
export const MIN_LAYOUT_WIDTH = 960;

/** The largest step at which `deviceWidth` (window width at 100 %) still leaves a 960 px layout; at least the smallest step. */
export function maxZoomFor(deviceWidth: number): number {
  const limit = (deviceWidth / MIN_LAYOUT_WIDTH) * 100;
  const fits = ZOOM_STEPS.filter((s) => s <= limit);
  return fits.length ? fits[fits.length - 1] : ZOOM_STEPS[0];
}

/** `maxZoomFor` from what the webview reports: `innerWidth` drops the fraction (960 px at 90 % reads 1066 = 959.4 px), so the lost pixel is added back (not at 100 %, where it is exact). */
export const maxZoomNow = (innerWidth: number, appliedPercent: number): number => maxZoomFor(((innerWidth + (appliedPercent === 100 ? 0 : 1)) * appliedPercent) / 100);

/** The next step up (1) or down (-1) from `percent`, staying inside the range and below `max`. */
export function stepZoom(percent: number, direction: 1 | -1, max: number = ZOOM_STEPS[ZOOM_STEPS.length - 1]): number {
  const next = direction > 0 ? ZOOM_STEPS.find((s) => s > percent && s <= max) : [...ZOOM_STEPS].reverse().find((s) => s < percent);
  return next ?? Math.min(parseZoom(percent), max);
}

/** The zoom in force: the saved choice, held down by the width the window has now (the choice itself is kept). */
export const effectiveZoom = (saved: number, max: number): number => Math.min(saved, max);
