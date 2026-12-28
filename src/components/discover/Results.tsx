import React from 'react';
import clsx from 'clsx';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { EyeOff, SearchX } from 'lucide-react';
import { AnimeCard } from '../AnimeCard';
import { SkeletonCard } from '../SkeletonCard';
import { Button } from '../ui/Button';
import { Spinner } from '../ui/Spinner';
import { EmptyState } from '../ui/EmptyState';
import { ErrorState } from '../ui/ErrorState';
import { Meme, MemeFrame, useHighModule } from '../meme/Meme';
import { useFunMode, usePlayful } from '../../hooks/useSettings';
import { useWhenVisible } from '../../hooks/useWhenVisible';
import type { useDiscoverResults } from './useDiscoverResults';
import { t } from '../../i18n';

const GRID_CLASS = 'grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-4 gap-y-6';
const SKELETONS = 24;

interface ResultsProps {
  results: ReturnType<typeof useDiscoverResults>;
  query: string;
  filtered: boolean;
  onClear: () => void;
  onSearch: (query: string) => void;
  onOpen: () => void;
}

export const Results: React.FC<ResultsProps> = ({ results, query, filtered, onClear, onSearch, onOpen }) => {
  const { found, shown, waiting, isError, error, isFetching, isFetchNextPageError, isPlaceholderData, hasNextPage, refetch, loadMore } = results;
  const playful = usePlayful();
  const fun = useFunMode();
  const high = useHighModule();
  const sentinel = useWhenVisible(loadMore, !waiting && !isFetching && !isFetchNextPageError);
  const nothingFound = !waiting && !isError && !isPlaceholderData && found.length === 0 && !hasNextPage;
  // A backend without suggestions rejects, and no suggestion is shown.
  const { data: suggestion } = useQuery({
    queryKey: ['suggestTitle', query],
    queryFn: () => invoke<string | null>('suggest_title', { query }),
    enabled: nothingFound && !!query,
    staleTime: 60 * 60 * 1000,
    retry: false,
  });

  const loading = (
    <>
      {high && (
        <p className="meme-greet justify-center">
          <MemeFrame spot="searching" className="meme-run-sm" />
          <Meme spot="searching" plain={t('common.loading')} />
        </p>
      )}
      <div aria-busy="true" className={GRID_CLASS}>
        {Array.from({ length: SKELETONS }, (_, i) => (
          <SkeletonCard key={i} />
        ))}
      </div>
    </>
  );
  if (isError && found.length === 0) {
    return (
      <ErrorState
        title={t('discover.searchFailed')}
        error={error}
        onRetry={() => refetch()}
        retryLabel={isFetching ? t('discover.retrying') : t('common.retry')}
      />
    );
  }
  if (waiting) return loading;

  // The next page is read when the end of the list comes near (at once while all of it is hidden).
  const more = isFetchNextPageError ? (
    <ErrorState compact title={t('discover.searchFailed')} error={error} onRetry={loadMore} />
  ) : (
    hasNextPage && (
      <div ref={sentinel} className="flex justify-center pt-2">
        <Spinner size="sm" />
      </div>
    )
  );

  if (shown.length === 0) {
    if (more) {
      return (
        <>
          {/* Before the skeletons, or it would start out of view and nothing more would be read. */}
          {more}
          {!isFetchNextPageError && loading}
        </>
      );
    }
    if (found.length > 0) {
      // The catalogue has titles, all of them hidden.
      return (
        <EmptyState
          icon={<EyeOff aria-hidden="true" className="h-8 w-8" />}
          title={t('discover.allHidden')}
          description={t('discover.allHiddenHint')}
        />
      );
    }
    return (
      <EmptyState
        icon={<SearchX aria-hidden="true" className="h-8 w-8" />}
        title={high ? t('discover.noAnimeFound') : fun ? t('fun.searchEmpty') : playful ? t('discover.noMatchPlayful') : t('discover.noAnimeFound')}
        description={playful ? t('discover.noMatchPlayfulHint') : t('discover.noMatchHint')}
        mood="confused"
        meme="noRes"
        memePlate
        kaomoji="(o_O)?"
        action={
          <div className="flex flex-wrap justify-center gap-2">
            {suggestion && (
              <Button variant="primary" onClick={() => onSearch(suggestion)}>
                {t('discover.didYouMean', { title: suggestion })}
              </Button>
            )}
            {filtered && (
              <Button variant={suggestion ? 'ghost' : 'primary'} onClick={onClear}>
                {t('discover.clearFilters')}
              </Button>
            )}
          </div>
        }
      />
    );
  }

  return (
    <>
      <div
        aria-busy={isPlaceholderData}
        // Opening a result keeps its search in the recent list.
        onClickCapture={(e) => {
          if (e.target instanceof Element && e.target.closest('a')) onOpen();
        }}
        className={clsx(GRID_CLASS, 'transition-opacity', isPlaceholderData && 'opacity-50')}
      >
        {shown.map((anime) => (
          <AnimeCard key={anime.id} media={anime} />
        ))}
      </div>
      {more}
      {!more && results.data && results.data.pages.length > 1 && (
        <EmptyState
          icon={<SearchX aria-hidden="true" className="h-8 w-8" />}
          title={high ? t('discover.noMoreResults') : fun ? t('fun.endOfResults') : playful ? t('discover.endPlayful') : t('discover.noMoreResults')}
          description={playful ? t('discover.endPlayfulHint') : t('discover.lastPage')}
          kaomoji="(^_^)b"
          meme="endRes"
        />
      )}
    </>
  );
};
