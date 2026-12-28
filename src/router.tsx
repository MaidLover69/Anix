import React, { useEffect, useLayoutEffect, useRef } from 'react';
import {
  createHashRouter,
  Navigate,
  Outlet,
  useLocation,
  useNavigate,
  useNavigationType,
  useParams,
} from 'react-router';
import { onOpenUrl, getCurrent } from '@tauri-apps/plugin-deep-link';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { TitleBar } from './components/TitleBar';
import { OfflineBanner } from './components/OfflineBanner';
import { ErrorBoundary } from './components/ErrorBoundary';
import { Sidebar } from './components/Sidebar';
import { ToastContainer } from './components/Toast';
import { EngineConfirmDialog } from './components/player/EngineConfirmDialog';
import { FastDrawingConfirmDialog } from './components/FastDrawingConfirmDialog';
import { PlayerHost } from './components/player/PlayerHost';
import { Button } from './components/ui/Button';
import { EmptyState } from './components/ui/EmptyState';
import { usePluginEvents } from './hooks/usePlugins';
import { usePartyFollow } from './hooks/usePartyFollow';
import { useCheckUpdate, usePlayful, useSaveSettings, useSettings } from './hooks/useSettings';
import { shouldPromptUpdate } from './lib/version';
import { useGlobalShortcuts } from './hooks/useGlobalShortcuts';
import { useSessionRestore } from './hooks/useSessionRestore';
import { useShortcutSync } from './hooks/useShortcuts';
import { useTabSync } from './hooks/useNavHistory';
import { savedScroll, setScroll } from './stores/tabsStore';
import { useUIStore } from './stores/uiStore';
import { t } from './i18n';
import { Home } from './screens/Home';
import { openAnimeId, parseAnimeId, parseDeepLink, parseVerifyLink } from './lib/routes';
import { errorMessage } from './components/ui/ErrorState';
import { VerifyLinkDialog, type VerifyLinkTarget } from './components/VerifyLinkDialog';

// Home is in the first file; the other screens (and the player's hls.js) load on their first visit,
// which keeps the start-up file small. Once loaded, a screen renders at once on later visits.
const Discover = React.lazy(() => import('./screens/Discover').then((m) => ({ default: m.Discover })));
const Detail = React.lazy(() => import('./screens/Detail').then((m) => ({ default: m.Detail })));
const Watch = React.lazy(() => import('./screens/Watch').then((m) => ({ default: m.Watch })));
const Library = React.lazy(() => import('./screens/Library').then((m) => ({ default: m.Library })));
const Schedule = React.lazy(() => import('./screens/Schedule').then((m) => ({ default: m.Schedule })));
const Settings = React.lazy(() => import('./screens/Settings').then((m) => ({ default: m.Settings })));
const Notifications = React.lazy(() =>
  import('./screens/Notifications').then((m) => ({ default: m.Notifications })),
);
// The shortcut list loads when it is first opened.
const HotkeyCheatSheet = React.lazy(() =>
  import('./components/HotkeyCheatSheet').then((m) => ({ default: m.HotkeyCheatSheet })),
);
// The command palette loads when it is first opened (it mounts its body only while open anyway).
const CommandPalette = React.lazy(() =>
  import('./components/CommandPalette').then((m) => ({ default: m.CommandPalette })),
);
const Downloads = React.lazy(() => import('./screens/Downloads').then((m) => ({ default: m.Downloads })));
const Recap = React.lazy(() => import('./screens/Recap').then((m) => ({ default: m.Recap })));
// The sign-in dialog loads when it is first opened (Modal renders nothing while closed anyway).
const AuthDialog = React.lazy(() => import('./components/AuthDialog').then((m) => ({ default: m.AuthDialog })));
const UpdateDialog = React.lazy(() => import('./components/UpdateDialog').then((m) => ({ default: m.UpdateDialog })));
const BulkDownloadDialog = React.lazy(() =>
  import('./components/BulkDownloadDialog').then((m) => ({ default: m.BulkDownloadDialog })),
);

