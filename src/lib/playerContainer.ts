/** The class that makes the player cover the window in fullscreen (global.css). */
export const FULLSCREEN_CLASS = 'app-fullscreen';

export interface PlayerContainerState {
  /** Embedded mpv is playing: it draws under the page, so the page stays see-through. */
  mpvPlaying: boolean;
  mini: boolean;
  fullscreen: boolean;
}

/**
 * Every class of the player's container, in one string. The fullscreen class is part of it
 * because React rewrites the whole `class` attribute when this string changes (with mpv it does
 * at each episode change); a class added by hand would be dropped while the page's other
 * elements stay hidden.
 */
export function playerContainerClass({ mpvPlaying, mini, fullscreen }: PlayerContainerState): string {
  return [
    'dark-scope overflow-hidden',
    mpvPlaying ? '' : 'bg-black',
    mini ? 'fixed inset-0 z-[1000]' : 'relative h-full w-full',
    fullscreen ? FULLSCREEN_CLASS : '',
  ]
    .filter(Boolean)
    .join(' ');
}
