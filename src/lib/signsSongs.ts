/**
 * "Signs & Songs" tracks only translate on-screen text and lyrics. They are never picked
 * automatically (the viewer can still choose one by hand). The words below are the labels
 * fansub releases use: signs, songs, S&S, forced, karaoke, lyrics and OP/ED, written together
 * ("SignsSongs") too, and the usual words in Russian, Spanish, Portuguese, French and German.
 * `normalize` turns a label into a language code (`normalizeLanguage`); it is passed in so
 * this file stays free of the translation tables.
 */
const SIGNS_SONGS =
  /(^|[^\p{L}])(signs?|songs?|forced|karaoke|lyrics?|s\s*&\s*s|op\s*\/\s*ed|signs?(?:and)?songs?|надписи|песни|carteles|letreros|letreiros|panneaux|schilder)(?![\p{L}])/iu;

type Normalize = (label: string | null | undefined) => string | null;

export function isSignsAndSongs(label: string | null | undefined): boolean {
  return !!label && SIGNS_SONGS.test(label);
}

interface ListedSubtitle {
  language: string;
  is_default?: boolean | null;
}

/**
 * Index of the file to show first: the first one in the most wanted language, else the
 * provider's default, else the first; Signs & Songs files never count. -1 when none is left.
 */
export function defaultSubtitleIndex(subtitles: ListedSubtitle[], wanted: string[], normalize: Normalize): number {
  const usable = subtitles.map((sub, index) => ({ sub, index })).filter(({ sub }) => !isSignsAndSongs(sub.language));
  if (usable.length === 0) return -1;
  for (const code of wanted) {
    const found = usable.find(({ sub }) => normalize(sub.language) === code);
    if (found) return found.index;
  }
  return (usable.find(({ sub }) => sub.is_default) ?? usable[0]).index;
}

interface ListedTrack {
  id: number | null;
  type: string | null;
  lang: string | null;
  title: string | null;
  selected: boolean;
  external_filename?: string | null;
}

/**
 * When mpv shows a Signs & Songs track of the video file and a full one exists, the id of the
 * full one to switch to (the wanted languages in order, else the first); null to leave it.
 */
export function avoidSignsSongs(tracks: ListedTrack[], wanted: string[], normalize: Normalize): number | null {
  const own = tracks.filter((t): t is ListedTrack & { id: number } => t.type === 'sub' && t.id !== null && !t.external_filename);
  const label = (t: ListedTrack) => [t.title, t.lang].filter(Boolean).join(' ');
  const shown = own.find((t) => t.selected);
  if (!shown || !isSignsAndSongs(label(shown))) return null;
  const full = own.filter((t) => !isSignsAndSongs(label(t)));
  for (const code of wanted) {
    const match = full.find((t) => normalize(t.lang) === code || normalize(t.title) === code);
    if (match) return match.id;
  }
  return full[0]?.id ?? null;
}
