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
  /** Something already moved off Home: a route mpv asked for, or a deep link. */
  movedAway: boolean;
  /** The launch carries an anix:// link. */
  deepLink: boolean;
}

/** Restore only when asked, not in safe mode, and when nothing else (a restart route, a deep link) chose the first screen. */
export const shouldRestore = (f: StartFacts): boolean =>
  parseStartPage(f.startPage) === 'last_session' && !f.safeMode && !f.movedAway && !f.deepLink;
