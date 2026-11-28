/** "Rewind shows subtitles": a short jump back turns them on for a few seconds. */

export const REWIND_SUBS_MS = 10_000;

/** The subtitle to show: the one used last, else the one the language settings want; null for none. */
export function rewindTarget(last: string | null, fallback: string | null, optionIds: string[]): string | null {
  for (const id of [last, fallback]) if (id && optionIds.includes(id)) return id;
  return null;
}

/** Turn the subtitles off again only if the rewind's own track is still the one showing. */
export function rewindOffDue(switchedOn: string, selectedNow: string): boolean {
  return switchedOn === selectedNow;
}
