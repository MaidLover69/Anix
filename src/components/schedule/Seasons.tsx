import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useInfiniteQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { CalendarSearch, ChevronLeft, ChevronRight } from 'lucide-react';
import { AnimeCard } from '../AnimeCard';
import { PosterGrid, PosterGridSkeleton } from '../library/PosterGrid';
import { CustomSelect } from '../CustomSelect';
import { SegmentedControl } from '../ui/SegmentedControl';
import { Button } from '../ui/Button';
import { Chip } from '../ui/Chip';
import { EmptyState } from '../ui/EmptyState';
import { ErrorState } from '../ui/ErrorState';
import { Spinner } from '../ui/Spinner';
import { mediaFormatLabel } from '../library/format';
import { searchInvokeArgs } from '../../lib/searchArgs';
import { useOfflineStatus } from '../../hooks/useSystem';
import { FIRST_SEASON_YEAR, SEASONS, clampSeason, latestSeason, readSeason, stepSeason, type Season, type SeasonOf } from '../../lib/seasons';
import { t, type TKey } from '../../i18n';
import type { Media } from '../../types';

const PER_PAGE = 50; // AniList's largest page.
const FORMATS = ['TV', 'MOVIE', 'OVA', 'SPECIAL'];
const SORTS: [string, TKey][] = [
  ['POPULARITY_DESC', 'discover.sortPopularity'],
  ['SCORE_DESC', 'discover.sortScore'],
  ['TITLE_ROMAJI', 'discover.sortTitle'],
];
const SEASON_LABELS: Record<Season, TKey> = {
  WINTER: 'discover.seasonWinter',
  SPRING: 'discover.seasonSpring',
  SUMMER: 'discover.seasonSummer',
  FALL: 'discover.seasonFall',
};

