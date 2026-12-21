import { useCallback, useEffect, useRef } from 'react';
import { choicesFor, matchOption, startDelayMs, startSpeed, startSubtitleSize, startVolume, viewerChange, SUBTITLES_OFF_CHOICE } from '../lib/showChoices';
import type { ChoiceCategory } from '../lib/showChoices';
import { normalizeLanguage } from '../lib/languages';
import { usePlayerStore } from '../stores/playerStore';
import { SUBTITLES_OFF } from './useSubtitleTracks';

interface ShowChoicesOptions {
  anilistId: number;
  /** Sub and dub keep their own choices; a dub keeps no subtitle choice (it starts with them off). */
  category: ChoiceCategory;
  /** Changes for every episode load (also a reload on another server). */
  episodeKey: string;
  /** The stream is playing, so its tracks are known. */
  ready: boolean;
  subtitleOptions: { id: string; label: string }[];
  selectedSubtitle: string;
  /** Switches the shown subtitle without saving it as a choice. */
  selectSubtitle: (id: string) => void;
  audioTracks: { id: number; label: string }[];
  audioTrack: number;
  selectAudioTrack: (id: number) => void;
  delayMs: number;
  setDelayMs: (delayMs: number) => void;
  /** Sets the playback speed without saving it as a choice. */
  setSpeed: (rate: number) => void;
  /** The live volume level and subtitle size; changes the viewer makes are saved for the show. */
  volume: number;
  subtitleSize: number;
  /** Sets the volume (store and player) without saving it as a choice. */
  setVolume: (level: number) => void;
  /** A watch party guest follows the host's picture and keeps its own levels untouched. */
  guest?: boolean;
}


/**
 * Per-show memory of the viewer's audio track, subtitle track, subtitle delay and speed (see
 * `showChoices.ts`). A saved choice is applied once per episode, when the episode has a track
 * of that name; the language ranking stays the base when nothing is saved or nothing matches.
 * With no saved delay an episode starts with none, so one show's delay never carries over.
 * Returns what to call when the viewer picks a track by hand.
 */
