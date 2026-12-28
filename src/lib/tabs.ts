import { parseAnimeId } from './routes.ts';

/**
 * Light tabs: each tab is its own back / forward stack of in-app paths. Only the active tab's
 * current entry is mounted (one router). Pure, so `scripts/tabs-test.mjs` can check it.
 */
export const MAX_TABS = 10;
export const HOME = '/';

export interface Entry {
  path: string;
  /** Keys the saved scroll position of this entry. */
  id: number;
}
export interface Tab {
  stack: readonly Entry[];
  index: number;
}
export interface Tabs {
  tabs: readonly Tab[];
  active: number;
  /** The next entry id. */
  next: number;
}

const entry = (s: Tabs, path: string): [Entry, number] => [{ path, id: s.next }, s.next + 1];
const withTab = (s: Tabs, i: number, tab: Tab): Tabs => ({ ...s, tabs: s.tabs.map((t, j) => (j === i ? tab : t)) });

/** `first` is the first entry id: a restore passes the current `next`, so saved scroll positions of old entries are never reused. */
export function startTabs(paths: readonly string[] = [HOME], active = 0, first = 1): Tabs {
  const list = paths.length > 0 ? paths : [HOME];
  let next = first;
  const tabs = list.map((path) => ({ stack: [{ path, id: next++ }], index: 0 }));
  return { tabs, active: Math.min(Math.max(active, 0), tabs.length - 1), next };
}

export const currentEntry = (s: Tabs): Entry => {
  const tab = s.tabs[s.active];
  return tab.stack[tab.index];
};
export const currentPath = (s: Tabs): string => currentEntry(s).path;
export const canOpen = (s: Tabs): boolean => s.tabs.length < MAX_TABS;
export const canBack = (s: Tabs): boolean => s.tabs[s.active].index > 0;
export const canForward = (s: Tabs): boolean => s.tabs[s.active].index < s.tabs[s.active].stack.length - 1;
/** The page of the entry before the current one in the active tab. */
export const previousPathOf = (s: Tabs): string | undefined => s.tabs[s.active].stack[s.tabs[s.active].index - 1]?.path;

/** A new tab at the end; `focus` makes it the active one. At the limit the state is returned unchanged. */
export function openTab(s: Tabs, path: string, focus: boolean): Tabs {
  if (!canOpen(s)) return s;
  const [e, next] = entry(s, path);
  const tabs = [...s.tabs, { stack: [e], index: 0 }];
  return { tabs, active: focus ? tabs.length - 1 : s.active, next };
}

/** Closes tab `i`; the last tab left becomes a fresh Home tab. */
export function closeTab(s: Tabs, i: number): Tabs {
  if (i < 0 || i >= s.tabs.length) return s;
  if (s.tabs.length === 1) {
    const [e, next] = entry(s, HOME);
    return { tabs: [{ stack: [e], index: 0 }], active: 0, next };
  }
  const tabs = s.tabs.filter((_, j) => j !== i);
  // Closing the active tab shows its right neighbour (the new tab at the same place), else the last one.
  const active = i < s.active ? s.active - 1 : i === s.active ? Math.min(i, tabs.length - 1) : s.active;
  return { ...s, tabs, active };
}

export const switchTab = (s: Tabs, i: number): Tabs => (i < 0 || i >= s.tabs.length ? s : { ...s, active: i });
export const cycleTab = (s: Tabs, step: 1 | -1): Tabs => ({ ...s, active: (s.active + step + s.tabs.length) % s.tabs.length });
/** Ctrl+1…8 the nth tab; Ctrl+9 the last. */
export const tabByKey = (s: Tabs, n: number): Tabs => (n === 9 ? switchTab(s, s.tabs.length - 1) : switchTab(s, n - 1));

/** The active tab went to `path` by a new entry; the entries after the current one are cut. */
export function pushPath(s: Tabs, path: string): Tabs {
  if (currentPath(s) === path) return s;
  const tab = s.tabs[s.active];
  const [e, next] = entry(s, path);
  return { ...withTab(s, s.active, { stack: [...tab.stack.slice(0, tab.index + 1), e], index: tab.index + 1 }), next };
}

