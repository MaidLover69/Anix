import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { useQuery, type UseQueryResult } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { Bookmark, ExternalLink, ListFilter, Pencil, Play, Search } from 'lucide-react';
import { Button, EmptyState, ErrorState, SegmentedControl, errorMessage } from '../ui';
import { AnimeCard } from '../AnimeCard';
import { CustomSelect } from '../CustomSelect';
import { useKeptList } from '../../hooks/useKeptList';
import { useMemeLevel, usePlayful } from '../../hooks/useSettings';
import { anyTrackerConnected, useAccountStatus } from '../../hooks/useAccounts';
import { useAniListLibrary } from '../../hooks/useAniList';
import { LIST_STATUS_OPTIONS, useSyncListStatuses } from '../../hooks/useLibrary';
import { useOpenExternal } from '../../hooks/useOpenExternal';
import { isHistoryEntryFinished, watchPath } from '../../hooks/watchProgress';
import { useUIStore } from '../../stores/uiStore';
import { filterMyList, mergeMyList, parseSort, parseStatus, resumeEntry, type MyListEntry, type StatusFilter } from '../../lib/myList';
import type { ComickLibraryEntry, HistoryEntry, ListStatusValue, MediaListEntry, WatchlistEntry } from '../../types';
import { locale, t } from '../../i18n';
import { Meme, type MemeSpot } from '../meme/Meme';
import { BrowseAnimeButton } from './BrowseAnimeButton';
import { CoverThumb } from './CoverThumb';
import { EditListEntryModal } from './EditListEntryModal';
import { categoryLabel, episodeLabel, INPUT_CLASS, mediaFromListRow } from './format';
import { PosterGrid, PosterGridSkeleton, ShowMore } from './PosterGrid';

const STATUS_MEME: Partial<Record<ListStatusValue, MemeSpot>> = {
  PLANNING: 'stPlan',
  COMPLETED: 'stDone',
  PAUSED: 'stHold',
  DROPPED: 'stDrop',
};

interface MyListTabProps {
  query: UseQueryResult<WatchlistEntry[]>;
  history: HistoryEntry[];
}

