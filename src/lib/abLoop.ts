/** Shortest loop; a B pressed this close after A is taken as a double press and ignored. */
const MIN_LOOP_SECONDS = 0.5;

export interface AbLoop {
  a: number | null;
  b: number | null;
}

export const NO_LOOP: AbLoop = { a: null, b: null };

/** One key: set A, then set B (the loop starts), then clear. */
export function cycleAbLoop(loop: AbLoop, time: number): AbLoop {
  if (loop.a === null) return { a: time, b: null };
  if (loop.b === null) return time - loop.a >= MIN_LOOP_SECONDS ? { a: loop.a, b: time } : loop;
  return NO_LOOP;
}

/** Where to jump to when the playhead has reached B (or gone past it), else null. */
export function loopJump(loop: AbLoop, time: number): number | null {
  return loop.a !== null && loop.b !== null && time >= loop.b ? loop.a : null;
}
