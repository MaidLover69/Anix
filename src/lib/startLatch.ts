/**
 * What an engine starts a stream with (saved position, audio language, ...) is read when loading
 * first begins, not when the hook was mounted: the saved position is read from the database after
 * the first render. `current` is replaced until `enabled` is first true, then kept for the
 * retries that follow.
 */
export interface StartLatch<T> {
  value: T;
  latched: boolean;
}

export function latchStart<T>(previous: StartLatch<T> | null, current: T, enabled: boolean): StartLatch<T> {
  if (previous?.latched) return previous;
  return { value: current, latched: enabled };
}
