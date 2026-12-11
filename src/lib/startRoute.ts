import { invoke } from '@tauri-apps/api/core';

let taken: Promise<string | null> | null = null;

/** The screen an engine restart asked to reopen. The backend hands it out once, so every caller shares this one promise. */
export function takeStartRoute(): Promise<string | null> {
  taken ??= invoke<string | null>('embedded_mpv_take_route').catch(() => null);
  return taken;
}

/** Only an in-app path counts. */
export const isAppRoute = (route: string | null): route is string => !!route && route.startsWith('/') && !route.startsWith('//');

let settle: (handled: boolean) => void = () => {};
const decided = new Promise<boolean>((resolve) => (settle = resolve));
/** The session restore says whether it opened the restart route itself (true) or left it to the dialog (false). */
export const settleRoute = (handled: boolean): void => settle(handled);
/** Resolves after the restore decision; false after `giveUpMs` so a route is never lost when settings do not load. */
export const routeHandledBySession = (giveUpMs = 4000): Promise<boolean> =>
  Promise.race([decided, new Promise<boolean>((r) => setTimeout(() => r(false), giveUpMs))]);
