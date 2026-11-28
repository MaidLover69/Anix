/** Picture adjustments, each -100 to 100 (0 is unchanged), as mpv takes them. */
export interface PictureAdjust {
  brightness: number;
  contrast: number;
  saturation: number;
  gamma: number;
}

export const NO_ADJUST: PictureAdjust = { brightness: 0, contrast: 0, saturation: 0, gamma: 0 };

const whole = (value: number) => (Number.isFinite(value) ? Math.min(100, Math.max(-100, Math.round(value))) : 0);

export function clampAdjust(adjust: PictureAdjust): PictureAdjust {
  return {
    brightness: whole(adjust.brightness),
    contrast: whole(adjust.contrast),
    saturation: whole(adjust.saturation),
    gamma: whole(adjust.gamma),
  };
}

export function isNeutral(adjust: PictureAdjust): boolean {
  return adjust.brightness === 0 && adjust.contrast === 0 && adjust.saturation === 0 && adjust.gamma === 0;
}

const factor = (value: number) => String(Number((1 + value / 100).toFixed(2)));

/** The web player's CSS `filter`. Gamma has no CSS filter, so it is mpv only. */
export function cssFilter(adjust: PictureAdjust): string {
  const parts = [
    adjust.brightness !== 0 && `brightness(${factor(adjust.brightness)})`,
    adjust.contrast !== 0 && `contrast(${factor(adjust.contrast)})`,
    adjust.saturation !== 0 && `saturate(${factor(adjust.saturation)})`,
  ].filter(Boolean);
  return parts.length ? parts.join(' ') : 'none';
}

export type AspectChoice = 'original' | '16_9' | '4_3' | '21_9';
export const ASPECTS: readonly AspectChoice[] = ['original', '16_9', '4_3', '21_9'];
const ASPECT_RATIO: Record<Exclude<AspectChoice, 'original'>, number> = { '16_9': 16 / 9, '4_3': 4 / 3, '21_9': 21 / 9 };

/** Zoom, pan and aspect of this episode (they start over with the next one). */
export interface PictureView {
  zoom: number;
  /** Shift as a fraction of the picture's size, -1 to 1. */
  panX: number;
  panY: number;
  aspect: AspectChoice;
}

export const NO_VIEW: PictureView = { zoom: 1, panX: 0, panY: 0, aspect: 'original' };
export const ZOOM_STEPS = [1, 1.25, 1.5, 2, 3, 4] as const;
export const PAN_STEP = 0.1;

/** The next zoom step in `direction`; it stays between the normal size and 4×. */
export function stepZoom(zoom: number, direction: 1 | -1): number {
  const index = ZOOM_STEPS.findIndex((step) => step >= zoom - 1e-9);
  const here = index === -1 ? ZOOM_STEPS.length - 1 : index;
  return ZOOM_STEPS[Math.min(ZOOM_STEPS.length - 1, Math.max(0, here + direction))];
}

const limit = (value: number) => Math.round(Math.min(1, Math.max(-1, value)) * 1000) / 1000;

/** Moves the picture; at the normal size there is nothing to move. */
export function panBy(view: PictureView, dx: number, dy: number): PictureView {
  if (view.zoom <= 1) return view;
  return { ...view, panX: limit(view.panX + dx), panY: limit(view.panY + dy) };
}

const round4 = (value: number) => Math.round(value * 10000) / 10000;

/**
 * The web player's CSS transform. A forced shape only shrinks the box (a wider shape lowers it,
 * a narrower one narrows it), so the picture never leaves the player; with a real mpv the same
 * choice stretches the picture within the window.
 */
export function viewTransform(view: PictureView, naturalRatio: number): string {
  const [sx, sy] = viewScale(view, naturalRatio);
  const move = view.panX !== 0 || view.panY !== 0;
  const scaled = sx !== 1 || sy !== 1;
  const parts = [
    move && `translate(${Math.round(view.panX * 1000) / 10}%, ${Math.round(view.panY * 1000) / 10}%)`,
    scaled && `scale(${round4(sx)}, ${round4(sy)})`,
  ].filter(Boolean);
  return parts.length ? parts.join(' ') : 'none';
}

/** The picture's scale on each axis: the forced shape times the zoom. */
function viewScale(view: PictureView, naturalRatio: number): [number, number] {
  let sx = 1;
  let sy = 1;
  if (view.aspect !== 'original' && naturalRatio > 0 && Number.isFinite(naturalRatio)) {
    const k = ASPECT_RATIO[view.aspect] / naturalRatio;
    if (k < 1) sx = k;
    else sy = 1 / k;
  }
  return [sx * view.zoom, sy * view.zoom];
}

/**
 * The inverse of `viewTransform` for the web player's subtitle area (`width` x `height`, the
 * `<video>` box in px, origin top left): the cues sit inside the `<video>`, so without it they
 * would be zoomed and moved out of the player with the picture.
 */
export function cueTransform(view: PictureView, naturalRatio: number, width: number, height: number): string {
  if (viewTransform(view, naturalRatio) === 'none' || !(width > 0 && height > 0)) return 'none';
  const [sx, sy] = viewScale(view, naturalRatio);
  const [a, d] = [1 / round4(sx), 1 / round4(sy)];
  // Pan as rounded by viewTransform, so the two cancel out exactly.
  const [px, py] = [Math.round(view.panX * 1000) / 1000, Math.round(view.panY * 1000) / 1000];
  const e = (width / 2) * (1 - a) - px * width * a;
  const f = (height / 2) * (1 - d) - py * height * d;
  return `matrix(${round4(a)}, 0, 0, ${round4(d)}, ${round4(e)}, ${round4(f)})`;
}
