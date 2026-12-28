import React, { useEffect } from 'react';
import { RouterProvider } from 'react-router/dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { router } from './router';
import { useThemeSync } from './hooks/useTheme';
import { useAppVersion, useSettings } from './hooks/useSettings';
import { needsSetup } from './lib/version';
import { applyLanguageSetting, useLocale } from './i18n';

// The first-start setup (and the language pickers it brings) loads only when it is due.
const SetupDialog = React.lazy(() =>
  import('./components/setup/SetupDialog').then((m) => ({ default: m.SetupDialog })),
);

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 5 * 60 * 1000, // 5 minutes
      gcTime: 30 * 60 * 1000, // 30 minutes in memory
      retry: 2,
      retryDelay: (attemptIndex) => Math.min(1000 * 2 ** attemptIndex, 10000),
      refetchOnWindowFocus: false, // don't refetch on tab focus
      // refetchOnReconnect is left at its default; queries that must not restart on a
      // network blip (episode sources) opt out in their own hook.
      // Every query is an IPC call to the backend, which also serves local data, so none
      // of them should pause when the webview thinks it is offline.
      networkMode: 'always',
    },
    mutations: {
      networkMode: 'always',
    },
  },
});

/** Renders nothing; it only has to live inside the query client. */
const ThemeSync: React.FC = () => {
  useThemeSync();
  return null;
};

/**
 * The screens, re-mounted when the interface language changes so every text is drawn again
 * in it (the route and the query cache are kept).
 */
const LocalizedApp: React.FC = () => {
  const settings = useSettings();
  const appLanguage = settings.data?.app_language;
  const settingsLoaded = settings.isSuccess;
  useEffect(() => {
    if (settingsLoaded) void applyLanguageSetting(appLanguage);
  }, [settingsLoaded, appLanguage]);
  const lang = useLocale();
  // React Router 6 timing: router updates are not wrapped in startTransition, so tabs and the
  // corner player see a new route in the same render as their own state.
  return <RouterProvider key={lang} router={router} useTransitions={false} />;
};

// Download ahead: its own chunk, started once.
void import('./hooks/useDownloadAhead').then((m) => m.startDownloadAhead(queryClient));

/** Mounts the setup dialog only while `needsSetup` holds; the dialog keeps its own other conditions. */
const SetupGate: React.FC = () => {
  const settings = useSettings().data;
  const version = useAppVersion().data;
  if (!settings || !version || !needsSetup(settings.setup_seen_version, version)) return null;
  return (
    <React.Suspense fallback={null}>
      <SetupDialog />
    </React.Suspense>
  );
};

export const App: React.FC = () => {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeSync />
      <LocalizedApp />
      <SetupGate />
    </QueryClientProvider>
  );
};
