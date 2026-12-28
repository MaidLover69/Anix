import { useCallback, useEffect, useMemo, useState } from 'react';
import type { CSSProperties, RefObject } from 'react';
import { pictureHeight } from '../lib/subtitleStyle';
import { invoke } from '@tauri-apps/api/core';
import { fetchMpvChapters, mpvAction, sendMpv } from './useEmbeddedMpv';
import { useDialogueBoost } from './useDialogueBoost';
import { useStoredChoice } from './useStoredChoice';
import { usePlayerStore } from '../stores/playerStore';
import { cssFilter, cueTransform, NO_ADJUST, NO_VIEW, PAN_STEP, panBy, stepZoom, viewTransform } from '../lib/pictureAdjust';
import type { PictureView } from '../lib/pictureAdjust';
import { migrateSoundMode, mpvPreset, SOUND_MODES, webBoost } from '../lib/soundMode';
import type { SoundMode } from '../lib/soundMode';
import { base64Payload, screenshotHint } from '../lib/screenshotName';
import { extraGain } from '../lib/volumeBoost';
import type { Chapter } from '../lib/timelineRanges';
import type { FeedbackMessage } from '../components/player/PlayerFeedback';
import { t } from '../i18n';

/** One frame at the usual 24 fps; the web player has no frame-accurate step. */
const WEB_FRAME_S = 1 / 24;
const NO_CHAPTERS: Chapter[] = [];

/** The old "Dialogue boost" switch's saved value, for a first run of the new Sound choice. */
function legacyAudioMode(): string | null {
  try {
    return window.localStorage.getItem('anix-choice:player-audio-mode');
  } catch {
    return null;
  }
}

/** A PNG of the frame on screen, or null when the browser refuses to draw it. */
async function captureFrame(video: HTMLVideoElement): Promise<string | null> {
  if (!video.videoWidth || !video.videoHeight) return null;
  const canvas = document.createElement('canvas');
  canvas.width = video.videoWidth;
  canvas.height = video.videoHeight;
  canvas.getContext('2d')?.drawImage(video, 0, 0);
  // A frame the page may not read (a cross-origin stream without CORS) throws here.
  return base64Payload(canvas.toDataURL('image/png'));
}

export interface PlayerExtrasOptions {
  videoRef: RefObject<HTMLVideoElement>;
  /** The real `<video>`; empty with embedded mpv. */
  elementRef: RefObject<HTMLVideoElement>;
  isMpv: boolean;
  /** Changes with every episode: zoom, pan and aspect start over. */
  episodeKey: string;
  title: string;
  episodeNumber: number;
  notify: (message: FeedbackMessage) => void;
}

/**
 * The player's extra controls that are not tied to the other hooks: the Sound choice, volume
 * above 100 %, audio delay, deband, picture adjustments, zoom/pan/aspect, frame step,
 * screenshots, the stats overlay and the chapters of a local file.
 */