/** The active tab's current entry now shows `path` (a replace). */
export function replacePath(s: Tabs, path: string): Tabs {
  if (currentPath(s) === path) return s;
  const tab = s.tabs[s.active];
  // The entry keeps its id, so its scroll position stays with it.
  return withTab(s, s.active, { stack: tab.stack.map((x, j) => (j === tab.index ? { ...x, path } : x)), index: tab.index });
}

const move = (s: Tabs, step: -1 | 1): Tabs => {
  const tab = s.tabs[s.active];
  const index = tab.index + step;
  return index < 0 || index >= tab.stack.length ? s : withTab(s, s.active, { ...tab, index });
};
export const goBack = (s: Tabs): Tabs => move(s, -1);
export const goForward = (s: Tabs): Tabs => move(s, 1);

const SCREENS = ['/discover', '/library', '/schedule', '/settings', '/notifications', '/downloads', '/recap'];

/** A route the app has, as it is kept in a snapshot (a watch page becomes its anime's page unless `keepWatch`), or null. */
export function knownPath(raw: unknown, keepWatch = false): string | null {
  if (typeof raw !== 'string' || raw.length > 300 || !raw.startsWith('/')) return null;
  const [path, ...rest] = raw.split('?');
  const query = rest.length > 0 ? `?${rest.join('?')}` : '';
  if (query.includes('#') || /[\s\u0000-\u001f]/.test(raw)) return null;
  if (path === HOME) return query ? `/${query}` : HOME;
  if (SCREENS.includes(path)) return path + query;
  const detail = /^\/detail\/([^/]+)$/.exec(path);
  if (detail) return parseAnimeId(detail[1]) === null ? null : `/detail/${detail[1]}`;
  const watch = /^\/watch\/([^/]+)\/\d+(?:\.\d+)?$/.exec(path);
  if (watch) return parseAnimeId(watch[1]) === null ? null : keepWatch ? raw : `/detail/${watch[1]}`;
  return null;
}

export interface TabsSnapshot {
  tabs: { path: string }[];
  active: number;
}

export const snapshotOf = (s: Tabs): TabsSnapshot => ({
  tabs: s.tabs.map((t) => ({ path: t.stack[t.index].path })),
  active: s.active,
});

/** A saved snapshot as far as it is usable (bad entries dropped, at most MAX_TABS), or null when nothing is. */
export function restoreSnapshot(raw: unknown, first = 1): Tabs | null {
  if (typeof raw !== 'object' || raw === null || !Array.isArray((raw as TabsSnapshot).tabs)) return null;
  const { tabs, active } = raw as { tabs: unknown[]; active?: unknown };
  const paths: string[] = [];
  let activeAt = 0;
  tabs.forEach((t, i) => {
    const path = knownPath(typeof t === 'object' && t !== null ? (t as { path?: unknown }).path : undefined);
    if (path === null || paths.length >= MAX_TABS) return;
    if (i === active) activeAt = paths.length;
    paths.push(path);
  });
  return paths.length === 0 ? null : startTabs(paths, activeAt, first);
}

/** Esc in the player: back when the entry before is that anime's page (no second copy of it), else replace. */
export const leavesByGoingBack = (previousPath: string | undefined, animeId: number): boolean => previousPath === `/detail/${animeId}`;

/**
 * Where the router and the tabs stand: the entry the router shows (path and id), and the path of a
 * move the tabs asked for that has not arrived yet.
 */
export interface Glue {
  shownPath: string;
  shownId: number;
  pending: string | null;
}

export const startGlue = (s: Tabs): Glue => ({ shownPath: currentPath(s), shownId: currentEntry(s).id, pending: null });