// The URL the app was launched with is delivered once; later mounts must not replay it.
let launchUrlHandled = false;

/** How often a pending update window looks for a moment with no other dialog open. */
const PROMPT_RETRY_MS = 3000;

/**
 * Opens the update window by itself for a newer release; true once it has been opened, so the
 * window (loaded on first use) stays mounted and keeps an install's progress.
 */
function useUpdatePrompt(): boolean {
  const updateDialogOpen = useUIStore((s) => s.updateDialogOpen);
  const setUpdateDialogOpen = useUIStore((s) => s.setUpdateDialogOpen);
  const latest = useCheckUpdate().data?.version;
  const settings = useSettings().data;
  const saveSettings = useSaveSettings().mutate;
  const path = useLocation().pathname;
  const prompted = settings?.update_prompted_version;
  // A newer release opens this window once by itself, when no other dialog (setup, player
  // check) is showing and not over the player. Settings › About can still open it any time.
  useEffect(() => {
    if (!settings || updateDialogOpen || !shouldPromptUpdate(latest, prompted, path)) return;
    const timer = window.setInterval(() => {
      if (document.querySelector('[role="dialog"]')) return;
      window.clearInterval(timer);
      saveSettings({ update_prompted_version: latest });
      setUpdateDialogOpen(true);
    }, PROMPT_RETRY_MS);
    return () => window.clearInterval(timer);
  }, [settings, latest, prompted, path, updateDialogOpen, saveSettings, setUpdateDialogOpen]);

  const [opened, setOpened] = React.useState(false);
  if (updateDialogOpen && !opened) setOpened(true);
  return opened;
}

