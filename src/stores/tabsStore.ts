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

// The router's navigate, and where the router and the tabs stand (lib/tabs.ts › Glue).
let navigator: ((path: string, options: { replace: true; state: { tab: number } }) => void) | null = null;
let glue = T.startGlue(T.startTabs());
const scrolls = new Map<number, number>();

export const registerNavigator = (fn: typeof navigator): void => {
  navigator = fn;
};

/** Shows the active tab's current entry in the router. A new location key makes the scroll restore run even on the same page. */
function show(): void {
  if (!navigator) return;
  const plan = T.planShow(get(), glue);
  glue = plan.glue;
  if (plan.to !== null) navigator(plan.to, { replace: true, state: { tab: T.currentEntry(get()).id } });
}

/** The router moved to `path`. Returns true when it was our own `show` (the scroll is then restored). */
export function routerMoved(path: string, type: T.RouterMove): boolean {
  const moved = T.applyRouterMove(get(), glue, path, type);
  glue = moved.glue;
  update(() => moved.tabs);
  return moved.restored;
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
  const first = get().next;
  const next = T.restoreSnapshot(snapshot, first);
  act(() => next ?? T.startTabs([T.HOME], 0, first));
  return next !== null;
}
