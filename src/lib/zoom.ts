/** UI zoom: the steps of Ctrl+= / Ctrl+- and what a stored value becomes. */
export const ZOOM_STEPS = [80, 90, 100, 110, 125, 150] as const;
export const DEFAULT_ZOOM = 100;

/** The step nearest to a stored value; 100 for anything that is not a number. */
export function parseZoom(value: unknown): number {
  const n = typeof value === 'string' ? Number(value) : value;
  if (typeof n !== 'number' || !Number.isFinite(n)) return DEFAULT_ZOOM;
  return ZOOM_STEPS.reduce((best, s) => (Math.abs(s - n) < Math.abs(best - n) ? s : best));
}

/** The next step up (1) or down (-1) from `percent`, staying at the end of the range. */
export function stepZoom(percent: number, direction: 1 | -1): number {
  const next = direction > 0 ? ZOOM_STEPS.find((s) => s > percent) : [...ZOOM_STEPS].reverse().find((s) => s < percent);
  return next ?? parseZoom(percent);
}
