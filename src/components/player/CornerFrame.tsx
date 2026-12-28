import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import clsx from 'clsx';
import { create } from 'zustand';
import { ArrowRightLeft, Maximize2, Pause, Play, X } from 'lucide-react';
import { hasOpenModal } from '../ui/Modal';
import { prefersLessMotion } from '../../lib/motion';
import {
  clampBox, cornerBox, nextCorner, snapCorner, START_CORNER,
  type Area, type Box, type Corner,
} from '../../lib/corner';
import { t } from '../../i18n';

/*
 * Corner player frame (#12). The player (web or embedded mpv) is rendered as `children` and fills
 * the inner box, which is the video area.
 *
 * mpv contract (whoever mounts this, i.e. PlayerHost):
 *  - Render <CornerFrame> OUTSIDE the `.ui-app` element (a sibling after it): the page is masked
 *    with a hole where the video box is, and a child of `.ui-app` would be masked too.
 *  - While embedded mpv has media, `html.mpv-video` is set (useEmbeddedMpv does it). This component
 *    adds `html.mpv-corner` and the variables --corner-x/-y/-w/-h (px) while mounted; the CSS in
 *    theme/global.css then makes the page opaque except for that box. Nothing else to set.
 *  - The player inside reports `[data-player-root]`'s rect through `set_video_rect` (its existing
 *    ResizeObserver path) so mpv draws exactly in the box.
 *  - A modal over the corner sets `html[data-corner-covered]`: the hole closes and the page hides mpv.
 *  - Subtitles: pass `subtitleSizeFor(size, true)` (lib/corner.ts) to cuePixels and to set_sub_scale.
 */

interface CornerState { corner: Corner; setCorner: (corner: Corner) => void }
/** Kept for the session only (no settings write per drag). */
export const useCornerStore = create<CornerState>((set) => ({
  corner: START_CORNER,
  setCorner: (corner) => set({ corner }),
}));

export interface CornerFrameProps {
  children: React.ReactNode;
  playing: boolean;
  title: string;
  onTogglePlay(): void;
  onClose(): void;
  onExpand(): void;
}

const FALLBACK_TOP = 32;

