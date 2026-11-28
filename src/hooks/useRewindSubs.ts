import { useCallback, useEffect, useRef } from 'react';
import { REWIND_SUBS_MS, rewindOffDue, rewindTarget } from '../lib/rewindSubs';
import { SUBTITLES_OFF } from './useSubtitleTracks';

interface RewindSubsOptions {
  enabled: boolean;
  selectedId: string;
  optionIds: string[];
  /** What the language settings would pick, for a dub that never had subtitles on. */
  fallbackId: string | null;
  /** Switches the shown subtitle without remembering it as the viewer's choice. */
  select: (id: string) => void;
  /** A new episode: a running rewind is dropped. */
  resetKey: string;
}

/**
 * "Rewind shows subtitles": returns the function to call after a jump back. With subtitles off
 * it shows the last used track for ten seconds, then turns it off again unless the viewer
 * changed the subtitles meanwhile.
 */
export function useRewindSubs({ enabled, selectedId, optionIds, fallbackId, select, resetKey }: RewindSubsOptions): () => void {
  const last = useRef<string | null>(null);
  if (selectedId !== SUBTITLES_OFF) last.current = selectedId;
  const latest = useRef({ enabled, selectedId, optionIds, fallbackId, select });
  latest.current = { enabled, selectedId, optionIds, fallbackId, select };
  const timer = useRef<number | null>(null);
  const switchedOn = useRef('');

  const clear = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }, []);
  useEffect(() => clear, [clear, resetKey]);

  return useCallback(() => {
    const now = latest.current;
    if (!now.enabled) return;
    const running = timer.current !== null;
    if (!running) {
      if (now.selectedId !== SUBTITLES_OFF) return;
      const target = rewindTarget(last.current, now.fallbackId, now.optionIds);
      if (target === null) return;
      switchedOn.current = target;
      now.select(target);
    }
    // Another jump back while they are shown starts the ten seconds again.
    clear();
    timer.current = window.setTimeout(() => {
      timer.current = null;
      const current = latest.current;
      if (rewindOffDue(switchedOn.current, current.selectedId)) current.select(SUBTITLES_OFF);
    }, REWIND_SUBS_MS);
  }, [clear]);
}
