import { useEffect, useRef } from 'react';
import { hasOpenModal } from '../components/ui/Modal';
import { useUIStore } from '../stores/uiStore';
import { HOLD_MS } from '../components/player/playerLogic';
import { keyJumpFraction, releasesHeldKey } from '../lib/playerKeys';
import { activeOverrides, lookupAction } from '../lib/shortcuts';
import { PLAYER_ACTIONS } from '../lib/shortcutsFull';
import { getFullscreenElement } from './useFullscreen';

export interface PlayerShortcutActions {
  togglePlay: () => void;
  seekBy: (seconds: number) => void;
  volumeBy: (delta: number) => void;
  toggleMute: () => void;
  toggleFullscreen: () => void;
  nextEpisode: () => void;
  previousEpisode: () => void;
  skipSegment: () => void;
  toggleMiniPlayer: () => void;
  /** `[` / `]`: one speed step down or up. */
  speedBy: (direction: 1 | -1) => void;
  /** Holding Space: play fast until it is let go. */
  holdStart: () => void;
  holdEnd: () => void;
  /** `C`: subtitles on or off. */
  toggleSubtitles: () => void;
  /** 0-9, Home, End: jump to this fraction (0 to 1) of the episode. */
  jumpTo: (fraction: number) => void;
  /** Backspace: back to normal speed. */
  resetSpeed: () => void;
  /** `z` / `Shift+Z`: subtitles 0.1 s earlier (-1) or later (1). */
  subtitleDelayBy: (direction: 1 | -1) => void;
  /** `Shift+G` / `Shift+F`: bigger (1) or smaller (-1) subtitles. */
  subtitleSizeBy: (direction: 1 | -1) => void;
  /** `R` / `T`: subtitles up (1) or down (-1). */
  subtitleHeightBy: (direction: 1 | -1) => void;
  /** `.` / `,`: the next / previous frame, while paused. */
  frameStep: (direction: 1 | -1) => void;
  /** `Shift+S`: a screenshot. */
  screenshot: () => void;
  /** `Shift+I`: the stats overlay. */
  toggleStats: () => void;
  /** `;` / `'`: the previous (-1) or next (1) subtitle line. */
  subtitleLineBy: (direction: 1 | -1) => void;
  /** `Y`: the line showing (or the last one) starts now; `Shift+Y`: the next line does. */
  syncSubtitles: (which: 'this' | 'next') => void;
  /** `B`: a bookmark at this time. */
  addBookmark: () => void;
  /** `A`: set loop start, set loop end, clear. */
  cycleAbLoop: () => void;
  /** Enter / Esc while the skip countdown runs; true when there was one. */
  confirmSkip: () => boolean;
  cancelSkip: () => boolean;
  /** Esc with nothing else to close: back to the anime's page. */
  leave: () => void;
}

const TEXT_INPUT_TYPES = new Set(['text', 'search', 'email', 'password', 'number', 'tel', 'url']);

function isTextEntry(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  return target instanceof HTMLInputElement && TEXT_INPUT_TYPES.has(target.type);
}

/** A focused control keeps Space and Enter for itself. */
function isActivatable(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    target.closest('button, a[href], [role="slider"], [role="menu"], [role="switch"], [role="tab"]') !== null
  );
}

function anyDialogOpen(): boolean {
  const ui = useUIStore.getState();
  return (
    hasOpenModal() ||
    ui.commandPaletteOpen ||
    ui.hotkeyCheatSheetOpen ||
    ui.authDialogOpen ||
    ui.updateDialogOpen ||
    ui.bulkDownloadDialogOpen ||
    document.querySelector('[aria-modal="true"]') !== null ||
    // The right-click menu handles its own keys; nothing acts on playback behind it.
    document.querySelector('[role="menu"]') !== null
  );
}