/** The page content box (clear of the title bar and the sidebar). */
function pageArea(): Area {
  const main = document.querySelector('main');
  const r = main?.getBoundingClientRect();
  if (r && r.width > 0) return { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
  return { left: 0, top: FALLBACK_TOP, right: window.innerWidth, bottom: window.innerHeight };
}

const buttonClass =
  'flex h-8 w-8 cursor-pointer items-center justify-center rounded-md text-text-primary hover:bg-bg-input ' +
  'focus-visible:ring-2 focus-visible:ring-accent-500';

export const CornerFrame: React.FC<CornerFrameProps> = ({ children, playing, title, onTogglePlay, onClose, onExpand }) => {
  const corner = useCornerStore((s) => s.corner);
  const setCorner = useCornerStore((s) => s.setCorner);
  const rootRef = useRef<HTMLDivElement>(null);
  /** The page element that had focus before focus moved into the frame; Escape returns there. */
  const returnTo = useRef<HTMLElement | null>(null);
  const drag = useRef<{ dx: number; dy: number; moved: boolean } | null>(null);
  const [layoutTick, setLayoutTick] = useState(0);
  const [dragBox, setDragBox] = useState<Box | null>(null);
  const [covered, setCovered] = useState(false);

  const rtl = document.documentElement.dir === 'rtl';
  // layoutTick makes this recompute when the window or the content area resizes.
  const area = pageArea();
  const box = dragBox ?? cornerBox(corner, area, window.innerWidth, rtl);
  void layoutTick;

  useEffect(() => {
    const bump = () => setLayoutTick((n) => n + 1);
    window.addEventListener('resize', bump);
    const main = document.querySelector('main');
    const observer = main ? new ResizeObserver(bump) : null;
    if (main) observer?.observe(main);
    return () => {
      window.removeEventListener('resize', bump);
      observer?.disconnect();
    };
  }, []);

  // The page hole for embedded mpv (see the contract above).
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.classList.add('mpv-corner');
    return () => {
      root.classList.remove('mpv-corner');
      for (const name of ['x', 'y', 'w', 'h']) root.style.removeProperty(`--corner-${name}`);
      root.removeAttribute('data-corner-covered');
    };
  }, []);
  useLayoutEffect(() => {
    const style = document.documentElement.style;
    style.setProperty('--corner-x', `${box.x}px`);
    style.setProperty('--corner-y', `${box.y}px`);
    style.setProperty('--corner-w', `${box.width}px`);
    style.setProperty('--corner-h', `${box.height}px`);
  }, [box.x, box.y, box.width, box.height]);

  // A modal (or any dialog) over the corner closes the hole so mpv's picture is hidden.
  useEffect(() => {
    let frame = 0;
    const check = () => {
      frame = 0;
      setCovered(hasOpenModal() || document.querySelector('[role="dialog"]') !== null);
    };
    const observer = new MutationObserver(() => {
      if (!frame) frame = requestAnimationFrame(check);
    });
    observer.observe(document.body, { childList: true, subtree: true });
    check();
    return () => {
      observer.disconnect();
      if (frame) cancelAnimationFrame(frame);
    };
  }, []);
  useEffect(() => {
    const root = document.documentElement;
    if (covered) root.setAttribute('data-corner-covered', '');
    else root.removeAttribute('data-corner-covered');
  }, [covered]);

  const onFocusIn = (e: React.FocusEvent) => {
    const from = e.relatedTarget;
    if (from instanceof HTMLElement && !rootRef.current?.contains(from)) returnTo.current = from;
  };
  // "Page" is the element that was focused before the frame took focus; if it is gone, `main`.
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    focusPage();
  };

  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.target as Element).closest('button')) return;
    drag.current = { dx: e.clientX - box.x, dy: e.clientY - box.y, moved: false };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    d.moved = true;
    setDragBox(clampBox({ ...box, x: e.clientX - d.dx, y: e.clientY - d.dy }, area));
  };
  const onPointerUp = (e: React.PointerEvent) => {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    if (d.moved && dragBox) {
      setCorner(snapCorner({ x: dragBox.x + dragBox.width / 2, y: dragBox.y + dragBox.height / 2 }, area, rtl));
    }
    setDragBox(null);
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
  };

  /** Close and Expand remove the focused button: hand focus back to the page (see onKeyDown). */
  const focusPage = () => {
    let target = returnTo.current;
    if (!target || !target.isConnected) {
      target = document.querySelector('main');
      if (target && !target.hasAttribute('tabindex')) target.setAttribute('tabindex', '-1');
    }
    target?.focus({ preventScroll: true });
  };
  const moveNext = useCallback(() => setCorner(nextCorner(corner)), [corner, setCorner]);
  // No glide with embedded mpv: the mask hole and mpv's rect would disagree for the 150 ms.
  const animate = !dragBox && !prefersLessMotion() && !document.documentElement.classList.contains('mpv-video');

  return (
    <div
      ref={rootRef}
      data-corner-frame=""
      role="region"
      aria-label={t('cornerFrame.label', { title })}
      onFocus={onFocusIn}
      onKeyDown={onKeyDown}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      style={{
        position: 'fixed',
        left: box.x,
        top: box.y,
        width: box.width,
        height: box.height,
        // Under a dialog: out of sight, clicks and focus, but still mounted so playback goes on.
        visibility: covered ? 'hidden' : 'visible',
        transition: animate ? 'left 150ms ease-out, top 150ms ease-out, width 150ms ease-out, height 150ms ease-out' : 'none',
      }}
      className={clsx(
        'group z-50 touch-none select-none overflow-hidden rounded-lg border border-border-strong shadow-lg',
        dragBox ? 'cursor-grabbing' : 'cursor-grab'
      )}
    >
      <div data-player-root="" className="absolute inset-0">
        {children}
      </div>
      <div className="absolute inset-x-0 top-0 flex items-center justify-between gap-1 bg-bg-deepest/80 px-1 py-1 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">
        <span className="truncate ps-1 text-xs text-text-primary">{title}</span>
        <div className="flex flex-shrink-0 items-center">
          <button type="button" className={buttonClass} aria-label={t('cornerFrame.nextCorner')} onClick={moveNext}>
            <ArrowRightLeft aria-hidden="true" className="h-4 w-4" />
          </button>
          <button type="button" className={buttonClass} aria-label={t('cornerFrame.expand')} onClick={() => { focusPage(); onExpand(); }}>
            <Maximize2 aria-hidden="true" className="h-4 w-4 rtl:-scale-x-100" />
          </button>
          <button type="button" className={buttonClass} aria-label={t('cornerFrame.close')} onClick={() => { focusPage(); onClose(); }}>
            <X aria-hidden="true" className="h-4 w-4" />
          </button>
        </div>
      </div>
      <div className="absolute inset-0 flex items-center justify-center opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 pointer-events-none">
        <button
          type="button"
          className={clsx(buttonClass, 'pointer-events-auto h-10 w-10 rounded-full bg-bg-deepest/80')}
          aria-label={playing ? t('cornerFrame.pause') : t('cornerFrame.play')}
          onClick={onTogglePlay}
        >
          {playing ? <Pause aria-hidden="true" className="h-5 w-5" /> : <Play aria-hidden="true" className="h-5 w-5" />}
        </button>
      </div>
    </div>
  );
};

export default CornerFrame;
