import type { TKey } from '../i18n';

/**
 * One list of every keyboard action: the app's own (`global`) and the player's. The key handlers,
 * Settings › Shortcuts and the `?` cheat sheet all read it, so they cannot drift apart. A combo is
 * `Ctrl+Alt+Shift+Key`: letters lower case, a space is `Space`, other keys as `KeyboardEvent.key`.
 */
export type Scope = 'global' | 'player';

export interface ShortcutAction {
  id: string;
  scope: Scope;
  /** The default key. */
  combo: string;
  /** A second default key (Ctrl++ next to Ctrl+=); it goes when the action is rebound. */
  extra?: string;
  label: TKey;
  /** One of two keys with the same label: `−` for the back / down / slower one, `+` for the other. */
  sign?: '−' | '+';
  /** A held Shift does not stop the key (J, L, arrows up/down, Backspace, Home, End always worked so). */
  anyShift?: true;
  /** What Settings calls this action when the cheat sheet's label is shared with another one. */
  settingsLabel?: TKey;
  /** Shown but not changeable. */
  fixed?: boolean;
}

/** Overrides as saved: a combo, or null for "no key". Actions not listed keep their default. */
export type Overrides = Record<string, string | null>;

const g = (id: string, combo: string, label: TKey, more: Partial<ShortcutAction> = {}): ShortcutAction => ({ id, scope: 'global', combo, label, ...more });
export const GLOBAL_ACTIONS: readonly ShortcutAction[] = [
  g('app.palette', 'Ctrl+k', 'hotkeyCheatSheet.search'),
  g('app.cheatSheet', '?', 'hotkeyCheatSheet.toggleList'),
  g('nav.back', 'Alt+ArrowLeft', 'nav.back'),
  g('nav.forward', 'Alt+ArrowRight', 'nav.forward'),
  g('tabs.new', 'Ctrl+t', 'tabs.new'),
  g('tabs.close', 'Ctrl+w', 'tabs.closeTab'),
  g('tabs.next', 'Ctrl+Tab', 'tabs.next'),
  g('tabs.prev', 'Ctrl+Shift+Tab', 'tabs.previous'),
  g('tabs.jump', 'Ctrl+1-9', 'tabs.jump', { fixed: true }),
  g('zoom.in', 'Ctrl+=', 'zoom.in', { extra: 'Ctrl++' }),
  g('zoom.out', 'Ctrl+-', 'zoom.out'),
  g('zoom.reset', 'Ctrl+0', 'zoom.reset'),
  g('app.close', 'Escape', 'hotkeyCheatSheet.closeDialog', { fixed: true }),
];

/**
 * TV mode's keys (lib/tvNavigation.ts). Not changeable and only in force while TV mode is on, so
 * they are kept out of the lists above: arrows move the focus where Tab order is not enough, Esc
 * (or a remote's Back) goes back, and Enter on the video shows the player's controls. Their labels
 * are never shown (no cheat sheet or Settings row lists them), so they reuse existing strings.
 */
export const TV_ACTIONS: readonly ShortcutAction[] = [
  g('tv.up', 'ArrowUp', 'tvMode.setting'),
  g('tv.down', 'ArrowDown', 'tvMode.setting'),
  g('tv.left', 'ArrowLeft', 'tvMode.setting'),
  g('tv.right', 'ArrowRight', 'tvMode.setting'),
  g('tv.back', 'Escape', 'nav.back', { extra: 'BrowserBack' }),
  g('tv.controls', 'Enter', 'tvMode.setting'),
];

export interface KeyLike {
  key: string;
  /** The physical key (`Digit1`), for keys whose character depends on the layout. */
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export const MODIFIER_KEYS = new Set(['Shift', 'Control', 'Alt', 'Meta', 'AltGraph', 'CapsLock', 'Dead', 'Unidentified']);
export const isLetter = (key: string) => key.length === 1 && key.toLowerCase() !== key.toUpperCase();

/**
 * The combo of a key press, or '' for a modifier alone. Shift counts for letters and named keys
 * (Shift+F, Shift+ArrowLeft) but not for punctuation and digits: there the character already says
 * it, and layouts differ in which ones need Shift (`;` on a German keyboard).
 */
export function comboOf(e: KeyLike): string {
  if (MODIFIER_KEYS.has(e.key)) return '';
  const named = e.key.length > 1 || e.key === ' ';
  const key = e.key === ' ' ? 'Space' : isLetter(e.key) ? e.key.toLowerCase() : e.key;
  const shift = e.shiftKey && (named || isLetter(e.key));
  return `${e.ctrlKey || e.metaKey ? 'Ctrl+' : ''}${e.altKey ? 'Alt+' : ''}${shift ? 'Shift+' : ''}${key}`;
}

/** The keys an action answers to now: its override, or its defaults. */
export function combosOf(action: ShortcutAction, overrides: Overrides): string[] {
  if (!action.fixed && action.id in overrides) {
    const own = overrides[action.id];
    return own ? [own] : [];
  }
  return action.extra ? [action.combo, action.extra] : [action.combo];
}

/** The key shown for an action, or null when it has none. */
export const effectiveCombo = (actions: readonly ShortcutAction[], id: string, overrides: Overrides): string | null => {
  const action = actions.find((a) => a.id === id);
  return (action && combosOf(action, overrides)[0]) ?? null;
};

/** The action of `actions` a key press runs, if any. */
export function lookupAction(actions: readonly ShortcutAction[], e: KeyLike, overrides: Overrides): ShortcutAction | undefined {
  const combo = comboOf(e);
  if (!combo) return undefined;
  const exact = actions.find((a) => !a.fixed && combosOf(a, overrides).includes(combo));
  if (exact || !combo.includes('Shift+')) return exact;
  // A key that always ignored Shift still works with it, unless a Shift combo was bound on purpose.
  const plain = combo.replace('Shift+', '');
  return actions.find((a) => a.anyShift && combosOf(a, overrides).includes(plain));
}

/** The tab (1–9) a Ctrl+digit press jumps to, or null: the digit typed (any layout, Shift or numpad), else the digit key's position when nothing is bound to what it types (AZERTY `&é"`). */
function tabNumberOf(e: KeyLike, bound: boolean): number | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  if (/^[1-9]$/.test(e.key)) return Number(e.key);
  const m = /^Numpad([1-9])$/.exec(e.code ?? '') ?? (bound ? null : /^Digit([1-9])$/.exec(e.code ?? ''));
  return m ? Number(m[1]) : null;
}

/** What a key press means for the app: an action, a tab jump (Ctrl+1…9, the fixed `tabs.jump` row), or nothing. A bound key wins unless it types a digit. */
export function resolveGlobalKey(e: KeyLike, overrides: Overrides): { action: ShortcutAction } | { tab: number } | null {
  const action = lookupAction(GLOBAL_ACTIONS, e, overrides);
  const tab = tabNumberOf(e, action !== undefined);
  return tab !== null ? { tab } : action ? { action } : null;
}

// The overrides in force, for the key handlers (they run outside React); `useShortcuts` keeps them current.
let active: Overrides = {};
export const activeOverrides = (): Overrides => active;
// Already checked by `workingOverrides` (lib/shortcutsFull.ts).
export const setActiveOverrides = (raw: Overrides): void => {
  active = raw as Overrides;
};
