/**
 * TV mode's key rules that need no page: which arrows a text field or a player slider keeps, and what
 * Esc / Back does. Used only by `tvNavigation.ts` (loaded in TV mode), tested in `scripts/zoom-test.mjs`.
 */
import type { Direction } from './tvMode';

/** Input types the arrows do nothing in (a radio moves its choice, so it is not here). */
export const BUTTON_INPUTS = new Set(['button', 'submit', 'reset', 'checkbox', 'image', 'file', 'color']);
/** Single-line text fields: Up / Down only jump the caret to an end, so they leave the field instead. */
const SINGLE_LINE = new Set(['text', 'search', 'email', 'url', 'tel', 'password']);

const isVertical = (direction: Direction) => direction === 'up' || direction === 'down';

/** Whether an `<input type>` keeps the arrow going `direction`; `suggests`: it opens a list (combobox, datalist), whose Up / Down pick. */
export function inputKeepsArrow(type: string, direction: Direction, suggests: boolean): boolean {
  if (BUTTON_INPUTS.has(type)) return false;
  return !(isVertical(direction) && SINGLE_LINE.has(type) && !suggests);
}

/** Whether a text field has a list to pick from: a datalist, or a combobox while its list is open. */
export function opensList(datalist: boolean, role: string | null, expanded: string | null): boolean {
  return datalist || (role === 'combobox' && expanded === 'true');
}

/**
 * Whether a slider in the player keeps the arrow going `direction`. The seek bar keeps Left / Right
 * (seek); the control bar's other sliders (volume) keep Up / Down, so Left / Right walk on along the
 * bar; any other slider (a side panel's subtitle size or delay) keeps Left / Right like on a page.
 */
export function sliderKeepsArrow(kind: 'seek' | 'bar' | 'panel', direction: Direction): boolean {
  return isVertical(direction) === (kind === 'bar');
}

/**
 * What Esc / Back does: go back, leave an empty text field, or nothing. Nothing for a held key's
 * repeats (one press, one step back), in a field with text (its own Esc), or while the player or an
 * open menu or dialog has the key.
 */
export function backAction(key: { repeat: boolean; field: 'none' | 'empty' | 'filled'; busy: boolean }): 'back' | 'blur' | null {
  if (key.repeat || key.field === 'filled') return null;
  if (key.field === 'empty') return 'blur';
  return key.busy ? null : 'back';
}