/** The watchlist and the connected trackers' lists as one grid. Status, sort and search live in the URL, so Back restores them. */
export const MyListTab: React.FC<MyListTabProps> = ({ query, history }) => {
  const [searchParams, setSearchParams] = useSearchParams();
  const status = parseStatus(searchParams.get('status'));
  const sort = parseSort(searchParams.get('sort'));
  const urlSearch = searchParams.get('q') ?? '';
  const setParam = (name: string, value: string, fallback: string) => {
    const next = new URLSearchParams(searchParams);
    if (value === fallback) next.delete(name);
    else next.set(name, value);
    setSearchParams(next, { replace: true });
  };
  // The field keeps its own text: a value read back from the URL arrives late and moves the caret.
  const [search, setSearch] = useState(urlSearch);
  const typed = useRef(urlSearch);
  useEffect(() => {
    if (urlSearch !== typed.current) setSearch((typed.current = urlSearch));
  }, [urlSearch]);

  const accountsQuery = useAccountStatus();
  const accounts = accountsQuery.data;
  const anilistOn = Boolean(accounts?.anilist.connected);
  const comickOn = Boolean(accounts?.comick.connected);
  const trackerOn = anyTrackerConnected(accounts);
  const anilistQuery = useAniListLibrary(anilistOn);
  const comickQuery = useQuery<ComickLibraryEntry[]>({
    queryKey: ['comickLibrary'],
    queryFn: () => invoke<ComickLibraryEntry[]>('get_comick_library'),
    enabled: comickOn,
    staleTime: 5 * 60 * 1000,
  });
  // With AniList connected its statuses win; read them in once per visit.
  useSyncListStatuses(anilistOn);
  const setAuthDialogOpen = useUIStore((state) => state.setAuthDialogOpen);
  const playful = usePlayful();
  const memeLevel = useMemeLevel();
  const [editing, setEditing] = useState<MediaListEntry | null>(null);

  const entries = useMemo(
    () => mergeMyList(query.data ?? [], (anilistOn && anilistQuery.data) || [], (comickOn && comickQuery.data) || [], history),
    [query.data, anilistOn, anilistQuery.data, comickOn, comickQuery.data, history]
  );
  const shown = filterMyList(entries, { status, query: urlSearch, sort }, locale());
  const list = useKeptList(shown, `list:${status}:${sort}:${urlSearch}`);

  const problems = [
    query.isError && entries.length > 0 && { title: t('watchlistTab.loadError'), error: query.error, retry: query.refetch },
    accountsQuery.isError && { title: t('aniListTab.accountsError'), error: accountsQuery.error, retry: accountsQuery.refetch },
    anilistOn && anilistQuery.isError && { title: t('aniListTab.listError'), error: anilistQuery.error, retry: anilistQuery.refetch },
    comickOn && comickQuery.isError && { title: t('comickTab.libraryError'), error: comickQuery.error, retry: comickQuery.refetch },
  ].filter((p) => !!p);

  const notices = (
    <>
      {problems.map((problem) => (
        <div key={problem.title} role="alert" className="flex flex-wrap items-center gap-2 text-xs text-state-error">
          <span className="select-text">{`${problem.title}: ${errorMessage(problem.error)}`}</span>
          <Button variant="ghost" size="sm" onClick={() => void problem.retry()}>
            {t('common.retry')}
          </Button>
        </div>
      ))}
      {accounts && !anilistOn && (
        <Button variant="ghost" size="sm" className="self-start" onClick={() => setAuthDialogOpen(true)}>
          {t('aniListTab.connect')}
        </Button>
      )}
    </>
  );

  // Nothing local yet: wait for the trackers before calling the list empty.
  const loading = query.isLoading || (entries.length === 0 && (anilistQuery.isLoading || comickQuery.isLoading));
  if (loading) return <PosterGridSkeleton />;

  if (query.isError && entries.length === 0) {
    return <ErrorState title={t('watchlistTab.loadError')} error={query.error} onRetry={() => query.refetch()} />;
  }

  if (entries.length === 0) {
    return (
      <>
        {notices}
        <EmptyState
          icon={<Bookmark className="w-8 h-8" aria-hidden="true" />}
          title={
            memeLevel === 'medium'
              ? t('fun.watchlistEmpty')
              : playful && memeLevel === 'low'
                ? t('watchlistTab.emptyPlayful')
                : t('watchlistTab.empty')
          }
          meme="wlEmpty"
          description={playful ? t('watchlistTab.emptyHintPlayful') : t('watchlistTab.emptyHint')}
          mood="sleepy"
          kaomoji="(._.)"
          action={<BrowseAnimeButton />}
        />
      </>
    );
  }

  const chips: { value: StatusFilter; label: string }[] = [...LIST_STATUS_OPTIONS, { value: 'ALL', label: t('watchlistTab.all') }];
  const statusLabel = chips.find((chip) => chip.value === status)!.label;

  return (
    <>
      <div className="flex flex-wrap items-center gap-3">
        <div className="max-w-full overflow-x-auto">
          <SegmentedControl<StatusFilter>
            aria-label={t('watchlistTab.filterLabel')}
            value={status}
            onChange={(value) => setParam('status', value, 'CURRENT')}
            options={chips.map((chip) => {
              const spot = chip.value === 'ALL' ? undefined : STATUS_MEME[chip.value];
              return {
                value: chip.value,
                label: (
                  <>
                    {spot ? <Meme spot={spot} plain={chip.label} /> : chip.label}
                    <span className="ms-1.5 tabular-nums opacity-70">
                      {chip.value === 'ALL' ? entries.length : entries.filter((e) => e.status === chip.value).length}
                    </span>
                  </>
                ),
              };
            })}
          />
        </div>
        <label className="relative ms-auto w-52 max-w-full">
          <Search aria-hidden="true" className="pointer-events-none absolute start-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" />
          <input
            type="search"
            aria-label={t('myList.search')}
            placeholder={t('myList.search')}
            value={search}
            onChange={(event) => {
              setSearch((typed.current = event.target.value));
              setParam('q', event.target.value, '');
            }}
            className={`${INPUT_CLASS} ps-8`}
          />
        </label>
        <CustomSelect
          aria-label={t('myList.sort')}
          className="w-44"
          value={sort}
          onChange={(value) => setParam('sort', value, 'added')}
          options={[
            { value: 'added', label: t('myList.sortAdded') },
            { value: 'watched', label: t('myList.sortWatched') },
            { value: 'title', label: t('myList.sortTitle') },
            { value: 'score', label: t('myList.sortScore') },
          ]}
        />
      </div>

      {notices}

      {shown.length === 0 ? (
        <EmptyState
          icon={<ListFilter className="w-8 h-8" aria-hidden="true" />}
          title={urlSearch.trim() ? t('myList.noMatch') : t('watchlistTab.filterEmpty', { status: statusLabel })}
          description={urlSearch.trim() ? undefined : t('watchlistTab.filterEmptyHint')}
        />
      ) : (
        <PosterGrid>
          {list.visible.map((entry) => (
            <MyListCard key={entry.key} entry={entry} waiting={trackerOn && !entry.synced} onEdit={setEditing} />
          ))}
        </PosterGrid>
      )}
      {list.hasMore && (
        <ShowMore sentinelRef={list.sentinelRef} onClick={list.showMore} remaining={shown.length - list.visible.length} />
      )}
      {editing && <EditListEntryModal entry={editing} onClose={() => setEditing(null)} />}
    </>
  );
};

