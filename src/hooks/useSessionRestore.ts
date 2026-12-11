import { useEffect, useRef } from 'react';
import { getCurrent } from '@tauri-apps/plugin-deep-link';
import { useSettings } from './useSettings';
import { useEmbeddedMpvStatus } from './useEmbeddedMpv';
import { getSnapshot, restore, subscribe } from '../stores/tabsStore';
import { parseSession, parseStartPage, SESSION_KEY, sessionWrite, shouldRestore } from '../lib/session';
import { isAppRoute, takeStartRoute } from '../lib/startRoute';

const SAVE_DELAY_MS = 1000;

/** Opens the tabs of the last run when "On start, open" says so (once), and keeps them saved while it does. */
export function useSessionRestore(): void {
  const settings = useSettings().data;
  const safeMode = useEmbeddedMpvStatus().data?.safe_mode;
  const startPage = settings ? parseStartPage(settings.start_page) : undefined;
  const ready = startPage !== undefined && safeMode !== undefined;
  const restoredRef = useRef(false);
  const saving = useRef(false);

  // Once, as soon as the setting and safe mode are known.
  useEffect(() => {
    if (!ready || restoredRef.current) return;
    restoredRef.current = true;
    const decide = async () => {
      if (startPage !== 'last_session') return;
      const [urls, route] = await Promise.all([getCurrent().catch(() => null), takeStartRoute()]);
      // A route the engine restart asked for, or a deep link, already moved the first tab off Home.
      const snap = getSnapshot();
      const movedAway = snap.tabs.length !== 1 || snap.tabs[0].path !== '/';
      if (shouldRestore({ startPage, safeMode: safeMode === true, movedAway, restartRoute: isAppRoute(route), deepLink: (urls?.length ?? 0) > 0 })) {
        restore(parseSession(localStorage.getItem(SESSION_KEY)));
      }
    };
    void decide().finally(() => {
      saving.current = true;
    });
  }, [ready, startPage, safeMode, restoredRef]);

  // Saving: only for "Last session", debounced, flushed when the window goes away. Home keeps nothing.
  useEffect(() => {
    if (startPage === undefined) return;
    if ('remove' in (sessionWrite(startPage, false, null) ?? {})) {
      localStorage.removeItem(SESSION_KEY);
      return;
    }
    let timer: number | undefined;
    const save = () => {
      window.clearTimeout(timer);
      const w = sessionWrite(startPage, saving.current, getSnapshot());
      if (w && 'save' in w) localStorage.setItem(SESSION_KEY, w.save);
    };
    const unsubscribe = subscribe(() => {
      window.clearTimeout(timer);
      timer = window.setTimeout(save, SAVE_DELAY_MS);
    });
    window.addEventListener('pagehide', save);
    window.addEventListener('beforeunload', save);
    return () => {
      window.clearTimeout(timer);
      unsubscribe();
      window.removeEventListener('pagehide', save);
      window.removeEventListener('beforeunload', save);
    };
  }, [startPage]);
}
