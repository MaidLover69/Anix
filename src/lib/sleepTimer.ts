/** The sleep timer: pause after some minutes, or at the end of this episode. Free of React. */

export const SLEEP_MINUTES = [15, 30, 45, 60] as const;

export type SleepTimer = { kind: 'minutes'; endsAt: number } | { kind: 'episode' } | null;

export function startSleepMinutes(minutes: number, now: number): SleepTimer {
  return { kind: 'minutes', endsAt: now + minutes * 60_000 };
}

/** Milliseconds left of a minutes timer; null for the others. */
export function sleepLeftMs(timer: SleepTimer, now: number): number | null {
  return timer?.kind === 'minutes' ? Math.max(0, timer.endsAt - now) : null;
}

/** A minutes timer has run out. The end-of-episode one fires at the boundary instead. */
export function sleepDue(timer: SleepTimer, now: number): boolean {
  return sleepLeftMs(timer, now) === 0;
}

/** `m:ss`, rounded up so the chip never shows 0:00 while time is left. */
export function formatSleepLeft(ms: number): string {
  const seconds = Math.ceil(Math.max(0, ms) / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}
