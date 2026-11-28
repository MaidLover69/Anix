import React from 'react';
import { useAnimeDetails, useAnimeThemes } from '../../hooks/useAniList';
import { mainCharacters, themeSongs } from '../../lib/pauseExtras';

interface PauseExtrasProps {
  anilistId: number;
  malId: number | null;
}

/**
 * Under the title of the pause screen: main characters and the opening and ending songs. It
 * is mounted only once the pause screen shows, so nothing is asked while the video plays; the
 * answers come from the queries the detail page uses (cached), and nothing shows without them.
 */
export const PauseExtras: React.FC<PauseExtrasProps> = ({ anilistId, malId }) => {
  const details = useAnimeDetails(anilistId);
  const themes = useAnimeThemes(malId);
  const characters = mainCharacters(details.data?.characters?.edges);
  const songs = themeSongs(themes.data);
  if (characters.length === 0 && songs.length === 0) return null;
  return (
    <div className="mt-3 flex flex-col gap-3">
      {characters.length > 0 && (
        <ul className="flex gap-3">
          {characters.map((character) => (
            <li key={character.id} className="flex w-16 flex-col items-center gap-1 text-center">
              <img src={character.image} alt="" loading="lazy" className="h-14 w-14 rounded-full object-cover ring-1 ring-white/30" />
              <span dir="auto" className="line-clamp-2 text-[11px] leading-tight text-white/80">{character.name}</span>
            </li>
          ))}
        </ul>
      )}
      {songs.length > 0 && (
        <ul className="flex flex-col gap-0.5">
          {songs.map((song) => (
            <li key={song.slug} dir="auto" className="text-xs text-white/70">
              <span className="font-bold text-white/90">{song.slug}</span>
              {' · '}
              {song.title}
              {song.artist ? ` · ${song.artist}` : ''}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
};
