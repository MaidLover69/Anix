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

export function startTabs(paths: readonly string[] = [HOME], active = 0): Tabs {
  const list = paths.length > 0 ? paths : [HOME];
  let next = 1;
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

const SCREENS = ['/discover', '/library', '/schedule', '/settings', '/notifications', '/downloads'];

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
export function restoreSnapshot(raw: unknown): Tabs | null {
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
  return paths.length === 0 ? null : startTabs(paths, activeAt);
}
