import React, { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import { useTabsStore } from '../stores/tabsStore';
import { onFiltersChange } from '../lib/discoverMemory';
import { keepPreviousData, useQuery, useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { Search, ChevronLeft, ChevronRight, ChevronDown, X, SearchX, Dices, History, Check, EyeOff, Info, SlidersHorizontal, BookmarkPlus } from 'lucide-react';
import clsx from 'clsx';
import { AnimeCard } from '../components/AnimeCard';
import { SkeletonCard } from '../components/SkeletonCard';
import { CustomSelect } from '../components/CustomSelect';
import { Button } from '../components/ui/Button';
import { Switch } from '../components/ui/Switch';
import { EmptyState } from '../components/ui/EmptyState';
import { ErrorState } from '../components/ui/ErrorState';
import { SurpriseCard } from '../components/SurpriseCard';
import { CreatePlaylistModal } from '../components/library/CreatePlaylistModal';
import { ruleFromSearch } from '../lib/smartRule';
import { searchInvokeArgs } from '../lib/searchArgs';
import { collectPages, hidesWatched, SURPRISE_MIN_SCORE, surpriseDraw, surprisePool, visibleTitles, type SurpriseMode } from '../lib/discoverFilters';
import { useWatchedSeries } from '../hooks/useWatchedSeries';
import { useSearchAnime } from '../hooks/useAniList';
import { useDebouncedValue } from '../hooks/useDebouncedValue';
import { useSearchHistory } from '../hooks/useSearchHistory';
import { Spinner } from '../components/ui/Spinner';
import { mediaFormatLabel } from '../components/library/format';
import { t, type TKey } from '../i18n';
import { useFunMode, usePlayful, useSettings } from '../hooks/useSettings';
import { useOfflineStatus } from '../hooks/useSystem';
import type { SearchParams } from '../hooks/useAniList';
import { Meme, MemeFrame, useHighModule, useMemeText } from '../components/meme/Meme';
import type { Media } from '../types';

const GENRES = [
  'Action',
  'Adventure',
  'Comedy',
  'Drama',
  'Fantasy',
  'Horror',
  'Mahou Shoujo',
  'Mecha',
  'Music',
  'Mystery',
  'Psychological',
  'Romance',
  'Sci-Fi',
  'Slice of Life',
  'Sports',
  'Supernatural',
  'Thriller',
];

// The genre values above go to AniList as they are; these are only the shown names.
const GENRE_LABELS: Record<string, TKey> = {
  Action: 'discover.genreAction',
  Adventure: 'discover.genreAdventure',
  Comedy: 'discover.genreComedy',
  Drama: 'discover.genreDrama',
  Fantasy: 'discover.genreFantasy',
  Horror: 'discover.genreHorror',
  'Mahou Shoujo': 'discover.genreMahouShoujo',
  Mecha: 'discover.genreMecha',
  Music: 'discover.genreMusic',
  Mystery: 'discover.genreMystery',
  Psychological: 'discover.genrePsychological',
  Romance: 'discover.genreRomance',
  'Sci-Fi': 'discover.genreSciFi',
  'Slice of Life': 'discover.genreSliceOfLife',
  Sports: 'discover.genreSports',
  Supernatural: 'discover.genreSupernatural',
  Thriller: 'discover.genreThriller',
};

// Option lists are functions so their labels follow the current interface language.
const FORMATS = () => [
  { label: t('discover.allFormats'), value: '' },
  ...['TV', 'MOVIE', 'TV_SHORT', 'OVA', 'ONA', 'SPECIAL'].map((value) => ({ label: mediaFormatLabel(value), value })),
];

const STATUSES = () => [
  { label: t('discover.anyStatus'), value: '' },
  { label: t('discover.statusReleasing'), value: 'RELEASING' },
  { label: t('discover.statusFinished'), value: 'FINISHED' },
  { label: t('discover.statusNotYetReleased'), value: 'NOT_YET_RELEASED' },
  { label: t('discover.statusCancelled'), value: 'CANCELLED' },
];

const SORTS = () => [
  { label: t('discover.sortPopularity'), value: 'POPULARITY_DESC' },
  { label: t('discover.sortTrending'), value: 'TRENDING_DESC' },
  { label: t('discover.sortScore'), value: 'SCORE_DESC' },
  { label: t('discover.sortNewest'), value: 'START_DATE_DESC' },
  { label: t('discover.sortFavorites'), value: 'FAVOURITES_DESC' },
  { label: t('discover.sortTitle'), value: 'TITLE_ROMAJI' },
];

const MIN_SCORES = () => [
  { label: t('discover.anyScore'), value: '' },
  ...[90, 80, 70, 60, 50].map((n) => ({ label: t('discover.scoreAtLeast', { score: n }), value: String(n) })),
];

const SEASONS = () => [
  { label: t('discover.anySeason'), value: '' },
  { label: t('discover.seasonWinter'), value: 'WINTER' },
  { label: t('discover.seasonSpring'), value: 'SPRING' },
  { label: t('discover.seasonSummer'), value: 'SUMMER' },
  { label: t('discover.seasonFall'), value: 'FALL' },
];

const FIRST_YEAR = 1970;
const YEARS = () => [
  { label: t('discover.anyYear'), value: '' },
  ...Array.from({ length: new Date().getFullYear() + 2 - FIRST_YEAR }, (_, i) => {
    const year = String(new Date().getFullYear() + 1 - i);
    return { label: year, value: year };
  }),
];

const DEFAULT_SORT = 'POPULARITY_DESC';
const PER_PAGE = 24;
const SEARCH_DEBOUNCE_MS = 350;
const GRID_CLASS = 'grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-4 gap-y-6';

// "Hide watched" reads on past the watched titles: this many catalogue pages of this size per page shown.
const WATCHED_PAGES = 8;
const BATCH_SIZE = 50;
// ...and never more than this in all: AniList allows 30 requests a minute.
const MAX_WATCHED_PAGES = 16;
// "Surprise me" tries a page this deep first, then shallower ones when a draw has nothing to show.
const SURPRISE_DEPTHS = [100, 40, 10, 3];

function oneOf(value: string | null, options: { value: string }[], fallback: string): string {
  return value !== null && options.some((o) => o.value === value) ? value : fallback;
}

export const Discover: React.FC = () => {
  // The URL is the single source of truth for filters and page, so Back restores them.
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  // The rule being saved as a smart collection (the name dialog is open while set).
  const [saveRule, setSaveRule] = useState<string | null>(null);
  const queryClient = useQueryClient();
  const { data: settings } = useSettings();
  const playful = usePlayful();
  const fun = useFunMode();
  const high = useHighModule();
  const memeText = useMemeText();
  const searchHistory = useSearchHistory();
  const [formats, statuses, sorts, minScores, seasons, years] = useMemo(
    () => [FORMATS(), STATUSES(), SORTS(), MIN_SCORES(), SEASONS(), YEARS()],
    []
  );

  // Each tab keeps its own filters: Discover opened bare in a tab gets that tab's last ones back.
  const tabId = useTabsStore((s) => s.state.tabs[s.state.active].stack[0].id);
  const search = searchParams.toString();
  // The tab's own location: while a tab switch is still moving the router, `search` is the old tab's.
  const tabSearch = useTabsStore((s) => {
    const tab = s.state.tabs[s.state.active];
    return new URL(tab.stack[tab.index].path, 'http://anix.invalid').search.slice(1);
  });
  const restoredFor = useRef<number | null>(null);
  useEffect(() => {
    if (tabSearch !== search) return;
    const step = onFiltersChange(tabId, search, restoredFor.current);
    restoredFor.current = step.restoredFor;
    if (step.restore) setSearchParams(new URLSearchParams(step.restore), { replace: true });
  }, [tabId, tabSearch, search, setSearchParams]);

  const urlQuery = searchParams.get('q') ?? '';
  const selectedGenres = searchParams.getAll('genre').filter((g) => GENRES.includes(g));
  // A genre is either wanted or left out, never both.
  const excludedGenres = searchParams.getAll('xgenre').filter((g) => GENRES.includes(g) && !selectedGenres.includes(g));
  const minScore = oneOf(searchParams.get('score'), minScores, '');
  const year = oneOf(searchParams.get('year'), years, '');
  const season = oneOf(searchParams.get('season'), seasons, '');
  const studio = (searchParams.get('studio') ?? '').trim().slice(0, 80);
  const hideWatched = hidesWatched(searchParams.get('unwatched'), urlQuery);
  // Only a choice that differs from the default is kept in the URL (and so per tab).
  const setHideWatched = (on: boolean) =>
    setParam('unwatched', on ? '1' : '0', hidesWatched(null, urlQuery) ? '1' : '0');
  const format = oneOf(searchParams.get('format'), formats, '');
  const status = oneOf(searchParams.get('status'), statuses, '');
  const sort = oneOf(searchParams.get('sort'), sorts, DEFAULT_SORT);
  const page = Math.max(1, parseInt(searchParams.get('page') ?? '1', 10) || 1);
  const [studioText, setStudioText] = useState(studio);
  useEffect(() => setStudioText(studio), [studio]); // the URL changed (back button, reset)
  const rareFilterSet = !!(format || status || season || year || minScore || studio);
  const [moreOpen, setMoreOpen] = useState(rareFilterSet);
  // A link or the palette can set one while the screen is open: unfold so no active filter is hidden.
  useEffect(() => {
    if (rareFilterSet) setMoreOpen(true);
  }, [rareFilterSet]);

  const updateParams = useCallback(
    (mutate: (params: URLSearchParams) => void, keepPage = false) => {
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          mutate(next);
          if (!keepPage) next.delete('page');
          return next;
        },
        // Filters edit the current history entry instead of adding one per change.
        { replace: true }
      );
    },
    [setSearchParams]
  );

  const setParam = (key: string, value: string, defaultValue = '') =>
    updateParams((params) => {
      if (value === defaultValue) params.delete(key);
      else params.set(key, value);
    });

  // The text box is local state; it reaches the URL (and the query) after a pause in typing.
  const [input, setInput] = useState(urlQuery);
  const debouncedInput = useDebouncedValue(input, SEARCH_DEBOUNCE_MS);
  const lastSyncedQuery = useRef(urlQuery);

  useEffect(() => {
    const trimmed = debouncedInput.trim();
    if (trimmed === lastSyncedQuery.current) return;
    lastSyncedQuery.current = trimmed;
    updateParams((params) => {
      if (trimmed) params.set('q', trimmed);
      else params.delete('q');
    });
  }, [debouncedInput, updateParams]);

  // Back/forward or Reset changed the URL: bring the text box in line.
  useEffect(() => {
    if (urlQuery === lastSyncedQuery.current) return;
    lastSyncedQuery.current = urlQuery;
    setInput(urlQuery);
  }, [urlQuery]);

  const filters: SearchParams = {
    query: urlQuery || undefined,
    genres: selectedGenres.length > 0 ? selectedGenres : undefined,
    format: format || undefined,
    status: status || undefined,
    sort,
    excludeGenres: excludedGenres.length > 0 ? excludedGenres : undefined,
    minScore: minScore ? Number(minScore) : undefined,
    year: year ? Number(year) : undefined,
    season: season || undefined,
    studio: studio || undefined,
  };
  // shortcut: with "Hide watched" off, one entry per series holds within a page; there is no
  // memory across pages.
  const onePerSeries = settings?.one_entry_per_series !== false;
  const plain = useSearchAnime({ ...filters, page, perPage: PER_PAGE }, { keepPrevious: true, enabled: !hideWatched });

  // "Hide watched": every season and part of a series with a watched episode, Watching or Completed.
  const [surpriseOpen, setSurpriseOpen] = useState(false);
  const { data: watched, ready: watchedReady } = useWatchedSeries({ enabled: hideWatched || surpriseOpen });
  const watchedKey = useMemo(() => [...(watched ?? [])].sort((a, b) => a - b), [watched]);
  // shortcut: a user who watched nearly all of the first hundreds can see short pages here; a
  // server-side "not in these ids" filter would fix that.
  const unwatched = useQuery({
    queryKey: ['searchAnime', 'unwatched', filters, page, onePerSeries, watchedKey],
    queryFn: () =>
      collectPages(
        (batch) => {
          const params: SearchParams = { ...filters, page: batch, perPage: BATCH_SIZE };
          return queryClient.fetchQuery<Media[]>({
            queryKey: ['searchAnime', params],
            queryFn: () => invoke<Media[]>('search_anime', searchInvokeArgs(params)),
            staleTime: 2 * 60 * 1000,
          });
        },
        (all) => visibleTitles(all, { hidden: watched, onePerSeries }),
        page * PER_PAGE,
        Math.min(page * WATCHED_PAGES, MAX_WATCHED_PAGES),
        { emptyEnds: !studio }
      ),
    // Waits for the linked ids, so watched sequels do not flash up first.
    enabled: hideWatched && watchedReady,
    placeholderData: keepPreviousData,
    staleTime: 2 * 60 * 1000,
    // A short answer after a failed page is shown, then read again.
    refetchInterval: (query) => (query.state.data?.partial ? 30 * 1000 : false),
  });

  const { isFetching, isError, error, isPlaceholderData, refetch } = hideWatched ? unwatched : plain;
  const isLoading = hideWatched ? unwatched.isPending : plain.isLoading;
  const animeList = plain.data ?? [];
  const shown = hideWatched
    ? (unwatched.data?.items.slice((page - 1) * PER_PAGE, page * PER_PAGE) ?? [])
    : visibleTitles(animeList, { onePerSeries });

  // A genre chip goes off → included → left out → off.
  const cycleGenre = (genre: string) =>
    updateParams((params) => {
      const included = params.getAll('genre').filter((g) => g !== genre);
      const excluded = params.getAll('xgenre').filter((g) => g !== genre);
      if (selectedGenres.includes(genre)) excluded.push(genre);
      else if (!excludedGenres.includes(genre)) included.push(genre);
      params.delete('genre');
      params.delete('xgenre');
      included.forEach((g) => params.append('genre', g));
      excluded.forEach((g) => params.append('xgenre', g));
    });

  const clearFilters = () => {
    lastSyncedQuery.current = '';
    setInput('');
    setSearchParams(new URLSearchParams(), { replace: true });
  };

  const goToPage = (next: number) => {
    updateParams((params) => {
      if (next <= 1) params.delete('page');
      else params.set('page', String(next));
    }, true);
    document.querySelector('main')?.scrollTo({ top: 0 });
  };

  // Puts a query in the box and the URL at once (a recent search, or Enter).
  const commitQuery = (value: string) => {
    const trimmed = value.trim();
    setInput(value);
    lastSyncedQuery.current = trimmed;
    updateParams((params) => {
      if (trimmed) params.set('q', trimmed);
      else params.delete('q');
    });
    if (trimmed) searchHistory.record(trimmed);
  };

  // One batch of "Surprise me" picks from a random corner of the catalogue. The ref keeps a
  // library change from replacing the card on screen.
  const watchedRef = useRef(watched);
  watchedRef.current = watched;
  const drawSurprise = useCallback(
    async (seen: Media[], mode: SurpriseMode, hideAdult: boolean): Promise<Media[]> => {
      let failure: unknown;
      for (const depth of SURPRISE_DEPTHS) {
        const minScore = mode === 'normal' ? SURPRISE_MIN_SCORE : undefined;
        const params: SearchParams = { ...surpriseDraw(depth), perPage: BATCH_SIZE, hideAdult, minScore };
        try {
          const list = await queryClient.fetchQuery<Media[]>({
            queryKey: ['searchAnime', params],
            queryFn: () => invoke<Media[]>('search_anime', searchInvokeArgs(params)),
            staleTime: 30 * 60 * 1000,
          });
          const pool = surprisePool(list, { mode, hideAdult, watched: watchedRef.current ?? new Set(), shown: seen });
          if (pool.length > 0) return pool;
        } catch (err) {
          // A fallback catalogue may not have this order; the next draw tries another.
          failure = err;
        }
      }
      throw failure ?? new Error(t('discover.nothingToPick'));
    },
    [queryClient]
  );

  const hasActiveFilters =
    !!input.trim() ||
    !!urlQuery ||
    selectedGenres.length > 0 ||
    excludedGenres.length > 0 ||
    !!format ||
    !!status ||
    !!minScore ||
    !!year ||
    !!season ||
    !!studio ||
    searchParams.has('unwatched') ||
    sort !== DEFAULT_SORT;

  // The filters in the URL as a smart-collection rule; null when only a sort order is set.
  const smartRule = ruleFromSearch(searchParams);

  const isTyping = input.trim() !== urlQuery;
  // A fallback catalogue's pages can be short (smaller pages, results filtered afterwards), so
  // while one serves, any non-empty page may have a next one.
  const { fallback } = useOfflineStatus();
  // A fallback catalogue cannot search with these; it only narrows each page it returns.
  const anilistOnly = fallback ? (
    <span
      title={t('discover.anilistOnlyHint', { source: fallback })}
      className="rounded-sm bg-state-warning/15 px-1.5 py-0.5 text-[11px] font-medium text-state-warning"
    >
      {t('discover.anilistOnly')}
    </span>
  ) : null;
  // shortcut: a studio page is cut down after AniList answers, so a short page may still have a next one.
  const mayHaveNext = hideWatched
    ? !!unwatched.data && (unwatched.data.items.length > page * PER_PAGE || (!unwatched.data.ended && page * WATCHED_PAGES < MAX_WATCHED_PAGES && shown.length > 0))
    : animeList.length >= PER_PAGE || (!!studio && animeList.length > 0) || (!!fallback && animeList.length > 0);
  // Past the first page the pager always shows, so an empty or failed page still has a way back.
  const showPager = page > 1 || (!isError && mayHaveNext);

  return (
    <div className="flex flex-col gap-6 pb-16 animate-fade-in">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="meme-title text-[1.8rem] font-black leading-tight text-text-primary">
          <Meme spot="discTitle" plain={t('discover.title')} />
        </h1>
        {high && <span aria-hidden="true" className="meme-sfx meme-page-sfx meme-sfx-don" />}
        <span className="flex-1" />
        <Button variant="primary" onClick={() => setSurpriseOpen(true)} title={t('discover.surpriseHint')}>
          <Dices aria-hidden="true" className="h-4 w-4" />
          <Meme spot="surprise" plain={t('discover.surpriseMe')} />
        </Button>
      </div>

      <div className="ui-card flex flex-col gap-3 rounded-xl bg-bg-card p-4">
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-[200px] flex-1">
            <Search
              aria-hidden="true"
              className="pointer-events-none absolute start-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted"
            />
            <input
              type="text"
              aria-label={t('discover.searchLabel')}
              placeholder={memeText('search', t('discover.searchPlaceholder'))}
              autoComplete="off"
              spellCheck={false}
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && input.trim()) commitQuery(input);
              }}
              className="h-9 w-full rounded-md bg-bg-input ps-9 pe-9 text-[13px] text-text-primary placeholder:text-text-muted"
            />
            {input && (
              <button
                type="button"
                aria-label={t('discover.clearSearch')}
                onClick={() => setInput('')}
                className="absolute end-1 top-1/2 flex h-7 w-7 -translate-y-1/2 cursor-pointer items-center justify-center rounded-md text-text-muted transition-colors hover:text-text-primary"
              >
                <X aria-hidden="true" className="h-4 w-4" />
              </button>
            )}
          </div>

          <CustomSelect
            aria-label={t('discover.sortOrder')}
            className="min-w-44 max-w-64"
            value={sort}
            onChange={(val) => setParam('sort', val, DEFAULT_SORT)}
            options={high ? sorts.map((o) => ({ ...o, label: memeText('sort', o.label) })) : sorts}
          />
          <label className="flex cursor-pointer items-center gap-2 text-[13px] text-text-secondary">
            <Switch checked={hideWatched} onChange={setHideWatched} />
            {t('discover.hideWatched')}
          </label>

          {smartRule && !isTyping && (
            <Button variant="ghost" onClick={() => setSaveRule(smartRule)} title={t('discover.saveCollectionHint')}>
              <BookmarkPlus aria-hidden="true" className="h-4 w-4" />
              {t('discover.saveCollection')}
            </Button>
          )}
          {hasActiveFilters && (
            <Button variant="ghost" onClick={clearFilters}>
              <X aria-hidden="true" className="h-4 w-4" />
              {t('discover.reset')}
            </Button>
          )}
        </div>

        <p className="flex items-center gap-1.5 text-xs text-text-muted">
          <Info aria-hidden="true" className="h-3.5 w-3.5" />
          <Meme spot="genres" plain={t('discover.genresHint')} />
        </p>
        <div role="group" aria-label={t('discover.genresHint')} className="flex flex-wrap items-center gap-2">
          {GENRES.map((genre) => {
            const state = selectedGenres.includes(genre) ? 'include' : excludedGenres.includes(genre) ? 'exclude' : 'off';
            const label = t(GENRE_LABELS[genre]);
            return (
              <button
                key={genre}
                type="button"
                onClick={() => cycleGenre(genre)}
                aria-label={
                  state === 'off'
                    ? label
                    : t(state === 'include' ? 'discover.genreIncluded' : 'discover.genreLeftOut', { genre: label })
                }
                title={t(
                  state === 'off' ? 'discover.clickToInclude' : state === 'include' ? 'discover.clickToLeaveOut' : 'discover.clickToClear'
                )}
                className={clsx(
                  'ui-chip inline-flex h-7 cursor-pointer items-center gap-1 whitespace-nowrap rounded-sm px-3 text-xs transition-colors select-none',
                  state === 'include' && 'bg-accent-tint text-accent-300',
                  state === 'exclude' && 'bg-state-error/15 text-state-error line-through',
                  state === 'off' && 'bg-bg-elevated text-text-secondary hover:text-text-primary'
                )}
              >
                {state === 'include' && <Check aria-hidden="true" className="h-3 w-3" />}
                {state === 'exclude' && <X aria-hidden="true" className="h-3 w-3" />}
                {label}
              </button>
            );
          })}
          {excludedGenres.length > 0 && anilistOnly}
        </div>

        {/* Rare filters fold away; they start open while one of them is set, so none is hidden. */}
        <details
          open={moreOpen}
          onToggle={(e) => setMoreOpen(e.currentTarget.open)}
          className="ui-more-filters"
        >
          <summary className="inline-flex h-8 cursor-pointer select-none items-center gap-1.5 rounded-md px-3 text-[13px] font-medium text-text-secondary transition-colors hover:bg-ink/10 hover:text-text-primary">
            <SlidersHorizontal aria-hidden="true" className="h-4 w-4" />
            {t('discover.moreFilters')}
            <ChevronDown aria-hidden="true" className="ui-more-chevron h-3.5 w-3.5 transition-transform" />
          </summary>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <CustomSelect
              aria-label={t('discover.format')}
              className="min-w-36 max-w-64"
              value={format}
              onChange={(val) => setParam('format', val)}
              options={formats}
            />
            <CustomSelect
              aria-label={t('discover.status')}
              className="min-w-44 max-w-64"
              value={status}
              onChange={(val) => setParam('status', val)}
              options={statuses}
            />
            <CustomSelect aria-label={t('discover.season')} className="min-w-32 max-w-64" value={season} onChange={(val) => setParam('season', val)} options={seasons} />
            <CustomSelect aria-label={t('discover.year')} className="min-w-28 max-w-64" value={year} onChange={(val) => setParam('year', val)} options={years} />
            {(year || season) && anilistOnly}
            <CustomSelect aria-label={t('discover.minimumScore')} className="min-w-36 max-w-64" value={minScore} onChange={(val) => setParam('score', val)} options={minScores} />
            {minScore && anilistOnly}
            {/* Committed on Enter or when the box loses focus. */}
            <input
              type="text"
              aria-label={t('discover.studio')}
              placeholder={t('discover.studioPlaceholder')}
              value={studioText}
              onChange={(e) => setStudioText(e.target.value)}
              maxLength={80}
              autoComplete="off"
              spellCheck={false}
              onBlur={(e) => e.target.value.trim() !== studio && setParam('studio', e.target.value.trim())}
              onKeyDown={(e) => e.key === 'Enter' && setParam('studio', e.currentTarget.value.trim())}
              className="h-9 w-40 rounded-md bg-bg-input px-3 text-[13px] text-text-primary placeholder:text-text-muted"
            />
          </div>
        </details>

        {!input.trim() && searchHistory.history.length > 0 && (
          <div role="group" aria-label={t('discover.recentSearches')} className="flex flex-wrap items-center gap-2">
            <History aria-hidden="true" className="h-4 w-4 text-text-muted" />
            {searchHistory.history.map((recent) => (
              <span
                key={recent}
                className="ui-chip inline-flex h-7 max-w-[16rem] items-center rounded-sm bg-bg-elevated text-xs text-text-secondary"
              >
                <button
                  type="button"
                  onClick={() => commitQuery(recent)}
                  title={t('discover.searchFor', { query: recent })}
                  className="h-full min-w-0 cursor-pointer truncate rounded-s-sm ps-3 pe-1.5 transition-colors hover:text-text-primary"
                >
                  {recent}
                </button>
                <button
                  type="button"
                  aria-label={t('discover.removeRecent', { query: recent })}
                  onClick={() => searchHistory.remove(recent)}
                  className="flex h-full w-6 flex-shrink-0 cursor-pointer items-center justify-center rounded-e-sm text-text-muted transition-colors hover:bg-ink/10 hover:text-text-primary"
                >
                  <X aria-hidden="true" className="h-3 w-3" />
                </button>
              </span>
            ))}
            <Button variant="ghost" size="sm" onClick={searchHistory.clear}>
              {t('discover.clear')}
            </Button>
          </div>
        )}
      </div>

      {isLoading && high && (
        <p className="meme-greet justify-center">
          <MemeFrame spot="searching" className="meme-run-sm" />
          <Meme spot="searching" plain={t('common.loading')} />
        </p>
      )}
      {isLoading ? (
        <div aria-busy="true" className={GRID_CLASS}>
          {Array.from({ length: PER_PAGE }).map((_, i) => (
            <SkeletonCard key={i} />
          ))}
        </div>
      ) : isError ? (
        <ErrorState
          title={t('discover.searchFailed')}
          error={error}
          onRetry={() => refetch()}
          retryLabel={isFetching ? t('discover.retrying') : t('common.retry')}
        />
      ) : shown.length === 0 ? (
        hideWatched && page === 1 && !!unwatched.data?.read ? (
          // The catalogue has titles, all of them watched.
          <EmptyState
            icon={<EyeOff aria-hidden="true" className="h-8 w-8" />}
            title={t('discover.allWatched')}
            description={t('discover.allWatchedHint')}
          />
        ) : page > 1 ? (
          <EmptyState
            icon={<SearchX aria-hidden="true" className="h-8 w-8" />}
            title={
              high ? t('discover.noMoreResults') : fun ? t('fun.endOfResults') : playful ? t('discover.endPlayful') : t('discover.noMoreResults')
            }
            description={playful ? t('discover.endPlayfulHint') : t('discover.lastPage')}
            kaomoji="(^_^)b"
            meme="endRes"
          />
        ) : (
          <EmptyState
            icon={<SearchX aria-hidden="true" className="h-8 w-8" />}
            title={
              high ? t('discover.noAnimeFound') : fun ? t('fun.searchEmpty') : playful ? t('discover.noMatchPlayful') : t('discover.noAnimeFound')
            }
            description={playful ? t('discover.noMatchPlayfulHint') : t('discover.noMatchHint')}
            mood="confused"
            meme="noRes"
            memePlate
            kaomoji="(o_O)?"
            action={
              hasActiveFilters ? (
                <Button variant="primary" onClick={clearFilters}>
                  {t('discover.clearFilters')}
                </Button>
              ) : undefined
            }
          />
        )
      ) : (
        <div
          aria-busy={isPlaceholderData}
          // Opening a result keeps its search in the recent list.
          onClickCapture={(e) => {
            if (urlQuery && e.target instanceof Element && e.target.closest('a')) searchHistory.record(urlQuery);
          }}
          className={clsx(GRID_CLASS, 'transition-opacity', isPlaceholderData && 'opacity-50')}
        >
          {shown.map((anime) => (
            <AnimeCard key={anime.id} media={anime} />
          ))}
        </div>
      )}

      {showPager && (
        <nav aria-label={t('discover.pages')} className="flex items-center justify-center gap-4 pt-2">
          <Button
            variant="ghost"
            onClick={() => goToPage(page - 1)}
            disabled={page <= 1 || isPlaceholderData}
          >
            <ChevronLeft aria-hidden="true" className="h-4 w-4 rtl:-scale-x-100" />
            {t('discover.previous')}
          </Button>

          <span className="flex min-w-[72px] items-center justify-center gap-2 text-xs tabular-nums text-text-muted">
            {t('discover.page', { page })}
            {(isFetching || isTyping) && <Spinner size="sm" />}
          </span>

          <Button
            variant="ghost"
            onClick={() => goToPage(page + 1)}
            disabled={isError || !mayHaveNext || isPlaceholderData}
          >
            {t('discover.next')}
            <ChevronRight aria-hidden="true" className="h-4 w-4 rtl:-scale-x-100" />
          </Button>
        </nav>
      )}

      <SurpriseCard isOpen={surpriseOpen} onClose={() => setSurpriseOpen(false)} draw={drawSurprise} watchedReady={watchedReady} />
      {saveRule && (
        <CreatePlaylistModal
          rule={saveRule}
          onClose={() => setSaveRule(null)}
          onCreated={(collection) => {
            setSaveRule(null);
            navigate(`/library?tab=playlists&playlist=${encodeURIComponent(collection.id)}`);
          }}
        />
      )}
    </div>
  );
};
