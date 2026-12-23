import React, { Suspense, useEffect, useMemo, useRef, useState } from 'react';
import { HeroBanner } from '../components/HeroBanner';
import { HorizontalRail } from '../components/HorizontalRail';
import { Recommendations } from '../components/Recommendations';
import { ErrorState } from '../components/ui/ErrorState';
import { useAnimeDetails, useHomeData } from '../hooks/useAniList';
import { useContinueWatching, useWatchlist } from '../hooks/useLibrary';
import { isHistoryEntryFinished } from '../hooks/watchProgress';
import { readHidden, visibleContinue, writeHidden } from '../lib/continueHidden';
import { usePlayful, useSettings } from '../hooks/useSettings';
import { livePlaylistRow, orderHomeRows, rowKind, visibleHomeRows, type HomeRowId } from '../lib/homeRows';
import { usePlaylists } from '../hooks/usePlaylists';
import { useWatchedSeries } from '../hooks/useWatchedSeries';
import { visibleTitles } from '../lib/discoverFilters';
import { t, type TKey } from '../i18n';
import { Meme, MemeFrame, useHighModule, type MemeSpot } from '../components/meme/Meme';
import type { AnimeDetails, HistoryEntry } from '../types';

// Rows the user added load with the first one, which keeps them out of the start-up file.
const CustomHomeRow = React.lazy(() => import('../components/CustomHomeRow').then((m) => ({ default: m.CustomHomeRow })));

const NewEpisodesRow = React.lazy(() => import('../components/home/NewEpisodesRow'));

const CATALOG_ROWS: Record<'trending' | 'popular' | 'top_rated', { title: TKey; link: string; spot: MemeSpot }> = {
  trending: { title: 'home.trendingNow', link: '/discover?sort=TRENDING_DESC', spot: 'trendTitle' },
  popular: { title: 'home.allTimePopular', link: '/discover?sort=POPULARITY_DESC', spot: 'popTitle' },
  top_rated: { title: 'home.highestRated', link: '/discover?sort=SCORE_DESC', spot: 'topTitle' },
};

