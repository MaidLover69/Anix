/** The loudest the volume goes: 130 % (mpv's own limit in `embedded_mpv::plan`). */
export const MAX_LEVEL = 1.3;
/** From here on the picture of the slider shows the extra part in a warning colour. */
export const BOOST_FROM = 1;

/** The volume level, 0 to 1.3; anything else becomes full volume. */
export function clampLevel(level: number): number {
  return Number.isFinite(level) ? Math.min(MAX_LEVEL, Math.max(0, level)) : 1;
}

/** One key or wheel step, rounded to whole percents. */
export function stepLevel(level: number, delta: number): number {
  return clampLevel(Math.round((level + delta) * 100) / 100);
}

/** What a `<video>` element takes (it throws above 1). */
export function elementVolume(level: number): number {
  return Math.min(1, level);
}

/** The Web Audio gain that carries the part above 100 %. */
export function extraGain(level: number): number {
  return Math.max(1, level);
}

/**
 * The level after the element reported `volume`. An element tops out at 1, so at 1 the level
 * keeps what it was above 100 %.
 */
export function levelFromElement(volume: number, level: number): number {
  return volume < 1 ? volume : Math.max(1, level);
}
