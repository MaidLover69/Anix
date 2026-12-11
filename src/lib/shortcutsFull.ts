import { GLOBAL_ACTIONS, MODIFIER_KEYS, combosOf, comboOf, isLetter, type Overrides, type Scope, type ShortcutAction } from './shortcuts.ts';
import type { TKey } from '../i18n';

// The whole registry: the player's actions and everything that edits or lists keys. Settings,
// the cheat sheet and the player load it; the start-up file holds only the app's own keys.
const p = (id: string, combo: string, label: TKey, more: Partial<ShortcutAction> = {}): ShortcutAction => ({ id: `player.${id}`, scope: 'player', combo, label, ...more });
const lo = '−';
const hi = '+';

export const PLAYER_ACTIONS: readonly ShortcutAction[] = [
  p('holdPlay', 'Space', 'hotkeyCheatSheet.playPause'),
  p('play', 'k', 'hotkeyCheatSheet.playPause', { settingsLabel: 'shortcuts.playAlt' }),
  p('speedDown', '[', 'hotkeyCheatSheet.speedStep', { sign: lo }),
  p('speedUp', ']', 'hotkeyCheatSheet.speedStep', { sign: hi }),
  p('seekBack5', 'ArrowLeft', 'hotkeyCheatSheet.seek5', { sign: lo }),
  p('seekFwd5', 'ArrowRight', 'hotkeyCheatSheet.seek5', { sign: hi }),
  p('seekBack30', 'Shift+ArrowLeft', 'hotkeyCheatSheet.seek30', { sign: lo }),
  p('seekFwd30', 'Shift+ArrowRight', 'hotkeyCheatSheet.seek30', { sign: hi }),
  p('seekBack10', 'j', 'hotkeyCheatSheet.seek10', { sign: lo, anyShift: true as const }),
  p('seekFwd10', 'l', 'hotkeyCheatSheet.seek10', { sign: hi, anyShift: true as const }),
  p('volUp', 'ArrowUp', 'hotkeyCheatSheet.volume', { sign: hi, anyShift: true as const }),
  p('volDown', 'ArrowDown', 'hotkeyCheatSheet.volume', { sign: lo, anyShift: true as const }),
  p('mute', 'm', 'hotkeyCheatSheet.mute'),
  p('fullscreen', 'f', 'hotkeyCheatSheet.fullscreen'),
  p('mini', 'i', 'hotkeyCheatSheet.miniPlayer'),
  p('skip', 's', 'hotkeyCheatSheet.skip'),
  p('jump', '0-9', 'playerInput.keyJump', { fixed: true }),
  p('start', 'Home', 'playerInput.keyHomeEnd', { sign: lo, anyShift: true as const }),
  p('end', 'End', 'playerInput.keyHomeEnd', { sign: hi, anyShift: true as const }),
  p('resetSpeed', 'Backspace', 'playerInput.keyBackspace', { anyShift: true as const }),
  p('captions', 'c', 'playerInput.keyCaptions'),
  p('subEarlier', 'z', 'playerInput.keySubDelay', { sign: lo }),
  p('subLater', 'Shift+z', 'playerInput.keySubDelay', { sign: hi }),
  p('subSmaller', 'Shift+f', 'playerInput.keySubSize', { sign: lo }),
  p('subBigger', 'Shift+g', 'playerInput.keySubSize', { sign: hi }),
  p('subUp', 'r', 'playerInput.keySubHeight', { sign: hi }),
  p('subDown', 't', 'playerInput.keySubHeight', { sign: lo }),
  p('abLoop', 'a', 'playerInput.keyAbLoop'),
  p('framePrev', ',', 'playerPicture.keyFrameStep', { sign: lo }),
  p('frameNext', '.', 'playerPicture.keyFrameStep', { sign: hi }),
  p('screenshot', 'Shift+s', 'playerPicture.keyScreenshot'),
  p('stats', 'Shift+i', 'playerPicture.keyStats'),
  p('lineBack', ';', 'playerTracks.keySubLine', { sign: lo }),
  p('lineNext', "'", 'playerTracks.keySubLine', { sign: hi }),
  p('syncThis', 'y', 'playerTracks.keySubSync', { sign: lo }),
  p('syncNext', 'Shift+y', 'playerTracks.keySubSync', { sign: hi }),
  p('bookmark', 'b', 'playerTracks.keyBookmark'),
  p('skipNow', 'Enter', 'hotkeyCheatSheet.skipNow', { fixed: true }),
  p('escape', 'Escape', 'shortcuts.escPlayer', { fixed: true }),
  p('nextEpisode', 'Shift+n', 'hotkeyCheatSheet.nextEpisode'),
  p('prevEpisode', 'Shift+p', 'hotkeyCheatSheet.previousEpisode'),
];

export const ACTIONS: readonly ShortcutAction[] = [...GLOBAL_ACTIONS, ...PLAYER_ACTIONS];
const BY_ID = new Map(ACTIONS.map((a) => [a.id, a]));
export const actionById = (id: string): ShortcutAction | undefined => BY_ID.get(id);

/** A combo written by hand or loaded from settings in its one canonical form, or null. */
export function normalizeCombo(raw: string): string | null {
  const m = /^((?:ctrl\+)?(?:alt\+)?(?:shift\+)?)(.+)$/i.exec(raw);
  if (!m) return null;
  const key = isLetter(m[2]) ? m[2].toLowerCase() : m[2];
  const mods = m[1].toLowerCase();
  return `${mods.includes('ctrl') ? 'Ctrl+' : ''}${mods.includes('alt') ? 'Alt+' : ''}${mods.includes('shift') ? 'Shift+' : ''}${key}`;
}

