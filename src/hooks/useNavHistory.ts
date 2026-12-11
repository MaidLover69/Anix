import { useLayoutEffect, useRef } from 'react';
import { useLocation, useNavigate, useNavigationType } from 'react-router-dom';
import { canBack, canForward, previousPathOf } from '../lib/tabs';
import { registerNavigator, routerMoved, useTabsStore } from '../stores/tabsStore';

/**
 * Follows the router into the active tab's own history, and lets the tab store drive the router
 * (tab switches, back, forward). Mounted once; runs in the layout phase so the scroll can follow.
 * `onMoved(true)` tells the move was the store's (back, forward, a tab switch): its scroll is restored.
 */
export function useTabSync(onMoved: (restored: boolean) => void): void {
  const navigate = useNavigate();
  const { key, pathname, search } = useLocation();
  const type = useNavigationType();
  const moved = useRef(onMoved);
  moved.current = onMoved;
  useLayoutEffect(() => {
    registerNavigator(navigate);
    return () => registerNavigator(null);
  }, [navigate]);
  useLayoutEffect(() => {
    moved.current(routerMoved(pathname + search, type));
  }, [key, pathname, search, type]);
}

/** The page of the entry before this one in the active tab. */
export const previousPath = (): string | undefined => previousPathOf(useTabsStore.getState().state);

/** Whether there is an entry before and after the current one in the active tab. */
export function useNavState(): { back: boolean; forward: boolean } {
  const back = useTabsStore((s) => canBack(s.state));
  const forward = useTabsStore((s) => canForward(s.state));
  return { back, forward };
}
