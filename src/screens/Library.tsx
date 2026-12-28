import React from 'react';
import { Navigate, useSearchParams } from 'react-router';
import { ArrowLeft, BarChart3 } from 'lucide-react';
import { useWatchlist, useWatchHistory } from '../hooks/useLibrary';
import { usePlaylists } from '../hooks/usePlaylists';
import { useLocalScan } from '../hooks/useLocalScan';
import { Button, Tabs } from '../components/ui';
import type { TabItem } from '../components/ui';
import { PlaylistsTab } from '../components/PlaylistsTab';
import { MyListTab } from '../components/library/MyListTab';
import { HistoryTab } from '../components/library/HistoryTab';
import { LocalFilesTab } from '../components/library/LocalFilesTab';
import { StatsTab } from '../components/library/StatsTab';
import { libraryView } from '../lib/myList';
import { t } from '../i18n';
import { Meme, MemeImage, useHighModule } from '../components/meme/Meme';

// The values written to `?tab=`; My List is the default and writes none.
type LibraryTab = 'list' | 'playlists' | 'history' | 'local';

export const Library: React.FC = () => {
  // The tab lives in the URL so Back from an anime or the player returns to the same tab.
  const [searchParams, setSearchParams] = useSearchParams();
  const view = libraryView(searchParams);
  const activeTab: LibraryTab = view === 'stats' ? 'history' : view === 'downloads' ? 'list' : view;
  const setActiveTab = (tab: LibraryTab) => {
    setSearchParams(tab === 'list' ? {} : { tab }, { replace: true });
  };

  const watchlistQuery = useWatchlist();
  const historyQuery = useWatchHistory();
  const playlistsQuery = usePlaylists();
  // Kept here so a scan and its results survive switching tabs.
  const localScan = useLocalScan({ active: activeTab === 'local' });
  const high = useHighModule();

  // Downloads have their own page; old links to the tab go there.
  if (view === 'downloads') return <Navigate to="/downloads" replace />;

  const tabs: TabItem<LibraryTab>[] = [
    { value: 'list', label: <Meme spot="tabWatch" plain={t('library.myList')} /> },
    { value: 'playlists', label: <Meme spot="tabPlay" plain={t('library.collections')} />, count: playlistsQuery.data?.length },
    { value: 'history', label: <Meme spot="tabHist" plain={t('library.history')} />, count: historyQuery.data?.length },
    {
      value: 'local',
      label: <Meme spot="tabLocal" plain={t('library.myFiles')} />,
      count: localScan.status === 'done' ? localScan.files.length : undefined,
    },
  ];

  return (
    <div className="flex flex-col gap-6 pb-16 animate-fade-in">
      <h1 className="sr-only">{t('library.title')}</h1>
      {high && (
        // High only: a visible manga-panel header; the sr-only h1 above names the page.
        <div aria-hidden="true" className="meme-page-head flex items-center gap-3">
          <span className="meme-title text-2xl font-black text-text-primary">
            <Meme spot="libTitle" plain={t('library.title')} />
          </span>
          <MemeImage name="gilgamesh-gate-of-babylon" className="meme-hdr" />
        </div>
      )}
      <Tabs
        aria-label={t('library.sections')}
        tabs={tabs}
        value={activeTab}
        onChange={setActiveTab}
        panelId="library-panel"
      />

      <div
        id="library-panel"
        role="tabpanel"
        aria-labelledby={`library-panel-${activeTab}`}
        className="flex flex-col gap-6"
      >
        {view === 'list' && <MyListTab query={watchlistQuery} history={historyQuery.data ?? NO_HISTORY} />}
        {view === 'playlists' && <PlaylistsTab />}
        {(view === 'history' || view === 'stats') && (
          <>
            <Button
              variant="ghost"
              size="sm"
              className="self-end"
              onClick={() =>
                setSearchParams(view === 'stats' ? { tab: 'history' } : { tab: 'history', view: 'stats' }, { replace: true })
              }
            >
              {view === 'stats' ? (
                <>
                  <ArrowLeft aria-hidden="true" className="h-4 w-4 rtl:-scale-x-100" />
                  <Meme spot="tabHist" plain={t('library.history')} />
                </>
              ) : (
                <>
                  <BarChart3 aria-hidden="true" className="h-4 w-4" />
                  <Meme spot="tabStats" plain={t('library.stats')} />
                </>
              )}
            </Button>
            {view === 'stats' ? <StatsTab /> : <HistoryTab query={historyQuery} />}
          </>
        )}
        {view === 'local' && <LocalFilesTab scan={localScan} />}
      </div>
    </div>
  );
};

/** One array for "nothing yet", so the merged list is not rebuilt on every render. */
const NO_HISTORY: never[] = [];
