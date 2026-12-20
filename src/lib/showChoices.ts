/**
 * What the viewer chose for one show: the audio track, the subtitle track and the subtitle
 * delay, and the speed. Tracks are kept by name (a track's number changes between episodes and servers), and
 * apply only when the next episode has a track of that name.
 * `normalize` is `normalizeLanguage`, passed in to keep this file free of the translation tables.
 */
import { isSignsAndSongs } from './signsSongs.ts';
import { clampLevel } from './volumeBoost.ts';

export interface ShowChoices {
  /** The audio track's label. */
  audio?: string;
  /** The subtitle track's label, or `Off` (see `SUBTITLES_OFF_CHOICE`). */
  subtitle?: string;
  delayMs?: number;
  /** Playback speed (the player's own range, 0.25x to 4x). */
  speed?: number;
  /** Volume level (0 to 1.3), kept for this show only. */
  volume?: number;
  /** Subtitle text size in pixels (the panel's range), kept for this show only. */
  subtitleSize?: number;
}

export type ShowChoiceMap = Record<string, ShowChoices>;

/** The shows kept; the one least recently changed makes room. */
export const MAX_SHOW_CHOICES = 200;
export const MAX_CHOICE_LABEL = 80;
/** The subtitle delay's range, milliseconds (the panel's slider). */
const DELAY_LIMIT_MS = 5000;
const MIN_SPEED = 0.25;
const MAX_SPEED = 4;
export const MIN_SUBTITLE_SIZE = 12;
export const MAX_SUBTITLE_SIZE = 40;
/** Stored for "subtitles were turned off" (labels are never this short). */
export const SUBTITLES_OFF_CHOICE = '\u0000off';

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/**
 * The id of the option named `saved` (exactly, else in the same language), or null. The
 * language fallback skips Signs & Songs tracks unless the saved one was one.
 */
export function matchOption(
  options: { id: string; label: string }[],
  saved: string | undefined,
  normalize: (label: string) => string | null
): string | null {
  if (!saved || !saved.trim()) return null;
  const exact = options.find((o) => same(o.label, saved));
  if (exact) return exact.id;
  const wanted = normalize(saved);
  const signs = isSignsAndSongs(saved);
  return wanted ? (options.find((o) => normalize(o.label) === wanted && isSignsAndSongs(o.label) === signs)?.id ?? null) : null;
}

export type ChoiceCategory = 'sub' | 'dub';

/**
 * Sub and dub keep their own choices. Not a bare number: an object lists number-like keys in
 * number order, which would hide which show is oldest.
 */
const keyOf = (anilistId: number, category: ChoiceCategory) => `show-${anilistId}-${category}`;

export function choicesFor(map: ShowChoiceMap | undefined, anilistId: number, category: ChoiceCategory = 'sub'): ShowChoices {
  return map?.[keyOf(anilistId, category)] ?? {};
}

/** The subtitle delay a new episode starts with: the show's saved one, else none. */
export const startDelayMs = (saved: ShowChoices) => saved.delayMs ?? 0;

/** The volume and subtitle size a new episode starts with: the show's saved one, else the default `base`. */
export const startVolume = (saved: ShowChoices, base: number) => saved.volume ?? base;
export const startSubtitleSize = (saved: ShowChoices, base: number) => saved.subtitleSize ?? base;

export interface Levels {
  volume: number;
  size: number;
}
const LEVEL_EPSILON: Levels = { volume: 0.01, size: 0.5 };

/**
 * What a viewer change means. `applied` is what the player last set itself (a restore or an
 * earlier save), `live` what it shows now. A difference beyond the rounding of volume (an mpv echo
 * stays within it) is the viewer's: it is saved for the show and becomes the default `base`.
 * A guest or a player not ready never saves. Null when there is nothing to save.
 */
export function viewerChange(
  applied: Levels,
  live: Levels,
  base: Levels,
  skip: boolean
): { choice: ShowChoices; base: Levels; applied: Levels } | null {
  if (skip) return null;
  const volumeMoved = Math.abs(live.volume - applied.volume) > LEVEL_EPSILON.volume;
  const sizeMoved = Math.abs(live.size - applied.size) > LEVEL_EPSILON.size;
  if (!volumeMoved && !sizeMoved) return null;
  return {
    choice: { ...(volumeMoved ? { volume: live.volume } : {}), ...(sizeMoved ? { subtitleSize: live.size } : {}) },
    base: { volume: volumeMoved ? live.volume : base.volume, size: sizeMoved ? live.size : base.size },
    applied: { volume: volumeMoved ? live.volume : applied.volume, size: sizeMoved ? live.size : applied.size },
  };
}

/** The speed a new episode starts at: the show's saved one, else null (the default speed setting stays). */
export const startSpeed = (saved: ShowChoices) => saved.speed ?? null;

/**
 * The map with `patch` merged into this show's choices (the show moves to the newest place).
 * A dub keeps no subtitle choice: it always starts with subtitles off.
 */
export function withChoice(
  map: ShowChoiceMap | undefined,
  anilistId: number,
  patch: ShowChoices,
  category: ChoiceCategory = 'sub'
): ShowChoiceMap {
  if (!Number.isInteger(anilistId)) return map ?? {};
  const key = keyOf(anilistId, category);
  const { [key]: old, ...rest } = map ?? {};
  const merged: ShowChoices = { ...old, ...patch };
  const clean: ShowChoices = {};
  if (merged.audio) clean.audio = merged.audio.slice(0, MAX_CHOICE_LABEL);
  if (merged.subtitle && category === 'sub') clean.subtitle = merged.subtitle.slice(0, MAX_CHOICE_LABEL);
  if (merged.delayMs !== undefined && Number.isFinite(merged.delayMs) && merged.delayMs !== 0) {
    clean.delayMs = Math.max(-DELAY_LIMIT_MS, Math.min(DELAY_LIMIT_MS, Math.round(merged.delayMs)));
  }
  if (merged.speed !== undefined && Number.isFinite(merged.speed)) {
    clean.speed = Math.max(MIN_SPEED, Math.min(MAX_SPEED, merged.speed));
  }
  if (merged.volume !== undefined && Number.isFinite(merged.volume)) clean.volume = clampLevel(merged.volume);
  if (merged.subtitleSize !== undefined && Number.isFinite(merged.subtitleSize)) {
    clean.subtitleSize = Math.max(MIN_SUBTITLE_SIZE, Math.min(MAX_SUBTITLE_SIZE, Math.round(merged.subtitleSize)));
  }
  if (Object.keys(clean).length === 0) return rest;
  const entries = Object.entries({ ...rest, [key]: clean });
  return Object.fromEntries(entries.slice(Math.max(0, entries.length - MAX_SHOW_CHOICES)));
}

/** Forgets both the sub and the dub choices of the show. */
export function forgetChoices(map: ShowChoiceMap | undefined, anilistId: number): ShowChoiceMap {
  const keys = [keyOf(anilistId, 'sub'), keyOf(anilistId, 'dub')];
  if (!map || !keys.some((key) => key in map)) return map ?? {};
  return Object.fromEntries(Object.entries(map).filter(([key]) => !keys.includes(key)));
}
