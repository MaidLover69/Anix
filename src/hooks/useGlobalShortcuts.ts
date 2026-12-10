import { useEffect, useRef } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { hasOpenModal } from '../components/ui/Modal';
import { useSaveSettings, useSettings } from './useSettings';
import { useUIStore } from '../stores/uiStore';
import { GLOBAL_ACTIONS, activeOverrides, lookupAction } from '../lib/shortcuts';
import { parseZoom, stepZoom, DEFAULT_ZOOM } from '../lib/zoom';
import { applyZoom } from '../lib/zoomApply';

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.isContentEditable;
}

/** The app's own keys (palette, cheat sheet, back / forward, zoom) and the mouse's back / forward buttons. */
export function useGlobalShortcuts(): void {
  const navigate = useNavigate();
  const inPlayer = useLocation().pathname.startsWith('/watch/');
  const settings = useSettings().data;
  const zoom = parseZoom(settings?.ui_zoom);
  const loaded = settings !== undefined;
  const save = useSaveSettings();
  const latest = useRef({ navigate, inPlayer, zoom, save });
  latest.current = { navigate, inPlayer, zoom, save };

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
          if (!hasOpenModal()) latest.current.navigate(id === 'nav.back' ? -1 : 1);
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
      if (!action) return;
      // Plain keys (the cheat sheet's ?) leave typing alone; keys with Ctrl or Alt work anywhere.
      if (!e.ctrlKey && !e.metaKey && !e.altKey && isEditableTarget(e.target)) return;
      if (e.repeat && !action.id.startsWith('zoom.')) return;
      if (run(action.id)) e.preventDefault();
    };
    // Mouse back / forward: in the player they stay previous / next episode (the player handles them).
    const onMouse = (e: MouseEvent) => {
      if ((e.button !== 3 && e.button !== 4) || latest.current.inPlayer) return;
      e.preventDefault();
      if (e.type === 'mouseup' && !hasOpenModal()) latest.current.navigate(e.button === 3 ? -1 : 1);
    };
    window.addEventListener('keydown', onKeyDown);
    for (const type of ['mousedown', 'mouseup', 'auxclick'] as const) window.addEventListener(type, onMouse);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      for (const type of ['mousedown', 'mouseup', 'auxclick'] as const) window.removeEventListener(type, onMouse);
    };
  }, []);
}
