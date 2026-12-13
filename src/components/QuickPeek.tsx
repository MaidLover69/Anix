/** When a card's quick look opens and closes (one at a time, app-wide); the look itself is `QuickPeekCard.tsx`. */
import { useCallback, useEffect, useRef, useState } from 'react';
import { create } from 'zustand';

/** Hover (or keyboard focus) this long before a card's quick look opens. */
export const PEEK_OPEN_DELAY_MS = 400;
/** Grace period for moving the pointer from a card onto its quick look. */
const PEEK_CLOSE_DELAY_MS = 150;
/** Right after one closes, the next card opens at once instead of waiting again. */
const PEEK_WARM_MS = 400;

interface PeekStore {
  /** The card whose quick look is open. One at a time, app-wide. */
  openKey: string | null;
  closedAt: number;
  open: (key: string) => void;
  close: (key: string) => void;
}

const usePeekStore = create<PeekStore>((set, get) => ({
  openKey: null,
  closedAt: 0,
  open: (key) => set({ openKey: key }),
  close: (key) => {
    if (get().openKey === key) set({ openKey: null, closedAt: Date.now() });
  },
}));

let nextPeekId = 0;

/**
 * Open/close behaviour of one card's quick look: a delayed open on hover or keyboard focus,
 * a short grace period on leaving, and no waiting when moving straight from one open card
 * to the next (so moving along a rail never flickers).
 */
export function useQuickPeek() {
  const [key] = useState(() => `peek-${++nextPeekId}`);
  const isOpen = usePeekStore((s) => s.openKey === key);
  const openTimer = useRef<number>();
  const closeTimer = useRef<number>();

  const clearTimers = () => {
    window.clearTimeout(openTimer.current);
    window.clearTimeout(closeTimer.current);
  };

  const requestOpen = useCallback(() => {
    window.clearTimeout(closeTimer.current);
    const state = usePeekStore.getState();
    if (state.openKey === key) return;
    const warm = state.openKey !== null || Date.now() - state.closedAt < PEEK_WARM_MS;
    window.clearTimeout(openTimer.current);
    if (warm) state.open(key);
    else openTimer.current = window.setTimeout(() => usePeekStore.getState().open(key), PEEK_OPEN_DELAY_MS);
  }, [key]);

  const requestClose = useCallback(() => {
    window.clearTimeout(openTimer.current);
    window.clearTimeout(closeTimer.current);
    closeTimer.current = window.setTimeout(() => usePeekStore.getState().close(key), PEEK_CLOSE_DELAY_MS);
  }, [key]);

  const closeNow = useCallback(() => {
    clearTimers();
    usePeekStore.getState().close(key);
  }, [key]);

  useEffect(
    () => () => {
      clearTimers();
      usePeekStore.getState().close(key);
    },
    [key]
  );

  return { isOpen, requestOpen, requestClose, closeNow };
}
