import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import { BookmarkPlus, Dices, History, SlidersHorizontal, X } from 'lucide-react';
import { useTabsStore } from '../stores/tabsStore';
import { onFiltersChange } from '../lib/discoverMemory';
import { CustomSelect } from '../components/CustomSelect';
import { Button } from '../components/ui/Button';
import { Modal } from '../components/ui/Modal';
import { SurpriseCard } from '../components/SurpriseCard';
import { CreatePlaylistModal } from '../components/library/CreatePlaylistModal';
import { BrowseRows } from '../components/discover/BrowseRows';
import { FilterChips } from '../components/discover/FilterChips';
import { FilterPanel } from '../components/discover/FilterPanel';
import { Results } from '../components/discover/Results';
import { SearchBox } from '../components/discover/SearchBox';
import { sortOptions } from '../components/discover/options';
import { useDiscoverResults } from '../components/discover/useDiscoverResults';
import { useSurpriseDraw } from '../components/discover/useSurprise';
import { ruleFromSearch } from '../lib/smartRule';
import { hidesWatched } from '../lib/discoverFilters';
import { activeChips, DEFAULT_SORT, isBrowsing, removeChip, searchFromParams, withParams } from '../lib/discoverView';
import { useDebouncedValue } from '../hooks/useDebouncedValue';
import { useSearchHistory } from '../hooks/useSearchHistory';
import { useMediaQuery } from '../hooks/useMediaQuery';
import { useStoredChoice } from '../hooks/useStoredChoice';
import { Meme, useHighModule, useMemeText } from '../components/meme/Meme';
import { t } from '../i18n';
import type { Media } from '../types';

const SEARCH_DEBOUNCE_MS = 350;
const SUGGESTIONS = 6;