export function usePlayerExtras({ videoRef, elementRef, isMpv, episodeKey, title, episodeNumber, notify }: PlayerExtrasOptions) {
  const level = usePlayerStore((s) => s.volume);
  const adjust = usePlayerStore((s) => s.pictureAdjust);
  const deband = usePlayerStore((s) => s.deband);
  const audioDelayMs = usePlayerStore((s) => s.audioDelayMs);

  // Sound: Normal / Dialogue / Night. mpv has one audio filter slot, so the three exclude each other.
  const [saved, saveSoundMode] = useStoredChoice<SoundMode | ''>('player-sound', ['', ...SOUND_MODES], '');
  const soundMode = migrateSoundMode(saved, legacyAudioMode());
  // The web player's one compressor is the dialogue boost; the part of the volume above 100 % is a gain.
  useDialogueBoost(elementRef, !isMpv && webBoost(soundMode), isMpv ? 1 : extraGain(level));
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_audio_preset', preset: mpvPreset(soundMode) });
  }, [isMpv, soundMode]);

  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_audio_delay', seconds: audioDelayMs / 1000 });
  }, [isMpv, audioDelayMs]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_video_preset', preset: deband ? 'deband' : 'none' });
  }, [isMpv, deband]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_picture', ...adjust });
  }, [isMpv, adjust]);

  // Zoom, pan and aspect last for this episode only.
  const [view, setView] = useState<PictureView>(NO_VIEW);
  useEffect(() => setView(NO_VIEW), [episodeKey]);
  useEffect(() => {
    if (!isMpv) return;
    sendMpv({ action: 'set_zoom', factor: view.zoom });
    sendMpv({ action: 'set_pan', x: view.panX, y: view.panY });
    sendMpv({ action: 'set_aspect', aspect: view.aspect });
  }, [isMpv, view]);
  const zoomBy = useCallback(
    (direction: 1 | -1) =>
      setView((v) => {
        const zoom = stepZoom(v.zoom, direction);
        return zoom === 1 ? { ...NO_VIEW, aspect: v.aspect } : { ...v, zoom };
      }),
    []
  );
  const moveBy = useCallback((dx: number, dy: number) => setView((v) => panBy(v, dx * PAN_STEP, dy * PAN_STEP)), []);
  const setAspect = useCallback((aspect: PictureView['aspect']) => setView((v) => ({ ...v, aspect })), []);
  const resetView = useCallback(() => setView(NO_VIEW), []);

  // The web player draws these with CSS; embedded mpv is sent them above.
  const [ratio, setRatio] = useState(Number.NaN);
  // The `<video>` box (layout size, the transform does not change it), for the cue inverse.
  const [box, setBox] = useState<[number, number]>([0, 0]);
  useEffect(() => {
    const video = elementRef.current;
    if (!video) return;
    const read = () => setRatio(video.videoHeight > 0 ? video.videoWidth / video.videoHeight : Number.NaN);
    const measure = () => setBox([video.clientWidth, video.clientHeight]);
    read();
    measure();
    video.addEventListener('loadedmetadata', read);
    video.addEventListener('resize', read);
    const observer = new ResizeObserver(measure);
    observer.observe(video);
    return () => {
      video.removeEventListener('loadedmetadata', read);
      video.removeEventListener('resize', read);
      observer.disconnect();
    };
    // isMpv: the `<video>` mounts only when the web player takes over (e.g. mpv fell back).
  }, [elementRef, isMpv]);
  const videoStyle = useMemo<CSSProperties | undefined>(() => {
    if (isMpv) return undefined;
    return { transform: viewTransform(view, ratio), filter: cssFilter(adjust) };
  }, [isMpv, view, ratio, adjust]);
  // mpv draws its own subtitles; only the web player's cues sit inside the transformed `<video>`.
  const cueStyle = isMpv ? 'none' : cueTransform(view, ratio, box[0], box[1]);

  const resetAdjust = useCallback(() => usePlayerStore.getState().setPictureAdjust(NO_ADJUST), []);

  // One frame, while paused.
  const frameStep = useCallback(
    (direction: 1 | -1) => {
      const video = videoRef.current;
      if (!video || !video.paused) return;
      if (isMpv) sendMpv({ action: direction > 0 ? 'frame_step' : 'frame_back_step' });
      else video.currentTime = Math.max(0, video.currentTime + direction * WEB_FRAME_S);
    },
    [videoRef, isMpv]
  );

  // Screenshots go into the Pictures folder (chosen by the backend, never by the page).
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const screenshot = useCallback(
    async (subtitles: boolean) => {
      const video = videoRef.current;
      if (!video) return;
      const name = screenshotHint(title, episodeNumber);
      const position = video.currentTime || 0;
      try {
        if (isMpv) await mpvAction({ action: 'screenshot', subtitles, name, position });
        else {
          const png = await captureFrame(elementRef.current as HTMLVideoElement);
          if (!png) throw new Error('no picture');
          await invoke('save_screenshot', { pngBase64: png, name, position });
        }
        setSavedAt(Date.now());
      } catch (e) {
        console.warn('screenshot:', e);
        notify({ text: t('playerPicture.shotFailed'), tone: 'error' });
      }
    },
    [videoRef, elementRef, isMpv, title, episodeNumber, notify]
  );
  const dismissSaved = useCallback(() => setSavedAt(null), []);
  const openShotFolder = useCallback(() => {
    invoke('open_screenshot_folder').catch((e) => console.warn('open screenshot folder:', e));
  }, []);

  const [statsOpen, setStatsOpen] = useState(false);
  const toggleStats = useCallback(() => setStatsOpen((open) => !open), []);

  // Chapters of the open file (embedded mpv; a stream has none).
  const [chapters, setChapters] = useState<Chapter[]>(NO_CHAPTERS);
  useEffect(() => {
    const media = videoRef.current;
    if (!isMpv || !media) return;
    let alive = true;
    const read = () =>
      fetchMpvChapters().then(
        (list) => alive && setChapters(list.length ? list : NO_CHAPTERS),
        () => alive && setChapters(NO_CHAPTERS)
      );
    media.addEventListener('loadedmetadata', read);
    return () => {
      alive = false;
      media.removeEventListener('loadedmetadata', read);
    };
  }, [videoRef, isMpv]);

  return {
    soundMode,
    setSoundMode: saveSoundMode as (mode: SoundMode) => void,
    view,
    zoomBy,
    moveBy,
    setAspect,
    resetView,
    resetAdjust,
    videoStyle,
    cueStyle,
    boxHeight: box[1],
    pictureHeight: pictureHeight(box[0], box[1], ratio),
    frameStep,
    screenshot,
    savedAt,
    dismissSaved,
    openShotFolder,
    statsOpen,
    toggleStats,
    chapters,
  };
}
