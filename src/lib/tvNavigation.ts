/**
 * TV mode's keys, for a keyboard or a TV remote (arrows, Enter, Esc / Back). Loaded only while TV
 * mode is on (hooks/useTvMode.ts). Arrows move the focus to the nearest control that way
 * (`pickSpatial`), which reaches rows and grids Tab order walks through one by one. Everything that
 * already uses an arrow keeps it: text fields, menus and lists, the player (seek and volume), a
 * slider's own direction. So the movement runs after every other key handler and only for keys
 * nobody took (`defaultPrevented`); the few places where TV mode must come first are listed in
 * `takesFirst`.
 */
import { pickSpatial, type Box, type Direction } from './tvMode';
import { lookupAction, TV_ACTIONS } from './shortcuts';
import { goBack } from '../stores/tabsStore';
import { prefersLessMotion } from './motion';
import { backAction, BUTTON_INPUTS, inputKeepsArrow, opensList, sliderKeepsArrow } from './tvKeys';

const FOCUSABLE = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]',
]
  .map((s) => `${s}:not([tabindex="-1"])`)
  .join(', ');

/** Containers and controls that move with the arrow keys themselves. */
const OWN_ARROWS =
  'textarea, select, [contenteditable]:not([contenteditable="false"]), [role="slider"], [role="spinbutton"], [role="combobox"], [role="listbox"], [role="menu"], [role="menubar"], [role="grid"], [role="tree"], [role="radiogroup"]';
/** Side by side choices whose Up / Down would change the value (or open the list) instead of leaving them. */
const ROW_CONTROLS = '[role="radiogroup"], [role="tablist"], [role="slider"], [aria-haspopup="listbox"][aria-expanded="false"]';
const PLAYER_ROOT = '[data-player-root]';
/** Parts of the screen the focus prefers to stay in. */
const REGIONS = 'main, nav, aside, header, [role="dialog"], [role="toolbar"], [data-player-bar]';
const PLAYER_CONTROL = 'button, a[href], [role="slider"]';
const OPEN_LAYER = '[aria-modal="true"], [role="menu"], [role="dialog"]';

const DIRECTION: Record<string, Direction> = { 'tv.up': 'up', 'tv.down': 'down', 'tv.left': 'left', 'tv.right': 'right' };

const actionOf = (e: KeyboardEvent): string | undefined => {
  if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return undefined;
  return lookupAction(TV_ACTIONS, e, {})?.id;
};

function usesArrows(el: Element, direction: Direction): boolean {
  if (el instanceof HTMLInputElement) return inputKeepsArrow(el.type, direction, opensList(el.list !== null, el.getAttribute('role'), el.getAttribute('aria-expanded')));
  return el.closest(OWN_ARROWS) !== null;
}

const isTextEntry = (el: Element) =>
  (el instanceof HTMLInputElement && !BUTTON_INPUTS.has(el.type)) || el instanceof HTMLTextAreaElement || (el instanceof HTMLElement && el.isContentEditable);

/** Whether `el` is a text field, and whether it holds text. */
function fieldOf(el: Element): 'none' | 'empty' | 'filled' {
  if (!isTextEntry(el)) return 'none';
  const text = el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement ? el.value : el.textContent;
  return text ? 'filled' : 'empty';
}

/** Where the focus may go: the front dialog if one is open, else the page. */
function scopeOf(from: Element | null): Element | Document {
  const layers = document.querySelectorAll('[aria-modal="true"]');
  const front = layers[layers.length - 1];
  if (front) return front;
  return (from && from.closest(PLAYER_ROOT)) ?? document;
}

function usable(el: Element): el is HTMLElement {
  if (!(el instanceof HTMLElement) || el.closest('[inert], [aria-hidden="true"]')) return false;
  const rect = el.getBoundingClientRect();
  if (rect.width === 0 || rect.height === 0) return false;
  return typeof el.checkVisibility !== 'function' || el.checkVisibility({ visibilityProperty: true } as CheckVisibilityOptions);
}

function focusOn(el: HTMLElement): void {
  el.focus({ preventScroll: true });
  el.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: prefersLessMotion() ? 'auto' : 'smooth' });
}

/** Moves the focus from `from` (null: nothing focused) inside `scope`; false when nothing lies that way. */
function move(from: Element | null, direction: Direction, scope: Element | Document): boolean {
  const candidates = Array.from(scope.querySelectorAll(FOCUSABLE)).filter((el): el is HTMLElement => el !== from && usable(el));
  // A dialog or a screen holds the focus as a whole: start inside it.
  if (!from || from === scope || !scope.contains(from) || from.matches('main, [role="dialog"]')) {
    // Nothing focused yet: start at the first control on screen, in the page's main area if it has one.
    const main = scope.querySelector('main');
    const inView = (el: HTMLElement) => {
      const r = el.getBoundingClientRect();
      return r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
    };
    const first = candidates.find((el) => inView(el) && (!main || main.contains(el)) && !el.hasAttribute('data-tv-not-first')) ?? candidates.find(inView);
    if (!first) return false;
    focusOn(first);
    return true;
  }
  const boxes: Box[] = candidates.map((el) => el.getBoundingClientRect());
  const here = from.getBoundingClientRect();
  // The nearest control in the same part of the screen first (the sidebar, the page, the title
  // bar, a player bar), widening one part at a time: Down on a page's Back button goes into the page.
  // Left and Right stay in line there, so Left from a row's first item reaches the sidebar beside
  // it rather than a control further up the page.
  const inLine = direction === 'left' || direction === 'right';
  let index = -1;
  for (let region = from.parentElement?.closest(REGIONS); region && index < 0; region = region.parentElement?.closest(REGIONS)) {
    const inside = candidates.flatMap((el, i) => (region.contains(el) ? [i] : []));
    const pick = pickSpatial(here, inside.map((i) => boxes[i]), direction, inLine);
    if (pick >= 0) index = inside[pick];
  }
  if (index < 0 && inLine) index = pickSpatial(here, boxes, direction, true);
  if (index < 0) index = pickSpatial(here, boxes, direction);
  if (index < 0) return false;
  focusOn(candidates[index]);
  return true;
}

