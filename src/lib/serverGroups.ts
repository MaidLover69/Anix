// The player's server list grouped by subtitle kind: burned into the picture or soft (pure rules, no imports).

export type SubtitleKind = 'hard' | 'soft' | 'unknown';

/** What a server's stream was like when it played in this visit. */
export interface SeenSubtitles {
  /** The source came with subtitle files. */
  tracks: boolean;
  /** The first stream's `subtitle_variant` ("h-sub", "s-sub"), when the plugin said. */
  variant?: string | null;
}

export interface ServerKind {
  kind: SubtitleKind;
  /** Burned-in only because the stream came without subtitle files. */
  guess: boolean;
}

/** An extension manifest's optional `subtitles` field; anything but these three is unknown. */
export function manifestSubtitles(value: unknown): 'hard' | 'soft' | 'both' | null {
  return value === 'hard' || value === 'soft' || value === 'both' ? value : null;
}

/** A server's subtitle kind for `category`; null for dubs, which keep the list as it was. */
export function serverKind(category: 'sub' | 'dub', seen: SeenSubtitles | undefined, manifest: unknown): ServerKind | null {
  if (category === 'dub') return null;
  const said = manifestSubtitles(manifest);
  if (seen) {
    if (seen.tracks || seen.variant === 's-sub') return { kind: 'soft', guess: false };
    const sure = seen.variant === 'h-sub' || said === 'hard' || said === 'both';
    return { kind: 'hard', guess: !sure };
  }
  if (said === 'hard' || said === 'soft') return { kind: said, guess: false };
  return { kind: 'unknown', guess: false };
}

export interface KindGroup<T> {
  kind: SubtitleKind;
  items: { item: T; guess: boolean }[];
}

const ORDER: SubtitleKind[] = ['hard', 'soft', 'unknown'];

/**
 * Burned-in, then soft, then not known; items keep their order within a group. Null when no
 * item has a known kind (a dub, or nothing said yet), so the list stays as it was.
 */
export function groupBySubtitles<T>(items: T[], kindOf: (item: T) => ServerKind | null): KindGroup<T>[] | null {
  const kinds = items.map((item) => ({ item, kind: kindOf(item) }));
  if (!kinds.some(({ kind }) => kind && kind.kind !== 'unknown')) return null;
  return ORDER.map((kind) => ({
    kind,
    items: kinds
      .filter((entry) => (entry.kind?.kind ?? 'unknown') === kind)
      .map((entry) => ({ item: entry.item, guess: entry.kind?.guess ?? false })),
  })).filter((group) => group.items.length > 0);
}

/** Whether the stream carries subtitle tracks of its own: hls.js renditions (`hls:`) or the video's tracks in mpv (`mpv:`). */
export function hasOwnSubtitleTracks(options: { id: string }[]): boolean {
  return options.some((option) => option.id.startsWith('hls:') || option.id.startsWith('mpv:'));
}

/** Where "Try all servers again" was started, and where the player is when its answer comes. */
export interface RetryPlace {
  /** The player session is still open (not closed by Back or the corner's close). */
  open: boolean;
  /** The session's route, choice of server and audio included. */
  route: string;
  /** The server playing. */
  serving: string | null;
}

/** An answer only takes over the place it was asked for: same open session, route and server. */
export function retryStillWanted(started: RetryPlace, now: RetryPlace): boolean {
  return now.open && now.route === started.route && now.serving === started.serving;
}
