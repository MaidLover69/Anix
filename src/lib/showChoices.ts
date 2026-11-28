/**
 * What the viewer chose for one show: the audio track, the subtitle track and the subtitle
 * delay. Tracks are kept by name (a track's number changes between episodes and servers), and
 * apply only when the next episode has a track of that name. Speed is not kept.
 * `normalize` is `normalizeLanguage`, passed in to keep this file free of the translation tables.
 */

export interface ShowChoices {
  /** The audio track's label. */
  audio?: string;
  /** The subtitle track's label, or `Off` (see `SUBTITLES_OFF_CHOICE`). */
  subtitle?: string;
  delayMs?: number;
}

export type ShowChoiceMap = Record<string, ShowChoices>;

/** The shows kept; the one least recently changed makes room. */
export const MAX_SHOW_CHOICES = 200;
export const MAX_CHOICE_LABEL = 80;
/** The subtitle delay's range, milliseconds (the panel's slider). */
const DELAY_LIMIT_MS = 5000;
/** Stored for "subtitles were turned off" (labels are never this short). */
export const SUBTITLES_OFF_CHOICE = '\u0000off';

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** The id of the option named `saved` (exactly, else in the same language), or null. */
export function matchOption(
  options: { id: string; label: string }[],
  saved: string | undefined,
  normalize: (label: string) => string | null
): string | null {
  if (!saved || !saved.trim()) return null;
  const exact = options.find((o) => same(o.label, saved));
  if (exact) return exact.id;
  const wanted = normalize(saved);
  return wanted ? (options.find((o) => normalize(o.label) === wanted)?.id ?? null) : null;
}

/** Not a bare number: an object lists number-like keys in number order, which would hide which show is oldest. */
const keyOf = (anilistId: number) => `show-${anilistId}`;

export function choicesFor(map: ShowChoiceMap | undefined, anilistId: number): ShowChoices {
  return map?.[keyOf(anilistId)] ?? {};
}

/** The map with `patch` merged into this show's choices (the show moves to the newest place). */
export function withChoice(map: ShowChoiceMap | undefined, anilistId: number, patch: ShowChoices): ShowChoiceMap {
  if (!Number.isInteger(anilistId)) return map ?? {};
  const key = keyOf(anilistId);
  const { [key]: old, ...rest } = map ?? {};
  const merged: ShowChoices = { ...old, ...patch };
  const clean: ShowChoices = {};
  if (merged.audio) clean.audio = merged.audio.slice(0, MAX_CHOICE_LABEL);
  if (merged.subtitle) clean.subtitle = merged.subtitle.slice(0, MAX_CHOICE_LABEL);
  if (merged.delayMs !== undefined && Number.isFinite(merged.delayMs) && merged.delayMs !== 0) {
    clean.delayMs = Math.max(-DELAY_LIMIT_MS, Math.min(DELAY_LIMIT_MS, Math.round(merged.delayMs)));
  }
  if (Object.keys(clean).length === 0) return rest;
  const entries = Object.entries({ ...rest, [key]: clean });
  return Object.fromEntries(entries.slice(Math.max(0, entries.length - MAX_SHOW_CHOICES)));
}

export function forgetChoices(map: ShowChoiceMap | undefined, anilistId: number): ShowChoiceMap {
  const key = keyOf(anilistId);
  if (!map || !(key in map)) return map ?? {};
  const { [key]: _gone, ...rest } = map;
  return rest;
}