export function useShowChoices(o: ShowChoicesOptions) {
  const touched = useRef({ key: '', subtitle: false, audio: false, speed: false });
  const applied = useRef({ key: '', subtitle: false, audio: false, speed: false });
  const delayInit = useRef({ key: '', last: 0 });
  const levelInit = useRef({ key: '', volume: -1, size: -1 });
  const latest = useRef(o);
  latest.current = o;
  const savedMap = usePlayerStore((s) => s.showChoices);
  const hasSaved = Object.keys(choicesFor(savedMap, o.anilistId, o.category)).length > 0;

  // Each episode starts with nothing applied and nothing touched.
  for (const ref of [touched, applied]) {
    if (ref.current.key !== o.episodeKey) ref.current = { key: o.episodeKey, subtitle: false, audio: false, speed: false };
  }

  useEffect(() => {
    if (!o.ready) return;
    const now = latest.current;
    const saved = choicesFor(usePlayerStore.getState().showChoices, now.anilistId, now.category);
    const done = applied.current;
    const hand = touched.current;

    if (!done.subtitle && !hand.subtitle && saved.subtitle !== undefined) {
      if (saved.subtitle === SUBTITLES_OFF_CHOICE) {
        if (now.selectedSubtitle !== SUBTITLES_OFF) now.selectSubtitle(SUBTITLES_OFF);
        done.subtitle = true;
      } else {
        const id = matchOption(now.subtitleOptions, saved.subtitle, normalizeLanguage);
        if (id !== null) {
          if (id !== now.selectedSubtitle) now.selectSubtitle(id);
          done.subtitle = true;
        }
      }
    }
    if (!done.audio && !hand.audio && saved.audio !== undefined) {
      const id = matchOption(
        now.audioTracks.map((track) => ({ id: String(track.id), label: track.label })),
        saved.audio,
        normalizeLanguage
      );
      if (id !== null) {
        if (Number(id) !== now.audioTrack) now.selectAudioTrack(Number(id));
        done.audio = true;
      }
    }
    const speed = startSpeed(saved);
    if (!done.speed && !hand.speed && speed !== null) {
      now.setSpeed(speed);
      done.speed = true;
    }
    if (levelInit.current.key !== now.episodeKey) {
      const store = usePlayerStore.getState();
      if (now.guest) {
        // A guest keeps what it has; leaving the party must not re-apply a level.
        levelInit.current = { key: now.episodeKey, volume: store.volume, size: store.subtitleFontSize };
      } else {
        const baseVolume = store.baseVolume ?? store.volume;
        const baseSize = store.baseSubtitleFontSize ?? store.subtitleFontSize;
        const volume = startVolume(saved, baseVolume);
        const size = startSubtitleSize(saved, baseSize);
        levelInit.current = { key: now.episodeKey, volume, size };
        // Restoring never touches the base.
        if (store.baseVolume === undefined) store.setLevelBases(baseVolume, baseSize);
        if (Math.abs(volume - store.volume) > 0.01) now.setVolume(volume);
        if (size !== store.subtitleFontSize) store.setSubtitleFontSize(size);
      }
    }
    if (delayInit.current.key !== now.episodeKey) {
      const delayMs = startDelayMs(saved);
      delayInit.current = { key: now.episodeKey, last: delayMs };
      if (delayMs !== now.delayMs) now.setDelayMs(delayMs);
    }
  }, [o.ready, o.episodeKey, o.subtitleOptions, o.audioTracks]);

  // A delay the viewer sets (keys, panel, sync) is saved for the show.
  useEffect(() => {
    if (!o.ready || delayInit.current.key !== o.episodeKey || delayInit.current.last === o.delayMs) return;
    delayInit.current.last = o.delayMs;
    usePlayerStore.getState().setShowChoice(o.anilistId, o.category, { delayMs: o.delayMs });
  }, [o.ready, o.episodeKey, o.delayMs, o.anilistId, o.category]);

  // A volume or subtitle size the viewer sets is saved for the show and becomes the default.
  // The live store is read (not the props): a restore in the same flush has already updated it.
  useEffect(() => {
    const init = levelInit.current;
    if (init.key !== o.episodeKey) return;
    const store = usePlayerStore.getState();
    const change = viewerChange(
      { volume: init.volume, size: init.size },
      { volume: store.volume, size: store.subtitleFontSize },
      { volume: store.baseVolume ?? store.volume, size: store.baseSubtitleFontSize ?? store.subtitleFontSize },
      !o.ready || !!o.guest
    );
    if (!change) return;
    init.volume = change.applied.volume;
    init.size = change.applied.size;
    store.setShowChoice(o.anilistId, o.category, change.choice);
    store.setLevelBases(change.base.volume, change.base.size);
  }, [o.ready, o.guest, o.episodeKey, o.volume, o.subtitleSize, o.anilistId, o.category]);

  const rememberSubtitle = useCallback((id: string) => {
    const now = latest.current;
    touched.current.subtitle = true;
    const label = id === SUBTITLES_OFF ? SUBTITLES_OFF_CHOICE : now.subtitleOptions.find((option) => option.id === id)?.label;
    if (label) usePlayerStore.getState().setShowChoice(now.anilistId, now.category, { subtitle: label });
  }, []);
  const rememberAudio = useCallback((id: number) => {
    const now = latest.current;
    touched.current.audio = true;
    const label = now.audioTracks.find((track) => track.id === id)?.label;
    if (label) usePlayerStore.getState().setShowChoice(now.anilistId, now.category, { audio: label });
  }, []);
  const rememberSpeed = useCallback((rate: number) => {
    const now = latest.current;
    touched.current.speed = true;
    usePlayerStore.getState().setShowChoice(now.anilistId, now.category, { speed: rate });
  }, []);
  const forget = useCallback(() => usePlayerStore.getState().forgetShowChoices(latest.current.anilistId), []);

  return { rememberSubtitle, rememberAudio, rememberSpeed, forget, hasSaved };
}
