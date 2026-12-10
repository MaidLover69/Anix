/** What each skippable part does: nothing, a button, or a jump by itself. Free of React. */

export type SkipKind = 'intro' | 'outro' | 'recap';
export type SkipMode = 'off' | 'button' | 'auto';
export const SKIP_MODES: SkipMode[] = ['off', 'button', 'auto'];
export const SKIP_KINDS: SkipKind[] = ['intro', 'outro', 'recap'];

/**
 * The mode of each part: the one chosen in the player when there is one, otherwise what the
 * old on/off switches said (on is automatic, off is the button). Recap starts as a button.
 */
export function resolveSkipModes(
  stored: Partial<Record<SkipKind, unknown>> | undefined,
  legacy: { intro: boolean; outro: boolean }
): Record<SkipKind, SkipMode> {
  const pick = (kind: SkipKind, fallback: SkipMode): SkipMode => {
    const value = stored?.[kind];
    return SKIP_MODES.find((mode) => mode === value) ?? fallback;
  };
  return {
    intro: pick('intro', legacy.intro ? 'auto' : 'button'),
    outro: pick('outro', legacy.outro ? 'auto' : 'button'),
    recap: pick('recap', 'button'),
  };
}

/** The jump offered when no skip times are known, and the range a show may set it to. */
export const FALLBACK_DEFAULT_SECONDS = 85;
export const FALLBACK_MIN_SECONDS = 60;
export const FALLBACK_MAX_SECONDS = 120;
export const FALLBACK_STEP_SECONDS = 5;
/** Shows that keep their own length; the longest unused ones make room. */
const MAX_FALLBACK_SHOWS = 200;

export function clampFallbackSeconds(value: unknown): number {
  const n = Number(value);
  if (typeof value === 'boolean' || value === null || value === '' || !Number.isFinite(n)) return FALLBACK_DEFAULT_SECONDS;
  const stepped = Math.round(n / FALLBACK_STEP_SECONDS) * FALLBACK_STEP_SECONDS;
  return Math.min(FALLBACK_MAX_SECONDS, Math.max(FALLBACK_MIN_SECONDS, stepped));
}

export function fallbackSecondsFor(map: Record<string, number> | undefined, anilistId: number): number {
  return clampFallbackSeconds(map?.[String(anilistId)]);
}

/** The map with this show's length set; the default is not stored. Keys are numeric ids, so no
 *  insertion order survives: when full, the lowest ids of the other shows make room. */
export function withFallbackSeconds(
  map: Record<string, number> | undefined,
  anilistId: number,
  seconds: number
): Record<string, number> {
  const key = String(anilistId);
  const { [key]: _old, ...rest } = map ?? {};
  const value = clampFallbackSeconds(seconds);
  if (value === FALLBACK_DEFAULT_SECONDS) return rest;
  const others = Object.entries(rest);
  const kept = others.slice(Math.max(0, others.length - (MAX_FALLBACK_SHOWS - 1)));
  return { ...Object.fromEntries(kept), [key]: value };
}