const MyListCard: React.FC<{ entry: MyListEntry; waiting: boolean; onEdit: (entry: MediaListEntry) => void }> = ({ entry, waiting, onEdit }) => {
  const openExternal = useOpenExternal();
  const { id, title, progress, total, tracker } = entry;
  const detail = [
    progress !== null
      ? t('myList.episodeOf', { progress, total: total ?? '?' })
      : total !== null
        ? t('common.episodeCount', { count: total })
        : null,
    entry.score > 0 ? t('aniListTab.score', { score: entry.score }) : null,
  ]
    .filter(Boolean)
    .join(' · ');

  let play: React.ReactNode = null;
  if (id !== null && entry.status === 'CURRENT') {
    const resume = resumeEntry(entry, isHistoryEntryFinished);
    const last = entry.history;
    const episode = last ? `${episodeLabel(last.episode_number)} · ${categoryLabel(last.category)}` : '';
    const label = resume
      ? t('historyTab.continueLabel', { title, episode })
      : last
        ? t('historyTab.finishedLabel', { title, episode })
        : t('historyTab.openLabel', { title });
    play = (
      <Link
        // Nothing to resume here: the anime page knows the next released episode.
        to={resume ? watchPath(id, resume.episode_number, resume.category, null, resume.provider?.trim()) : `/detail/${id}`}
        aria-label={label}
        title={label}
        className="flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-full bg-accent-600 text-on-accent hover:bg-accent-700"
      >
        <Play aria-hidden="true" className="h-3.5 w-3.5 fill-current" />
      </Link>
    );
  }

  return (
    <div className="flex min-w-0 flex-col">
      {id === null ? (
        // Comick titles carry no AniList id, so the card opens the title on Comick.
        <button
          type="button"
          onClick={() => entry.url && openExternal(entry.url)}
          disabled={!entry.url}
          title={entry.url ? t('comickTab.openOnComick', { title }) : undefined}
          className="group flex flex-col gap-2 text-start focus-visible:outline-none"
        >
          <CoverThumb
            src={entry.cover}
            className="aspect-[2/3] w-full rounded-lg object-cover ring-accent-500/60 group-focus-visible:ring-2"
          />
          <span className="flex items-start gap-1 text-[13px] font-medium leading-snug text-text-primary">
            <span className="line-clamp-2">
              <bdi>{title}</bdi>
            </span>
            {entry.url && <ExternalLink aria-hidden="true" className="mt-0.5 h-3 w-3 flex-shrink-0 text-text-muted" />}
          </span>
        </button>
      ) : (
        <AnimeCard
          media={mediaFromListRow({
            id,
            title,
            cover: entry.cover,
            format: entry.format,
            averageScore: entry.averageScore,
            episodes: total,
          })}
        />
      )}
      <div className="mt-1 flex items-center justify-between gap-1 ps-0.5 text-[11px] tabular-nums text-text-muted">
        <span className="min-w-0 flex-1 truncate">{detail}</span>
        {tracker && (
          <Button
            icon
            variant="ghost"
            size="sm"
            aria-label={title ? t('aniListTab.editEntry', { title }) : t('aniListTab.editThisEntry')}
            onClick={() => onEdit(tracker)}
          >
            <Pencil aria-hidden="true" className="h-3.5 w-3.5" />
          </Button>
        )}
        {play}
      </div>
      {waiting && <span className="ps-0.5 text-[11px] text-state-warning">{t('detailStickyBar.notSentYet')}</span>}
    </div>
  );
};
