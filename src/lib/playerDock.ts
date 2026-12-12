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
}

export interface DockInput {
  /** pathname + search when the page is a Watch screen (see `watchPathOf`), else null. */
  watchPath: string | null;
  /** The video is playing (or buffering to play) right now. */
  playing: boolean;
  /** Settings › Player: keep playing in a corner when I leave the player. */
  cornerAllowed: boolean;
}

/** `/watch/<id>/<episode>` with a valid anime id and episode number: its pathname + search, else null. */
export function watchPathOf(pathname: string, search: string): string | null {
  const match = /^\/watch\/([^/]+)\/(\d+(?:\.\d+)?)$/.exec(pathname);
  return match && parseAnimeId(match[1]) !== null ? pathname + search : null;
}

const pathnameOf = (path: string): string => path.split('?')[0];

/**
 * Tells one router move from the next. The key alone is not enough: hash history gives every
 * entry without history state (the first page after a load, a hash set by hand or a deep link)
 * the same key, "default".
 */
export const routeMark = (key: string, pathname: string, search: string): string => `${key}|${pathname}${search}`;
const categoryOf = (path: string): string | null => new URLSearchParams(path.split('?')[1] ?? '').get('cat');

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
 * The session after the router moved. On a Watch screen it is docked there; leaving one while
 * playing (and allowed) moves it to the corner; leaving it paused, loading or not allowed ends
 * it, as before. A corner session stays until it is closed or another episode is opened.
 */
export function nextDock(prev: DockSession | null, input: DockInput): DockSession | null {
  const { watchPath } = input;
  if (watchPath !== null) {
    if (!prev) return { path: watchPath, corner: false, generation: 1 };
    if (!prev.corner) return { ...prev, path: watchPath };
    // Back from the corner to its own episode (Expand, or its tab): the same player carries on,
    // with what it has chosen since (the tab may hold an older server or audio choice).
    if (pathnameOf(prev.path) === pathnameOf(watchPath)) return { ...prev, corner: false };
    return { path: watchPath, corner: false, generation: prev.generation + 1 };
  }
  if (!prev || prev.corner) return prev;
  return input.playing && input.cornerAllowed ? { ...prev, corner: true } : null;
}
