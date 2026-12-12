/**
 * The player's track menus (subtitles, second subtitle, audio): how a track is named and which
 * tracks show before "+N more". No imports (node tests load it); the language tables come in
 * as functions, as in `signsSongs.ts`.
 */

/** A label to an ISO 639-1 code, or null. */
type ToCode = (label: string | null | undefined) => string | null;

export interface TrackFacts {
  /** A language tag ("en", "pt-BR", "jpn") or, from extensions, a language's name ("Español"). */
  lang?: string | null;
  /** The track's own title ("Signs & Songs"), when it has one. */
  title?: string | null;
  /** What the track is called without these rules; shown when the language is not known. */
  label: string;
}

/** Codes that name no language: undetermined, several, none, uncoded. */
const NO_LANGUAGE = new Set(['und', 'mul', 'zxx', 'mis']);
const TAG = /^([a-z]{2,3})((?:-[a-z0-9]{2,8})*)$/i;

let cached: { locale: string; names: Intl.DisplayNames | null } | null = null;

function displayNames(locale: string): Intl.DisplayNames | null {
  if (cached?.locale !== locale) {
    let names: Intl.DisplayNames | null = null;
    try {
      // `standard` gives "Portuguese (Brazil)" rather than "Brazilian Portuguese".
      names = new Intl.DisplayNames([locale], { type: 'language', fallback: 'none', languageDisplay: 'standard' });
    } catch {
      // Without Intl.DisplayNames tracks keep their own labels.
    }
    cached = { locale, names };
  }
  return cached.names;
}

/**
 * The name of a language tag in `locale` ("jpn" → "Japanese", "pt_BR" → "Portuguese (Brazil)"),
 * or null for undetermined and unknown codes. ISO 639-2 codes Intl does not take are mapped
 * to 639-1 through `exact` (the app's language table).
 */
export function tagName(raw: string, locale: string, exact: ToCode): string | null {
  const match = TAG.exec(raw.trim().replace(/_/g, '-'));
  if (!match) return null;
  const primary = match[1].toLowerCase();
  if (NO_LANGUAGE.has(primary)) return null;
  const names = displayNames(locale);
  if (!names) return null;
  const mapped = primary.length === 3 ? exact(primary) : null;
  for (const tag of [primary + match[2], ...(mapped ? [mapped + match[2]] : [])]) {
    let name: string | undefined;
    try {
      name = names.of(tag);
    } catch {
      // A malformed region or script: try the next form.
    }
    if (name && name.toLowerCase() !== tag.toLowerCase()) {
      return name.charAt(0).toLocaleUpperCase(locale) + name.slice(1);
    }
  }
  return null;
}

/**
 * How a track reads in a menu: the language's name in the app language, then the track's own
 * title when it says more ("English — Signs & Songs"). A track whose language is not known
 * keeps its label. `exact` matches a whole label against the language table (no guessing
 * from parts, so "English [CC]" stays as it is).
 */
export function trackName(track: TrackFacts, locale: string, exact: ToCode): string {
  const lang = track.lang?.trim() ?? '';
  const title = track.title?.trim() ?? '';
  if (!lang) return track.label;
  // A tag, or an extension's label that is only a language's name ("Español").
  const byName = TAG.test(lang) ? null : exact(lang);
  const name = tagName(byName ?? lang, locale, exact);
  if (!name) return track.label;
  const code = byName ?? exact(lang.split(/[-_]/)[0]);
  const same =
    !title ||
    title.toLowerCase() === name.toLowerCase() ||
    title.toLowerCase() === lang.toLowerCase() ||
    (code !== null && exact(title) === code);
  return same ? name : `${name} — ${title}`;
}

export interface TrackSplit<T> {
  /** The wanted languages' tracks in rank order, then the selected one if it is not among them. */
  shown: T[];
  /** Everything else, in the stream's order, behind "+N more". */
  more: T[];
}

/**
 * Which tracks a menu shows at first. `codeOf` gives a track's ISO 639-1 code (or null).
 * When no track is in a wanted language, all are shown (a menu is never empty).
 */
export function splitTracks<T extends { id: string | number }>(
  tracks: T[],
  wanted: string[],
  selectedId: string | number,
  codeOf: (track: T) => string | null
): TrackSplit<T> {
  const codes = tracks.map(codeOf);
  const ranked = wanted.flatMap((code) => tracks.filter((_, i) => codes[i] === code));
  if (ranked.length === 0) return { shown: tracks, more: [] };
  const shown = [...ranked, ...tracks.filter((t) => t.id === selectedId && !ranked.includes(t))];
  return { shown, more: tracks.filter((t) => !shown.includes(t)) };
}

/** "720p" for the one quality a stream offers, or null when its height is not known. */
export function onlyQuality(height: number | null | undefined): string | null {
  return typeof height === 'number' && Number.isFinite(height) && height > 0 ? `${Math.round(height)}p` : null;
}
