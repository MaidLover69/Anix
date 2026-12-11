import { create } from 'zustand';
import * as T from '../lib/tabs';
import { useUIStore } from './uiStore';
import { t } from '../i18n';

interface TabsState {
  state: T.Tabs;
}

export const useTabsStore = create<TabsState>(() => ({ state: T.startTabs() }));

const update = (fn: (s: T.Tabs) => T.Tabs): void => useTabsStore.setState((cur) => {
  const state = fn(cur.state);
  return state === cur.state ? cur : { state };
});
const get = (): T.Tabs => useTabsStore.getState().state;

// The router's navigate, and the path the router last showed (set by `useTabSync`).
let navigator: ((path: string, options: { replace: true }) => void) | null = null;
let shown = T.HOME;
let pending: string | null = null;
const scrolls = new Map<number, number>();

export const registerNavigator = (fn: typeof navigator): void => {
  navigator = fn;
};

/** Shows the active tab's current entry in the router (nothing to do when it is there already). */
function show(): void {
  const path = T.currentPath(get());
  if (path === shown || !navigator) return;
  pending = path;
  navigator(path, { replace: true });
}

/** The router moved to `path` by itself. Returns true when it was our own `show` (the scroll is then restored). */
export function routerMoved(path: string, type: 'PUSH' | 'POP' | 'REPLACE'): boolean {
  shown = path;
  if (pending !== null) {
    const ours = pending === path;
    pending = null;
    if (ours) return true;
  }
  update((s) => (type === 'PUSH' ? T.pushPath(s, path) : T.replacePath(s, path)));
  return false;
}

export const setScroll = (top: number): void => void scrolls.set(T.currentEntry(get()).id, top);
export const savedScroll = (): number => scrolls.get(T.currentEntry(get()).id) ?? 0;

const act = (fn: (s: T.Tabs) => T.Tabs): void => {
  update(fn);
  show();
};

export const switchTab = (i: number): void => act((s) => T.switchTab(s, i));
export const cycleTab = (step: 1 | -1): void => act((s) => T.cycleTab(s, step));
export const tabByKey = (n: number): void => act((s) => T.tabByKey(s, n));
export const closeTab = (i: number): void => act((s) => T.closeTab(s, i));
export const goBack = (): void => act(T.goBack);
export const goForward = (): void => act(T.goForward);

/** A new tab (Home unless `path` is given); a background one keeps the current tab in front. At the limit: a toast. */
export function openTab(path: string = T.HOME, focus = true): void {
  if (!T.canOpen(get())) {
    useUIStore.getState().showToast({ type: 'info', title: t('tabs.limit', { max: T.MAX_TABS }) });
    return;
  }
  act((s) => T.openTab(s, path, focus));
}

/** For "On start, open: last session" and the like. */
export const getSnapshot = (): T.TabsSnapshot => T.snapshotOf(get());
export const subscribe = useTabsStore.subscribe;

/** Replaces the tabs by a saved snapshot (fresh history per tab); false when nothing in it was usable. */
export function restore(snapshot: unknown): boolean {
  const next = T.restoreSnapshot(snapshot);
  act(() => next ?? T.startTabs());
  return next !== null;
}
