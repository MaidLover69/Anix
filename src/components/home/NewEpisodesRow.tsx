/** Home's "New episodes" row: belled titles with an aired episode not watched yet. Loaded on demand. */
import React, { useState } from 'react';
import { Link } from 'react-router';
import { ListPlus, Play } from 'lucide-react';
import { AddToPlaylistModal, type PlaylistEntry } from '../AddToPlaylistModal';
import { HorizontalRail } from '../HorizontalRail';
import { Button } from '../ui/Button';
import { useSettings } from '../../hooks/useSettings';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { CoverThumb } from '../library/CoverThumb';
import { episodeLabel } from '../library/format';
import { watchPath } from '../../hooks/watchProgress';
import { newEpisodeItems, playlistEntries, type BellProgress } from '../../lib/newEpisodes';
import { t } from '../../i18n';

const CARD = 'ui-card block overflow-hidden rounded-xl bg-bg-card';

const NewEpisodesRow: React.FC = () => {
  const { data } = useQuery({
    queryKey: ['bellProgress'],
    queryFn: () => invoke<BellProgress[]>('list_bell_progress'),
    networkMode: 'always',
    // A watched episode must drop out when Home is opened again.
    staleTime: 0,
  });
  const { data: settings } = useSettings();
  // The ids ticked in select mode; null outside it.
  const [picked, setPicked] = useState<Set<number> | null>(null);
  const [adding, setAdding] = useState<PlaylistEntry[] | null>(null);
  const items = newEpisodeItems(data);
  if (items.length === 0) return null;
  const chosen = picked ? playlistEntries(items, picked) : [];
  const toggle = (id: number) => {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    setPicked(next);
  };
  return (
    <>
      <HorizontalRail
        title={t('home.newEpisodes')}
        actions={
          picked ? (
            <>
              <Button variant="primary" size="sm" disabled={chosen.length === 0} onClick={() => setAdding(chosen)}>
                {t('home.addSelected', { count: chosen.length })}
              </Button>
              <Button variant="ghost" size="sm" onClick={() => setPicked(null)}>
                {t('common.cancel')}
              </Button>
            </>
          ) : (
            <>
              <Button variant="ghost" size="sm" onClick={() => setAdding(playlistEntries(items))}>
                <ListPlus aria-hidden="true" className="h-4 w-4" />
                {t('home.addAllToPlaylist')}
              </Button>
              <Button variant="ghost" size="sm" onClick={() => setPicked(new Set())}>
                {t('home.selectEpisodes')}
              </Button>
            </>
          )
        }
      >
        {items.map((item) => {
          const body = (
            <>
              <CoverThumb src={item.cover} className="aspect-[2/3] w-full" />
              <span className="block p-2">
                <span className="line-clamp-2 block text-sm font-medium text-text-primary">{item.title}</span>
                <span className="block text-xs text-text-secondary">{episodeLabel(item.episode)}</span>
              </span>
            </>
          );
          return (
            <div key={item.id} className="relative w-44 flex-shrink-0 snap-start">
              {picked ? (
                <label className={`${CARD} cursor-pointer`}>
                  <input
                    type="checkbox"
                    checked={picked.has(item.id)}
                    onChange={() => toggle(item.id)}
                    className="absolute start-2 top-2 z-10 h-5 w-5 cursor-pointer rounded accent-accent-500 outline outline-2 outline-white/80 focus-visible:outline-accent-500"
                  />
                  {body}
                </label>
              ) : (
                <>
                  <Link to={`/detail/${item.id}`} draggable={false} className={`${CARD} focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent-500`}>
                    {body}
                  </Link>
                  {/* Over the poster's lower corner; the box repeats the poster's shape. */}
                  <div className="pointer-events-none absolute inset-x-0 top-0 flex aspect-[2/3] items-end justify-end p-2">
                    <Link
                      to={watchPath(item.id, item.episode)}
                      draggable={false}
                      aria-label={t('home.playEpisode', { title: item.title, episode: episodeLabel(item.episode) })}
                      title={t('home.playEpisode', { title: item.title, episode: episodeLabel(item.episode) })}
                      className="pointer-events-auto grid h-10 w-10 place-items-center rounded-full bg-black/70 text-white hover:bg-black/90"
                    >
                      <Play aria-hidden="true" className="ml-0.5 h-4 w-4 fill-current" />
                    </Link>
                  </div>
                </>
              )}
            </div>
          );
        })}
      </HorizontalRail>
      {adding && (
        <AddToPlaylistModal
          isOpen
          onClose={() => {
            setAdding(null);
            setPicked(null);
          }}
          category={settings?.prefer_dub ? 'dub' : 'sub'}
          entries={adding}
        />
      )}
    </>
  );
};

export default NewEpisodesRow;
