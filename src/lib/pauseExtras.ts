/** What the pause screen may add below the title: main characters and the opening/ending songs. */

import type { CharacterEdge } from '../types';

const MAX_CHARACTERS = 4;

export interface PauseCharacter {
  id: number;
  name: string;
  image: string;
}

/** Up to four main characters that have a name and a picture, in AniList's order. */
export function mainCharacters(edges: CharacterEdge[] | null | undefined): PauseCharacter[] {
  const found: PauseCharacter[] = [];
  for (const edge of edges ?? []) {
    const node = edge.node;
    const name = node?.name?.full?.trim();
    const image = node?.image?.medium ?? node?.image?.large;
    if (edge.role === 'MAIN' && node && name && image) found.push({ id: node.id, name, image });
    if (found.length === MAX_CHARACTERS) break;
  }
  return found;
}

export interface PauseSong {
  slug: string;
  title: string;
  artist: string | null;
}

interface ListedTheme {
  slug: string;
  theme_type: string;
  song_title: string | null;
  artist_name: string | null;
}

/** The first opening and the first ending that have a song name (a theme listed twice counts once). */
export function themeSongs(themes: ListedTheme[] | null | undefined): PauseSong[] {
  const named = (themes ?? []).filter((theme) => theme.song_title?.trim());
  const pick = (type: string) => named.find((theme) => theme.theme_type === type);
  return [pick('OP'), pick('ED')]
    .filter((theme): theme is ListedTheme => !!theme)
    .map((theme) => ({ slug: theme.slug, title: theme.song_title!.trim(), artist: theme.artist_name?.trim() || null }));
}
