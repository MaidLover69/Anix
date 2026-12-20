/**
 * The filters of Discover, remembered per tab: opening Discover again in the same tab (from the
 * sidebar, with no filters in the link) brings back what that tab had. Kept in memory, keyed by
 * the id of the tab's first entry. Pure; `scripts/continue-test.mjs` checks it.
 */
const saved = new Map<number, string>();

export const rememberFilters = (tabId: number, search: string): void => void saved.set(tabId, search);

/** The search string to restore for a tab that opened Discover with none, or null. */
export function filtersToRestore(tabId: number, current: string): string | null {
  const last = saved.get(tabId);
  return !current && last ? last : null;
}
