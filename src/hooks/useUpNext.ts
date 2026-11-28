import { useCallback, useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { upNextLeft } from '../lib/upNext';

interface UpNextOptions {
  videoRef: RefObject<HTMLVideoElement>;
  /** Second the card appears at; null when this episode gets none. */
  start: number | null;
  /** The card may show (setting on, host, not the mini-player). */
  enabled: boolean;
  /** A countdown runs and ends in `onDue`; otherwise the card waits. */
  auto: boolean;
  seconds: number;
  onDue: () => void;
  /** Second at which `onReach` fires; null while it must not (no look-ahead now). */
  reachAt: number | null;
  /** The playhead reached `reachAt`: once per episode, also when the card is off (look-ahead). */
  onReach: () => void;
}

/**
 * State of the "up next" card of one episode: whether it shows, the countdown, and what the user
 * chose. Cancel stops the advance for this episode; Watch credits only hides the card.
 */
export function useUpNext({ videoRef, start, enabled, auto, seconds, onDue, reachAt, onReach }: UpNextOptions) {
  const [inZone, setInZone] = useState(false);
  const [hidden, setHidden] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  const [left, setLeft] = useState<number | null>(null);
  const run = useRef<{ startedAt: number; pausedAt: number | null } | null>(null);
  const fired = useRef(false);
  const reached = useRef(false);
  const cancelledRef = useRef(false);
  const onDueRef = useRef(onDue);
  onDueRef.current = onDue;
  const onReachRef = useRef(onReach);
  onReachRef.current = onReach;

  const shown = enabled && inZone && !hidden && !cancelled;
  const counting = shown && auto;

  useEffect(() => {
    const video = videoRef.current;
    if (!video || start === null) return;
    const check = () => setInZone(video.currentTime >= start);
    return onTime(video, check);
  }, [videoRef, start]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video || reachAt === null) return;
    const check = () => {
      if (reached.current || video.currentTime < reachAt) return;
      reached.current = true;
      onReachRef.current();
    };
    return onTime(video, check);
  }, [videoRef, reachAt]);

  useEffect(() => {
    const video = videoRef.current;
    if (!counting || !video) {
      run.current = null;
      setLeft(null);
      return;
    }
    run.current = { startedAt: Date.now(), pausedAt: null };
    setLeft(seconds);
    const tick = window.setInterval(() => {
      const running = run.current;
      if (!running || fired.current) return;
      const now = Date.now();
      // Pausing holds the countdown.
      if (video.paused) {
        running.pausedAt ??= now;
        return;
      }
      if (running.pausedAt !== null) {
        running.startedAt += now - running.pausedAt;
        running.pausedAt = null;
      }
      const remaining = upNextLeft(running.startedAt, now, seconds);
      setLeft(remaining);
      if (remaining <= 0) {
        fired.current = true;
        // The card has done its job; if the episode did not change (a question was asked), it stays gone.
        setHidden(true);
        onDueRef.current();
      }
    }, 200);
    return () => window.clearInterval(tick);
  }, [videoRef, counting, seconds]);

  /** Esc: no advance for this episode (the video simply ends). */
  const cancel = useCallback(() => {
    cancelledRef.current = true;
    setCancelled(true);
  }, []);
  /** Hides the card; the episode plays to its end and goes on as autoplay says. */
  const watchCredits = useCallback(() => setHidden(true), []);

  return { shown, left, cancel, watchCredits, cancelled: () => cancelledRef.current };
}

/** Runs `check` now and on every time update or seek; returns the cleanup. */
function onTime(video: HTMLVideoElement, check: () => void): () => void {
  check();
  video.addEventListener('timeupdate', check);
  video.addEventListener('seeked', check);
  return () => {
    video.removeEventListener('timeupdate', check);
    video.removeEventListener('seeked', check);
  };
}
