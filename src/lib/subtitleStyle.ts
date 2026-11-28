/** Subtitle look shared by the web player (CSS) and embedded mpv (properties). */

export const DEFAULT_SUBTITLE_COLOR = '#ffffff';
export const DEFAULT_BACKGROUND_COLOR = '#000000';
/** Percent. Today's look is a 50 % black box. */
export const DEFAULT_BACKGROUND_OPACITY = 50;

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
  return clean ? `"${clean}", sans-serif` : 'inherit';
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
          text-shadow: 0 0 4px #000, 0 0 8px #000 !important;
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
