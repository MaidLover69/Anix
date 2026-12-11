import { create } from 'zustand';
import * as T from '../lib/tabs';
import { useUIStore } from './uiStore';
import { t } from '../i18n';

interface TabsState {
  state: T.Tabs;
}

export const useTabsStore = create<TabsState>(() => ({ state: T.startTabs() }));

// The router's navigate and where the router and the tabs stand live in the controller (lib/tabs.ts).
const controller = T.createTabsController((state) => useTabsStore.setState({ state }));
const get = (): T.Tabs => controller.get();
const scrolls = new Map<number, number>();

type Navigate = (path: string, options: { replace: true; state: { tab: number } }) => void;
/** A new location key (replace with the entry id in state) makes the scroll restore run even on the same page. */
export const registerNavigator = (fn: Navigate | null): void =>
  controller.setNavigator(fn && ((path, state) => fn(path, { replace: true, state })));

/** The router moved to `path`. Returns true when it was our own `show` (the scroll is then restored). */
export const routerMoved = (path: string, type: T.RouterMove): boolean => controller.routerMoved(path, type);

export const setScroll = (top: number): void => void scrolls.set(T.currentEntry(get()).id, top);
export const savedScroll = (): number => scrolls.get(T.currentEntry(get()).id) ?? 0;

const act = controller.act;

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