export const Home: React.FC = () => {
  const { data, isLoading, isError, error, refetch, isFetching } = useHomeData();
  // History is local, so it is read on its own and still shows when AniList is unreachable.
  const { data: localHistory } = useContinueWatching();
  const { data: settings } = useSettings();
  const playful = usePlayful();
  const high = useHighModule();

  // Cards sliding under a still pointer would each lift, tilt and open a quick look over their
  // neighbours, so they ignore the pointer until the scrolling (page or row) stops.
  const rootRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let timer = 0;
    const onScroll = () => {
      rootRef.current?.setAttribute('data-scrolling', '');
      window.clearTimeout(timer);
      timer = window.setTimeout(() => rootRef.current?.removeAttribute('data-scrolling'), 150);
    };
    window.addEventListener('scroll', onScroll, { capture: true, passive: true });
    return () => {
      window.removeEventListener('scroll', onScroll, true);
      window.clearTimeout(timer);
    };
  }, []);

  const { data: watchlist = [] } = useWatchlist();
  const [hidden, setHidden] = useState(readHidden);
  const continueWatching = useMemo(
    () =>
      visibleContinue(
        localHistory ?? data?.continue_watching ?? [],
        hidden,
        (id) => watchlist.find((w) => w.anilist_id === id)?.status ?? null,
        isHistoryEntryFinished,
        (id) => watchlist.find((w) => w.anilist_id === id)?.episodes ?? null
      ),
    [localHistory, data?.continue_watching, hidden, watchlist]
  );
  const removeFromContinue = (entry: HistoryEntry) => {
    const next = { ...hidden, [entry.anilist_id]: entry.updated_at };
    setHidden(next);
    writeHidden(next);
  };
  // Finished series leave "All-time popular"; every catalogue row can show one entry per series.
  const { data: completed } = useWatchedSeries({ completedOnly: true, enabled: false });
  const onePerSeries = settings?.one_entry_per_series !== false;
  const catalogItems = (id: keyof typeof CATALOG_ROWS) =>
    data?.[id] && visibleTitles(data[id], { hidden: id === 'popular' ? completed : undefined, onePerSeries, limit: 10 });
  const heroItems = catalogItems('trending')?.slice(0, 5) ?? [];

  const catalogIsEmpty =
    !!data && !data.trending?.length && !data.popular?.length && !data.top_rated?.length;

  // "Because you watched…" follows the anime watched last (the history is newest first).
  const lastWatched = continueWatching[0] ?? null;
  const { data: lastDetails } = useAnimeDetails(lastWatched?.anilist_id ?? null);

  const { data: playlists } = usePlaylists();
  const playlistIds = playlists?.map((p) => p.id);
  const order = visibleHomeRows(orderHomeRows(settings?.home_row_order), settings?.home_rows_hidden).filter((id) =>
    livePlaylistRow(id, playlistIds)
  );
  // When the catalogue fails, one error takes the place of the first of its rows.
  const firstCatalogRow = order.find((id) => id in CATALOG_ROWS);

  const row = (id: HomeRowId): React.ReactNode => {
    const kind = rowKind(id);
    if (kind.kind !== 'builtin')
      return (
        <Suspense key={id} fallback={null}>
          <CustomHomeRow kind={kind} />
        </Suspense>
      );
    if (id === 'continue') {
      return <HorizontalRail key={id} title={t('home.continueWatching')} titleSpot="contTitle" historyItems={continueWatching} onRemoveHistory={removeFromContinue} />;
    }
    if (id === 'because') {
      return lastWatched ? (
        <Recommendations
          key={id}
          details={lastDetails as AnimeDetails | null | undefined}
          title={t('home.becauseYouWatched', { title: lastWatched.title })}
          titleSpot="becauseW"
        />
      ) : null;
    }
    if (isError || catalogIsEmpty) {
      return id !== firstCatalogRow ? null : (
        <ErrorState
          key="catalog-error"
          title={playful && !high ? t('home.anilistDownPlayful') : t('home.anilistDown')}
          mood="sleepy"
          meme="catDown"
          message={
            isError
              ? undefined
              : data?.error || t('home.anilistEmpty')
          }
          error={isError ? error : undefined}
          onRetry={() => refetch()}
          retryLabel={isFetching ? t('home.retrying') : t('common.retry')}
        />
      );
    }
    const catalogId = kind.id as keyof typeof CATALOG_ROWS;
    const { title, link, spot } = CATALOG_ROWS[catalogId];
    return (
      <HorizontalRail key={id} title={t(title)} titleSpot={spot} items={catalogItems(catalogId)} isLoading={isLoading} viewAllLink={link} />
    );
  };

  return (
    <div
      ref={rootRef}
      className="flex flex-col gap-8 pb-16 animate-fade-in [&[data-scrolling]_.ui-anime-card]:pointer-events-none [&[data-scrolling]_.ui-continue-card]:pointer-events-none"
    >
      <h1 className="sr-only">{t('home.title')}</h1>
      {isLoading ? (
        <div
          aria-hidden="true"
          className="ui-hero-panel h-[clamp(260px,40vh,420px)] w-full flex-shrink-0 rounded-2xl shimmer-placeholder"
        />
      ) : (
        heroItems.length > 0 && (
          <HeroBanner
            items={heroItems}
            history={continueWatching}
            defaultCategory={settings?.prefer_dub ? 'dub' : 'sub'}
            defaultProvider={settings?.preferred_provider}
          />
        )
      )}
      {high && (
        // High only: a greeting above the rails, or Naruto running while they load.
        <p className="meme-greet">
          {isLoading ? (
            <>
              <MemeFrame spot="searching" className="meme-run-sm" />
              <Meme spot="searching" plain={t('common.loading')} />
            </>
          ) : (
            <>
              <MemeFrame spot="greet" />
              <Meme spot="greet" plain={t('home.welcomeBack')} />
            </>
          )}
        </p>
      )}

      {/* Empty (renders nothing) unless a switched-on bell has an unwatched aired episode. */}
      <Suspense fallback={null}>
        <NewEpisodesRow />
      </Suspense>
      {order.map(row)}
    </div>
  );
};
