/** 0-9 jump to 0-90 % of the episode. */
export function digitFraction(key: string): number | null {
  return /^[0-9]$/.test(key) ? Number(key) / 10 : null;
}

/** The jump for a key press. Shift is allowed: AZERTY needs it for the top-row digits. */
export function keyJumpFraction(e: { key: string; repeat: boolean }): number | null {
  return e.repeat ? null : digitFraction(e.key);
}

/** "+0.3", "-0.1" or "0" for a delay in milliseconds. */
export function signedSeconds(ms: number): string {
  if (ms === 0) return '0';
  return `${ms > 0 ? '+' : '-'}${Math.abs(ms / 1000).toFixed(1)}`;
}

/** `value + step` kept inside the limits, rounded to whole units. */
export function nudge(value: number, step: number, min: number, max: number): number {
  return Math.round(Math.min(max, Math.max(min, value + step)));
}
