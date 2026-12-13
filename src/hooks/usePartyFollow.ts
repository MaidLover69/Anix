/**
 * The watch-party part the app layout needs on every screen: the backend's party events and
 * `usePartyFollow`, which takes a guest to the host's episode. Kept apart from `useWatchParty`
 * (the player's half) so the player's party code loads with the player, not at start.
 */
import { useCallback, useEffect, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useLocation, useNavigate } from 'react-router';
import { watchPath } from './watchProgress';
import { moveCorner, playerCornerPath, playerInCorner } from '../components/player/PlayerHost';
import { partyFollow } from '../lib/playerDock';

export type PartyRole = 'none' | 'host' | 'guest';

export interface PartyStatus {
  role: PartyRole;
  code: string | null;
  addresses: string[];
  port: number;
  guests: number;
  locked: boolean;
  waiting: boolean;
  rtt_ms: number | null;
}

/** What the host plays (`party::protocol::Load`). */
export interface PartyLoad {
  anime_id: number;
  episode: number;
  category: 'sub' | 'dub';
  language: string | null;
  extension: string | null;
  server: string | null;
  duration_ms: number | null;
}

interface PlayState {
  seq: number;
  paused: boolean;
  position_ms: number;
  rate: number;
  age_ms: number;
}

export type PartyEvent =
  | ({ kind: 'status' } & PartyStatus)
  | ({ kind: 'load' } & PartyLoad)
  | { kind: 'prepare'; seq: number; position_ms: number }
  | ({ kind: 'state' } & PlayState)
  | { kind: 'ended'; reason: 'left' | 'host_left' | 'lost' };

export interface Snapshot {
  status: PartyStatus;
  load: PartyLoad | null;
  play: PartyEvent | null;
}

export function onPartyEvent(handler: (event: PartyEvent) => void): () => void {
  let disposed = false;
  let unlisten: (() => void) | null = null;
  listen<PartyEvent>('party-event', ({ payload }) => handler(payload)).then((fn) => {
    if (disposed) fn();
    else unlisten = fn;
  });
  return () => {
    disposed = true;
    unlisten?.();
  };
}

/**
 * Takes a guest to the host's episode, from any screen, and back to it when the guest opens
 * another one; a guest whose player is in the corner gets the episode there and keeps browsing.
 * Ends a hosted party when the host leaves the player (the corner still counts; closing it leaves), and any party when the
 * window is hidden to the tray: nobody would see it still running.
 */
export function usePartyFollow(): () => void {
  const navigate = useNavigate();
  const location = useLocation();
  const here = useRef(location);
  here.current = location;
  const follow = useCallback(
    (load: PartyLoad) => {
      const target = watchPath(load.anime_id, load.episode, load.category, null);
      const now = here.current;
      const step = partyFollow(now.pathname + now.search, playerCornerPath(), target);
      if (step.kind === 'corner') moveCorner(target);
      else if (step.kind === 'route') navigate(target, { replace: step.replace });
    },
    [navigate]
  );
  useEffect(() => onPartyEvent((event) => event.kind === 'load' && follow(event)), [follow]);
  const route = location.pathname + location.search;
  // Run on every route change and when the corner is closed (returned for PlayerHost).
  const check = useCallback(() => {
    // A player in the corner is still the player: a host there keeps the party.
    const watching = here.current.pathname.startsWith('/watch/') || playerInCorner();
    invoke<Snapshot>('party_status')
      .then(({ status, load }) => {
        if (status.role === 'host' && !watching) return invoke('party_leave');
        if (status.role === 'guest' && watching && load) follow(load);
      })
      .catch(() => {});
  }, [follow]);
  useEffect(check, [route, check]);
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen('main-window-hidden', () => void invoke('party_leave').catch(() => {})).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
  return check;
}
