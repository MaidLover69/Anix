/**
 * The history stack as the router moves through it. react-router tells whether it can go back
 * only through the entry index, and not at all whether it can go forward, so the keys of the
 * entries are kept here: a push cuts the entries after the current one, a pop finds its entry.
 */
export interface NavHistory {
  keys: readonly string[];
  index: number;
}

export type NavType = 'PUSH' | 'POP' | 'REPLACE';

export const startHistory = (key: string): NavHistory => ({ keys: [key], index: 0 });

export const canGoBack = (h: NavHistory): boolean => h.index > 0;
export const canGoForward = (h: NavHistory): boolean => h.index < h.keys.length - 1;

/** Esc in the player: back when the entry before is that anime's page (no second copy of it), else replace. */
export const leavesByGoingBack = (previousPath: string | undefined, animeId: number): boolean => previousPath === `/detail/${animeId}`;

/** The key of the entry before the current one. */
export const previousKey = (h: NavHistory): string | undefined => h.keys[h.index - 1];

/** The stack after the router moved to the entry `key`. */
export function visit(h: NavHistory, key: string, type: NavType): NavHistory {
  if (h.keys[h.index] === key) return h;
  if (type === 'PUSH') return { keys: [...h.keys.slice(0, h.index + 1), key], index: h.index + 1 };
  if (type === 'REPLACE') return { keys: h.keys.map((k, i) => (i === h.index ? key : k)), index: h.index };
  const found = h.keys.indexOf(key);
  // An entry this model never saw (a reload, a jump of several steps): start over from it.
  return found < 0 ? startHistory(key) : { keys: h.keys, index: found };
}