/** What came out in one season. Everything chosen lives in the URL, so Back returns to it. */
export const Seasons: React.FC = () => {
  const [params, setParams] = useSearchParams();
  const now = new Date();
  const shown = readSeason(params.get('year'), params.get('season'), now);
  const latest = latestSeason(now);
  const sort = SORTS.find(([value]) => value === params.get('sort'))?.[0] ?? SORTS[0][0];
  const format = FORMATS.find((value) => value === params.get('format')) ?? '';

  const update = (changes: Record<string, string>) =>
    setParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        for (const [key, value] of Object.entries(changes)) {
          if (value) next.set(key, value);
          else next.delete(key);
        }
        return next;
      },
      { replace: true }
    );
  const go = (wanted: SeasonOf) => {
    const { year, season } = clampSeason(wanted, now);
    update({ year: String(year), season });
  };

  const sortOptions = useMemo(() => SORTS.map(([value, key]) => ({ value, label: t(key) })), []);
  const years = useMemo(
    () => Array.from({ length: latest.year - FIRST_SEASON_YEAR + 1 }, (_, i) => String(latest.year - i)).map((y) => ({ value: y, label: y })),
    [latest.year]
  );

  // A fallback catalogue's pages can be short, so while one serves, only an empty page ends the list.
  const { fallback } = useOfflineStatus();
  const search = { year: shown.year, season: shown.season, sort, format: format || undefined, perPage: PER_PAGE };
  const { data, isPending, isError, error, refetch, isFetching, hasNextPage, fetchNextPage, isFetchNextPageError } = useInfiniteQuery({
    queryKey: ['searchAnime', 'season', search],
    queryFn: ({ pageParam }) => invoke<Media[]>('search_anime', searchInvokeArgs({ ...search, page: pageParam })),
    initialPageParam: 1,
    getNextPageParam: (last, pages) => (last.length >= PER_PAGE || (fallback && last.length > 0) ? pages.length + 1 : undefined),
    // Kept while an anime is open, so Back finds the same list and scroll position.
    staleTime: 10 * 60 * 1000,
  });
  const list = useMemo(() => [...new Map(data?.pages.flat().map((m) => [m.id, m])).values()], [data]);

  // The next page is read when the end of the grid comes near.
  const [sentinel, setSentinel] = useState<HTMLDivElement | null>(null);
  const loadMore = useCallback(() => void fetchNextPage(), [fetchNextPage]);
  useEffect(() => {
    if (!sentinel || isFetching || isFetchNextPageError) return;
    const observer = new IntersectionObserver(
      (entries) => entries.some((e) => e.isIntersecting) && loadMore(),
      { rootMargin: '600px' }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [sentinel, isFetching, isFetchNextPageError, loadMore]);

  const title = t('schedule.seasonTitle', { season: t(SEASON_LABELS[shown.season]), year: String(shown.year) });
  const isLatest = shown.year === latest.year && shown.season === latest.season;
  const isFirst = shown.year === FIRST_SEASON_YEAR && shown.season === SEASONS[0];

  return (
    <div className="flex flex-col gap-5 pb-16 animate-fade-in">
      <div className="flex flex-wrap items-center gap-3">
        <div className="flex items-center gap-1">
          <Button variant="ghost" aria-label={t('schedule.previousSeason')} title={t('schedule.previousSeason')} disabled={isFirst} onClick={() => go(stepSeason(shown, -1))}>
            <ChevronLeft aria-hidden="true" className="h-4 w-4 rtl:-scale-x-100" />
          </Button>
          <h1 aria-live="polite" className="meme-title min-w-36 text-center text-xl font-semibold text-text-primary">
            {title}
          </h1>
          <Button variant="ghost" aria-label={t('schedule.nextSeason')} title={t('schedule.nextSeason')} disabled={isLatest} onClick={() => go(stepSeason(shown, 1))}>
            <ChevronRight aria-hidden="true" className="h-4 w-4 rtl:-scale-x-100" />
          </Button>
        </div>
        <SegmentedControl
          aria-label={t('discover.season')}
          value={shown.season}
          onChange={(season) => go({ year: shown.year, season })}
          options={SEASONS.map((season) => ({
            value: season,
            label: t(SEASON_LABELS[season]),
            disabled: shown.year === latest.year && SEASONS.indexOf(season) > SEASONS.indexOf(latest.season),
          }))}
        />
        <CustomSelect
          aria-label={t('discover.year')}
          className="min-w-28 max-w-64"
          value={String(shown.year)}
          onChange={(year) => go({ year: Number(year), season: shown.season })}
          options={years}
        />
        <span className="flex-1" />
        <CustomSelect
          aria-label={t('discover.sortOrder')}
          className="min-w-44 max-w-64"
          value={sort}
          onChange={(value) => update({ sort: value === SORTS[0][0] ? '' : value })}
          options={sortOptions}
        />
      </div>

      <div role="group" aria-label={t('discover.format')} className="flex flex-wrap items-center gap-2">
        <Chip selected={!format} onClick={() => update({ format: '' })}>
          {t('schedule.allFormats')}
        </Chip>
        {FORMATS.map((value) => (
          <Chip key={value} selected={format === value} onClick={() => update({ format: format === value ? '' : value })}>
            {mediaFormatLabel(value)}
          </Chip>
        ))}
      </div>

      {isPending ? (
        <PosterGridSkeleton count={24} />
      ) : isError && list.length === 0 ? (
        <ErrorState
          title={t('schedule.seasonCouldNotLoad')}
          error={error}
          onRetry={() => refetch()}
          retryLabel={isFetching ? t('discover.retrying') : t('common.retry')}
        />
      ) : list.length === 0 ? (
        <EmptyState
          icon={<CalendarSearch aria-hidden="true" className="h-8 w-8" />}
          title={t('schedule.seasonEmptyTitle')}
          description={t('schedule.seasonEmptyDescription', { season: title })}
          mood="sleepy"
        />
      ) : (
        <>
          <PosterGrid>
            {list.map((anime) => (
              <AnimeCard key={anime.id} media={anime} />
            ))}
          </PosterGrid>
          {isFetchNextPageError ? (
            <ErrorState compact title={t('schedule.seasonCouldNotLoad')} error={error} onRetry={loadMore} />
          ) : (
            hasNextPage && (
              <div ref={setSentinel} className="flex justify-center pt-2">
                <Spinner size="sm" />
              </div>
            )
          )}
        </>
      )}
    </div>
  );
};
