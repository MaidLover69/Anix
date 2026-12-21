import type { SeriesMatch } from '../hooks/useLocalLibrary';

/** Adds `found` to `current`; a late reply never un-confirms a match (no backend path does). */
export function mergeMatches(current: Record<string, SeriesMatch>, found: SeriesMatch[]): Record<string, SeriesMatch> {
  const next = { ...current };
  for (const match of found) {
    if (current[match.key]?.status === 'confirmed' && match.status !== 'confirmed') continue;
    next[match.key] = match;
  }
  return next;
}