export const Discover: React.FC = () => {
  // The URL is the single source of truth for filters, so Back restores them.
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();
  // The rule being saved as a smart collection (the name dialog is open while set).
  const [saveRule, setSaveRule] = useState<string | null>(null);
  const [surpriseOpen, setSurpriseOpen] = useState(false);
  const high = useHighModule();
  const memeText = useMemeText();
  const searchHistory = useSearchHistory();
  const sorts = useMemo(sortOptions, []);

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

  // Filters edit the current history entry instead of adding one per change.
  const update = useCallback(
    (next: (params: URLSearchParams) => URLSearchParams) => setSearchParams(next, { replace: true }),
    [setSearchParams]
  );

  const urlQuery = searchParams.get('q') ?? '';
  const filters = searchFromParams(searchParams);
  const chips = activeChips(searchParams);
  const browsing = isBrowsing(searchParams);

  // The text box is local state; it reaches the URL (and the query) after a pause in typing.
  const [input, setInput] = useState(urlQuery);
  const debouncedInput = useDebouncedValue(input, SEARCH_DEBOUNCE_MS);
  const lastSyncedQuery = useRef(urlQuery);
  // Through a ref: `update` changes with the URL, and a stale debounced text must not overwrite a committed one.
  const updateRef = useRef(update);
  updateRef.current = update;
  useEffect(() => {
    const trimmed = debouncedInput.trim();
    if (trimmed === lastSyncedQuery.current) return;
    lastSyncedQuery.current = trimmed;
    updateRef.current((params) => withParams(params, { q: trimmed }));
  }, [debouncedInput]);
  // Back/forward or a reset changed the URL: bring the text box in line.
  useEffect(() => {
    if (urlQuery === lastSyncedQuery.current) return;
    lastSyncedQuery.current = urlQuery;
    setInput(urlQuery);
  }, [urlQuery]);

  // Puts a query in the box and the URL at once (a recent search, a suggestion, or Enter).
  const commitQuery = (value: string) => {
    const trimmed = value.trim();
    setInput(value);
    lastSyncedQuery.current = trimmed;
    update((params) => withParams(params, { q: trimmed }));
    if (trimmed) searchHistory.record(trimmed);
  };

  const clearAll = () => {
    lastSyncedQuery.current = '';
    setInput('');
    setSearchParams(new URLSearchParams(), { replace: true });
  };

  const results = useDiscoverResults(filters, {
    hideWatched: hidesWatched(searchParams.get('unwatched'), urlQuery),
    notInList: searchParams.get('mine') === '0',
    needWatched: surpriseOpen,
    enabled: !browsing,
  });
  const drawSurprise = useSurpriseDraw(results.watched);
  // The list under the box is the top of the grid: one request serves both.
  const isTyping = input.trim() !== urlQuery;
  const suggestions = isTyping || browsing || results.isPlaceholderData ? [] : results.shown.slice(0, SUGGESTIONS);
  const openPick = (anime: Media) => {
    searchHistory.record(urlQuery);
    navigate(`/detail/${anime.id}`);
  };

  // Beside the grid on wide windows (and then remembered, so Back finds the same columns), over it otherwise.
  const wide = useMediaQuery('(min-width: 1200px)');
  const [docked, setDocked] = useStoredChoice('discover-filters', ['closed', 'open'], 'closed');
  const [sheetOpen, setSheetOpen] = useState(false);
  const panelOpen = wide ? docked === 'open' : sheetOpen;
  const toggleButton = useRef<HTMLDivElement>(null);
  const togglePanel = () => (wide ? setDocked(panelOpen ? 'closed' : 'open') : setSheetOpen(true));
  const closeDocked = () => {
    setDocked('closed');
    toggleButton.current?.querySelector('button')?.focus();
  };

  // The filters in the URL as a smart-collection rule; null when only a sort order is set.
  const smartRule = ruleFromSearch(searchParams);
  const panel = <FilterPanel params={searchParams} onChange={update} />;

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
          <SearchBox
            value={input}
            placeholder={memeText('search', t('discover.searchPlaceholder'))}
            suggestions={suggestions}
            onChange={setInput}
            onSubmit={() => commitQuery(input)}
            onPick={openPick}
          />
          <CustomSelect
            aria-label={t('discover.sortOrder')}
            className="min-w-44 max-w-64"
            value={filters.sort}
            onChange={(sort) => update((params) => withParams(params, { sort: sort === DEFAULT_SORT ? '' : sort }))}
            options={high ? sorts.map((o) => ({ ...o, label: memeText('sort', o.label) })) : sorts}
          />
          <div ref={toggleButton}>
            <Button variant={panelOpen ? 'secondary' : 'ghost'} onClick={togglePanel} aria-expanded={panelOpen}>
              <SlidersHorizontal aria-hidden="true" className="h-4 w-4" />
              {t('discover.filters')}
              {chips.length > 0 && (
                <span className="rounded-full bg-accent-tint px-1.5 text-[11px] tabular-nums text-accent-300">{chips.length}</span>
              )}
            </Button>
          </div>
          {smartRule && !isTyping && (
            <Button variant="ghost" onClick={() => setSaveRule(smartRule)} title={t('discover.saveCollectionHint')}>
              <BookmarkPlus aria-hidden="true" className="h-4 w-4" />
              {t('discover.saveCollection')}
            </Button>
          )}
        </div>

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

      <FilterChips
        chips={chips}
        onRemove={(chip) => update((params) => removeChip(params, chip))}
        onClear={() => update((params) => chips.reduce(removeChip, params))}
        onEmpty={() => toggleButton.current?.querySelector('button')?.focus()}
      />

      <div className="flex items-start gap-6">
        {wide && panelOpen && (
          <aside
            aria-label={t('discover.filters')}
            onKeyDown={(e) => {
              if (e.key !== 'Escape' || e.defaultPrevented) return;
              e.preventDefault(); // or TV mode would also go back
              closeDocked();
            }}
            className="ui-card sticky top-0 max-h-[calc(100vh-7rem)] w-72 flex-shrink-0 overflow-y-auto rounded-xl bg-bg-card p-4"
          >
            {panel}
          </aside>
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-6">
          {browsing ? (
            <BrowseRows />
          ) : (
            <Results
              results={results}
              query={urlQuery}
              filtered={chips.length > 0 || !!urlQuery}
              onClear={clearAll}
              onSearch={commitQuery}
              onOpen={() => urlQuery && searchHistory.record(urlQuery)}
            />
          )}
        </div>
      </div>

      {!wide && (
        <Modal isOpen={sheetOpen} onClose={() => setSheetOpen(false)} title={t('discover.filters')} size="md">
          <div className="max-h-[70vh] overflow-y-auto p-0.5">{panel}</div>
        </Modal>
      )}

      <SurpriseCard isOpen={surpriseOpen} onClose={() => setSurpriseOpen(false)} draw={drawSurprise} watchedReady={results.watchedReady} />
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
