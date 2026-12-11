import { useEffect, useSyncExternalStore } from 'react';
import { useLocation, useNavigationType } from 'react-router-dom';
import { canGoBack, canGoForward, previousKey, startHistory, visit, type NavHistory } from '../lib/navHistory';

let history: NavHistory | null = null;
const paths = new Map<string, string>();
const listeners = new Set<() => void>();
const snapshot = () => (history && `${canGoBack(history) ? 1 : 0}${canGoForward(history) ? 1 : 0}`) ?? '00';

/** Follows the router's entries so the title bar knows whether back and forward lead anywhere; mounted once. */
export function useNavTracker(): void {
  const { key, pathname } = useLocation();
  const type = useNavigationType();
  useEffect(() => {
    paths.set(key, pathname);
    history = history ? visit(history, key, type) : startHistory(key);
    listeners.forEach((l) => l());
  }, [key, pathname, type]);
}

/** The page of the entry before this one. */
export const previousPath = (): string | undefined => (history ? paths.get(previousKey(history) ?? '') : undefined);

/** Whether there is an entry before and after the current one. */
export function useNavState(): { back: boolean; forward: boolean } {
  const s = useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    snapshot
  );
  return { back: s[0] === '1', forward: s[1] === '1' };
}
