import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import type { CustomPlaylistItem } from '../types';
import type { ScreenFit } from '../components/player/playerLogic';
import type { Anime4kPreset } from '../lib/anime4k';
import { DEFAULT_STILL_WATCHING, normalizeStillWatching } from '../lib/stillWatching';
import { DEFAULT_UP_NEXT_SECONDS, normalizeUpNextSeconds } from '../lib/upNext';
import { SKIP_MODES, withFallbackSeconds } from '../lib/skipMode';
import type { SkipKind, SkipMode } from '../lib/skipMode';
import type { SleepTimer } from '../lib/sleepTimer';
import { clampAdjust, NO_ADJUST } from '../lib/pictureAdjust';
import type { PictureAdjust } from '../lib/pictureAdjust';
import { forgetChoices, withChoice } from '../lib/showChoices';
import type { ChoiceCategory, ShowChoiceMap, ShowChoices } from '../lib/showChoices';

import { DEFAULT_BACKGROUND_COLOR, DEFAULT_BACKGROUND_OPACITY, DEFAULT_SUBTITLE_COLOR, isHexColor, migrateLegacyBackground, migrateOldLook } from '../lib/subtitleStyle';

interface PlayerState {
  // Preferences, kept across launches.
  autoPlayNext: boolean;
  volume: number;
  muted: boolean;
  subtitleFontSize: number;
  /** How far subtitles are raised from the bottom of the picture, in percent of its height. */
  subtitleRaise: number;
  subtitleColor: string;
  /** The box behind the text. */
  subtitleBackgroundOn: boolean;
  subtitleBackgroundColor: string;
  /** Percent, 0 to 100. */
  subtitleBackgroundOpacity: number;
  /** A font family installed on the system; empty is the default font. */
  subtitleFont: string;
  /** Text size of the second subtitle, shown at the top of the picture. */
  secondarySubtitleFontSize: number;
  /** Fit, Crop or Fill the screen with the picture. */
  screenFit: ScreenFit;
  /** Anime4K upscaling (embedded mpv only). */
  anime4k: Anime4kPreset;
  /** The time at the right of the seek bar counts down instead of showing the duration. */
  showRemaining: boolean;
  /** A 2 px progress line at the bottom edge while the controls are hidden. */
  progressLine: boolean;
  /** Brightness, contrast, saturation and gamma, for every episode. */
  pictureAdjust: PictureAdjust;
  /** Smooths colour banding (embedded mpv only). */
  deband: boolean;
  /** Audio later (+) or earlier (-) in ms, for the output device (embedded mpv only). */
  audioDelayMs: number;

  // End of an episode.
  /** The "up next" card in the last seconds / the ending. */
  upNextCard: boolean;
  /** Countdown of the card, seconds. */
  upNextSeconds: number;
  /** Auto-advanced episodes without any input before "Still watching?" asks; 0 is Off. */
  stillWatchingAfter: number;
  /** What each skippable part does; a part not listed follows the old Settings switches. */
  skipModes: Partial<Record<SkipKind, SkipMode>>;
  /** Length of the jump offered when no skip times are known, per anime id; absent is 85 s. */
  fallbackSeconds: Record<string, number>;

  // Tracks.
  /** Per show (by anime id): the audio track, subtitle track and delay the viewer chose. Bounded; see `showChoices.ts`. */
  showChoices: ShowChoiceMap;
  /** A short jump back shows the subtitles for 10 seconds when they are off. */
  rewindSubtitles: boolean;
  /** The default volume and subtitle size, for shows with nothing saved (the live values follow the show being watched). */
  baseVolume?: number;
  baseSubtitleFontSize?: number;
  setLevelBases: (volume: number, subtitleFontSize: number) => void;

  // Kept for the running session only.
  /** Sleep timer; not kept across launches. */
  sleepTimer: SleepTimer;
  playbackRate: number;
  subtitleDelayMs: number;
  /** The window is the compact always-on-top mini-player. */
  miniPlayer: boolean;

  // Playlist queue started from the Library; it may span several anime.
  customQueue: CustomPlaylistItem[];
  customQueueIndex: number;
  activePlaylistName: string | null;

