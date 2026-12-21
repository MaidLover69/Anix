/**
 * The playback session, kept in the app shell so it can outlive the Watch screen (#12). The
 * player is rendered into one host element (`playerNode`), and that element is moved between the
 * Watch screen's box (`dockPlayer`) and the corner frame. Moving the element, not re-rendering into
 * another one, keeps the same `<video>` and hls.js (or embedded-mpv stand-in) playing: React would
 * remount everything under a portal whose target changes. Both moves happen in one commit, so the
 * element is never out of the page when the browser checks whether to pause it.
 */
import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useLocation, useNavigate, useNavigationType } from 'react-router';
import { useSettings } from '../../hooks/useSettings';
import { pauseMedia } from '../../lib/pauseMedia';
import { isNewPage, movedTo, nextDock, routeMark, watchPathOf } from '../../lib/playerDock';
import type { DockSession } from '../../lib/playerDock';

// The player's code loads with the Watch screen, not at start.
const PlayerSession = React.lazy(() => import('../../screens/Watch').then((m) => ({ default: m.PlayerSession })));

let node: HTMLDivElement | null = null;
let cornerPath: string | null = null;
let moveSession: ((path: string) => void) | null = null;
// Changing the language re-mounts the router and this host with it; the session carries over
// (the player reloads at its saved place, so every text is drawn again in the new language).
let kept: DockSession | null = null;

/** True while the session plays in the corner (a watch party host is still in the player then). */
export const playerInCorner = (): boolean => cornerPath !== null;
/** The corner's episode (pathname + search), or null when nothing plays in the corner. */
export const playerCornerPath = (): string | null => cornerPath;
/** Changes the corner's episode without touching the tab (a watch party guest following the host). */
export const moveCorner = (path: string): void => moveSession?.(path);

/** The one element the player is rendered into. */
export function playerNode(): HTMLDivElement {
  if (!node) {
    node = document.createElement('div');
    node.className = 'h-full w-full';
  }
  return node;
}

/** Ref for a box the player shows in (the Watch screen, the corner): moves the player into it. */
export function dockPlayer(box: HTMLElement | null): void {
  if (box) box.appendChild(playerNode());
}

/** What the session tells the host and asks of it. */
export interface PlayerHostLink {
  corner: boolean;
  /** Moves the session to another episode or choice: the tab follows when docked, only the corner otherwise. */
  navigate: (path: string) => void;
  /** Stops playback (progress is saved as the player unmounts). */
  close: () => void;
  /** The player reports whether it plays, and how to play or pause it (null once it is gone). */
  report: (playing: boolean, toggle: (() => void) | null) => void;
}

/** `onClosed`: the corner was closed (a watch party host has then left the player). */
export const PlayerHost: React.FC<{ onClosed: () => void }> = ({ onClosed }) => {
  const location = useLocation();
  const navigate = useNavigate();
  const navigationType = useNavigationType();
  const cornerAllowed = useSettings().data?.corner_player ?? true;
  // Hidden to the tray: also stops plain media the player does not own (the themes player).
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    listen('main-window-hidden', () => pauseMedia(document)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
  const [playing, setPlaying] = useState(false);
  const toggle = useRef<(() => void) | null>(null);
  const [session, setSession] = useState<DockSession | null>(() => kept);

  // Follows the router in the same render, so the player is moved in the commit that removes
  // the Watch screen (a later commit could leave the video out of the page for a moment).
  const [seen, setSeen] = useState<string | null>(null);
  const mark = routeMark(location.key, location.pathname, location.search);
  const watchPath = watchPathOf(location.pathname, location.search);
  if (mark !== seen) {
    setSeen(mark);
    setSession(nextDock(session, { watchPath, playing, cornerAllowed, pushed: isNewPage(navigationType, location.key) }));
  }
  // Docked on a URL that leaves out the audio or extension, or on one of its own older entries: the tab shows what plays.
  const stalePath = session && !session.corner && watchPath !== null && session.path !== watchPath ? session.path : null;
  useLayoutEffect(() => {
    if (stalePath !== null) navigate(stalePath, { replace: true });
  }, [stalePath, navigate]);
  useLayoutEffect(() => {
    kept = session;
  }, [session]);

  const corner = session?.corner ?? false;
  const cornerRef = useRef(corner);
  cornerRef.current = corner;
  // The session takes the path first, so the router move it makes is its own (not a new player).
  const hostNavigate = useCallback(
    (path: string) => {
      setSession((s) => s && movedTo(s, path));
      if (!cornerRef.current) navigate(path, { replace: true });
    },
    [navigate]
  );
  const closed = useRef(onClosed);
  closed.current = onClosed;
  const close = useCallback(() => {
    cornerPath = null; // the party check reads it before the layout effect would clear it
    setSession(null);
    closed.current();
  }, []);
  const sessionPath = session?.path ?? null;
  useLayoutEffect(() => {
    cornerPath = corner ? sessionPath : null;
    moveSession = hostNavigate;
  }, [corner, sessionPath, hostNavigate]);
  const report = useCallback((now: boolean, fn: (() => void) | null) => {
    toggle.current = fn;
    setPlaying(now);
  }, []);
  // Stable between play and pause, so the session is not rendered again for them.
  const link = useMemo<PlayerHostLink>(() => ({ corner, navigate: hostNavigate, close, report }), [corner, hostNavigate, close, report]);
  const togglePlay = useCallback(() => toggle.current?.(), []);
  // Back to the full player: the corner's episode in the current tab, as a new page of its history.
  const expand = useCallback(() => {
    if (session) navigate(session.path);
  }, [session, navigate]);

  if (!session) return null;
  return (
    <React.Suspense fallback={null}>
      <PlayerSession session={session} playing={playing} link={link} onTogglePlay={togglePlay} onExpand={expand} />
    </React.Suspense>
  );
};
