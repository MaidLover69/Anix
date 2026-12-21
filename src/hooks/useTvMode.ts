/** TV mode: on from Settings › Appearance or for one start with `--tv` (reported by `embedded_mpv_status`). */
import { useEffect } from 'react';
import { useSettings } from './useSettings';
import { useEmbeddedMpvStatus } from './useEmbeddedMpvStatus';
import { tvModeActive } from '../lib/tvMode';

/** Whether TV mode is on and whether `--tv` turned it on (false until the start flags are loaded). */
export function useTvMode(): { on: boolean; fromFlag: boolean } {
  const settings = useSettings().data;
  const status = useEmbeddedMpvStatus();
  const fromFlag = status.data?.tv_mode === true;
  return { on: tvModeActive(settings?.tv_mode, fromFlag), fromFlag };
}

/** Puts `data-tv` on <html> (the bigger targets and rings in global.css) and runs the arrow-key movement while TV mode is on. */
export function useTvModeSync(on: boolean): void {
  useEffect(() => {
    if (!on) return;
    const root = document.documentElement;
    root.setAttribute('data-tv', '');
    let stop: (() => void) | undefined;
    let cancelled = false;
    // Loaded only in TV mode, which keeps it out of the start-up file.
    import('../lib/tvNavigation')
      .then((m) => {
        if (!cancelled) stop = m.startTvNavigation();
      })
      .catch((err) => console.debug('[tv] navigation not loaded:', err));
    return () => {
      cancelled = true;
      stop?.();
      root.removeAttribute('data-tv');
    };
  }, [on]);
}
