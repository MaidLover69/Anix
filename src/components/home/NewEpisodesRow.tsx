/** Home's "New episodes" row: belled titles with an aired episode not watched yet. Loaded on demand. */
import React from 'react';
import { Link } from 'react-router-dom';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { CoverThumb } from '../library/CoverThumb';
import { episodeLabel } from '../library/format';
import { watchPath } from '../../hooks/watchProgress';
import { newEpisodeItems, type BellProgress } from '../../lib/newEpisodes';
import { t } from '../../i18n';

const NewEpisodesRow: React.FC = () => {
  const { data } = useQuery({
    queryKey: ['bellProgress'],
    queryFn: () => invoke<BellProgress[]>('list_bell_progress'),
    networkMode: 'always',
    // A watched episode must drop out when Home is opened again.
    staleTime: 0,
  });
  const items = newEpisodeItems(data);
  if (items.length === 0) return null;
  return (
    <section aria-labelledby="home-new-episodes" className="flex flex-col gap-3">
      <h2 id="home-new-episodes" className="ui-rail-title text-xl font-semibold text-text-primary">
        {t('home.newEpisodes')}
      </h2>
      <ul className="-mx-1 -my-1 flex snap-x scroll-px-1 items-start gap-4 overflow-x-auto px-1 py-2 no-scrollbar">
        {items.map((item) => (
          <li key={item.id} className="w-44 flex-shrink-0 snap-start">
            <Link
              to={watchPath(item.id, item.episode)}
              draggable={false}
              className="ui-card group block overflow-hidden rounded-xl bg-bg-card focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent-500"
            >
              <CoverThumb src={item.cover} className="aspect-[2/3] w-full" />
              <span className="block p-2">
                <span className="line-clamp-2 block text-sm font-medium text-text-primary">{item.title}</span>
                <span className="block text-xs text-text-secondary">{episodeLabel(item.episode)}</span>
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </section>
  );
};

export default NewEpisodesRow;
