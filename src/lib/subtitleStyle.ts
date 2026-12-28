/** Subtitle look shared by the web player (CSS) and embedded mpv (properties). */

export const DEFAULT_SUBTITLE_COLOR = '#ffffff';
export const DEFAULT_BACKGROUND_COLOR = '#000000';
/** Percent, for a box the viewer turns on; without one the text has an outline and a shadow. */
export const DEFAULT_BACKGROUND_OPACITY = 50;

// The default look is the one common in official releases, so soft subtitles look like part of the
// picture: on a 720-line picture 48 units of text, an outline of 4 and a shadow of 2
// (`SUBTITLE_LOOK` in `embedded_mpv/mod.rs` gives mpv the same numbers).
const LINES = 720;
/** 48 units are the whole line; the letters' em is 1/1.2 of it (Fira Sans, Trebuchet MS 1/1.16). */
const EM = 48 / 1.2 / LINES;
const OUTLINE_PER_EM = 4 / (EM * LINES);
const SHADOW_PER_EM = 2 / (EM * LINES);
const MIN_CUE_PX = 10;
/** The stored text size that means 100 %. */
export const FULL_SUBTITLE_SIZE = 20;

/** The stored text size as a percent, for the settings. */
export const sizePercent = (size: number): number => Math.round((size / FULL_SUBTITLE_SIZE) * 100);

/** CSS pixels for a stored text size on a picture this high; the text grows with the picture. */
export function cuePixels(size: number, pictureHeight: number): number {
  return Math.max(MIN_CUE_PX, Math.round((size / FULL_SUBTITLE_SIZE) * EM * pictureHeight));
}

/** The space below the text, as a part of the picture's height (36 of 720 lines). */
const MARGIN = 36 / LINES;

/** CSS pixels from the bottom of the element to the text: the black bar, then the margin. */
export const cueBottom = (elementHeight: number, picture: number): number =>
  Math.round(Math.max(0, elementHeight - picture) / 2 + picture * MARGIN);

/** The height of the picture inside its (letterboxed) element. */
export function pictureHeight(width: number, height: number, ratio: number): number {
  return ratio > 0 ? Math.min(height, width / ratio) : height;
}

/** A solid outline and a small drop shadow; behind a box only a soft edge. */
export function subtitleShadow(fontSize: number, boxed: boolean): string {
  if (boxed) return '0 0 4px #000, 0 0 8px #000';
  const outline = Math.max(1, fontSize * OUTLINE_PER_EM);
  const drop = fontSize * SHADOW_PER_EM;
  const px = (value: number) => `${Number(value.toFixed(1))}px`;
  const ring = (radius: number, offset: number) =>
    Array.from({ length: 16 }, (_, i) => {
      const angle = (i * Math.PI) / 8;
      return `${px(Math.cos(angle) * radius + offset)} ${px(Math.sin(angle) * radius + offset)} 0 #000`;
    });
  // The inner ring fills the gap a wide outline would leave at thin strokes.
  return [...ring(outline / 2, 0), ...ring(outline, 0), ...ring(outline, drop)].join(', ');
}

const HEX = /^#[0-9a-fA-F]{6}$/;

export function isHexColor(value: unknown): value is string {
  return typeof value === 'string' && HEX.test(value);
}

/** `#rrggbb` and a percent as `rgba(...)`. */
export function rgbaCss(hex: string, opacityPercent: number): string {
  const safe = isHexColor(hex) ? hex : DEFAULT_BACKGROUND_COLOR;
  const alpha = Math.min(100, Math.max(0, Math.round(opacityPercent))) / 100;
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(safe.slice(i, i + 2), 16));
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** The cue box colour: `transparent` when the background is off. */
export function backgroundCss(on: boolean, hex: string, opacityPercent: number): string {
  return on ? rgbaCss(hex, opacityPercent) : 'transparent';
}

/** Without a chosen font: Trebuchet MS where it is installed, else the similar font Anix brings. */
export const DEFAULT_FONT_CSS = '"Trebuchet MS", "Anix Subtitles", sans-serif';

/**
 * A font family as a CSS value. Quotes, backslashes, braces, semicolons, angle brackets and
 * control characters are dropped so a name cannot leave its string or the style block.
 */
export function fontFamilyCss(name: string): string {
  const clean = Array.from(name)
    .filter((c) => c.charCodeAt(0) > 0x1f && c !== '\u007f' && !'"\'\\<>{};'.includes(c))
    .join('')
    .trim()
    .slice(0, 100);
  // Not `inherit` as the fallback: a keyword inside a list makes the whole declaration invalid.
  return clean ? `"${clean}", sans-serif` : DEFAULT_FONT_CSS;
}

export interface CueStyle {
  fontSize: number;
  color: string;
  background: string;
  fontFamily: string;
}

/** The `::cue` rule of the web player. */
export function cueRule(style: CueStyle): string {
  const color = isHexColor(style.color) ? style.color : DEFAULT_SUBTITLE_COLOR;
  return `.anilili-video::cue {
          font-size: ${Math.round(style.fontSize)}px !important;
          color: ${color} !important;
          background-color: ${style.background} !important;
          font-family: ${style.fontFamily} !important;
          text-shadow: ${subtitleShadow(style.fontSize, style.background !== 'transparent')} !important;
        }`;
}

/**
 * Settings saved before the background had its own switch kept one CSS string.
 * Returns the new fields, or null when the value is not one of the old choices.
 */
export function migrateLegacyBackground(
  value: unknown,
): { subtitleBackgroundOn: boolean; subtitleBackgroundColor: string; subtitleBackgroundOpacity: number } | null {
  if (value === 'transparent') return { subtitleBackgroundOn: false, subtitleBackgroundColor: DEFAULT_BACKGROUND_COLOR, subtitleBackgroundOpacity: DEFAULT_BACKGROUND_OPACITY };
  if (value === '#000000') return { subtitleBackgroundOn: true, subtitleBackgroundColor: DEFAULT_BACKGROUND_COLOR, subtitleBackgroundOpacity: 100 };
  return null;
}

/** mpv's own text size (of 720 lines) before Anix set 48. */
const OLD_LINE = 38;

/**
 * Settings saved before the outlined look: the old grey box goes unless it was changed, and a
 * chosen size (also one saved for a show) keeps its height on screen now that 100 % is larger.
 */
export function migrateOldLook(old: Record<string, unknown>): Record<string, unknown> {
  const boxUntouched =
    old.subtitleBackgroundOn === true &&
    old.subtitleBackgroundColor === DEFAULT_BACKGROUND_COLOR &&
    old.subtitleBackgroundOpacity === DEFAULT_BACKGROUND_OPACITY &&
    old.subtitleColor === DEFAULT_SUBTITLE_COLOR;
  const resized = (size: unknown) =>
    typeof size === 'number' && size !== FULL_SUBTITLE_SIZE ? Math.max(12, Math.round((size * OLD_LINE) / 48)) : size;
  const next: Record<string, unknown> = { ...old, ...(boxUntouched ? { subtitleBackgroundOn: false } : {}) };
  for (const key of ['subtitleFontSize', 'baseSubtitleFontSize']) if (key in next) next[key] = resized(next[key]);
  const shows = old.showChoices;
  if (shows && typeof shows === 'object') {
    next.showChoices = Object.fromEntries(
      Object.entries(shows).map(([id, show]) => [id, show?.subtitleSize === undefined ? show : { ...show, subtitleSize: resized(show.subtitleSize) }]),
    );
  }
  return next;
}