  setAutoPlayNext: (auto: boolean) => void;
  setVolume: (volume: number, muted: boolean) => void;
  setPlaybackRate: (rate: number) => void;
  setSubtitleFontSize: (size: number) => void;
  setSubtitleRaise: (percent: number) => void;
  setSubtitleColor: (color: string) => void;
  setSubtitleBackgroundOn: (on: boolean) => void;
  setSubtitleBackgroundColor: (color: string) => void;
  setSubtitleBackgroundOpacity: (percent: number) => void;
  setSubtitleFont: (font: string) => void;
  setSubtitleDelayMs: (delay: number) => void;
  setSecondarySubtitleFontSize: (size: number) => void;
  setScreenFit: (fit: ScreenFit) => void;
  setAnime4k: (preset: Anime4kPreset) => void;
  setShowRemaining: (show: boolean) => void;
  setProgressLine: (show: boolean) => void;
  setPictureAdjust: (adjust: PictureAdjust) => void;
  setDeband: (on: boolean) => void;
  setAudioDelayMs: (ms: number) => void;
  setMiniPlayer: (mini: boolean) => void;
  setUpNextCard: (on: boolean) => void;
  setUpNextSeconds: (seconds: number) => void;
  setStillWatchingAfter: (count: number) => void;
  setSkipMode: (kind: SkipKind, mode: SkipMode) => void;
  setFallbackSeconds: (anilistId: number, seconds: number) => void;
  setSleepTimer: (timer: SleepTimer) => void;
  setShowChoice: (anilistId: number, category: ChoiceCategory, patch: ShowChoices) => void;
  forgetShowChoices: (anilistId: number) => void;
  setRewindSubtitles: (on: boolean) => void;
  setCustomQueue: (items: CustomPlaylistItem[], startIndex?: number, playlistName?: string) => void;
  clearCustomQueue: () => void;
  jumpToCustomQueueIndex: (index: number) => CustomPlaylistItem | null;
}

