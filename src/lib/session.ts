import * as T from './tabs.ts';

/** "On start, open: Home / Last session": the stored value, the saved tabs and the restore-or-Home decision. */
export const START_PAGES = ['home', 'last_session'] as const;
export type StartPage = (typeof START_PAGES)[number];
export const SESSION_KEY = 'anix.session.v1';

/** Anything but a known value is Home, so nothing changes for anyone who never picked it. */
export const parseStartPage = (value: unknown): StartPage => (value === 'last_session' ? 'last_session' : 'home');

/** The saved tabs, or null for nothing stored, corrupt JSON or the wrong shape (restore() checks the paths). */
export function parseSession(raw: string | null): unknown {
  if (!raw) return null;
  try {
    const v: unknown = JSON.parse(raw);
    return typeof v === 'object' && v !== null && Array.isArray((v as { tabs?: unknown }).tabs) ? v : null;
  } catch {
    return null;
  }
}

export interface StartFacts {
  startPage: unknown;
  safeMode: boolean;
  /** The parsed stored session (`parseSession`), or null. */
  saved: unknown;
  /** The active tab's path right now (a deep link or restart route may already have landed; a reload keeps its hash). */
  currentPath: string;
  /** What an engine restart asked to reopen (already awaited), and the screen an anix:// launch link names. */
  route: string | null;
  deepLinkPath: string | null;
}

export type Extra = { kind: 'none' } | { kind: 'open'; path: string } | { kind: 'replace'; path: string };
export interface StartPlan {
  restore: boolean;
  /** After the restore: the first screen that something else chose, in a new tab (or the active one at the limit). */
  extra: Extra;
  /** The restart route is dealt with here; the dialog must not navigate again. */
  routeHandled: boolean;
}

const NOTHING: StartPlan = { restore: false, extra: { kind: 'none' }, routeHandled: false };

/** The path as the tab model would keep it (a /watch page becomes its /detail page), or null for Home and unknown paths. */
function keptPath(path: string | null): string | null {
  const t = path ? T.restoreSnapshot({ tabs: [{ path }], active: 0 }) : null;
  const kept = t ? T.snapshotOf(t).tabs[0].path : null;
  return kept === null || kept === T.HOME ? null : kept;
}

/**
 * The start decision. Last session restores the saved tabs, never in safe mode. A restart route, a deep link, or a reload
 * (the current page is not Home) then opens in a new tab, unless it is the saved active page already (a reload of it).
 * At the tab limit the active tab shows it instead. No saved session: nothing changes and the first screen stays as it is.
 */
export function planStart(f: StartFacts): StartPlan {
  if (parseStartPage(f.startPage) !== 'last_session' || f.safeMode) return NOTHING;
  const tabs = T.restoreSnapshot(f.saved);
  if (!tabs) return NOTHING;
  const snap = T.snapshotOf(tabs);
  const wanted = keptPath(f.route ?? f.deepLinkPath ?? f.currentPath);
  const same = wanted === snap.tabs[snap.active].path;
  const extra: Extra =
    wanted === null || same ? { kind: 'none' } : { kind: T.canOpen(tabs) ? 'open' : 'replace', path: wanted };
  return { restore: true, extra, routeHandled: f.route !== null };
}

/** Whether the tabs differ in number or in which one is active: what counts as the user changing tabs. */
export const tabsChanged = (a: T.TabsSnapshot, b: T.TabsSnapshot): boolean => a.tabs.length !== b.tabs.length || a.active !== b.active;

/** Whether saving is on: after the decision, and in safe mode (nothing was restored) only once the user changed tabs. */
export const mayOverwrite = (decided: boolean, safeMode: boolean, baseline: T.TabsSnapshot, now: T.TabsSnapshot): boolean =>
  decided && (!safeMode || tabsChanged(baseline, now));

/** What to do with the stored session now: nothing before the restore decision, drop it for Home, else save the tabs. */
export function sessionWrite(startPage: unknown, decided: boolean, snapshot: unknown): { remove: true } | { save: string } | null {
  if (parseStartPage(startPage) !== 'last_session') return { remove: true };
  return decided ? { save: JSON.stringify(snapshot) } : null;
}
