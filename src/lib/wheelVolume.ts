/** Wheel distance (px) that makes one volume step. */
export const WHEEL_STEP = 50;
/** A partial sum older than this is dropped. */
export const WHEEL_IDLE_MS = 250;
const LINE_PX = 40;
const PAGE_PX = 800;

export interface WheelState {
  sum: number;
  at: number;
}

/**
 * Adds one wheel event to the running sum. Wayland touchpads send many tiny deltas, so the
 * volume only moves once they add up to a step. `steps` is positive for volume up (wheel up).
 */
export function wheelSteps(
  state: WheelState,
  deltaY: number,
  deltaMode: number,
  now: number
): { state: WheelState; steps: number } {
  const delta = deltaY * (deltaMode === 1 ? LINE_PX : deltaMode === 2 ? PAGE_PX : 1);
  const fresh = now - state.at > WHEEL_IDLE_MS || Math.sign(state.sum) !== Math.sign(delta);
  const sum = (fresh ? 0 : state.sum) + delta;
  const whole = Math.trunc(sum / WHEEL_STEP);
  return { state: { sum: sum - whole * WHEEL_STEP, at: now }, steps: 0 - whole };
}
