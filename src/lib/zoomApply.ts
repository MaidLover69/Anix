import { invoke } from '@tauri-apps/api/core';
import { DEFAULT_ZOOM, parseZoom } from './zoom.ts';

const STORAGE_KEY = 'anix-ui-zoom';

/** The zoom remembered from the last run (localStorage, so it applies before the settings load). */
export function storedZoom(): number {
  try {
    return parseZoom(localStorage.getItem(STORAGE_KEY));
  } catch {
    return DEFAULT_ZOOM;
  }
}

/** Zooms the whole webview (the layout width in CSS pixels shrinks with it) and, unless `remember` is false, remembers it. */
export function applyZoom(percent: number, remember = true): void {
  try {
    if (remember) localStorage.setItem(STORAGE_KEY, String(percent));
  } catch {
    // Storage can be unavailable; the zoom still applies for this run.
  }
  invoke('plugin:webview|set_webview_zoom', { label: 'main', value: percent / 100 }).catch((err) =>
    console.debug('[zoom] not applied:', err)
  );
}
