/**
 * Which subtitle files the embedded mpv player loads. mpv downloads a file before it can show
 * it, and adding every file the extension lists (about nine on some sites) at load time made
 * starts take close to a minute. So only the shown file is added when a video opens, and the
 * others when the user picks them. Pure functions, so they can be tested without the app.
 */
import type { MpvTrack } from '../hooks/useEmbeddedMpv';

/** A subtitle entry of a local file's own track (mpv lists the file's styled track itself). */
export const isEmbeddedCopy = (sub: { embedded?: boolean | null }): boolean => !!sub.embedded;

/**
 * The default file's index in `subtitles`, ignoring embedded copies, or -1. Indices stay those of
 * the full list (`ext:N`), so the list is never filtered for callers that index into it.
 */
export function defaultIndexIgnoringEmbedded<T extends { embedded?: boolean | null }>(
  subtitles: T[],
  pick: (list: T[]) => number
): number {
  const kept = subtitles.map((_, i) => i).filter((i) => !isEmbeddedCopy(subtitles[i]));
  const found = pick(kept.map((i) => subtitles[i]));
  return found >= 0 && found < kept.length ? kept[found] : -1;
}

/** What to do with subtitles once mpv opened a file. */
export type SubtitleAtLoad =
  | { kind: 'add'; index: number }
  | { kind: 'off' }
  /** Keep what mpv shows by itself (a track inside the video file, or none). */
  | { kind: 'follow' };

/** The extension file's index of an `ext:<index>` option id, else null. */
export function providerIndex(id: string): number | null {
  const match = /^ext:(\d+)$/.exec(id);
  return match ? Number(match[1]) : null;
}

/**
 * The subtitle step at load. `wanted` is the current selection, or undefined before the first
 * file of the episode; then the default file is shown, or none for a dub.
 */
export function subtitleAtLoad(
  wanted: string | undefined,
  offId: string,
  count: number,
  defaultIndex: number,
  startOff: boolean,
  isEmbedded: (index: number) => boolean = () => false
): SubtitleAtLoad {
  if (wanted === undefined) {
    if (startOff) return { kind: 'off' };
    return defaultIndex >= 0 && defaultIndex < count ? { kind: 'add', index: defaultIndex } : { kind: 'follow' };
  }
  if (wanted === offId) return { kind: 'off' };
  const index = providerIndex(wanted);
  // A track of the file itself may have a new id in a new file, so mpv's own choice is kept.
  // An embedded copy is never added: mpv shows the file's own (styled) track.
  return index !== null && index < count && !isEmbedded(index) ? { kind: 'add', index } : { kind: 'follow' };
}

/** mpv's id of the track added from `url`, once mpv lists it. */
export function addedTrackId(tracks: MpvTrack[], url: string): number | null {
  return tracks.find((t) => t.type === 'sub' && t.id !== null && t.external_filename === url)?.id ?? null;
}

/** The video file's own subtitle tracks (added files are listed from the extension's list). */
export function fileSubtitleTracks(tracks: MpvTrack[]): MpvTrack[] {
  return tracks.filter((t) => t.type === 'sub' && t.id !== null && !t.external_filename);
}

/**
 * Whether the side file labelled `label` ("english", "spanish_(latin_america)") is exactly a
 * track already inside the video: a downloaded episode keeps its first subtitle in the file
 * (titled with the language) and as a side file, and the picker would list it twice. `_` in the
 * label reads as a space; a track's language code counts only when it is the whole label.
 */
export function duplicatesFileTrack(label: string, tracks: MpvTrack[]): boolean {
  const norm = (text: string | null) => (text ?? '').trim().toLowerCase();
  const wanted = norm(label.replace(/_/g, ' '));
  if (wanted.length < 2) return false;
  return fileSubtitleTracks(tracks).some((t) => wanted === norm(t.title) || wanted === norm(t.lang));
}

/**
 * The track mpv must switch to so it shows the user's latest choice, or undefined when it
 * already does (or the choice is not known to mpv yet). Files are added in the background, so a
 * download that finishes after the user picked something else can select itself; this undoes
 * that. `wanted` is `off`, `ext:<index>` (with `urlOf` giving its proxy URL) or `mpv:<id>`.
 */
export function subtitleCorrection(
  tracks: MpvTrack[],
  wanted: string,
  urlOf: (index: number) => string | null
): number | null | undefined {
  const shown = tracks.find((t) => t.type === 'sub' && t.selected)?.id ?? null;
  let target: number | null;
  if (wanted === 'off') target = null;
  else if (wanted.startsWith('mpv:')) target = Number(wanted.slice(4));
  else {
    const index = providerIndex(wanted);
    const url = index === null ? null : urlOf(index);
    if (url === null) return undefined;
    target = addedTrackId(tracks, url);
    // Still downloading: its own select flag shows it when it is done.
    if (target === null) return undefined;
  }
  return shown === target ? undefined : target;
}
