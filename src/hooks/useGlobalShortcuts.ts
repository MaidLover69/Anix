import { useEffect, useRef } from 'react';
import { hasOpenModal } from '../components/ui/Modal';
import { useSaveSettings, useSettings } from './useSettings';
import { useUIStore } from '../stores/uiStore';
import { GLOBAL_ACTIONS, activeOverrides, lookupAction } from '../lib/shortcuts';
import { closeTab, cycleTab, goBack, goForward, openTab, tabByKey, useTabsStore } from '../stores/tabsStore';
import { knownPath } from '../lib/tabs';
import { parseZoom, stepZoom, DEFAULT_ZOOM } from '../lib/zoom';
import { applyZoom } from '../lib/zoomApply';

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.isContentEditable;
}

/** The app's own keys (palette, cheat sheet, back / forward, zoom) and the mouse's back / forward buttons. */
export function useGlobalShortcuts(): void {
  const settings = useSettings().data;
  const zoom = parseZoom(settings?.ui_zoom);
  const loaded = settings !== undefined;
  const save = useSaveSettings();
  const latest = useRef({ zoom, save });
  latest.current = { zoom, save };

  // The saved zoom is the one in force (the bootstrap applied the remembered copy before the first paint).
  useEffect(() => {
    if (loaded) applyZoom(zoom);
  }, [loaded, zoom]);

  useEffect(() => {
    const setZoom = (percent: number) => {
      latest.current.zoom = percent; // a held key steps again before the saved value comes back
      latest.current.save.mutate({ ui_zoom: percent });
    };
    const run = (id: string, ui = useUIStore.getState()): boolean => {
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
          setZoom(stepZoom(latest.current.zoom, id === 'zoom.in' ? 1 : -1));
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
      const action = lookupAction(GLOBAL_ACTIONS, e, activeOverrides());
      // Ctrl+1…9 (shown as one fixed row) when no rebound action took the key.
      if (!action && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && /^[1-9]$/.test(e.key)) {
        if (!hasOpenModal()) tabByKey(Number(e.key));
        e.preventDefault();
        return;
      }
      if (!action) return;
      // Plain keys (the cheat sheet's ?) leave typing alone; keys with Ctrl or Alt work anywhere.
      if (!e.ctrlKey && !e.metaKey && !e.altKey && isEditableTarget(e.target)) return;
      if (e.repeat && !action.id.startsWith('zoom.')) return;
      if (run(action.id)) e.preventDefault();
    };
    // Mouse back / forward; on the video they stay previous / next episode (the player handles them there).
    const onMouse = (e: MouseEvent) => {
      if ((e.button !== 3 && e.button !== 4) || (e.target instanceof Element && e.target.closest('[data-player-root]'))) return;
      e.preventDefault();
      if (e.type === 'mouseup' && !hasOpenModal()) (e.button === 3 ? goBack : goForward)();
    };
    // Middle-click or Ctrl+click on an in-app link opens it in a new background tab.
    const onLinkClick = (e: MouseEvent) => {
      const middle = e.type === 'auxclick' && e.button === 1;
      if (!middle && !(e.type === 'click' && e.button === 0 && (e.ctrlKey || e.metaKey))) return;
      const href = e.target instanceof Element ? e.target.closest('a')?.getAttribute('href') : null;
      if (!href?.startsWith('#/')) return;
      const path = knownPath(href.slice(1), true);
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
      document.removeEventListener('click', onLinkClick, true);
      document.removeEventListener('auxclick', onLinkClick, true);
      document.removeEventListener('mousedown', onMiddleDown, true);
      window.removeEventListener('keydown', onKeyDown);
      for (const type of ['mousedown', 'mouseup', 'auxclick'] as const) window.removeEventListener(type, onMouse);
    };
  }, []);
}
