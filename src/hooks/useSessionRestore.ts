import { useEffect, useRef } from 'react';
import { useNavigate } from 'react-router-dom';
import { getCurrent } from '@tauri-apps/plugin-deep-link';
import { useSettings } from './useSettings';
import { useEmbeddedMpvStatus } from './useEmbeddedMpvStatus';
import { getSnapshot, openTab, restore, subscribe } from '../stores/tabsStore';
import { mayOverwrite, parseSession, parseStartPage, planStart, SESSION_KEY, sessionWrite } from '../lib/session';
import { isAppRoute, settleRoute, takeStartRoute } from '../lib/startRoute';
import { parseDeepLink } from '../lib/routes';

const SAVE_DELAY_MS = 1000;

/** Opens the tabs of the last run when "On start, open" says so (once), and keeps them saved while it does. */
export function useSessionRestore(): void {
  const settings = useSettings().data;
  const safeMode = useEmbeddedMpvStatus().data?.safe_mode;
  const navigate = useNavigate();
  const startPage = settings ? parseStartPage(settings.start_page) : undefined;
  const ready = startPage !== undefined && safeMode !== undefined;
  const restoredRef = useRef(false);
  // Saving starts after the restore decision; in safe mode only once the user has changed tabs.
  const saving = useRef(false);
  const decided = useRef(false);
  const baseline = useRef(getSnapshot());

  // Once, as soon as the setting and safe mode are known. It waits for the engine-restart route first.
  useEffect(() => {
    if (!ready || restoredRef.current) return;
    restoredRef.current = true;
    const decide = async () => {
      if (startPage !== 'last_session') return;
      const [urls, route] = await Promise.all([getCurrent().catch(() => null), takeStartRoute()]);
      const id = (urls ?? []).map(parseDeepLink).find((n) => n !== null) ?? null;
      const current = getSnapshot();
      const plan = planStart({
        startPage,
        safeMode: safeMode === true,
        saved: parseSession(localStorage.getItem(SESSION_KEY)),
        currentPath: current.tabs[current.active].path,
        route: isAppRoute(route) ? route : null,
        deepLinkPath: id === null ? null : `/detail/${id}`,
      });
      if (plan.restore && restore(parseSession(localStorage.getItem(SESSION_KEY)))) {
        if (plan.extra.kind === 'open') openTab(plan.extra.path, true);
        else if (plan.extra.kind === 'replace') navigate(plan.extra.path, { replace: true });
      }
      settleRoute(plan.routeHandled);
    };
    void decide().finally(() => {
      settleRoute(false);
      baseline.current = getSnapshot();
      decided.current = true;
      saving.current = mayOverwrite(true, safeMode === true, baseline.current, baseline.current);
    });
  }, [ready, startPage, safeMode, navigate]);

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
      saving.current = saving.current || mayOverwrite(decided.current, safeMode === true, baseline.current, getSnapshot());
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
  }, [startPage, safeMode]);
}