/** The path the router must be sent to so it shows the active tab's entry, or null when it does already. A same-page entry of another tab counts: its scroll must come back. */
export function planShow(s: Tabs, g: Glue): { to: string | null; glue: Glue } {
  const e = currentEntry(s);
  if (e.path === g.shownPath && e.id === g.shownId) return { to: null, glue: g };
  return { to: e.path, glue: { ...g, pending: e.path } };
}

export type RouterMove = 'PUSH' | 'POP' | 'REPLACE';

/** The router arrived at `path`. `restored` is true for a move the tabs asked for (the scroll comes back); any other move is the active tab's own navigation. */
export function applyRouterMove(s: Tabs, g: Glue, path: string, type: RouterMove): { tabs: Tabs; glue: Glue; restored: boolean } {
  const ours = g.pending !== null && g.pending === path;
  const tabs = ours ? s : type === 'PUSH' ? pushPath(s, path) : replacePath(s, path);
  const e = currentEntry(tabs);
  return { tabs, glue: { shownPath: path, shownId: e.id, pending: null }, restored: ours };
}

/** The in-app path a click opens in a new background tab (middle button, or Ctrl / Meta + primary button on a `#/…` link), or null. */
export function linkTabTarget(e: { type: string; button: number; ctrlKey: boolean; metaKey: boolean }, href: string | null | undefined): string | null {
  const middle = e.type === 'auxclick' && e.button === 1;
  const modified = e.type === 'click' && e.button === 0 && (e.ctrlKey || e.metaKey);
  if ((!middle && !modified) || !href?.startsWith('#/')) return null;
  return knownPath(href.slice(1), true);
}

/** The tabs plus their glue to the router; the store wraps one of these, tests drive it with a fake router. */
export function createTabsController(onChange: (s: Tabs) => void, start: Tabs = startTabs()) {
  let tabs = start;
  let glue = startGlue(tabs);
  let navigator: ((path: string, state: { tab: number }) => void) | null = null;
  const set = (next: Tabs) => {
    if (next === tabs) return;
    tabs = next;
    onChange(next);
  };
  const show = () => {
    if (!navigator) return;
    const plan = planShow(tabs, glue);
    glue = plan.glue;
    if (plan.to !== null) navigator(plan.to, { tab: currentEntry(tabs).id });
  };
  return {
    get: () => tabs,
    setNavigator: (fn: typeof navigator) => {
      navigator = fn;
    },
    /** A tab operation, then the router shows the result. */
    act(fn: (s: Tabs) => Tabs) {
      set(fn(tabs));
      show();
    },
    /** The router moved by itself; true when it was a move `act` asked for (restore the scroll). */
    routerMoved(path: string, type: RouterMove): boolean {
      const moved = applyRouterMove(tabs, glue, path, type);
      glue = moved.glue;
      set(moved.tabs);
      return moved.restored;
    },
  };
}

/** The tab an arrow / Home / End key moves to from `index` (arrows swap in right to left), or -1. */
export function tabKeyTarget(key: string, rtl: boolean, index: number, count: number): number {
  const arrow = rtl && key === 'ArrowLeft' ? 'ArrowRight' : rtl && key === 'ArrowRight' ? 'ArrowLeft' : key;
  const to = arrow === 'ArrowRight' ? index + 1 : arrow === 'ArrowLeft' ? index - 1 : key === 'Home' ? 0 : key === 'End' ? count - 1 : -1;
  return to < 0 || to >= count ? -1 : to;
}

/** Mouse back / forward (buttons 3 / 4): always kept from the webview's own history; the app navigates only outside the player's areas and with no dialog open. */
export function mouseNavDecision(e: { button: number; type: string }, inPlayerArea: boolean, modalOpen: boolean): { prevent: boolean; go: 'back' | 'forward' | null } {
  if (e.button !== 3 && e.button !== 4) return { prevent: false, go: null };
  const go = e.type === 'mouseup' && !inPlayerArea && !modalOpen ? (e.button === 3 ? 'back' : 'forward') : null;
  return { prevent: true, go };
}