/** Whether `combo` can be bound in `scope`: the player stands down for Ctrl and Alt, the app needs one of them. */
export function validCombo(combo: string, scope: Scope): boolean {
  const c = parseCombo(combo);
  if (!c || MODIFIER_KEYS.has(c.key) || c.key === 'Escape' || (c.key === 'Tab' && !c.ctrl)) return false;
  if (comboOf({ key: c.key === 'Space' ? ' ' : c.key, ctrlKey: c.ctrl, metaKey: false, altKey: c.alt, shiftKey: c.shift }) !== combo) return false;
  if (c.ctrl && !c.alt && /^[acvxyz]$/.test(c.key)) return false; // select all, copy, paste, cut, undo, redo
  if (scope === 'player') return !c.ctrl && !c.alt && !/^[0-9]$/.test(c.key) && c.key !== 'Enter';
  // Without a modifier the key would act while typing; the cheat sheet's `?` is the one exception.
  return c.ctrl || c.alt || c.key === '?';
}

/** The saved overrides as far as they are usable: known, changeable actions with valid keys that differ from the default. */
export function cleanOverrides(raw: unknown): Overrides {
  const out: Overrides = {};
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return out;
  for (const [id, value] of Object.entries(raw)) {
    const action = BY_ID.get(id);
    if (!action || action.fixed) continue;
    if (value === null) {
      out[id] = null;
      continue;
    }
    const combo = typeof value === 'string' ? normalizeCombo(value) : null;
    if (combo && validCombo(combo, action.scope) && combo !== action.combo) out[id] = combo;
  }
  return out;
}



/** The keys the fixed `tabs.jump` row (Ctrl+1-9) answers to. */
const JUMP_COMBOS = new Set(Array.from({ length: 9 }, (_, i) => `Ctrl+${i + 1}`));

/** The other actions of the same scope that already use `combo` (fixed ones included). */
export function conflictsFor(id: string, combo: string, overrides: Overrides) {
  // Across scopes too: a player key bound to the app's `?` would open the cheat sheet instead.
  return ACTIONS.filter((a) => a.id !== id && (combosOf(a, overrides).includes(combo) || (a.id === 'tabs.jump' && JUMP_COMBOS.has(combo))));
}

/** `overrides` with `id` bound to `combo` (null: no key); binding the default again drops the override. */
export function setBinding(overrides: Overrides, id: string, combo: string | null): Overrides {
  const { [id]: _old, ...rest } = overrides;
  return combo !== null && combo === actionById(id)?.combo ? rest : { ...rest, [id]: combo };
}

export function resetBinding(overrides: Overrides, id: string): Overrides {
  const { [id]: _old, ...rest } = overrides;
  return rest;
}

export const resetAll = (): Overrides => ({});

export interface ShortcutRow {
  label: TKey;
  /** The keys that run it now (alternatives). */
  combos: string[];
  /** The row is the Space key's hold-to-speed-up note, not a second action. */
  hold?: boolean;
}

/** The actions of `scope` as rows, those with one label (back / forward pairs, K and Space) on one row. */
export function rowsFor(scope: Scope, overrides: Overrides): ShortcutRow[] {
  const rows: ShortcutRow[] = [];
  for (const a of ACTIONS.filter((x) => x.scope === scope)) {
    const combos = combosOf(a, overrides);
    const row = rows.find((r) => r.label === a.label);
    if (row) row.combos.push(...combos);
    else rows.push({ label: a.label, combos: [...combos] });
    if (a.id === 'player.holdPlay') rows.push({ label: 'hotkeyCheatSheet.holdFast', combos, hold: true });
  }
  return rows;
}

interface Parsed {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

function parseCombo(combo: string): Parsed | null {
  const m = /^((?:Ctrl\+)?(?:Alt\+)?(?:Shift\+)?)(.+)$/.exec(combo);
  if (!m) return null;
  return { ctrl: m[1].includes('Ctrl'), alt: m[1].includes('Alt'), shift: m[1].includes('Shift'), key: m[2] };
}


const KEY_LABELS: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Escape: 'Esc', '0-9': '0–9', '1-9': '1–9' };

/** The parts of a combo as shown on key caps. */
export function formatCombo(combo: string): string[] {
  const c = parseCombo(combo);
  if (!c) return [combo];
  return [...(c.ctrl ? ['Ctrl'] : []), ...(c.alt ? ['Alt'] : []), ...(c.shift ? ['Shift'] : []), KEY_LABELS[c.key] ?? (isLetter(c.key) ? c.key.toUpperCase() : c.key)];
}

/**
 * What the key handlers use: the valid overrides, minus any whose key another action already
 * has (that action keeps it, the other falls back to its default).
 */
export function workingOverrides(raw: unknown): Overrides {
  const clean = cleanOverrides(raw);
  const taken = new Set([...JUMP_COMBOS, ...ACTIONS.filter((a) => !(a.id in clean) || a.fixed).flatMap((a) => combosOf(a, clean))]);
  const out: Overrides = {};
  for (const a of ACTIONS) {
    if (!(a.id in clean)) continue;
    const combo = clean[a.id];
    if (combo !== null && taken.has(combo)) continue;
    if (combo !== null) taken.add(combo);
    out[a.id] = combo;
  }
  return out;
}
