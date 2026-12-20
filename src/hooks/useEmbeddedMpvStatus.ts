/**
 * The embedded player's status (`embedded_mpv_status`), apart from the engine in `useEmbeddedMpv`
 * so screens that only ask whether mpv runs do not load the player.
 */
import { useEffect } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { MpvEvent } from './useEmbeddedMpv';

export const EVENT = 'embedded-mpv';

/** The hidden hardware decoding self-test's stored result. */
export interface HwdecSelfTest {
  ok: boolean;
  driver: string;
  mpv: string;
  app: string;
  /** Unix seconds. */
  at: number;
}

/** `embedded_mpv_status`: whether the embedded player runs, and what the backend knows. */
export interface EmbeddedMpvStatus {
  requested: boolean;
  available: boolean;
  error: string | null;
  /** `error` is only a system package without libmpv: no notice, Settings still shows it. */
  quiet: boolean;
  /** "Is the video player showing correctly?" must be asked now. */
  ask_confirm: boolean;
  /** Why the web player is used although embedded mpv was chosen before. */
  reason: string | null;
  /** mpv's `hwdec` value in use. */
  hwdec: string;
  selftest: HwdecSelfTest | null;
  running_engine: 'mpv' | 'web';
  /** This run started in safe mode. */
  safe_mode: boolean;
  /** This run was started with `--tv`: TV mode is on whatever the setting says. */
  tv_mode: boolean;
}

export const MPV_STATUS_KEY = ['embeddedMpvStatus'] as const;

export function useEmbeddedMpvStatus() {
  const queryClient = useQueryClient();
  // The backend reports changes (self-test done, hwdec switched, answer stored).
  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    listen<MpvEvent>(EVENT, ({ payload }) => {
      if (payload.kind === 'status' || payload.kind === 'hwdec_fallback') {
        queryClient.invalidateQueries({ queryKey: MPV_STATUS_KEY });
      }
    }).then((fn) => (cancelled ? fn() : (stop = fn)));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [queryClient]);
  return useQuery<EmbeddedMpvStatus>({
    queryKey: MPV_STATUS_KEY,
    queryFn: () => invoke<EmbeddedMpvStatus>('embedded_mpv_status'),
    // The GL layer can still fail after start-up, so ask again on every mount.
    staleTime: 0,
    retry: false,
  });
}
