/** `[episode, positionMs, durationMs]` rows of one anime's watch history. */
export type ProgressRow = [number, number, number];

/** How far into an episode the history says you are, 0 to 1 (0 when unknown). */
export function progressFor(rows: ProgressRow[] | undefined, episode: number): number {
  const row = rows?.find(([n]) => Math.abs(n - episode) < 0.01);
  if (!row || !(row[2] > 0)) return 0;
  return Math.min(1, Math.max(0, row[1] / row[2]));
}
