/**
 * The filters of Discover, remembered per tab: opening Discover again in the same tab (from the
 * sidebar, with no filters in the link) brings back what that tab had. Kept in memory, keyed by
 * the id of the tab's first entry. Pure; `scripts/continue-test.mjs` checks it.
 */
const saved = new Map<number, string>();

export const rememberFilters = (tabId: number, search: string): void => void saved.set(tabId, search);

/**
 * What Discover does when its tab or its search string changed. `restoredFor` is the tab whose
 * filters were last brought back: that happens once per tab, so clearing the filters afterwards
 * stays cleared. Returns the search string to put in the URL (or null) and the new `restoredFor`.
 */
export function onFiltersChange(
  tabId: number,
  current: string,
  restoredFor: number | null
): { restore: string | null; restoredFor: number } {
  if (restoredFor !== tabId) {
    const last = saved.get(tabId);
    if (!current && last) return { restore: last, restoredFor: tabId };
  }
  rememberFilters(tabId, current);
  return { restore: null, restoredFor: tabId };
}
