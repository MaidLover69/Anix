/** Jumping between subtitle lines and syncing them to what is heard (web player; mpv does it itself). */

/** The most the subtitle delay may reach, milliseconds (the same as the panel's range). */
export const LINE_SYNC_LIMIT_MS = 5000;
/** A press this soon after a line began goes back to the line before it. */
const SAME_LINE_S = 1;

/** Start times in time order, without repeats or junk. */
export function linesFrom(starts: number[]): number[] {
  return [...new Set(starts.filter((s) => Number.isFinite(s) && s >= 0))].sort((a, b) => a - b);
}

/** The first line that begins after `time`. */
export function nextLineStart(starts: number[], time: number): number | null {
  return starts.find((s) => s > time) ?? null;
}

/** The line showing at `time`, or the last one that began before it. */
export function lastLineStart(starts: number[], time: number): number | null {
  let found: number | null = null;
  for (const s of starts) if (s <= time) found = s;
  return found;
}

/** Where "previous line" goes: the line before the one that just began. */
export function previousLineStart(starts: number[], time: number): number | null {
  let found: number | null = null;
  for (const s of starts) if (s < time - SAME_LINE_S) found = s;
  return found;
}

/** The delay that makes a line shown from `lineStart` (delay included) begin at `time`. */
export function syncedDelayMs(delayMs: number, lineStart: number, time: number): number {
  const next = Math.round(delayMs + (time - lineStart) * 1000);
  return Math.max(-LINE_SYNC_LIMIT_MS, Math.min(LINE_SYNC_LIMIT_MS, next));
}