export const usePlayerStore = create<PlayerState>()(
  persist(
    (set, get) => ({
      autoPlayNext: true,
      volume: 1,
      muted: false,
      subtitleFontSize: 20,
      subtitleRaise: 0,
      subtitleColor: DEFAULT_SUBTITLE_COLOR,
      subtitleBackgroundOn: false,
      subtitleBackgroundColor: DEFAULT_BACKGROUND_COLOR,
      subtitleBackgroundOpacity: DEFAULT_BACKGROUND_OPACITY,
      subtitleFont: '',
      secondarySubtitleFontSize: 18,
      screenFit: 'fit',
      anime4k: 'off',
      showRemaining: false,
      progressLine: false,
      pictureAdjust: NO_ADJUST,
      deband: false,
      audioDelayMs: 0,

      upNextCard: true,
      upNextSeconds: DEFAULT_UP_NEXT_SECONDS,
      stillWatchingAfter: DEFAULT_STILL_WATCHING,
      skipModes: {},
      fallbackSeconds: {},

      showChoices: {},
      rewindSubtitles: false,

      sleepTimer: null,
      playbackRate: 1,
      subtitleDelayMs: 0,
      miniPlayer: false,

      customQueue: [],
      customQueueIndex: 0,
      activePlaylistName: null,

      setAutoPlayNext: (autoPlayNext) => set({ autoPlayNext }),
      setVolume: (volume, muted) => {
        const current = get();
        if (current.volume !== volume || current.muted !== muted) set({ volume, muted });
      },
      setPlaybackRate: (playbackRate) => set({ playbackRate }),
      setSubtitleFontSize: (subtitleFontSize) => set({ subtitleFontSize }),
      setSubtitleRaise: (subtitleRaise) => set({ subtitleRaise: Math.min(40, Math.max(0, subtitleRaise)) }),
      setSubtitleColor: (subtitleColor) => {
        if (isHexColor(subtitleColor)) set({ subtitleColor });
      },
      setSubtitleBackgroundOn: (subtitleBackgroundOn) => set({ subtitleBackgroundOn }),
      setSubtitleBackgroundColor: (subtitleBackgroundColor) => {
        if (isHexColor(subtitleBackgroundColor)) set({ subtitleBackgroundColor });
      },
      setSubtitleBackgroundOpacity: (percent) =>
        set({ subtitleBackgroundOpacity: Math.min(100, Math.max(0, Math.round(percent))) }),
      setSubtitleFont: (subtitleFont) => set({ subtitleFont }),
      setSubtitleDelayMs: (subtitleDelayMs) => set({ subtitleDelayMs }),
      setSecondarySubtitleFontSize: (secondarySubtitleFontSize) => set({ secondarySubtitleFontSize }),
      setMiniPlayer: (miniPlayer) => set({ miniPlayer }),
      setUpNextCard: (upNextCard) => set({ upNextCard }),
      setUpNextSeconds: (seconds) => set({ upNextSeconds: normalizeUpNextSeconds(seconds) }),
      setStillWatchingAfter: (count) => set({ stillWatchingAfter: normalizeStillWatching(count) }),
      setSkipMode: (kind, mode) => {
        if (SKIP_MODES.includes(mode)) set({ skipModes: { ...get().skipModes, [kind]: mode } });
      },
      setFallbackSeconds: (anilistId, seconds) =>
        set({ fallbackSeconds: withFallbackSeconds(get().fallbackSeconds, anilistId, seconds) }),
      setSleepTimer: (sleepTimer) => set({ sleepTimer }),
      setShowChoice: (anilistId, category, patch) => set({ showChoices: withChoice(get().showChoices, anilistId, patch, category) }),
      forgetShowChoices: (anilistId) => set({ showChoices: forgetChoices(get().showChoices, anilistId) }),
      setRewindSubtitles: (rewindSubtitles) => set({ rewindSubtitles }),
      setLevelBases: (baseVolume, baseSubtitleFontSize) => set({ baseVolume, baseSubtitleFontSize }),
      setScreenFit: (screenFit) => set({ screenFit }),
      setAnime4k: (anime4k) => set({ anime4k }),
      setShowRemaining: (showRemaining) => set({ showRemaining }),
      setProgressLine: (progressLine) => set({ progressLine }),
      setPictureAdjust: (adjust) => set({ pictureAdjust: clampAdjust(adjust) }),
      setDeband: (deband) => set({ deband }),
      setAudioDelayMs: (ms) => set({ audioDelayMs: Number.isFinite(ms) ? Math.min(5000, Math.max(-5000, Math.round(ms))) : 0 }),

      setCustomQueue: (items, startIndex = 0, playlistName) => {
        set({
          customQueue: items,
          customQueueIndex: Math.max(0, Math.min(items.length - 1, startIndex)),
          activePlaylistName: playlistName || null,
        });
      },

      clearCustomQueue: () => {
        if (get().customQueue.length === 0 && get().activePlaylistName === null) return;
        set({ customQueue: [], customQueueIndex: 0, activePlaylistName: null });
      },

      jumpToCustomQueueIndex: (index) => {
        const { customQueue } = get();
        if (index < 0 || index >= customQueue.length) return null;
        set({ customQueueIndex: index });
        return customQueue[index];
      },
    }),
    {
      name: 'anilili-player',
      version: 3,
      // 1 -> 2: the background was one CSS string; the text colour could be any string.
      // 2 -> 3: outlined text without a box is the default.
      migrate: (persisted) => {
        const old = (persisted ?? {}) as Record<string, unknown>;
        const { subtitleBackground, ...rest } = old;
        return migrateOldLook({
          ...rest,
          ...(migrateLegacyBackground(subtitleBackground) ?? {}),
          ...(isHexColor(old.subtitleColor) ? {} : { subtitleColor: DEFAULT_SUBTITLE_COLOR }),
        }) as never;
      },
      partialize: (state) => ({
        autoPlayNext: state.autoPlayNext,
        volume: state.volume,
        muted: state.muted,
        subtitleFontSize: state.subtitleFontSize,
        subtitleRaise: state.subtitleRaise,
        subtitleColor: state.subtitleColor,
        subtitleBackgroundOn: state.subtitleBackgroundOn,
        subtitleBackgroundColor: state.subtitleBackgroundColor,
        subtitleBackgroundOpacity: state.subtitleBackgroundOpacity,
        subtitleFont: state.subtitleFont,
        secondarySubtitleFontSize: state.secondarySubtitleFontSize,
        screenFit: state.screenFit,
        anime4k: state.anime4k,
        showRemaining: state.showRemaining,
        progressLine: state.progressLine,
        upNextCard: state.upNextCard,
        upNextSeconds: state.upNextSeconds,
        stillWatchingAfter: state.stillWatchingAfter,
        skipModes: state.skipModes,
        fallbackSeconds: state.fallbackSeconds,
        pictureAdjust: state.pictureAdjust,
        deband: state.deband,
        audioDelayMs: state.audioDelayMs,
        showChoices: state.showChoices,
        rewindSubtitles: state.rewindSubtitles,
        baseVolume: state.baseVolume,
        baseSubtitleFontSize: state.baseSubtitleFontSize,
      }),
    }
  )
);