const AppLayout: React.FC = () => {
  const location = useLocation();
  const navigate = useNavigate();
  const navigationType = useNavigationType();
  const isWatchScreen = location.pathname.startsWith('/watch/');

  // The layout lives as long as the app, so plugin state stays current on every screen.
  usePluginEvents();
  // A watch party guest goes wherever the host's episode is.
  const partyCheck = usePartyFollow();

  const updateOpened = useUpdatePrompt();
  const commandPaletteOpen = useUIStore((s) => s.commandPaletteOpen);
  const playful = usePlayful();
  const setCommandPaletteOpen = useUIStore((s) => s.setCommandPaletteOpen);
  const hotkeyCheatSheetOpen = useUIStore((s) => s.hotkeyCheatSheetOpen);
  const setHotkeyCheatSheetOpen = useUIStore((s) => s.setHotkeyCheatSheetOpen);
  // The bulk download dialog loads on first open, which keeps it out of the start-up file.
  const bulkDownloadOpen = useUIStore((s) => s.bulkDownloadDialogOpen);
  const authDialogOpen = useUIStore((s) => s.authDialogOpen);

  const showToast = useUIStore((s) => s.showToast);
  // A verify link is ignored while its confirm dialog is open or its check is being opened.
  const [verifyTarget, setVerifyTarget] = React.useState<VerifyLinkTarget | null>(null);
  const verifyBusy = useRef(false);
  const failVerify = React.useCallback(
    (err: unknown) => showToast({ type: 'error', title: t('useSiteVerification.openFailed'), message: errorMessage(err) }),
    [showToast],
  );
  const finishVerify = React.useCallback(() => {
    verifyBusy.current = false;
    setVerifyTarget(null);
  }, []);
  const openVerify = React.useCallback(
    (target: VerifyLinkTarget) => {
      setVerifyTarget(null);
      invoke('open_extension_verification', { id: target.id })
        .catch(failVerify)
        .finally(() => {
          verifyBusy.current = false;
        });
    },
    [failVerify],
  );

  // Deep links: anix://anime/:id and anix://verify/:extension (and the older anilili://), at launch and while running (the single-instance
  // plugin forwards a second launch to this listener).
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    const handleUrls = (urls: string[] | null | undefined) => {
      for (const url of urls ?? []) {
        const id = parseDeepLink(url);
        if (id !== null) {
          navigate(`/detail/${id}`);
          return;
        }
        const extension = parseVerifyLink(url);
        if (extension !== null) {
          // Only asks: the backend checks the id (no search, no window) and the user confirms first.
          if (verifyBusy.current) return;
          verifyBusy.current = true;
          invoke<string>('prepare_extension_verification', { id: extension })
            .then((name) => setVerifyTarget({ id: extension, name }))
            .catch((err) => {
              verifyBusy.current = false;
              failVerify(err);
            });
          return;
        }
        console.warn('[DeepLink] ignored unsupported URL:', url);
      }
    };

    if (!launchUrlHandled) {
      launchUrlHandled = true;
      getCurrent()
        .then((urls) => {
          if (!cancelled) handleUrls(urls);
        })
        .catch((err) => {
          console.debug('[DeepLink] getCurrent failed (not running in Tauri?):', err);
        });
    }

    onOpenUrl(handleUrls)
      .then((fn) => {
        // The effect may have been cleaned up before the listener was registered.
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        console.debug('[DeepLink] onOpenUrl failed (not running in Tauri?):', err);
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [navigate, failVerify]);

  // A clicked release alert or tray item: the backend sends the id of the anime to open
  // (negative for a stand-in while AniList does not list it).
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    listen<number>('open-anime', (event) => {
      const id = openAnimeId(event.payload);
      if (id !== null) navigate(`/detail/${id}`);
    })
      .then((fn) => {
        // The effect may have been cleaned up before the listener was registered.
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch((err) => {
        console.debug('[Notifications] listen failed (not running in Tauri?):', err);
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [navigate]);

  useGlobalShortcuts();
  useSessionRestore();
  useShortcutSync();

  // Scroll: a new screen starts at the top; Back/Forward returns to where it was.
  const mainRef = useRef<HTMLElement>(null);
  // A move the tab store made (back, forward, a tab switch) restores the scroll; a replace keeps it; a new page starts at the top.
  const replaced = useRef(false);
  replaced.current = navigationType === 'REPLACE';
  useTabSync((restored) => {
    const main = mainRef.current;
    if (!main) return;
    if (restored) main.scrollTop = savedScroll();
    else if (!replaced.current) main.scrollTop = 0;
  });

  // Cards sliding under a still pointer would each lift, tilt and open a quick look over their
  // neighbours, so they ignore the pointer until the scrolling (page or row) stops.
  const settled = useRef(0);
  const holdCards = () => {
    const main = mainRef.current;
    main?.setAttribute('data-scrolling', '');
    window.clearTimeout(settled.current);
    settled.current = window.setTimeout(() => main?.removeAttribute('data-scrolling'), 150);
  };

  return (
    <>
    <div className="ui-app flex h-screen w-screen flex-col overflow-hidden bg-bg-page text-text-primary select-none">
      <TitleBar />
      <OfflineBanner />

      <div className="flex min-h-0 w-full flex-1 overflow-hidden">
        {!isWatchScreen && <Sidebar />}

        <main
          ref={mainRef}
          onScroll={(e) => setScroll(e.currentTarget.scrollTop)}
          onScrollCapture={holdCards}
          // The 6px scrollbar gutter is always reserved, so content keeps its width whether or
          // not a screen is long enough to scroll; the right padding is 6px less to balance it.
          className={`h-full min-w-0 flex-1 [&[data-scrolling]_.ui-anime-card]:pointer-events-none [&[data-scrolling]_.ui-continue-card]:pointer-events-none ${
            isWatchScreen
              ? 'overflow-hidden'
              : 'overflow-y-scroll py-6 ps-6 pe-[18px] xl:py-8 xl:ps-8 xl:pe-[26px]'
          }`}
        >
          <ErrorBoundary resetKey={location.pathname} playful={playful}>
            <React.Suspense fallback={null}>
              {isWatchScreen ? (
                <Outlet />
              ) : (
                <div className="mx-auto w-full max-w-[1600px]">
                  <Outlet />
                </div>
              )}
              <FocusNewScreen mainRef={mainRef} />
            </React.Suspense>
          </ErrorBoundary>
        </main>
      </div>

      <ToastContainer placement={isWatchScreen ? 'top-center' : 'bottom-right'} />
      {authDialogOpen && (
        <React.Suspense fallback={null}>
          <AuthDialog />
        </React.Suspense>
      )}
      {bulkDownloadOpen && (
        <React.Suspense fallback={null}>
          <BulkDownloadDialog />
        </React.Suspense>
      )}
      {updateOpened && (
        <React.Suspense fallback={null}>
          <UpdateDialog />
        </React.Suspense>
      )}
      <EngineConfirmDialog />
      <FastDrawingConfirmDialog />
      <VerifyLinkDialog target={verifyTarget} onOpen={openVerify} onCancel={finishVerify} />
      {commandPaletteOpen && (
        <React.Suspense fallback={null}>
          <CommandPalette isOpen onClose={() => setCommandPaletteOpen(false)} />
        </React.Suspense>
      )}
      {hotkeyCheatSheetOpen && (
        <React.Suspense fallback={null}>
          <HotkeyCheatSheet isOpen onClose={() => setHotkeyCheatSheetOpen(false)} />
        </React.Suspense>
      )}
    </div>
    {/* The playback session outlives the Watch screen; its corner frame sits outside `.ui-app`, whose mask has a hole for embedded mpv there. */}
    <PlayerHost onClosed={partyCheck} />
    </>
  );
};

/**
 * The clicked link is often gone with the old screen: start keyboard and screen-reader users at the new
 * screen's heading instead of the top of the window. It sits inside the Suspense boundary, so on a screen's
 * first visit it runs once that screen has loaded and its heading exists.
 */
const FocusNewScreen: React.FC<{ mainRef: React.RefObject<HTMLElement> }> = ({ mainRef }) => {
  const location = useLocation();
  const navigationType = useNavigationType();
  useLayoutEffect(() => {
    const main = mainRef.current;
    const active = document.activeElement;
    if (!main || navigationType !== 'PUSH' || (active && active !== document.body && active.isConnected)) return;
    const target = main.querySelector<HTMLElement>('h1') ?? main;
    if (!target.hasAttribute('tabindex')) target.tabIndex = -1;
    target.focus({ preventScroll: true });
  }, [location.key, navigationType, mainRef]);
  return null;
};

/** Rejects `/watch/abc/x` and the like before the player sees NaN ids. */
const WatchRoute: React.FC = () => {
  const { id, episodeNum } = useParams<{ id: string; episodeNum: string }>();
  const navigate = useNavigate();
  const idValid = parseAnimeId(id) !== null;
  const episodeValid = !!episodeNum && /^\d+(\.\d+)?$/.test(episodeNum);

  if (!idValid || !episodeValid) {
    return (
      <EmptyState
        className="h-full"
        title={t('router.invalidEpisode')}
        description={t('router.invalidEpisodeDetail', { path: `/watch/${id ?? ''}/${episodeNum ?? ''}` })}
        action={
          <Button
            variant="secondary"
            onClick={() => navigate(idValid ? `/detail/${id}` : '/', { replace: true })}
          >
            {idValid ? t('router.openAnime') : t('router.goHome')}
          </Button>
        }
      />
    );
  }

  return <Watch />;
};

export const router = createHashRouter([
  {
    path: '/',
    element: <AppLayout />,
    children: [
      { index: true, element: <Home /> },
      { path: 'discover', element: <Discover /> },
      { path: 'detail/:id', element: <Detail /> },
      { path: 'watch/:id/:episodeNum', element: <WatchRoute /> },
      { path: 'library', element: <Library /> },
      { path: 'schedule', element: <Schedule /> },
      { path: 'settings', element: <Settings /> },
      { path: 'notifications', element: <Notifications /> },
      { path: 'downloads', element: <Downloads /> },
      { path: 'recap', element: <Recap /> },
      { path: '*', element: <Navigate to="/" replace /> },
    ],
  },
]);
