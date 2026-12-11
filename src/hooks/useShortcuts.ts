import { useEffect } from 'react';
import { useSettings } from './useSettings';
import { setActiveOverrides, type Overrides } from '../lib/shortcuts';

/** The saved keys, as stored (`cleanOverrides` in lib/shortcutsFull.ts checks them for the screens that list keys). */
export function useShortcutOverrides(): Overrides {
  const raw = useSettings().data?.shortcuts;
  return typeof raw === 'object' && raw !== null && !Array.isArray(raw) ? raw : NONE;
}
const NONE: Overrides = {};

/** Hands the saved keys to the key handlers; mounted once, in the app layout. */
export function useShortcutSync(): void {
  const raw = useSettings().data?.shortcuts;
  useEffect(() => {
    setActiveOverrides({});
    if (raw === undefined || Object.keys(raw).length === 0) return;
    // The checking code loads only when there are changed keys; until then the defaults apply.
    let stale = false;
    import('../lib/shortcutsFull').then((m) => {
      if (!stale) setActiveOverrides(m.workingOverrides(raw));
    });
    return () => {
      stale = true;
    };
  }, [raw]);
}
