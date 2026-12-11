import { invoke } from '@tauri-apps/api/core';

let taken: Promise<string | null> | null = null;

/** The screen an engine restart asked to reopen. The backend hands it out once, so every caller shares this one promise. */
export function takeStartRoute(): Promise<string | null> {
  taken ??= invoke<string | null>('embedded_mpv_take_route').catch(() => null);
  return taken;
}

/** Only an in-app path counts. */
export const isAppRoute = (route: string | null): route is string => !!route && route.startsWith('/') && !route.startsWith('//');
