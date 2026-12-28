/** Whether the sidebar is expanded, chosen separately for wide and narrow windows and kept in localStorage. */
export interface SidebarChoice {
  wide: boolean;
  narrow: boolean;
}

/** Under this the expanded sidebar takes much of the page, so it starts collapsed there (TV mode included). */
export const NARROW_QUERY = '(max-width: 1099px)';

const KEY = 'anix-sidebar';

export function parseSidebarChoice(raw: string | null): SidebarChoice {
  let stored: Partial<SidebarChoice> | null = null;
  try {
    stored = JSON.parse(raw ?? 'null');
  } catch {
    // A damaged value counts as no choice.
  }
  return {
    wide: typeof stored?.wide === 'boolean' ? stored.wide : true,
    narrow: typeof stored?.narrow === 'boolean' ? stored.narrow : false,
  };
}

export const sidebarExpandedAt = (choice: SidebarChoice, isNarrow: boolean): boolean =>
  isNarrow ? choice.narrow : choice.wide;

export function toggledSidebar(choice: SidebarChoice, isNarrow: boolean): SidebarChoice {
  return isNarrow ? { ...choice, narrow: !choice.narrow } : { ...choice, wide: !choice.wide };
}

export function readSidebarChoice(): SidebarChoice {
  try {
    return parseSidebarChoice(window.localStorage.getItem(KEY));
  } catch {
    return parseSidebarChoice(null);
  }
}

export function writeSidebarChoice(choice: SidebarChoice): void {
  try {
    window.localStorage.setItem(KEY, JSON.stringify(choice));
  } catch (err) {
    console.debug('[sidebar] choice not saved:', err);
  }
}
