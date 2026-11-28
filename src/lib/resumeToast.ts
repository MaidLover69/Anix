/** Saved positions below this are not a resume (the engine does not seek to them either). */
const MIN_RESUME_SECONDS = 5;
/** How far the playhead may be from the saved position and still count as resumed from it. */
const RESUME_TOLERANCE_SECONDS = 10;

/** True when playback really started from a saved position, so "Start over" makes sense. */
export function showResumeToast(savedSeconds: number, currentSeconds: number): boolean {
  return savedSeconds >= MIN_RESUME_SECONDS && Math.abs(currentSeconds - savedSeconds) <= RESUME_TOLERANCE_SECONDS;
}