/** What each registry action does; `repeat` lets a held key run it again and again. */
const RUN: Record<string, { run: (a: PlayerShortcutActions) => void; repeat?: boolean }> = {
  'player.play': { run: (a) => a.togglePlay() },
  'player.speedDown': { run: (a) => a.speedBy(-1), repeat: true },
  'player.speedUp': { run: (a) => a.speedBy(1), repeat: true },
  'player.fullscreen': { run: (a) => a.toggleFullscreen() },
  'player.subSmaller': { run: (a) => a.subtitleSizeBy(-1), repeat: true },
  'player.subBigger': { run: (a) => a.subtitleSizeBy(1), repeat: true },
  'player.captions': { run: (a) => a.toggleSubtitles() },
  'player.abLoop': { run: (a) => a.cycleAbLoop() },
  'player.subEarlier': { run: (a) => a.subtitleDelayBy(-1), repeat: true },
  'player.subLater': { run: (a) => a.subtitleDelayBy(1), repeat: true },
  'player.syncThis': { run: (a) => a.syncSubtitles('this') },
  'player.syncNext': { run: (a) => a.syncSubtitles('next') },
  'player.lineBack': { run: (a) => a.subtitleLineBy(-1), repeat: true },
  'player.lineNext': { run: (a) => a.subtitleLineBy(1), repeat: true },
  'player.bookmark': { run: (a) => a.addBookmark() },
  'player.subUp': { run: (a) => a.subtitleHeightBy(1), repeat: true },
  'player.subDown': { run: (a) => a.subtitleHeightBy(-1), repeat: true },
  'player.resetSpeed': { run: (a) => a.resetSpeed() },
  'player.start': { run: (a) => a.jumpTo(0) },
  'player.end': { run: (a) => a.jumpTo(1) },
  'player.mute': { run: (a) => a.toggleMute() },
  'player.screenshot': { run: (a) => a.screenshot() },
  'player.skip': { run: (a) => a.skipSegment() },
  'player.stats': { run: (a) => a.toggleStats() },
  'player.mini': { run: (a) => a.toggleMiniPlayer() },
  'player.frameNext': { run: (a) => a.frameStep(1) },
  'player.framePrev': { run: (a) => a.frameStep(-1) },
  'player.seekBack10': { run: (a) => a.seekBy(-10), repeat: true },
  'player.seekFwd10': { run: (a) => a.seekBy(10), repeat: true },
  'player.seekBack5': { run: (a) => a.seekBy(-5), repeat: true },
  'player.seekFwd5': { run: (a) => a.seekBy(5), repeat: true },
  'player.seekBack30': { run: (a) => a.seekBy(-30), repeat: true },
  'player.seekFwd30': { run: (a) => a.seekBy(30), repeat: true },
  'player.volUp': { run: (a) => a.volumeBy(0.05), repeat: true },
  'player.volDown': { run: (a) => a.volumeBy(-0.05), repeat: true },
  'player.nextEpisode': { run: (a) => a.nextEpisode() },
  'player.prevEpisode': { run: (a) => a.previousEpisode() },
};

/**
 * Keyboard shortcuts of the player; which key runs what comes from `lib/shortcuts.ts` (the user's
 * own keys included). They stand down while Ctrl, Alt or Meta is held, while focus is in a text
 * field and while any dialog, drawer or menu is open. Enter, Esc and 0-9 are fixed.
 */
export function usePlayerShortcuts(actions: PlayerShortcutActions) {
  const actionsRef = useRef(actions);
  actionsRef.current = actions;

  useEffect(() => {
    // The key of the Space-style action is pressed since, its hold timer, and whether it plays fast right now.
    let spaceDownAt: number | null = null;
    let heldKey = '';
    let heldCode = '';
    let holdTimer: number | null = null;
    let holding = false;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
      if (isTextEntry(e.target) || anyDialogOpen()) return;

      const a = actionsRef.current;
      let handled = true;

      if (e.key === 'Enter') {
        handled = !isActivatable(e.target) && a.confirmSkip();
      } else if (e.key === 'Escape') {
        // Cancels a skip countdown; otherwise useFullscreen's own listener leaves fullscreen, and
        // with neither the player leaves for the anime page.
        if (!a.cancelSkip()) {
          if (getFullscreenElement()) handled = false;
          else if (!e.repeat) a.leave();
        }
      } else {
        const id = lookupAction(PLAYER_ACTIONS, e, activeOverrides())?.id;
        if (id === 'player.holdPlay') {
          // A tap toggles play when it is let go; held longer, it plays fast (see keyup).
          if (isActivatable(e.target)) handled = false;
          else if (!e.repeat && spaceDownAt === null) {
            spaceDownAt = Date.now();
            heldKey = e.key.toLowerCase();
            heldCode = e.code;
            holdTimer = window.setTimeout(() => {
              holding = true;
              actionsRef.current.holdStart();
            }, HOLD_MS);
          }
        } else if (id !== undefined && (!e.repeat || RUN[id]?.repeat)) {
          RUN[id].run(a);
        } else if (id === undefined) {
          const fraction = keyJumpFraction(e);
          if (fraction === null) handled = false;
          else a.jumpTo(fraction);
        }
      }

      if (handled) e.preventDefault();
    };

    const endSpace = (toggle: boolean) => {
      if (holdTimer !== null) window.clearTimeout(holdTimer);
      holdTimer = null;
      const wasHolding = holding;
      const pressed = spaceDownAt !== null;
      spaceDownAt = null;
      holding = false;
      if (wasHolding) actionsRef.current.holdEnd();
      else if (pressed && toggle) actionsRef.current.togglePlay();
    };
    const onKeyUp = (e: KeyboardEvent) => {
      // Shift or Caps Lock can change what the key reports on release; the key's place does not change.
      if (spaceDownAt === null || !releasesHeldKey(e, { key: heldKey, code: heldCode })) return;
      e.preventDefault();
      endSpace(true);
    };
    // Focus leaving the window while Space is held must not leave the speed up.
    const onBlur = () => endSpace(false);

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', onBlur);
    return () => {
      endSpace(false);
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', onBlur);
    };
  }, []);
}
