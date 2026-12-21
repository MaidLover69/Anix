import React, { useEffect, useRef, useState } from 'react';

/** How long the preview stays after a key press moves the bar. */
const KEY_PREVIEW_MS = 1200;

interface SliderProps {
  value: number;
  min?: number;
  max: number;
  /** Values snap to multiples of this when set. */
  step?: number;
  /** Change per arrow key press; defaults to `step` or 1% of the range. */
  keyStep?: number;
  /** Shown as a lighter fill behind the value (same unit as `value`). */
  buffered?: number;
  /** Tinted spans behind the fill (same unit as `value`), e.g. an opening. */
  ranges?: { start: number; end: number }[];
  /** Values from here up are drawn in the warning colour (the volume past 100 %). */
  warnFrom?: number;
  /** Thin marks at these values (chapter starts). */
  ticks?: number[];
  /** Shown above the pointer while it hovers or drags; not read by screen readers (use `valueText`). */
  hoverLabel?: (value: number) => React.ReactNode;
  /** Accessible name. */
  label: string;
  valueText?: string;
  /** Called continuously while dragging and on every key press. */
  onChange: (value: number) => void;
  /** Called once when a drag ends or a key press is done. */
  onCommit?: (value: number) => void;
  disabled?: boolean;
  className?: string;
}

/**
 * A slider with a fixed-height track, an accent fill and a thumb that grows through a
 * transform, so hovering never moves the layout. A mouse press does not take focus, which
 * keeps the arrow keys with the player shortcuts.
 */
export const Slider: React.FC<SliderProps> = ({
  value,
  min = 0,
  max,
  step,
  keyStep,
  buffered,
  ranges,
  warnFrom,
  ticks,
  hoverLabel,
  label,
  valueText,
  onChange,
  onCommit,
  disabled = false,
  className = '',
}) => {
  const trackRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const lastValueRef = useRef(value);
  const [dragging, setDragging] = useState(false);
  // Value under a mouse pointer that is not pressed; null when it is away.
  const [hover, setHover] = useState<number | null>(null);
  const keyTimerRef = useRef<number>();
  useEffect(() => () => window.clearTimeout(keyTimerRef.current), []);

  const span = max - min;
  const usable = !disabled && span > 0;
  const clamp = (v: number) => Math.min(max, Math.max(min, v));
  const snap = (v: number) => (step ? min + Math.round((v - min) / step) * step : v);
  const fraction = (v: number) => (span > 0 ? (clamp(v) - min) / span : 0);

  const valueAt = (clientX: number) => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return clamp(value);
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return clamp(snap(min + ratio * span));
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!usable || e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    draggingRef.current = true;
    setDragging(true);
    lastValueRef.current = valueAt(e.clientX);
    onChange(lastValueRef.current);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (hoverLabel && usable && e.pointerType !== 'touch') setHover(valueAt(e.clientX));
    if (!draggingRef.current) return;
    lastValueRef.current = valueAt(e.clientX);
    onChange(lastValueRef.current);
  };

  const endDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    draggingRef.current = false;
    setDragging(false);
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    onCommit?.(lastValueRef.current);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!usable || e.ctrlKey || e.metaKey || e.altKey) return;
    const delta = keyStep ?? step ?? span / 100;
    let next: number;
    switch (e.key) {
      case 'ArrowRight':
      case 'ArrowUp':
        next = value + delta;
        break;
      case 'ArrowLeft':
      case 'ArrowDown':
        next = value - delta;
        break;
      case 'Home':
        next = min;
        break;
      case 'End':
        next = max;
        break;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
    next = clamp(snap(next));
    onChange(next);
    onCommit?.(next);
    if (hoverLabel) {
      // The preview follows the key press for a moment, like a pointer would.
      setHover(next);
      window.clearTimeout(keyTimerRef.current);
      keyTimerRef.current = window.setTimeout(() => setHover(null), KEY_PREVIEW_MS);
    }
  };

  const filled = `${fraction(value) * 100}%`;

  return (
    <div
      role="slider"
      tabIndex={usable ? 0 : -1}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={clamp(value)}
      aria-valuetext={valueText}
      aria-disabled={!usable}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      onPointerLeave={() => setHover(null)}
      onKeyDown={handleKeyDown}
      onBlur={() => setHover(null)}
      className={`group/slider relative flex h-4 items-center touch-none rounded-sm ${
        usable ? 'cursor-pointer' : 'opacity-50'
      } ${className}`}
    >
      <div ref={trackRef} className="relative h-1 w-full rounded-full bg-white/20">
        {buffered !== undefined && (
          <div
            className="absolute inset-y-0 left-0 rounded-full bg-white/25"
            style={{ width: `${fraction(buffered) * 100}%` }}
          />
        )}
        <div className="absolute inset-y-0 left-0 rounded-full bg-accent-500" style={{ width: filled }} />
        {warnFrom !== undefined && value > warnFrom && (
          <div
            aria-hidden="true"
            className="absolute inset-y-0 rounded-full bg-state-warning"
            style={{ left: `${fraction(warnFrom) * 100}%`, width: `${(fraction(value) - fraction(warnFrom)) * 100}%` }}
          />
        )}
        {ticks?.map((tick) => (
          <div
            key={tick}
            aria-hidden="true"
            className="absolute -inset-y-px w-0.5 -ml-px bg-black/60"
            style={{ left: `${fraction(tick) * 100}%` }}
          />
        ))}
        {ranges?.map((range) => (
          <div
            key={`${range.start}-${range.end}`}
            aria-hidden="true"
            className="absolute -inset-y-px bg-state-warning/60"
            style={{ left: `${fraction(range.start) * 100}%`, width: `${(fraction(range.end) - fraction(range.start)) * 100}%` }}
          />
        ))}
        <div
          data-slider-thumb=""
          className={`absolute top-1/2 -ml-1.5 -mt-1.5 h-3 w-3 rounded-full bg-white shadow transition-transform duration-100 group-hover/slider:scale-125 group-focus-visible/slider:scale-125 ${
            dragging ? 'scale-125' : 'scale-75'
          }`}
          style={{ left: filled }}
        />
        {hoverLabel && hover !== null && (
          <div
            aria-hidden="true"
            // Slides from left-aligned at the start to right-aligned at the end, so it never leaves the bar.
            className="pointer-events-none absolute bottom-full mb-3 whitespace-nowrap rounded-md bg-black/80 px-2 py-1 text-center text-xs tabular-nums text-white"
            style={{ left: `${fraction(hover) * 100}%`, transform: `translateX(-${fraction(hover) * 100}%)` }}
          >
            {hoverLabel(hover)}
          </div>
        )}
      </div>
    </div>
  );
};