/**
 * Keys TV mode handles before anyone else: arrows on the player's controls move between them
 * (on the video they still seek), Up / Down leave a row of choices, a slider or a closed list
 * instead of changing it, and a page control next to the playing video keeps its arrows. True when
 * the key was used.
 */
function takesFirst(target: Element, direction: Direction): boolean {
  const vertical = direction === 'up' || direction === 'down';
  const player = target.closest(PLAYER_ROOT);
  if (player && target !== player && target.matches(PLAYER_CONTROL) && !target.closest('[role="menu"], [role="listbox"], [role="radiogroup"], [role="tablist"]')) {
    if (target.matches('[role="slider"]')) {
      const kind = target === seekBarIn(player) ? 'seek' : target.closest('[data-player-bar]') ? 'bar' : 'panel';
      if (sliderKeepsArrow(kind, direction)) return false;
    }
    move(target, direction, player);
    return true; // even at the edge: an arrow on a control never seeks behind the user's back
  }
  const row = target.closest(ROW_CONTROLS);
  if (vertical && row && row.getAttribute('aria-orientation') !== 'vertical') {
    move(target, direction, scopeOf(target));
    return true;
  }
  // Beside a playing video the player answers arrows from anywhere on the page; a control of the
  // page that holds the focus moves on instead (the video itself, or no focus, still seeks). Title-bar
  // tabs keep Left / Right to move between themselves.
  if (player || target === document.body || usesArrows(target, direction) || target.closest('[role="tablist"]') || !document.querySelector(`.ui-app ${PLAYER_ROOT}`)) return false;
  move(target, direction, scopeOf(target));
  return true;
}

const seekBarIn = (player: Element | null) => player?.querySelector<HTMLElement>('[data-player-bar="bottom"] [role="slider"]') ?? null;

/** The player's seek bar to show the controls with: the one around `target`, or the docked player's when nothing is focused. */
function seekBarFor(target: Element): HTMLElement | null {
  return seekBarIn(target.closest(PLAYER_ROOT) ?? (target === document.body ? document.querySelector(`.ui-app ${PLAYER_ROOT}`) : null));
}

/** Runs after every other handler of the same key press. */
function afterOthers(e: KeyboardEvent): void {
  if (e.defaultPrevented || !(e.target instanceof Element)) return;
  const target = e.target;
  const id = actionOf(e);
  const direction = id ? DIRECTION[id] : undefined;
  if (direction) {
    if (usesArrows(target, direction) || target.closest(PLAYER_ROOT)) return;
    const from = target === document.body ? null : target;
    if (move(from, direction, scopeOf(from))) e.preventDefault();
  } else if (id === 'tv.back') {
    const action = backAction({ repeat: e.repeat, field: fieldOf(target), busy: target.closest(PLAYER_ROOT) !== null || document.querySelector(OPEN_LAYER) !== null });
    if (!action) return;
    e.preventDefault();
    if (action === 'blur') (target as HTMLElement).blur();
    else goBack();
  } else if (id === 'tv.controls') {
    // A remote has no Space: Enter ticks a checkbox.
    if (target instanceof HTMLInputElement && target.type === 'checkbox') {
      e.preventDefault();
      if (!e.repeat) target.click();
      return;
    }
    // Enter on the video (no skip countdown took it): show the controls with the seek bar focused.
    if (target.closest(PLAYER_CONTROL)) return;
    const bar = seekBarFor(target);
    if (!bar || !usable(bar)) return;
    e.preventDefault();
    bar.focus();
  }
}

function onKeyDown(e: KeyboardEvent): void {
  // Added during this key press's capture phase, it runs at the end of its bubble phase, after the
  // listeners already there (the player's keys among them). A press stopped on the way leaves it
  // waiting, so the next press removes it first.
  window.removeEventListener('keydown', afterOthers);
  const id = actionOf(e);
  const direction = id ? DIRECTION[id] : undefined;
  if (direction && e.target instanceof Element && takesFirst(e.target, direction)) {
    e.preventDefault();
    e.stopPropagation();
    return;
  }
  if (id) window.addEventListener('keydown', afterOthers, { once: true });
}

/** Starts TV mode's keys; returns the function that stops them. */
export function startTvNavigation(): () => void {
  window.addEventListener('keydown', onKeyDown, true);
  return () => {
    window.removeEventListener('keydown', onKeyDown, true);
    window.removeEventListener('keydown', afterOthers);
  };
}
