import { useEffect, useRef } from 'react';
import { hasOpenModal } from '../components/ui/Modal';
import { useSaveSettings, useSettings } from './useSettings';
import { useUIStore } from '../stores/uiStore';
import { activeOverrides, resolveGlobalKey } from '../lib/shortcuts';
import { closeTab, cycleTab, goBack, goForward, openTab, tabByKey, useTabsStore } from '../stores/tabsStore';
import { linkTabTarget, mouseNavDecision } from '../lib/tabs';
import { parseZoom, stepZoom, maxZoomNow, effectiveZoom, DEFAULT_ZOOM } from '../lib/zoom';
import { applyZoom, storedZoom } from '../lib/zoomApply';
import { tvZoomFor } from '../lib/tvMode';
import { useTvMode, useTvModeSync } from './useTvMode';

const ZOOM_SAVE_DELAY_MS = 400;

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.isContentEditable;
}

/** The app's own keys (palette, cheat sheet, back / forward, zoom) and the mouse's back / forward buttons. */
export function useGlobalShortcuts(): void {
  const settings = useSettings().data;
  const zoom = parseZoom(settings?.ui_zoom);
  const tv = useTvMode();
  // Settings alone decide, as before TV mode; a later `--tv` from the start flags re-runs the zoom effect.
  const loaded = settings !== undefined;
  const save = useSaveSettings();
  const latest = useRef({ zoom, save, tv: tv.on });
  latest.current = { zoom, save, tv: tv.on };
  useTvModeSync(tv.on);

  // `applied` is what the webview shows now; at 100 % the window is `innerWidth` wide, so the width at any zoom follows from it.
  const applied = useRef(storedZoom()); // the bootstrap already applied the remembered copy
  const maxNow = () => maxZoomNow(window.innerWidth, applied.current);
  // TV mode zooms as far as the window allows (lib/tvMode.ts); the saved zoom comes back when it ends.
  // innerWidth/innerHeight drop the fraction (960 px at 90 % reads 1066 = 959.4 px), so add the lost CSS pixel back.
  const tvZoomNow = () => tvZoomFor(((window.innerWidth + 1) * applied.current) / 100, ((window.innerHeight + 1) * applied.current) / 100);
  const show = (saved: number, force = false) => {
    const shown = latest.current.tv ? tvZoomNow() : effectiveZoom(saved, maxNow());
    if (shown === applied.current && !force) return;
    applied.current = shown;
    applyZoom(shown, !latest.current.tv); // TV mode's zoom is never remembered for the next start
  };

  // The saved zoom is the one in force (the bootstrap applied the remembered copy before the first paint),
  // held down while the window is too narrow for it; the saved choice itself is never overwritten.
  useEffect(() => {
    if (!loaded) return;
    show(zoom, true); // the bootstrap's remembered copy may differ from the saved value
    const onResize = () => show(latest.current.zoom);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [loaded, zoom, tv.on]);

  useEffect(() => {
    let saveTimer: ReturnType<typeof setTimeout> | undefined;
    let pending: number | null = null;
    const flush = () => {
      clearTimeout(saveTimer);
      if (pending !== null) latest.current.save.mutate({ ui_zoom: pending });
      pending = null;
    };
    const setZoom = (percent: number) => {
      if (percent === latest.current.zoom) return; // already at the limit: a held key must not save again
      latest.current.zoom = percent; // a held key steps again before the saved value comes back
      show(percent);
      pending = percent;
      clearTimeout(saveTimer);
      saveTimer = setTimeout(flush, ZOOM_SAVE_DELAY_MS);
    };
    const run = (id: string, ui = useUIStore.getState()): boolean => {
      if (id.startsWith('zoom.') && latest.current.tv) return true; // TV mode sets the zoom itself
      switch (id) {
        case 'app.palette':
          // Another dialog is in front: do not stack the palette on top of it.
          if (!ui.commandPaletteOpen && hasOpenModal()) return true;
          ui.setCommandPaletteOpen(!ui.commandPaletteOpen);
          return true;
        case 'app.cheatSheet':
          if (ui.hotkeyCheatSheetOpen) ui.setHotkeyCheatSheetOpen(false);
          else if (!hasOpenModal()) ui.setHotkeyCheatSheetOpen(true);
          return true;
        case 'nav.back':
        case 'nav.forward':
          if (!hasOpenModal()) (id === 'nav.back' ? goBack : goForward)();
          return true;
        case 'tabs.new':
          if (!hasOpenModal()) openTab();
          return true;
        case 'tabs.close':
          if (!hasOpenModal()) closeTab(useTabsStore.getState().state.active);
          return true;
        case 'tabs.next':
        case 'tabs.prev':
          if (!hasOpenModal()) cycleTab(id === 'tabs.next' ? 1 : -1);
          return true;
        case 'zoom.in':
        case 'zoom.out':
          setZoom(stepZoom(latest.current.zoom, id === 'zoom.in' ? 1 : -1, maxNow()));
          return true;
        case 'zoom.reset':
          setZoom(DEFAULT_ZOOM);
          return true;
      }
      return false;
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.repeat && !e.ctrlKey) return;
      if (e.isComposing) return;
      const hit = resolveGlobalKey(e, activeOverrides());
      if (!hit) return;
      if ('tab' in hit) {
        if (!hasOpenModal()) tabByKey(hit.tab);
        e.preventDefault();
        return;
      }
      const action = hit.action;
      // Plain keys (the cheat sheet's ?) leave typing alone; keys with Ctrl or Alt work anywhere.
      if (!e.ctrlKey && !e.metaKey && !e.altKey && isEditableTarget(e.target)) return;
      if (e.repeat && !action.id.startsWith('zoom.')) return;
      if (run(action.id)) e.preventDefault();
    };
    // Mouse back / forward; on the video they stay previous / next episode (the player handles them there).
    const onMouse = (e: MouseEvent) => {
      const { prevent, go } = mouseNavDecision(e, e.target instanceof Element && e.target.closest('[data-player-root]') !== null, hasOpenModal());
      if (prevent) e.preventDefault(); // never left to the webview's own history: it would desync the tabs
      if (go) (go === 'back' ? goBack : goForward)();
    };
    // Middle-click or Ctrl+click on an in-app link opens it in a new background tab.
    const onLinkClick = (e: MouseEvent) => {
      const href = e.target instanceof Element ? e.target.closest('a')?.getAttribute('href') : null;
      const path = linkTabTarget(e, href);
      if (path === null) return;
      e.preventDefault();
      e.stopPropagation();
      openTab(path, false);
    };
    // The middle button would start autoscroll on mousedown.
    const onMiddleDown = (e: MouseEvent) => {
      if (e.button === 1 && e.target instanceof Element && e.target.closest('a[href^="#/"]')) e.preventDefault();
    };
    document.addEventListener('click', onLinkClick, true);
    document.addEventListener('auxclick', onLinkClick, true);
    document.addEventListener('mousedown', onMiddleDown, true);
    window.addEventListener('keydown', onKeyDown);
    for (const type of ['mousedown', 'mouseup', 'auxclick'] as const) window.addEventListener(type, onMouse);
    return () => {
      flush();
      document.removeEventListener('click', onLinkClick, true);
      document.removeEventListener('auxclick', onLinkClick, true);
      document.removeEventListener('mousedown', onMiddleDown, true);
      window.removeEventListener('keydown', onKeyDown);
      for (const type of ['mousedown', 'mouseup', 'auxclick'] as const) window.removeEventListener(type, onMouse);
    };
  }, []);
}
