import React, { useCallback, useState } from 'react';
import { HorizontalRail } from '../HorizontalRail';
import { Recommendations } from '../Recommendations';
import { ErrorState } from '../ui/ErrorState';
import { useAnimeDetails, useHomeData, useSearchAnime, type SearchParams } from '../../hooks/useAniList';
import { useContinueWatching } from '../../hooks/useLibrary';
import { useSettings } from '../../hooks/useSettings';
import { useWatchedSeries } from '../../hooks/useWatchedSeries';
import { useWhenVisible } from '../../hooks/useWhenVisible';
import { visibleTitles } from '../../lib/discoverFilters';
import { seasonAt } from '../../lib/seasons';
import { t } from '../../i18n';
import type { MemeSpot } from '../meme/Meme';
import type { AnimeDetails, Media } from '../../types';

const ROW_SIZE = 20;

/** Draws its row only once it comes near the view, so opening the page is no burst of requests. */
const LazyRow: React.FC<{ title: string; children: React.ReactNode }> = ({ title, children }) => {
  const [seen, setSeen] = useState(false);
  const ref = useWhenVisible(useCallback(() => setSeen(true), []), !seen, '100px');
  if (seen) return <>{children}</>;
  return (
    <div ref={ref}>
      <HorizontalRail title={title} isLoading />
    </div>
  );
};

/** The same leaving-out as the results grid while browsing: watched series and repeats. */
function useRowItems(list: Media[] | undefined) {
  const { data: watched, ready } = useWatchedSeries();
  const onePerSeries = useSettings().data?.one_entry_per_series !== false;
  return ready && list ? visibleTitles(list, { hidden: watched, onePerSeries, limit: ROW_SIZE }) : undefined;
}

interface RowProps {
  title: string;
  titleSpot?: MemeSpot;
  link: string;
}

/** Trending and Top rated come with Home's one request (and its cache). */
const HomeRow: React.FC<RowProps & { list: 'trending' | 'top_rated' }> = ({ list, title, titleSpot, link }) => {
  const { data, isPending, isError, error, refetch, isFetching } = useHomeData();
  const items = useRowItems(data?.[list]);
  // One error for the page; the other rows are just left out.
  if (isError && list === 'trending') {
    return (
      <ErrorState compact title={t('discover.searchFailed')} error={error} onRetry={() => refetch()} retryLabel={isFetching ? t('discover.retrying') : t('common.retry')} />
    );
  }
  return <HorizontalRail title={title} titleSpot={titleSpot} viewAllLink={link} items={items} isLoading={isPending || (!!data && !items)} />;
};

const SearchRow: React.FC<RowProps & { search: SearchParams }> = ({ search, title, link }) => {
  const { data, isLoading } = useSearchAnime({ ...search, perPage: ROW_SIZE });
  const items = useRowItems(data);
  return <HorizontalRail title={title} viewAllLink={link} items={items} isLoading={isLoading || (!!data && !items)} />;
};

const BecauseCards: React.FC<{ id: number; title: string }> = ({ id, title }) => {
  const { data } = useAnimeDetails(id);
  return <Recommendations details={data as AnimeDetails | null | undefined} title={title} titleSpot="becauseW" />;
};

/** Left out without a watch history (which is local, so asking costs nothing). */
const BecauseRow: React.FC = () => {
  const last = useContinueWatching().data?.[0];
  if (!last) return null;
  const title = t('home.becauseYouWatched', { title: last.title });
  return (
    <LazyRow title={title}>
      <BecauseCards id={last.anilist_id} title={title} />
    </LazyRow>
  );
};

/** What Discover shows before anything is typed or filtered. */
export const BrowseRows: React.FC = () => {
  const { year, season } = seasonAt(new Date());
  const trending = t('home.trendingNow');
  const thisSeason = t('discover.thisSeason');
  const topRated = t('home.highestRated');
  const gems = t('discover.hiddenGems');
  return (
    <div className="flex flex-col gap-8">
      <LazyRow title={trending}>
        <HomeRow list="trending" title={trending} titleSpot="trendTitle" link="/discover?sort=TRENDING_DESC" />
      </LazyRow>
      <LazyRow title={thisSeason}>
        <SearchRow search={{ season, year }} title={thisSeason} link={`/discover?season=${season}&year=${year}`} />
      </LazyRow>
      <LazyRow title={topRated}>
        <HomeRow list="top_rated" title={topRated} titleSpot="topTitle" link="/discover?sort=SCORE_DESC" />
      </LazyRow>
      <LazyRow title={gems}>
        <SearchRow
          search={{ minScore: 75, maxPopularity: 30000, sort: 'SCORE_DESC' }}
          title={gems}
          link="/discover?maxpop=30000&score=75&sort=SCORE_DESC"
        />
      </LazyRow>
      <BecauseRow />
    </div>
  );
};
