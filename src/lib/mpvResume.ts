/** Where the next stream starts after one failed: where the failed one had got to, else the saved start. */
export function startAfterFailure(startAt: number, failedAt: number): number {
  return Number.isFinite(failedAt) && failedAt > 0 ? failedAt : startAt;
}
