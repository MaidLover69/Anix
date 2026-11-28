/** Seeks in the same direction this close together (the pill's own time on screen) show one pill with their sum. */
export const SEEK_STACK_MS = 700;

export interface SeekStack {
  /** Signed seconds added up so far. */
  total: number;
  /** When the last seek was made (ms). */
  at: number;
}

/** The running sum after another seek of `delta` seconds. */
export function stackSeek(previous: SeekStack | null, delta: number, now: number): SeekStack {
  const continues =
    previous !== null && now - previous.at < SEEK_STACK_MS && Math.sign(previous.total) === Math.sign(delta);
  return { total: continues ? previous.total + delta : delta, at: now };
}
