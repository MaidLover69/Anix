/**
 * Where the playback session is (`components/player/PlayerHost.tsx`): docked in the Watch
 * screen, in the corner while the user browses (Settings `corner_player`), or gone. Pure, so the
 * rules are tested in `scripts/player-test.mjs`.
 */
import { parseAnimeId } from './routes.ts';

export interface DockSession {
  /** pathname + search of the episode being played. */
  path: string;
  /** True while it plays in the corner instead of the Watch screen. */
  corner: boolean;
  /** A new number starts a new player; the old one unmounts and saves, as leaving Watch did. */
  generation: number;
  /**
   * Paths the session played before `path` (its auto-advances, server and audio changes). Their tab
   * entries are its own: Back or Forward to one is the same player, not a new one.
   */
  own?: string[];
}

export interface DockInput {
  /** pathname + search when the page is a Watch screen (see `watchPathOf`), else null. */
  watchPath: string | null;
  /** The video is playing (or buffering to play) right now. */
  playing: boolean;
  /** Settings › Player: keep playing in a corner when I leave the player. */
  cornerAllowed: boolean;
  /** The move opened a new page (a link, Expand), not Back, Forward or a tab switch to an older one. */
  pushed: boolean;
}

/** `/watch/<id>/<episode>` with a valid anime id and episode number: its pathname + search, else null. */
export function watchPathOf(pathname: string, search: string): string | null {
  // The router also shows `/watch/21/3/` (one trailing slash) as that episode.
  const path = pathname.endsWith('/') ? pathname.slice(0, -1) : pathname;
  const match = /^\/watch\/([^/]+)\/(\d+(?:\.\d+)?)$/.exec(path);
  return match && parseAnimeId(match[1]) !== null ? path + search : null;
}

/**
 * Whether a router move opened a new page. A PUSH did; so did a hash set by hand (`dev app go`, a typed
 * address): it arrives as POP on an entry with the placeholder key "default", which is never one of the
 * session's own entries while docked (it replaces its entries, and a replace gives them a fresh key). In the
 * corner the session does not touch the tab's entries, so a webview-level POP to such an entry also starts a
 * new player. Without this, a hand-set hash to an episode the session had moved on from showed the
 * episode it plays now.
 */
export const isNewPage = (navigationType: string, key: string): boolean => navigationType === 'PUSH' || key === 'default';

const pathnameOf = (path: string): string => path.split('?')[0];

/**
 * Tells one router move from the next. The key alone is not enough: hash history gives every
 * entry without history state (the first page after a load or a hash set by hand)
 * the same key, "default".
 */
export const routeMark = (key: string, pathname: string, search: string): string => `${key}|${pathname}${search}`;
const paramsOf = (path: string): URLSearchParams => new URLSearchParams(path.split('?')[1] ?? '');
const categoryOf = (path: string): string | null => paramsOf(path).get('cat');

/** How many earlier paths a session remembers as its own. */
const OWN_PATHS = 20;

/**
 * A Watch URL asks for what the session plays: the same anime and episode, and its audio (`cat`) and
 * extension (`prov`) where the URL names them (left out, or `prov=auto` as Watch reads it, means no preference).
 */
export function asksForSession(sessionPath: string, watchPath: string): boolean {
  if (pathnameOf(sessionPath) !== pathnameOf(watchPath)) return false;
  const want = paramsOf(watchPath);
  const has = paramsOf(sessionPath);
  const open = (key: string) => !want.has(key) || (key === 'prov' && want.get(key) === 'auto');
  return ['cat', 'prov'].every((key) => open(key) || want.get(key) === has.get(key));
}

/** The session moved itself to `path` (next episode, server, audio): the old path stays its own. */
export const movedTo = (session: DockSession, path: string): DockSession =>
  path === session.path ? session : { ...session, path, own: [...(session.own ?? []), session.path].slice(-OWN_PATHS) };

/** What a watch party guest does when the host plays `target` (a watch path with its `cat`). */
export type PartyFollow = { kind: 'stay' } | { kind: 'corner' } | { kind: 'route'; replace: boolean };

/**
 * A guest whose player is in the corner (`cornerPath`) changes the corner's episode and keeps
 * browsing; otherwise the tab goes to the host's episode (replacing a Watch page, so Back leaves
 * the player). Already on that episode and audio: nothing.
 */
export function partyFollow(routePath: string, cornerPath: string | null, target: string): PartyFollow {
  const here = cornerPath ?? routePath;
  if (pathnameOf(here) === pathnameOf(target) && categoryOf(here) === categoryOf(target)) return { kind: 'stay' };
  if (cornerPath !== null) return { kind: 'corner' };
  return { kind: 'route', replace: pathnameOf(routePath).startsWith('/watch/') };
}

/**
 * The session after the router moved. A Watch URL that asks for what the session plays docks it (it
 * keeps its own choices; PlayerHost then puts its path in the tab), and so does Back or Forward to one
 * of its own earlier entries. Any other Watch URL (another anime, episode, audio or extension, a hash
 * set by hand) starts a new player. Leaving Watch while playing (and allowed) moves the session to
 * the corner; leaving it paused, loading or not allowed ends it. A corner session stays until it is
 * closed or another episode is opened.
 */
export function nextDock(prev: DockSession | null, input: DockInput): DockSession | null {
  const { watchPath } = input;
  if (watchPath !== null) {
    if (!prev) return { path: watchPath, corner: false, generation: 1 };
    if (asksForSession(prev.path, watchPath) || (!input.pushed && prev.own?.includes(watchPath))) {
      return prev.corner ? { ...prev, corner: false } : prev;
    }
    return { path: watchPath, corner: false, generation: prev.generation + 1 };
  }
  if (!prev || prev.corner) return prev;
  return input.playing && input.cornerAllowed ? { ...prev, corner: true } : null;
}
