import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { Captions, Download, ExternalLink, LoaderCircle, RefreshCw, Users } from 'lucide-react';
import { formatTime, sameEpisode } from './format';
import { IconButton } from './IconButton';
import { MiniPlayerChrome } from './MiniPlayerChrome';
import { MpvMedia } from './mpvMedia';
import { PlayerControls } from './PlayerControls';
import type { EpisodeStep } from './PlayerControls';
import { PlayerSettingsPanel } from './PlayerSettingsPanel';
import { PauseDetails, PlayerClock } from './PlayerTopBar';
import { PlayerProgressLine } from './PlayerTimeline';
import { EpisodeActionsMenu } from '../EpisodeActionsMenu';
import type { MenuAction } from '../EpisodeActionsMenu';
import { subtitleSizeFor } from '../../lib/corner';
import { hasOwnSubtitleTracks } from '../../lib/serverGroups';
import { cycleAbLoop, loopJump, NO_LOOP } from '../../lib/abLoop';
import type { AbLoop } from '../../lib/abLoop';
import { nudge, signedSeconds } from '../../lib/playerKeys';
import { stackSeek } from '../../lib/seekStack';
import type { SeekStack } from '../../lib/seekStack';
import { timelineRanges } from '../../lib/timelineRanges';
import { wheelSteps } from '../../lib/wheelVolume';
import type { WheelState } from '../../lib/wheelVolume';
import {
  countdownLabel,
  HOLD_RATE,
  mpvSubtitlePositions,
  objectFitClass,
  PAUSE_DETAILS_MS,
  SKIP_COUNTDOWN_SECONDS,
  stepSpeed,
} from './playerLogic';
import { END_SLACK_S, watchStall } from '../../lib/stall';
import type { StallWatch } from '../../lib/stall';
import { SecondarySubtitle } from './SecondarySubtitle';
import type { FeedbackMessage } from './PlayerFeedback';
import type { PlayerMenuOption } from './PlayerSettingsPanel';
import { PlayerStatus } from './PlayerStatus';
import type { PlayerStatusAction } from './PlayerStatus';
import { PlayerTopBar } from './PlayerTopBar';
import { backgroundCss, cueBottom, cuePixels, cueRule, fontFamilyCss, FULL_SUBTITLE_SIZE, sizePercent, subtitleShadow } from '../../lib/subtitleStyle';
import { SubtitleSettingsModal } from '../SubtitleSettingsModal';
import { SubtitleTools } from './SubtitleTools';
import { BookmarksSection } from './BookmarksSection';
import { PauseExtras } from './PauseExtras';
import { useBookmarks } from '../../hooks/useBookmarks';
import { useRewindSubs } from '../../hooks/useRewindSubs';
import { useShowChoices } from '../../hooks/useShowChoices';
import { bookmarkTicks, nearBookmark } from '../../lib/bookmarks';
import { lastLineStart, linesFrom, nextLineStart, previousLineStart, syncedDelayMs } from '../../lib/subtitleLines';
import { WatchPartyDialog } from '../party/WatchPartyDialog';
import { errorMessage } from '../ui/ErrorState';
import { useAutoHide } from '../../hooks/useAutoHide';
import { usePlayerExtras } from '../../hooks/usePlayerExtras';
import { StatsOverlay } from './StatsOverlay';
import { ScreenshotToast } from './ScreenshotToast';
import { clampLevel, elementVolume, levelFromElement, stepLevel } from '../../lib/volumeBoost';
import { sendMpv, useMpvEngine } from '../../hooks/useEmbeddedMpv';
import { useLanguagePrefs } from '../../hooks/useLanguagePrefs';
import { useResumePosition } from '../../hooks/useLibrary';
import { useMediaState } from '../../hooks/useMediaState';
import { wantedHeight as wantedHeightOf } from '../../lib/resolution';
import { supportsPictureInPicture, useMiniPlayer } from '../../hooks/useMiniPlayer';
import { useMpris } from '../../hooks/useMpris';
import { usePlayerEngine } from '../../hooks/usePlayerEngine';
import type { PlayerEngine, QualityLevel } from '../../hooks/usePlayerEngine';
import { usePlayerShortcuts } from '../../hooks/usePlayerShortcuts';
import type { PlayerShortcutActions } from '../../hooks/usePlayerShortcuts';
import { useSkipTimes } from '../../hooks/useProviders';
import { useFunMode, useMemeLevel, useSettings } from '../../hooks/useSettings';
import { Meme, useHighModule } from '../meme/Meme';
import { useSubtitleDrop } from '../../hooks/useSubtitleDrop';
import { useDesktopStatus } from '../../hooks/useSystem';
import { hasSkipTimes, skipSegments, useSkipSegments } from '../../hooks/useSkipSegments';
import type { SkipModes } from '../../hooks/useSkipSegments';
import { useUpNext } from '../../hooks/useUpNext';
import { upNextStart } from '../../lib/upNext';
import { UpNextCard } from './UpNextCard';
import type { UpNextInfo } from './UpNextCard';
import { ResumeToast } from './ResumeToast';
import { SleepChip, useSleepDue } from './SleepChip';
import { sleepDue } from '../../lib/sleepTimer';
import { defaultSubtitleIndex, SUBTITLES_OFF, useSubtitleTracks } from '../../hooks/useSubtitleTracks';
import { useWatchProgress } from '../../hooks/useWatchProgress';
import { useDownloadAhead, useStreamIdle } from '../../hooks/useDownloadAhead';
import { useWatchParty } from '../../hooks/useWatchParty';
import { usePlayerStore } from '../../stores/playerStore';
import { t, type TKey } from '../../i18n';
import type { SourcesResult, SubtitleItem } from '../../types';

export interface VideoPlayerProps {
  anilistId: number;
  malId: number | null;
  animeTitle: string;
  animeCover: string | null;
  episodeNumber: number;
  /** The number the episode was asked for as, when it was read as another (an older saved number). */
  askedEpisodeNumber?: number;
  episodeTitle: string | null;
  category: 'sub' | 'dub';
  /** The muted line under the title. */
  metaLine: string;

  sources: SourcesResult;
  /** Key of the provider that served `sources`; recorded with history and downloads. */
  provider: string;
  /** Its display name, when the provider is known. */
  providerName: string | null;
  proxyBase: string;
  /** Identifies this load of the sources; a retry gets a new one. */
  loadKey: string | number;

  autoplay: boolean;
  /** What each skippable part does (off, a button, or by itself). */
  skipModes: SkipModes;
  /** The jump offered when no skip times are known, seconds. */
  fallbackSeconds: number;
  externalPlayer: 'mpv' | 'vlc';
  /** Embedded mpv draws the video under the page; 'web' plays it in a `<video>`. */
  engineKind: 'web' | 'mpv';
  /** No stream would play in embedded mpv: the screen switches to the web player. */
  onEngineFail: (message: string) => void;
  /** The "External player" engine: hand the episode to mpv/VLC as soon as its stream is known. */
  openExternally: boolean;

  previous: EpisodeStep | null;
  next: EpisodeStep | null;
  queuedCount: number;
  /** The episode played to its end (or its end card ran out): go on as autoplay says. True when it paused to ask "Still watching?". */
  onEnded: () => boolean;
  /** What comes after this episode, for the end card; null when nothing does. */
  upNext: UpNextInfo | null;
  /** The end of the episode is near: get the next one's stream ready. */
  onLookAhead: () => void;

  onBack: () => void;
  /** Esc with nothing left to close: go to the anime's page. */
  onLeave: () => void;
  onOpenEpisodes: () => void;
  onOpenServers: () => void;
  /** Resolves the sources again (new stream URLs). */
  onReload: () => void;
  /** Present when a specific provider was requested and others could be tried. */
  onTryOtherServers?: () => void;
  /** Shown after the usual actions when playback fails (a local file: open it elsewhere). */
  extraErrorActions?: PlayerStatusAction[];
  onToggleCategory: (category: 'sub' | 'dub') => void;

  isFullscreen: boolean;
  onToggleFullscreen: () => void;
  /** True while a dialog or drawer of the screen is open. */
  overlayOpen: boolean;
  /** The element shown fullscreen; dialogs are rendered into it. */
  container: HTMLElement | null;
  notify: (message: FeedbackMessage) => void;
  /** Playing in the corner while the user browses: only the video shows and the player's keys stand down. */
  corner?: boolean;
  /** Whether it plays, and how to play or pause it from outside (null once this player is gone). */
  onPlayback?: (playing: boolean, toggle: (() => void) | null) => void;
  /** Whether the stream has subtitle tracks of its own (HLS renditions, mpv's tracks), for the server list. */
  onOwnSubtitles?: (has: boolean) => void;
}

interface ExternalPlayerProgress {
  anilistId: number;
  episodeNumber: number;
  positionMs: number;
  durationMs: number;
  paused: boolean;
  ended: boolean;
  running: boolean;
}

/** A watch party guest follows the host's position, so it skips nothing by itself. */
const NO_SKIP: SkipModes = { intro: 'off', outro: 'off', recap: 'off' };
const NO_SUBTITLES: SubtitleItem[] = [];

/** The bars and the cursor hide after this long without mouse or keyboard activity. */
const CHROME_IDLE_MS = 2500;

/** One wheel step over the picture changes the volume by this much (mpv's default is 2 %). */
const WHEEL_VOLUME_STEP = 0.02;
/** How often an A-B loop or a looped episode checks the playhead, and how near the end counts as the end. */
const LOOP_CHECK_MS = 100;

/** How long the mpv picture follows a moved corner box (its glide is 150 ms). */
const RECT_FOLLOW_MS = 300;
const LOOP_END_MARGIN_S = 0.35;
const SUBTITLE_DELAY_STEP_MS = 100;
const SUBTITLE_DELAY_LIMIT_MS = 5000;
/** Counts player mounts, so each one reads the saved position afresh. */
let mounts = 0;

/** Saved positions this close to the end, or to the start, are not resumed. */
const RESUME_END_FRACTION = 0.95;
const RESUME_MIN_SECONDS = 5;

function resumeStart(saved: [number, number] | null | undefined): { time: number; verified: boolean } {
  if (!saved) return { time: 0, verified: true };
  const position = saved[0] / 1000;
  const duration = saved[1] / 1000;
  if (!(position >= RESUME_MIN_SECONDS)) return { time: 0, verified: true };
  // Rows written by older versions can carry a bogus duration; the engine then checks the
  // position against the real one once the media has loaded.
  if (!(duration > 60)) return { time: position, verified: false };
  return position < duration * RESUME_END_FRACTION
    ? { time: position, verified: true }
    : { time: 0, verified: true };
}

const SKIP_KEY = { intro: 'videoPlayer.skipIntro', outro: 'videoPlayer.skipEnding', recap: 'playerEnd.skipRecap' } as const;
const SKIP_IN_KEY = { intro: 'videoPlayer.skipIntroIn', outro: 'videoPlayer.skipEndingIn', recap: 'playerEnd.skipRecapIn' } as const;
const SKIP_ANNOUNCE_KEY = {
  intro: 'videoPlayer.skippingIntroAnnounce',
  outro: 'videoPlayer.skippingEndingAnnounce',
  recap: 'playerEnd.skippingRecapAnnounce',
} as const;

function qualityMenu(levels: QualityLevel[], activeLevel: number): PlayerMenuOption[] {
  if (levels.length < 2) return [];
  const active = levels.find((level) => level.id === activeLevel);
  const heights = levels.map((level) => level.height);
  const label = (level: QualityLevel) => {
    const mbps = t('videoPlayer.mbps', { value: (level.bitrate / 1_000_000).toFixed(1) });
    if (!level.height) return level.bitrate ? mbps : t('videoPlayer.qualityLevel', { number: level.id + 1 });
    const ambiguous = heights.filter((h) => h === level.height).length > 1;
    if (!ambiguous) return `${level.height}p`;
    if (level.bitrate) return `${level.height}p · ${mbps}`;
    // No bitrate to tell equal heights apart: number them.
    const same = levels.filter((l) => l.height === level.height);
    return `${level.height}p (${same.indexOf(level) + 1})`;
  };
  return [
    { value: '-1', label: active?.height ? t('videoPlayer.autoQuality', { height: active.height }) : t('common.auto') },
    ...[...levels]
      .sort((a, b) => b.height - a.height || b.bitrate - a.bitrate)
      .map((level) => ({ value: String(level.id), label: label(level) })),
  ];
}

export const VideoPlayer: React.FC<VideoPlayerProps> = ({
  anilistId,
  malId,
  animeTitle,
  animeCover,
  episodeNumber,
  askedEpisodeNumber,
  episodeTitle,
  category,
  metaLine,
  sources,
  provider,
  providerName,
  proxyBase,
  loadKey,
  autoplay,
  skipModes,
  fallbackSeconds,
  externalPlayer,
  engineKind,
  onEngineFail,
  openExternally,
  previous,
  next,
  queuedCount,
  onEnded,
  upNext,
  onLookAhead,
  onBack,
  onLeave,
  onOpenEpisodes,
  onOpenServers,
  onReload,
  onTryOtherServers,
  extraErrorActions,
  onToggleCategory,
  isFullscreen,
  onToggleFullscreen,
  overlayOpen,
  container,
  notify,
  corner = false,
  onPlayback,
  onOwnSubtitles,
}) => {
  const videoRef = useRef<HTMLVideoElement>(null);
  const queryClient = useQueryClient();
  // With embedded mpv, `videoRef` holds a stand-in with the element's members and events, so
  // progress, skip times, MPRIS and the controls work unchanged. Hooks that need a real
  // `<video>` (hls.js, `<track>`s, Web Audio) get `elementRef`, which then stays empty.
  const isMpv = engineKind === 'mpv';
  const [mpvMedia] = useState(() => (isMpv ? new MpvMedia(sendMpv) : null));
  if (mpvMedia) (videoRef as React.MutableRefObject<HTMLVideoElement | null>).current = mpvMedia as unknown as HTMLVideoElement;
  // `anix dev app player`: one handle for both engines, the `<video>` or the stand-in. Needs
  // TAURI_WEBVIEW_AUTOMATION=true at launch and a live WebDriver session (`navigator.webdriver`).
  useEffect(() => {
    if (!navigator.webdriver) return;
    const handle = { engine: engineKind, media: videoRef.current };
    (window as unknown as { __anixMedia?: unknown }).__anixMedia = handle;
    return () => {
      const w = window as unknown as { __anixMedia?: unknown };
      if (w.__anixMedia === handle) delete w.__anixMedia;
    };
  }, [engineKind]);
  const noElementRef = useRef<HTMLVideoElement>(null);
  const elementRef = isMpv ? noElementRef : videoRef;
  const regionRef = useRef<HTMLDivElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const languagePrefs = useLanguagePrefs();

  // The saved position has to be known before the stream is loaded. Read for each mount: one in
  // the same load (the language re-mount, a fallback to the web player) starts where the last left off.
  const [mount] = useState(() => ++mounts);
  const resume = useResumePosition(anilistId, episodeNumber, `${loadKey}:${mount}`, askedEpisodeNumber);
  const start = useMemo(() => resumeStart(resume.data), [resume.data]);

  const { data: settings } = useSettings();
  // A dub starts in the first preferred dub language the stream has, a sub in Japanese.
  const preferredAudioLanguages = category === 'dub' ? settings?.preferred_dub_languages ?? [] : ['ja'];
  const wantedHeight = wantedHeightOf(settings?.streaming_resolution);
  // A minutes sleep timer that ran out while no episode was on screen (the next one was loading)
  // keeps this one paused; one running out later pauses it too (`useSleepDue` below).
  const [sleptOut, setSleptOut] = useState(() => sleepDue(usePlayerStore.getState().sleepTimer, Date.now()));
  const startPlaying = autoplay && !sleptOut;
  const webEngine = usePlayerEngine({
    videoRef: elementRef,
    streams: sources.streams,
    proxyBase,
    enabled: !isMpv && !resume.isPending,
    startAt: start.time,
    startVerified: start.verified,
    autoplay: startPlaying,
    preferredAudioLanguages,
    wantedHeight,
  });
  // Subtitle files the viewer picked from disk join the provider's, for this load of the sources.
  const [pickedState, setPickedState] = useState<{ from: SourcesResult; items: SubtitleItem[] }>({ from: sources, items: [] });
  const pickedSubtitles = pickedState.from === sources ? pickedState.items : NO_SUBTITLES;
  const allSubtitles = useMemo(
    () => (pickedSubtitles.length === 0 ? sources.subtitles : [...sources.subtitles, ...pickedSubtitles]),
    [sources.subtitles, pickedSubtitles]
  );
  const mpvEngine = useMpvEngine({
    media: mpvMedia,
    streams: sources.streams,
    subtitles: allSubtitles,
    proxyBase,
    enabled: isMpv && !resume.isPending,
    startAt: start.time,
    startVerified: start.verified,
    autoplay: startPlaying,
    preferredAudioLanguages,
    wantedHeight,
    subtitleLanguages: languagePrefs.sub,
    startSubtitlesOff: category === 'dub',
    onFail: onEngineFail,
  });
  const engine: PlayerEngine = isMpv ? mpvEngine : webEngine;
  const media = useMediaState(videoRef, `${anilistId}:${episodeNumber}`, settings?.default_playback_speed);

  // Watch together: a guest follows the host, so its play, pause, seek, speed and episode
  // steps are the host's; volume, subtitles and quality stay its own.
  const party = useWatchParty(
    videoRef,
    {
      anilistId,
      episodeNumber,
      category,
      language: sources.language ?? null,
      extension: provider === 'local' || provider === 'auto' ? null : provider,
      server: providerName,
      duration: media.duration,
    },
    { play: engine.play, pause: engine.pause, wantsPlay: engine.wantsPlay },
    (reason) => notify({ text: t(reason === 'host_left' ? 'party.endedByHost' : 'party.connectionLost'), tone: 'error' })
  );
  const guest = party.isGuest;
  const hostControls = useCallback(() => notify({ text: t('party.hostControls') }), [notify]);
  const [partyOpen, setPartyOpen] = useState(false);
  /** The handler, or for a guest the note that the host controls this. */
  const hostOnly = <A extends unknown[]>(handler: (...args: A) => void): ((...args: A) => void) =>
    guest ? hostControls : handler;
  const inParty = party.status.role !== 'none';
  const partyChip = party.isHost
    ? party.status.waiting
      ? t('party.chipWaiting')
      : t('party.chipHost', { count: party.status.guests })
    : t('party.chipGuest');

  const subtitleFontSize = usePlayerStore((s) => s.subtitleFontSize);
  const liveVolume = usePlayerStore((s) => s.volume);
  const subtitleRaise = usePlayerStore((s) => s.subtitleRaise);
  const subtitleColor = usePlayerStore((s) => s.subtitleColor);
  const subtitleBackgroundOn = usePlayerStore((s) => s.subtitleBackgroundOn);
  const subtitleBackgroundColor = usePlayerStore((s) => s.subtitleBackgroundColor);
  const subtitleBackgroundOpacity = usePlayerStore((s) => s.subtitleBackgroundOpacity);
  const subtitleFont = usePlayerStore((s) => s.subtitleFont);
  const subtitleBackground = backgroundCss(subtitleBackgroundOn, subtitleBackgroundColor, subtitleBackgroundOpacity);
  const subtitleDelayMs = usePlayerStore((s) => s.subtitleDelayMs);
  const secondaryFontSize = usePlayerStore((s) => s.secondarySubtitleFontSize);
  const screenFit = usePlayerStore((s) => s.screenFit);
  const anime4k = usePlayerStore((s) => s.anime4k);

  // A dropped subtitle file becomes a track and is switched on straight away.
  const selectSubtitleRef = useRef<(id: string) => void>(() => {});
  const dropped = useSubtitleDrop(
    (file, index) => {
      if (isMpv) {
        notify({ text: t('videoPlayer.droppedSubtitlesWebOnly'), tone: 'error' });
        return;
      }
      selectSubtitleRef.current(`file:${index}`);
      notify({ text: t('videoPlayer.subtitlesNamed', { name: file.label }) });
    },
    (message) => notify({ text: message, tone: 'error' })
  );

  const webSubtitles = useSubtitleTracks({
    videoRef: elementRef,
    subtitles: allSubtitles,
    stream: engine.stream,
    proxyBase,
    usesHls: engine.usesHls,
    embeddedTracks: engine.textTracks,
    embeddedTrack: engine.textTrack,
    selectEmbeddedTrack: engine.selectTextTrack,
    delayMs: subtitleDelayMs,
    startOff: category === 'dub',
    localFiles: dropped.files,
  });
  const subtitles = isMpv
    ? { options: mpvEngine.subtitleOptions, selectedId: mpvEngine.selectedSubtitle, select: mpvEngine.selectSubtitle }
    : webSubtitles;
  const ownSubtitles = hasOwnSubtitleTracks(subtitles.options);
  useEffect(() => onOwnSubtitles?.(ownSubtitles), [onOwnSubtitles, ownSubtitles]);
  const selectSubtitle = subtitles.select;
  selectSubtitleRef.current = selectSubtitle;

  // A subtitle file from disk: the backend opens the picker and hands back a proxy link, so
  // the page never sees a path and both engines load it like a provider's file.
  const [pickedSelect, setPickedSelect] = useState<string | null>(null);
  const pickSubtitleFile = async () => {
    try {
      const item = await invoke<SubtitleItem | null>('pick_subtitle_file');
      if (!item) return;
      const known = allSubtitles.findIndex((sub) => sub.url === item.url);
      if (known === -1) setPickedState({ from: sources, items: [...pickedSubtitles, item] });
      setPickedSelect(`ext:${known === -1 ? allSubtitles.length : known}`);
    } catch (err) {
      notify({ text: t('playerTracks.pickFailed', { error: errorMessage(err) }), tone: 'error' });
    }
  };
  // Shown once the list has the new file (mpv adds it by its position in the list).
  useEffect(() => {
    const option = pickedSelect === null ? undefined : subtitles.options.find((o) => o.id === pickedSelect);
    if (!option) return;
    setPickedSelect(null);
    selectSubtitle(option.id);
    notify({ text: t('videoPlayer.subtitlesNamed', { name: option.label }) });
  }, [pickedSelect, subtitles.options, selectSubtitle, notify]);

  // Per-show choices, and "rewind shows subtitles" (a short jump back shows them for 10 s).
  const episodeLoad = `${anilistId}:${episodeNumber}:${loadKey}`;
  const setRateRef = useRef<(rate: number) => void>(() => {});
  const setVolumeRef = useRef<(level: number, keepMute?: boolean) => void>(() => {});
  const showChoices = useShowChoices({
    anilistId,
    category,
    episodeKey: episodeLoad,
    ready: engine.phase === 'ready',
    subtitleOptions: subtitles.options,
    selectedSubtitle: subtitles.selectedId,
    selectSubtitle,
    audioTracks: engine.audioTracks,
    audioTrack: engine.audioTrack,
    selectAudioTrack: engine.selectAudioTrack,
    delayMs: subtitleDelayMs,
    setDelayMs: (delayMs) => usePlayerStore.getState().setSubtitleDelayMs(delayMs),
    // A guest's speed is the host's.
    setSpeed: (rate) => !guest && setRateRef.current(rate),
    volume: liveVolume,
    subtitleSize: subtitleFontSize,
    // Restoring a saved level must not unmute a muted player.
    setVolume: (level) => {
      setVolumeRef.current(level, true);
    },
    guest,
  });
  const wantedSubtitle = defaultSubtitleIndex(allSubtitles, languagePrefs.sub);
  const rewindOn = usePlayerStore((s) => s.rewindSubtitles);
  const rewindSubs = useRewindSubs({
    enabled: rewindOn,
    selectedId: subtitles.selectedId,
    optionIds: subtitles.options.map((o) => o.id),
    fallbackId: wantedSubtitle >= 0 ? `ext:${wantedSubtitle}` : null,
    select: selectSubtitle,
    resetKey: episodeLoad,
  });

  // The optional second subtitle, from the same files, drawn at the top of the picture.
  const [webSecondaryId, setWebSecondaryId] = useState(SUBTITLES_OFF);
  const secondaryId = isMpv ? mpvEngine.selectedSecondary : webSecondaryId;
  const setSecondaryId = isMpv ? mpvEngine.selectSecondary : setWebSecondaryId;
  const secondaryOptions = useMemo(
    () =>
      isMpv
        ? subtitles.options.filter((o) => o.id !== subtitles.selectedId)
        : subtitles.options.filter((o) => o.id.startsWith('ext:') || o.id.startsWith('file:')),
    [isMpv, subtitles.options, subtitles.selectedId]
  );
  const secondarySrc = isMpv || webSecondaryId === SUBTITLES_OFF ? null : webSubtitles.fileSrc(webSecondaryId);

  const volumeLevel = usePlayerStore((s) => s.volume);
  const extras = usePlayerExtras({
    videoRef,
    elementRef,
    isMpv,
    episodeKey: `${episodeNumber}:${loadKey}`,
    title: animeTitle,
    episodeNumber,
    notify,
  });
  // Crop and Fill cover the whole element.
  const picture = screenFit === 'fit' ? extras.pictureHeight : extras.boxHeight;

  const miniPlayer = useMiniPlayer();
  // The mini-player window and the corner show only the video and the bare minimum.
  const small = miniPlayer.mini || corner;
  const [pictureInPicture] = useState(() => supportsPictureInPicture(document.createElement('video')));

  // Skip times: the provider's own when it sent any, otherwise AniSkip, asked once with the
  // length this episode turned out to have.
  const providerSkip = hasSkipTimes(sources.skip) ? sources.skip : null;
  const [episodeLength, setEpisodeLength] = useState(0);
  useEffect(() => {
    if (episodeLength === 0 && media.duration > 60) setEpisodeLength(Math.round(media.duration));
  }, [episodeLength, media.duration]);
  const aniSkipPossible = !providerSkip && Number.isInteger(episodeNumber) && malId !== null;
  const aniSkip = useSkipTimes(malId, episodeNumber, episodeLength, aniSkipPossible);
  // The fixed jump is only offered once it is clear that no skip times will come.
  const skipLookupDone = !aniSkipPossible || aniSkip.isFetched;
  const skipTimes = providerSkip ?? aniSkip.data;
  const skip = useSkipSegments(
    videoRef,
    skipTimes,
    guest ? NO_SKIP : skipModes,
    skipLookupDone,
    (kind) =>
      notify({
        text: t(kind === 'intro' ? 'videoPlayer.skippedIntro' : kind === 'outro' ? 'videoPlayer.skippedEnding' : 'playerEnd.skippedRecap'),
      }),
    fallbackSeconds
  );

  useWatchProgress(videoRef, {
    anilistId,
    title: animeTitle,
    cover: animeCover,
    episodeNumber,
    episodeTitle,
    provider,
    category,
  });

  const finishDownloadAhead = useDownloadAhead(videoRef, { anilistId, episodeNumber, category, local: provider === 'local' });
  // A failed stream, or an external player that was closed, loads nothing: downloads need not wait.
  const [externalStopped, setExternalStopped] = useState(false);
  useStreamIdle(engine.phase === 'error' || externalStopped);

  const [subtitleSettingsOpen, setSubtitleSettingsOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  // Right-click menu: where it opens, and what had focus (it gets it back).
  const [menu, setMenu] = useState<{ at: { x: number; y: number }; returnTo: HTMLElement | null } | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  // A-B loop and loop episode last for this episode only.
  const [abLoop, setAbLoop] = useState<AbLoop>(NO_LOOP);
  const [loopEpisode, setLoopEpisode] = useState(false);
  // "Sleep: end of episode" wins over looping: the episode ends there.
  const sleepEpisode = usePlayerStore((s) => s.sleepTimer?.kind === 'episode');
  const loopsEpisode = loopEpisode && !sleepEpisode;
  const panelOpen = subtitleSettingsOpen || settingsOpen || partyOpen || overlayOpen || menu !== null;
  const chrome = useAutoHide((media.playing || engine.rebuffering) && engine.phase === 'ready' && !panelOpen, CHROME_IDLE_MS);

  // The end of the episode: the end card's countdown running out or the video ending, once.
  const advanced = useRef(false);
  // The first frame has come (`playing`); before it the player is still loading.
  const [flowed, setFlowed] = useState(false);
  const upNextRef = useRef<{ cancelled: () => boolean }>({ cancelled: () => false });
  const onEndedRef = useRef(onEnded);
  onEndedRef.current = guest
    ? () => false
    : loopsEpisode || abLoop.b !== null
      ? () => {
          // An A-B loop whose B lies past where playback ended goes back to A, not on.
          seekTo(abLoop.b !== null ? (abLoop.a ?? 0) : 0);
          engine.play();
          return false;
        }
      : () => {
          if (advanced.current || upNextRef.current.cancelled()) return false;
          advanced.current = true;
          const asked = onEnded();
          if (asked) engine.pause();
          return asked;
        };
  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    const handleEnded = () => {
      // A stream that failed or was torn down while play was requested also fires `ended`;
      // only an episode that actually played to its end may advance to the next one.
      const { duration, currentTime } = video;
      if (Number.isFinite(duration) && duration > 0 && currentTime >= duration - 2) {
        onEndedRef.current();
      }
    };
    // Playing again (a replay after the end, or autoplay turned on) lets the next end advance.
    const handlePlay = () => {
      advanced.current = false;
    };
    const handlePlaying = () => setFlowed(true);
    video.addEventListener('ended', handleEnded);
    video.addEventListener('play', handlePlay);
    video.addEventListener('playing', handlePlaying);
    return () => {
      video.removeEventListener('ended', handleEnded);
      video.removeEventListener('play', handlePlay);
      video.removeEventListener('playing', handlePlaying);
    };
  }, []);

  // The end card: from the ending's start (or the last seconds) until the episode is over.
  const upNextCardOn = usePlayerStore((s) => s.upNextCard);
  const upNextSeconds = usePlayerStore((s) => s.upNextSeconds);
  const endingSegment = useMemo(() => skipSegments(skipTimes).find((segment) => segment.kind === 'outro') ?? null, [skipTimes]);
  const upNextPlan = upNextStart({
    duration: media.duration,
    edStart: endingSegment?.start,
    edEnd: endingSegment?.end,
    mixedEdEnd: skipTimes?.mixed_outro_end,
  });
  // A loop (episode, or A-B with its B set) replays here: no card and no advance.
  const looping = loopsEpisode || abLoop.b !== null;
  const endCard = useUpNext({
    videoRef,
    start: upNextPlan?.at ?? null,
    enabled: upNext !== null && upNextCardOn && !looping && !guest && !small && !sleepEpisode && engine.phase === 'ready',
    // A post-credits scene: the card waits and the episode's real end goes on.
    auto: upNext?.auto === true && !upNextPlan?.postCredits,
    seconds: upNextSeconds,
    onDue: () => onEndedRef.current(),
    // The next episode's streams are asked for while the ending plays.
    reachAt: !guest && !looping && upNext && (upNextCardOn || upNext.auto) ? upNextPlan?.lookAt ?? null : null,
    onReach: onLookAhead,
  });
  upNextRef.current = endCard;

  const seekTo = useCallback((time: number) => {
    const video = videoRef.current;
    if (video && Number.isFinite(time)) video.currentTime = Math.max(0, time);
  }, []);

  const seekStackRef = useRef<SeekStack | null>(null);
  const seekBy = useCallback(
    (seconds: number) => {
      const video = videoRef.current;
      if (!video || !Number.isFinite(video.duration) || video.duration <= 0) return;
      video.currentTime = Math.min(video.duration, Math.max(0, video.currentTime + seconds));
      if (seconds < 0) rewindSubs();
      // Presses in a row show one pill with their sum.
      const stacked = stackSeek(seekStackRef.current, seconds, Date.now());
      seekStackRef.current = stacked;
      notify({
        text: t(stacked.total > 0 ? 'videoPlayer.seekForward' : 'videoPlayer.seekBack', { seconds: Math.abs(stacked.total) }),
        side: stacked.total > 0 ? 'right' : 'left',
      });
    },
    [notify, rewindSubs]
  );

  // Volume and mute are written to the element only; the UI follows its `volumechange`.
  const setVolume = useCallback((volume: number, keepMute = false) => {
    const video = videoRef.current;
    if (!video) return;
    // The level goes up to 130 %. An element takes at most 1 (the rest is a Web Audio gain), so the
    // store gets the level first; embedded mpv takes all of it.
    const next = clampLevel(Math.round(volume * 100) / 100);
    usePlayerStore.getState().setVolume(next, video.muted);
    video.volume = isMpv ? next : elementVolume(next);
    if (next > 0 && video.muted && !keepMute) video.muted = false;
  }, [isMpv]);
  setVolumeRef.current = setVolume;

  const volumeBy = useCallback(
    (delta: number) => {
      const video = videoRef.current;
      if (!video) return;
      const next = stepLevel(video.muted ? 0 : usePlayerStore.getState().volume, delta);
      setVolume(next);
      notify({ text: t('videoPlayer.volumePercent', { percent: Math.round(next * 100) }) });
    },
    [notify, setVolume]
  );

  const toggleMute = useCallback(() => {
    const video = videoRef.current;
    if (!video) return;
    if (video.muted || video.volume === 0) {
      video.muted = false;
      if (video.volume === 0) video.volume = 0.5;
      notify({ text: t('videoPlayer.volumePercent', { percent: Math.round(levelFromElement(video.volume, usePlayerStore.getState().volume) * 100) }) });
    } else {
      video.muted = true;
      notify({ text: t('videoPlayer.muted') });
    }
  }, [notify]);

  const setRate = useCallback((rate: number) => {
    const video = videoRef.current;
    if (!video || !(rate > 0)) return;
    usePlayerStore.getState().setPlaybackRate(rate);
    video.defaultPlaybackRate = rate;
    video.playbackRate = rate;
  }, []);
  setRateRef.current = setRate;
  // What the viewer picks is also kept for the show; the other callers (a party host, the saved speed) only set it.
  const chooseRate = useCallback((rate: number) => {
    setRate(rate);
    showChoices.rememberSpeed(rate);
  }, [setRate, showChoices.rememberSpeed]);

  const speedBy = useCallback(
    (direction: 1 | -1) => {
      const next = stepSpeed(videoRef.current?.playbackRate ?? 1, direction);
      chooseRate(next);
      notify({ text: t('videoPlayer.speed', { rate: Number(next.toFixed(2)) }) });
    },
    [chooseRate, notify]
  );

  // Holding Space plays at 2x and lets go back to the speed from before.
  const heldFrom = useRef<number | null>(null);
  const holdStart = useCallback(() => {
    const video = videoRef.current;
    if (!video || heldFrom.current !== null) return;
    heldFrom.current = video.playbackRate || 1;
    if (video.paused) engine.play();
    video.playbackRate = HOLD_RATE;
    notify({ text: t('videoPlayer.holdSpeed', { rate: HOLD_RATE }) });
  }, [engine, notify]);
  const holdEnd = useCallback(() => {
    const video = videoRef.current;
    const previousRate = heldFrom.current;
    heldFrom.current = null;
    if (video && previousRate !== null) video.playbackRate = previousRate;
  }, []);

  const handleSelectSubtitle = useCallback(
    (id: string) => {
      selectSubtitle(id);
      showChoices.rememberSubtitle(id);
      const option = subtitles.options.find((o) => o.id === id);
      notify({
        text:
          id === SUBTITLES_OFF
            ? t('videoPlayer.subtitlesOff')
            : option
              ? t('videoPlayer.subtitlesNamed', { name: option.label })
              : t('videoPlayer.subtitlesOn'),
      });
    },
    [selectSubtitle, showChoices.rememberSubtitle, subtitles.options, notify]
  );

  const handleSubtitleError = useCallback(() => {
    selectSubtitle(SUBTITLES_OFF);
    notify({ text: t('videoPlayer.subtitleLoadFailed'), tone: 'error' });
  }, [selectSubtitle, notify]);

  const handleDownload = () => {
    const stream = engine.stream;
    if (!stream) return;
    invoke('start_episode_download', {
      // Status, progress and timestamps are set by the backend.
      record: {
        id: `dl-${anilistId}-${episodeNumber}-${Date.now()}`,
        anilist_id: anilistId,
        episode_num: episodeNumber,
        episode_title: episodeTitle ?? `Episode ${episodeNumber}`,
        series_title: animeTitle,
        series_cover: animeCover,
        provider,
        category,
        quality: stream.quality || 'auto',
        status: 'QUEUED',
        progress: 0,
        file_path: null,
        file_size: null,
        duration_s: media.duration > 0 ? media.duration : null,
        error_msg: null,
        created_at: 0,
        updated_at: 0,
      },
      streamUrl: stream.url,
      referer: stream.referer ?? null,
      origin: stream.origin ?? null,
      subtitles: sources.subtitles,
      headers: stream.headers ?? null,
      streamType: stream.stream_type || null,
    })
      .then(() => {
        notify({ text: t('videoPlayer.downloadStarted', { number: episodeNumber }) });
        queryClient.invalidateQueries({ queryKey: ['allDownloads'] });
      })
      .catch((err) =>
        notify({ text: t('videoPlayer.downloadFailed', { error: errorMessage(err) }), tone: 'error' })
      );
  };

  const handleOpenExternal = () => {
    const stream = engine.stream;
    if (!stream) return;
    // The subtitle shown here goes first so the external player starts with it.
    const selected = subtitles.selectedId.startsWith('ext:') ? Number(subtitles.selectedId.slice(4)) : -1;
    const ordered = allSubtitles
      .map((sub, index) => ({ sub, index }))
      .sort((a, b) => Number(b.index === selected) - Number(a.index === selected))
      .map(({ sub }) => ({ url: sub.url, language: sub.language }));
    // mpv starts where this player is (or at the saved position) and reports its own back.
    const video = videoRef.current;
    const here = video && video.readyState > 0 && video.currentTime > 0 ? video.currentTime : start.time;
    invoke('launch_external_player', {
      player: externalPlayer,
      url: stream.url,
      title: `${animeTitle} - Episode ${episodeNumber}`,
      referer: stream.referer ?? null,
      subtitles: ordered,
      subtitlesOn: subtitles.selectedId !== SUBTITLES_OFF,
      episode: {
        anilistId,
        title: animeTitle,
        cover: animeCover,
        episodeNumber,
        episodeTitle,
        provider,
        category,
      },
      startSeconds: here > 0 ? here : null,
    })
      .then(() => {
        setExternalStopped(false);
        engine.pause();
        notify({ text: t('videoPlayer.openedIn', { player: externalPlayer === 'vlc' ? 'VLC' : 'mpv' }) });
      })
      .catch((err) =>
        notify({ text: t('videoPlayer.externalPlayerFailed', { error: errorMessage(err) }), tone: 'error' })
      );
  };

  // Progress made in mpv is saved by the backend; this screen follows it.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    listen<ExternalPlayerProgress>('external-player-progress', ({ payload }) => {
      if (payload.anilistId !== anilistId || !sameEpisode(payload.episodeNumber, episodeNumber)) return;
      queryClient.invalidateQueries({ queryKey: ['continueWatching'] });
      queryClient.invalidateQueries({ queryKey: ['homeData'] });
      queryClient.invalidateQueries({ queryKey: ['watchedEpisodes', anilistId] });
      setExternalStopped(!payload.running);
      if (payload.ended) finishDownloadAhead();
      if (payload.running) return;
      if (payload.ended) {
        notify({ text: t('videoPlayer.finishedInMpv', { number: episodeNumber }) });
      } else if (payload.positionMs > 0) {
        const seconds = payload.positionMs / 1000;
        const video = videoRef.current;
        if (video && video.readyState > 0) video.currentTime = seconds;
        notify({ text: t('videoPlayer.backFromMpv', { time: formatTime(seconds) }) });
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [anilistId, episodeNumber, queryClient, notify, finishDownloadAhead]);

  // Playing here again loads the stream again.
  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    const resumed = () => setExternalStopped(false);
    video.addEventListener('play', resumed);
    return () => video.removeEventListener('play', resumed);
  }, [isMpv]);

  // Hidden to the tray: nobody can see or stop the video, so it pauses through the engine (both
  // engines; the backend also pauses mpv), so a late load or a rebuffer release can't restart
  // playback behind the tray. It does not resume when the window comes back.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    listen('main-window-hidden', () => engine.pause()).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [engine.pause]);

  // The event above fires once. A player that mounts after the window was hidden (an episode still
  // loading when Anix went to the tray) would autoplay unseen, so check once on mount.
  // shortcut: the check is async, so a stream that wins the race can play for an instant; fine, it pauses at once.
  const pauseLate = useRef(engine.pause);
  pauseLate.current = engine.pause;
  useEffect(() => {
    getCurrentWindow().isVisible().then((visible) => { if (!visible) pauseLate.current(); }).catch(() => {});
  }, []);

  // While the web player plays, the backend keeps a marker so a crash of WebKit during web
  // playback is recognised and Anix can move to embedded mpv (repeated reports are ignored).
  useEffect(() => {
    const video = videoRef.current;
    if (isMpv || !video) return;
    const playing = () => invoke('web_player_active', { active: true }).catch(() => {});
    const stopped = () => invoke('web_player_active', { active: false }).catch(() => {});
    // Cleared whenever playback stops, not only at the end: a paused or failed player left open
    // at logout (SIGTERM gives no clean exit) must not look like a crash on the next start.
    const stops = ['ended', 'pause', 'error', 'emptied'];
    video.addEventListener('playing', playing);
    stops.forEach((name) => video.addEventListener(name, stopped));
    return () => {
      video.removeEventListener('playing', playing);
      stops.forEach((name) => video.removeEventListener(name, stopped));
      stopped();
    };
  }, [isMpv]);

  useMpris(
    videoRef,
    {
      title: t('videoPlayer.titleWithEpisode', { title: animeTitle, number: episodeNumber }),
      album: animeTitle,
      artUrl: animeCover,
      track: `${anilistId}-${episodeNumber}-${category}`,
      canNext: next !== null,
      canPrevious: previous !== null,
    },
    {
      play: hostOnly(engine.play),
      pause: hostOnly(engine.pause),
      togglePlay: hostOnly(engine.togglePlay),
      next: hostOnly(() => next?.onClick()),
      previous: hostOnly(() => previous?.onClick()),
      seekTo: hostOnly((time: number) => {
        const video = videoRef.current;
        if (!video) return;
        const end = Number.isFinite(video.duration) && video.duration > 0 ? video.duration : time;
        seekTo(Math.min(end, time));
      }),
      setVolume,
      setRate: hostOnly(setRate),
    }
  );

  const handlePictureInPicture = useCallback(() => {
    const video = videoRef.current;
    if (!video) return;
    const request = document.pictureInPictureElement === video
      ? document.exitPictureInPicture()
      : video.requestPictureInPicture();
    Promise.resolve(request).catch(() => notify({ text: t('videoPlayer.pipUnavailable'), tone: 'error' }));
  }, [notify]);

  // The new keys. Loops and jumps change playback, so they are the host's; subtitles are the viewer's own.
  const lastSubtitle = useRef<string | null>(null);
  if (subtitles.selectedId !== SUBTITLES_OFF) lastSubtitle.current = subtitles.selectedId;
  const toggleSubtitles = () => {
    if (subtitles.selectedId !== SUBTITLES_OFF) return handleSelectSubtitle(SUBTITLES_OFF);
    const choices = subtitles.options.filter((o) => o.id !== SUBTITLES_OFF);
    const back = choices.find((o) => o.id === lastSubtitle.current) ?? choices[0];
    if (back) handleSelectSubtitle(back.id);
    else notify({ text: t('playerInput.noSubtitles') });
  };
  const jumpTo = (fraction: number) => {
    const video = videoRef.current;
    if (!video || !Number.isFinite(video.duration) || video.duration <= 0) return;
    seekTo(video.duration * fraction);
    notify({ text: t('playerInput.jumpedTo', { percent: Math.round(fraction * 100) }) });
  };
  const resetSpeed = () => {
    chooseRate(1);
    notify({ text: t('videoPlayer.speed', { rate: 1 }) });
  };
  const subtitleDelayBy = (direction: 1 | -1) => {
    const player = usePlayerStore.getState();
    const next = nudge(player.subtitleDelayMs, direction * SUBTITLE_DELAY_STEP_MS, -SUBTITLE_DELAY_LIMIT_MS, SUBTITLE_DELAY_LIMIT_MS);
    player.setSubtitleDelayMs(next);
    notify({ text: t('playerInput.subtitleDelay', { seconds: signedSeconds(next) }) });
  };
  // Subtitle lines. mpv does the jump and the sync itself (`sub-seek`, `sub-step`) and reports
  // the new delay (see the listener below); the web player reads the cues of the shown track.
  const webLineStarts = (): number[] => {
    const tracks = videoRef.current?.textTracks;
    for (let i = 0; tracks && i < tracks.length; i++) {
      const cues = tracks[i].mode === 'showing' ? tracks[i].cues : null;
      if (cues) return linesFrom(Array.from(cues, (cue) => cue.startTime));
    }
    return [];
  };
  const subtitleLineBy = (direction: 1 | -1) => {
    if (subtitles.selectedId === SUBTITLES_OFF) return notify({ text: t('playerTracks.turnOnFirst') });
    if (isMpv) return sendMpv({ action: 'sub_seek', direction });
    const now = videoRef.current?.currentTime ?? 0;
    const starts = webLineStarts();
    const target = direction < 0 ? previousLineStart(starts, now) : nextLineStart(starts, now);
    if (target === null) return notify({ text: t('playerTracks.noLines') });
    seekTo(target);
  };
  // Jumping to a line seeks, so in a watch party only the host may.
  const lineBy = hostOnly(subtitleLineBy);
  const syncSubtitles = (which: 'this' | 'next') => {
    if (subtitles.selectedId === SUBTITLES_OFF) return notify({ text: t('playerTracks.turnOnFirst') });
    // libass counts from the line on screen: 0 is that line (or the last one), as lastLineStart.
    if (isMpv) return sendMpv({ action: 'sub_step', direction: which === 'next' ? 1 : 0 });
    const now = videoRef.current?.currentTime ?? 0;
    const starts = webLineStarts();
    const line = which === 'next' ? nextLineStart(starts, now) : lastLineStart(starts, now);
    if (line === null) return notify({ text: t('playerTracks.noLines') });
    const player = usePlayerStore.getState();
    const next = syncedDelayMs(player.subtitleDelayMs, line, now);
    player.setSubtitleDelayMs(next);
    notify({ text: t('playerInput.subtitleDelay', { seconds: signedSeconds(next) }) });
  };
  const subtitleSizeBy = (direction: 1 | -1) => {
    const player = usePlayerStore.getState();
    const next = nudge(player.subtitleFontSize, direction * 2, 12, 40);
    player.setSubtitleFontSize(next);
    notify({ text: t('playerInput.subtitleSize', { value: sizePercent(next) }) });
  };
  const subtitleHeightBy = (direction: 1 | -1) => {
    const player = usePlayerStore.getState();
    const next = nudge(player.subtitleRaise, direction * 2, 0, 40);
    player.setSubtitleRaise(next);
    notify({ text: t('playerInput.subtitleHeight', { value: next }) });
  };
  // Bookmarks of this episode: the host adds, deletes and jumps (a guest follows the host's position).
  const bookmarkStore = useBookmarks(anilistId, episodeNumber);
  const addBookmark = (label = '', onAdded?: () => void) => {
    const seconds = videoRef.current?.currentTime ?? 0;
    if (nearBookmark(bookmarkStore.bookmarks, seconds)) return notify({ text: t('playerTracks.bookmarkExists') });
    bookmarkStore.add.mutate(
      { seconds, label },
      {
        onSuccess: () => {
          onAdded?.();
          notify({ text: t('playerTracks.bookmarkAdded', { time: formatTime(seconds) }) });
        },
        onError: (err) => notify({ text: t('playerTracks.bookmarkFailed', { error: errorMessage(err) }), tone: 'error' }),
      }
    );
  };
  const seekTicks = useMemo(() => bookmarkTicks(bookmarkStore.bookmarks, media.duration), [bookmarkStore.bookmarks, media.duration]);
  const toggleAbLoop = () => {
    const video = videoRef.current;
    if (!video) return;
    const next = cycleAbLoop(abLoop, video.currentTime);
    if (next === abLoop) return notify({ text: t('playerInput.loopTooShort') });
    setAbLoop(next);
    notify({
      text:
        next.a === null
          ? t('playerInput.loopCleared')
          : next.b === null
            ? t('playerInput.loopStart', { time: formatTime(next.a) })
            : t('playerInput.loopRange', { from: formatTime(next.a), to: formatTime(next.b) }),
    });
  };
  const toggleLoopEpisode = () => {
    setLoopEpisode(!loopEpisode);
    notify({ text: t(loopEpisode ? 'playerInput.loopEpisodeOff' : 'playerInput.loopEpisodeOn') });
  };
  // New episode, new loops.
  const episodeKey = `${episodeNumber}:${loadKey}`;
  useEffect(() => {
    setAbLoop(NO_LOOP);
    setLoopEpisode(false);
  }, [episodeKey]);
  // Jump back at B (or at the end of a looped episode). shortcut: polled every 100 ms because
  // `timeupdate` is too coarse; upgrade to mpv's own ab-loop if a loop must be frame exact.
  useEffect(() => {
    if (abLoop.b === null && !loopsEpisode) return;
    const timer = window.setInterval(() => {
      const video = videoRef.current;
      if (!video) return;
      const jump = loopJump(abLoop, video.currentTime);
      if (jump !== null) seekTo(jump);
      else if (loopsEpisode && !video.paused && video.duration > 0 && video.duration - video.currentTime < LOOP_END_MARGIN_S) seekTo(0);
    }, LOOP_CHECK_MS);
    return () => window.clearInterval(timer);
  }, [abLoop, loopsEpisode, seekTo]);

  const shortcutActions: PlayerShortcutActions = {
    toggleSubtitles,
    jumpTo: hostOnly(jumpTo),
    resetSpeed: hostOnly(resetSpeed),
    frameStep: hostOnly(extras.frameStep),
    screenshot: () => void extras.screenshot(isMpv),
    toggleStats: extras.toggleStats,
    subtitleDelayBy,
    subtitleSizeBy,
    subtitleHeightBy,
    subtitleLineBy: lineBy,
    syncSubtitles,
    addBookmark: hostOnly(() => addBookmark()),
    cycleAbLoop: hostOnly(toggleAbLoop),
    speedBy: hostOnly(speedBy),
    holdStart: hostOnly(holdStart),
    holdEnd,
    confirmSkip: () => {
      if (guest) return false;
      if (skip.countdown !== null) {
        skip.skipActive();
        return true;
      }
      // The end card: Enter plays what is next.
      if (!endCard.shown || !upNext) return false;
      upNext.play();
      return true;
    },
    cancelSkip: () => {
      if (skip.cancelCountdown()) return true;
      // The end card: Esc cancels the countdown, or hides a card that was only waiting.
      if (!endCard.shown) return false;
      if (endCard.left !== null) endCard.cancel();
      else endCard.watchCredits();
      return true;
    },
    leave: () => {
      if (!miniPlayer.mini) onLeave();
    },
    togglePlay: hostOnly(engine.togglePlay),
    seekBy: hostOnly(seekBy),
    volumeBy,
    toggleMute,
    toggleFullscreen: onToggleFullscreen,
    nextEpisode: hostOnly(() => next?.onClick()),
    previousEpisode: hostOnly(() => previous?.onClick()),
    skipSegment: hostOnly(skip.active ? skip.skipActive : skip.skipFallback),
    toggleMiniPlayer: miniPlayer.toggle,
  };

  // The corner (PlayerHost): what plays, and play/pause for its frame. Panels close there.
  // Not until the first frame came: leaving while the first segment loads ends the session. A stall
  // later still counts (the web engine's hold is `rebuffering`; mpv's cache wait keeps `playing`).
  const playingNow = (media.playing && flowed) || engine.rebuffering;
  const toggleFromOutside = useRef(hostOnly(engine.togglePlay));
  toggleFromOutside.current = hostOnly(engine.togglePlay);
  useEffect(() => {
    onPlayback?.(playingNow, () => toggleFromOutside.current());
  }, [onPlayback, playingNow]);
  useEffect(() => () => onPlayback?.(false, null), [onPlayback]);
  useEffect(() => {
    if (!corner) return;
    setSettingsOpen(false);
    setSubtitleSettingsOpen(false);
    setPartyOpen(false);
    closeMenu();
  }, [corner, closeMenu]);

  // Mouse on the picture. Play/pause is the host's; fullscreen, volume and the menu are the viewer's own.
  const togglePlayFromPicture = hostOnly(engine.togglePlay);
  const pictureProps = {
    // The second click of a double-click undoes the first one's play/pause, so only fullscreen changes.
    onClick: (e: React.MouseEvent) => {
      if (guest && e.detail > 1) return;
      togglePlayFromPicture();
    },
    onDoubleClick: () => {
      if (!miniPlayer.mini) onToggleFullscreen();
    },
    onContextMenu: (e: React.MouseEvent) => {
      e.preventDefault();
      if (miniPlayer.mini) return;
      const focused = document.activeElement;
      setMenu({ at: { x: e.clientX, y: e.clientY }, returnTo: focused instanceof HTMLElement ? focused : null });
    },
  };
  const latest = useRef({ volumeBy, previous, next, guest, hostControls });
  latest.current = { volumeBy, previous, next, guest, hostControls };
  useEffect(() => {
    const picture: HTMLElement | null = isMpv ? regionRef.current : videoRef.current;
    const root = rootRef.current;
    if (!picture || !root) return;
    let wheel: WheelState = { sum: 0, at: 0 };
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey) return;
      e.preventDefault();
      const result = wheelSteps(wheel, e.deltaY, e.deltaMode, e.timeStamp);
      wheel = result.state;
      if (result.steps !== 0) latest.current.volumeBy(result.steps * WHEEL_VOLUME_STEP);
    };
    // Mouse back / forward = previous / next episode. They are also kept from reaching the
    // webview's own history (the Watch screen uses it); whether WebKitGTK sends them there is unverified.
    const onButton = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      if (e.type !== 'mouseup') return;
      const { guest: isGuest, previous: before, next: after, hostControls: explain } = latest.current;
      if (isGuest) explain();
      else (e.button === 3 ? before : after)?.onClick();
    };
    picture.addEventListener('wheel', onWheel, { passive: false });
    const buttonEvents = ['mousedown', 'mouseup', 'auxclick'] as const;
    buttonEvents.forEach((name) => root.addEventListener(name, onButton));
    return () => {
      picture.removeEventListener('wheel', onWheel);
      buttonEvents.forEach((name) => root.removeEventListener(name, onButton));
    };
  }, [isMpv]);

  const copyTime = () => {
    const time = formatTime(videoRef.current?.currentTime ?? 0);
    navigator.clipboard.writeText(time).then(
      () => notify({ text: t('playerInput.timeCopied', { time }) }),
      () => notify({ text: t('playerInput.copyFailed'), tone: 'error' })
    );
  };
  const menuActions: MenuAction[] = [
    { label: t(media.playing ? 'playerInput.menuPause' : 'playerInput.menuPlay'), onSelect: hostOnly(engine.togglePlay) },
    { label: t(isFullscreen ? 'playerInput.menuExitFullscreen' : 'playerInput.menuFullscreen'), onSelect: onToggleFullscreen },
    { label: t(subtitles.selectedId !== SUBTITLES_OFF ? 'playerInput.menuSubtitlesOff' : 'playerInput.menuSubtitlesOn'), onSelect: toggleSubtitles },
    { label: t('playerInput.menuLoopEpisode'), checked: loopEpisode, onSelect: hostOnly(toggleLoopEpisode) },
    {
      label: t(abLoop.a === null ? 'playerInput.menuLoopA' : abLoop.b === null ? 'playerInput.menuLoopB' : 'playerInput.menuLoopClear'),
      onSelect: hostOnly(toggleAbLoop),
    },
    { label: t('playerTracks.menuBookmark'), onSelect: hostOnly(() => addBookmark()) },
    { label: t('playerInput.menuCopyTime'), onSelect: copyTime },
    ...(isMpv ? [{ label: t('playerPicture.menuShotSubs'), onSelect: () => void extras.screenshot(true) }] : []),
    { label: t(isMpv ? 'playerPicture.menuShotVideo' : 'playerPicture.menuShot'), onSelect: () => void extras.screenshot(false) },
    { label: t('playerPicture.menuStats'), checked: extras.statsOpen, onSelect: extras.toggleStats },
    { label: t('playerInput.menuSettings'), onSelect: () => setSettingsOpen(true) },
  ];
  const seekRanges = useMemo(
    () => timelineRanges(providerSkip ?? aniSkip.data, media.duration),
    [providerSkip, aniSkip.data, media.duration]
  );
  const progressLine = usePlayerStore((s) => s.progressLine);
  // Sleep timer: a minutes timer pauses the video when it runs out; the end-of-episode one is
  // handled where the episode ends (Watch).
  const sleepTimer = usePlayerStore((s) => s.sleepTimer);
  const clearSleepTimer = useCallback(() => usePlayerStore.getState().setSleepTimer(null), []);
  useSleepDue(
    sleepTimer,
    useCallback(() => {
      clearSleepTimer();
      // Also when already paused: a paused load would otherwise start playing once it is ready.
      setSleptOut(true);
      engine.pause();
      notify({ text: t('playerEnd.sleepPaused') });
    }, [clearSleepTimer, engine, notify])
  );

  // Embedded mpv: the page's choices applied to mpv.
  const delaySentAt = useRef(0);
  useEffect(() => {
    if (!isMpv) return;
    delaySentAt.current = Date.now();
    sendMpv({ action: 'set_sub_delay', seconds: subtitleDelayMs / 1000 });
  }, [isMpv, subtitleDelayMs]);
  // A delay mpv changed by itself (sub-step) becomes the page's. shortcut: an echo of the page's
  // own value is told apart by arriving within half a second of sending; upgrade to a request id if that ever misfires.
  useEffect(() => {
    if (!mpvMedia) return;
    const onDelay = () => {
      const ms = Math.max(-SUBTITLE_DELAY_LIMIT_MS, Math.min(SUBTITLE_DELAY_LIMIT_MS, Math.round(mpvMedia.subtitleDelay * 1000)));
      const player = usePlayerStore.getState();
      if (Date.now() - delaySentAt.current < 500 || ms === player.subtitleDelayMs) return;
      player.setSubtitleDelayMs(ms);
      notify({ text: t('playerInput.subtitleDelay', { seconds: signedSeconds(ms) }) });
    };
    mpvMedia.addEventListener('subdelaychange', onDelay);
    return () => mpvMedia.removeEventListener('subdelaychange', onDelay);
  }, [mpvMedia, notify]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_sub_scale', value: subtitleSizeFor(subtitleFontSize, corner) / FULL_SUBTITLE_SIZE });
  }, [isMpv, subtitleFontSize, corner]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_sub_color', color: subtitleColor });
  }, [isMpv, subtitleColor]);
  useEffect(() => {
    if (!isMpv) return;
    // Without a box this is the shadow's colour.
    sendMpv({ action: 'set_sub_back_color', color: subtitleBackgroundOn ? subtitleBackgroundColor : '#000000', opacity: subtitleBackgroundOn ? subtitleBackgroundOpacity / 100 : 1 });
    sendMpv({ action: 'set_sub_border_style', boxed: subtitleBackgroundOn });
  }, [isMpv, subtitleBackgroundOn, subtitleBackgroundColor, subtitleBackgroundOpacity]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_sub_font', name: subtitleFont || null });
  }, [isMpv, subtitleFont]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_fit', fit: screenFit });
  }, [isMpv, screenFit]);
  useEffect(() => {
    if (isMpv) sendMpv({ action: 'set_shaders', preset: anime4k });
  }, [isMpv, anime4k]);

  // Embedded mpv: keep the video inside the player's region, and its subtitles clear of the
  // bars while they show (raised by the "Subtitle height" setting otherwise).
  useEffect(() => {
    const region = regionRef.current;
    const root = rootRef.current;
    if (!isMpv || !region || !root) return;
    let lastPositions = '';
    const report = () => {
      const r = region.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) return;
      sendMpv({
        action: 'set_video_rect',
        x: r.left,
        y: r.top,
        width: r.width,
        height: r.height,
        viewport_width: window.innerWidth,
        viewport_height: window.innerHeight,
      });
      const bar = (name: string) =>
        root.querySelector<HTMLElement>(`[data-player-bar="${name}"]`)?.getBoundingClientRect().height ?? 0;
      const positions = mpvSubtitlePositions({
        regionHeight: r.height,
        bottomBar: bar('bottom'),
        topBar: bar('top'),
        raisePercent: subtitleRaise,
        chromeVisible: chrome.visible,
      });
      const key = `${positions.primary}:${positions.secondary}`;
      if (key === lastPositions) return;
      lastPositions = key;
      sendMpv({ action: 'set_sub_pos', value: positions.primary });
      sendMpv({ action: 'set_secondary_sub_pos', value: positions.secondary });
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(region);
    window.addEventListener('resize', report);
    // The corner frame moves without resizing (drag, another corner, its 150 ms glide): follow
    // style and class changes of the boxes around the player for a moment after each one.
    let followUntil = 0;
    let frame = 0;
    const step = () => {
      report();
      frame = performance.now() < followUntil ? requestAnimationFrame(step) : 0;
    };
    const moved = new MutationObserver(() => {
      followUntil = performance.now() + RECT_FOLLOW_MS;
      if (!frame) frame = requestAnimationFrame(step);
    });
    for (let box = root.parentElement; box && box !== document.body; box = box.parentElement) {
      moved.observe(box, { attributes: true, attributeFilter: ['style', 'class'] });
    }
    return () => {
      observer.disconnect();
      moved.disconnect();
      if (frame) cancelAnimationFrame(frame);
      window.removeEventListener('resize', report);
    };
  }, [isMpv, subtitleRaise, chrome.visible, miniPlayer.mini, corner]);

  const qualityOptions = useMemo(
    () => qualityMenu(engine.levels, engine.activeLevel),
    [engine.levels, engine.activeLevel]
  );

  const fun = useFunMode();
  // Retry keeps plain words on High, where the picture is the meme.
  const medium = useMemeLevel() === 'medium';
  const high = useHighModule();
  // The Flatpak cannot start mpv or VLC on the host.
  const flatpak = useDesktopStatus().data?.flatpak === true;
  const errorActions: PlayerStatusAction[] = [
    { label: t(medium ? 'fun.retry' : 'common.retry'), onClick: onReload, primary: true },
    { label: t('videoPlayer.changeServer'), onClick: onOpenServers },
    ...(onTryOtherServers ? [{ label: t('videoPlayer.tryOtherServers'), onClick: onTryOtherServers }] : []),
    ...(extraErrorActions ?? []),
  ];

  const failed = engine.phase === 'error';
  const loading = engine.phase === 'loading';
  const hasStream = engine.stream !== null && !failed;

  // The "External player" engine hands each episode over as soon as its stream is known.
  const openExternalRef = useRef(handleOpenExternal);
  openExternalRef.current = handleOpenExternal;
  const openedExternally = useRef(false);
  useEffect(() => {
    if (!openExternally || !hasStream || openedExternally.current) return;
    openedExternally.current = true;
    openExternalRef.current();
  }, [openExternally, hasStream]);

  // A long pause shows what is playing over the picture; playing hides it again.
  const pausedNow = !media.playing && !engine.rebuffering && engine.phase === 'ready' && !failed;
  const [pausedLong, setPausedLong] = useState(false);
  useEffect(() => {
    setPausedLong(false);
    if (!pausedNow) return;
    const timer = window.setTimeout(() => setPausedLong(true), PAUSE_DETAILS_MS);
    return () => window.clearTimeout(timer);
  }, [pausedNow]);

  // Playback that should be moving but is not gets one offer per load to change server or,
  // in embedded mpv, to use the web player; a stalled stream otherwise just spins forever.
  const [stuck, setStuck] = useState(false);
  const stallOffered = useRef<string | null>(null);
  /** The stall watchdog ended the episode itself (the element never reported `ended`). */
  const endedHere = useRef(false);
  const loadId = `${episodeNumber}:${loadKey}`;
  const wantsPlay = engine.wantsPlay;
  const pauseEngine = engine.pause;
  const enginePhase = engine.phase;
  const holdingNow = useRef(false);
  holdingNow.current = engine.rebuffering;
  useEffect(() => {
    setStuck(false);
    // Runs after the offer is spent too: the synthetic end below still has to fire.
    if (openExternally || enginePhase === 'error') return;
    let watch: StallWatch | null = null;
    const timer = window.setInterval(() => {
      const video = videoRef.current;
      if (!video) return;
      const web = video instanceof HTMLMediaElement;
      const next = watchStall(watch, {
        now: Date.now(),
        time: video.currentTime,
        phase: enginePhase,
        wantsPlay: wantsPlay(),
        paused: video.paused,
        rebuffering: holdingNow.current,
        duration: video.duration,
        mayMissEnd: web,
      });
      watch = next.watch;
      // The web player stopped at the end without `ended` (seeked into the last segment): send it,
      // once, so progress, autoplay and the end card all see a normal end. The engine's pause
      // drops the wish to play (and a rebuffer hold), so the next ticks do not end it again.
      if (next.ended && web) {
        watch = null;
        endedHere.current = true;
        pauseEngine();
        video.dispatchEvent(new Event('ended'));
        return;
      }
      // Keeps watching: a stall that clears itself must not use up the offer for a later one.
      if (next.stuck && stallOffered.current !== loadId) setStuck(true);
    }, 500);
    return () => window.clearInterval(timer);
  }, [loadId, enginePhase, openExternally, wantsPlay, pauseEngine]);
  // After a synthetic end the element is not `ended` and sits a hair before the end, so Play
  // would resume the frozen frame: it starts the episode over, as after a real end.
  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;
    const onPlay = () => {
      if (!endedHere.current) return;
      endedHere.current = false;
      // A loop that already sought back (its `seeking` may come after `play`) stays where it went.
      if (video.currentTime >= video.duration - END_SLACK_S) video.currentTime = 0;
    };
    const clear = () => {
      endedHere.current = false;
    };
    video.addEventListener('play', onPlay);
    video.addEventListener('seeking', clear);
    video.addEventListener('loadstart', clear);
    return () => {
      video.removeEventListener('play', onPlay);
      video.removeEventListener('seeking', clear);
      video.removeEventListener('loadstart', clear);
    };
  }, []);
  // Only the user's answer to the bar spends this load's offer.
  const spendStallOffer = () => {
    stallOffered.current = loadId;
    setStuck(false);
  };
  // Moving again (or paused by the user) takes the offer away.
  useEffect(() => {
    if (!stuck) return;
    const video = videoRef.current;
    if (!video) return;
    const startedAt = video.currentTime;
    const onTime = () => {
      if (Math.abs(video.currentTime - startedAt) > 1) setStuck(false);
    };
    const onPause = () => {
      if (!wantsPlay()) setStuck(false);
    };
    video.addEventListener('timeupdate', onTime);
    video.addEventListener('pause', onPause);
    return () => {
      video.removeEventListener('timeupdate', onTime);
      video.removeEventListener('pause', onPause);
    };
  }, [stuck, wantsPlay]);

  return (
    <div
      ref={rootRef}
      data-player-root=""
      // Time, seek bar and the left/right seek zones read left to right in every language.
      dir="ltr"
      // Entering the mini-player, the web player shrinks in with a small spring (player.css). Not
      // with embedded mpv: it draws the picture under the page, which a page transform cannot move.
      className={`absolute inset-0 select-none ${chrome.visible ? '' : 'cursor-none'} ${
        miniPlayer.mini && !isMpv ? 'player-shrink-in' : ''
      }`}
      onMouseMove={chrome.poke}
      onKeyDownCapture={chrome.poke}
      onFocusCapture={chrome.poke}
    >
      {isMpv ? (
        // mpv draws under the page here; this region stays see-through.
        <div ref={regionRef} aria-hidden="true" className="absolute inset-0" {...pictureProps} />
      ) : (
        <video
          ref={videoRef}
          crossOrigin="anonymous"
          playsInline
          {...pictureProps}
          style={extras.videoStyle}
          className={`anilili-video h-full w-full bg-black ${objectFitClass(screenFit)} ${
            chrome.visible && !corner ? 'anilili-chrome-visible' : ''
          }`}
        >
          {webSubtitles.trackSrc && (
            <SubtitleTrack key={webSubtitles.trackSrc} src={webSubtitles.trackSrc} onError={handleSubtitleError} />
          )}
        </video>
      )}

      {secondarySrc && !isMpv && (
        <SecondarySubtitle
          key={secondarySrc}
          videoRef={videoRef}
          src={secondarySrc}
          fontSize={cuePixels(secondaryFontSize, picture)}
          fontFamily={fontFamilyCss(subtitleFont)}
          textShadow={subtitleShadow(cuePixels(secondaryFontSize, picture), subtitleBackgroundOn)}
          color={subtitleColor}
          background={subtitleBackground}
          delayMs={subtitleDelayMs}
          onError={() => {
            setWebSecondaryId(SUBTITLES_OFF);
            notify({ text: t('videoPlayer.subtitleLoadFailed'), tone: 'error' });
          }}
        />
      )}

      {dropped.dragging && (
        <div className="pointer-events-none absolute inset-4 z-30 flex flex-col items-center justify-center gap-2 rounded-xl border-2 border-dashed border-white/60 bg-black/60 text-white">
          <Captions aria-hidden="true" className="h-8 w-8" />
          <span className="text-sm font-medium">{t('videoPlayer.dropSubtitle')}</span>
        </div>
      )}

      <style>{`
        ${cueRule({ fontSize: cuePixels(subtitleSizeFor(subtitleFontSize, corner), picture), color: subtitleColor, background: subtitleBackground, fontFamily: fontFamilyCss(subtitleFont) })}
        /* Subtitles are laid out against the bottom of the cue area, so shortening it raises
           them: by the chosen height, and at least above the control bar while it shows. */
        .anilili-video::-webkit-media-text-track-container {
          height: calc(100% - ${subtitleRaise}% - ${cueBottom(extras.boxHeight, picture)}px) !important;
          /* Undoes the picture's zoom, move and shape, so the cues keep their size and place. */
          transform-origin: 0 0;
          transform: ${extras.cueStyle};
        }
        .anilili-video.anilili-chrome-visible::-webkit-media-text-track-container {
          height: calc(100% - max(${subtitleRaise}% + ${cueBottom(extras.boxHeight, picture)}px, var(--chrome-cue-lift, 80px))) !important;
        }
      `}</style>

      {failed ? (
        <PlayerStatus
          scrim
          kind="error"
          title={
            providerName
              ? t('videoPlayer.playbackFailedOn', { provider: providerName })
              : t('videoPlayer.playbackFailed')
          }
          medium={providerName ? t('fun.streamFledOn', { provider: providerName }) : t('fun.streamFled')}
          nani
          detail={engine.error}
          actions={errorActions}
        />
      ) : loading ? (
        <PlayerStatus kind="loading" title={t('videoPlayer.loadingStream')} medium={t('fun.chargingBeam')} />
      ) : (
        (media.buffering || engine.rebuffering) && (
          <div role="status" className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center">
            <LoaderCircle aria-hidden="true" className="h-10 w-10 animate-spin text-white" />
            {high ? (
              // High: the words show under the spinner (static, so nothing moves but the spinner).
              <span className="meme-buffering absolute top-1/2 mt-9 text-[13px] font-semibold text-white">
                <Meme spot="buffering" plain={t('videoPlayer.buffering')} />
              </span>
            ) : (
              <span className="sr-only">{t('videoPlayer.buffering')}</span>
            )}
          </div>
        )
      )}

      {stuck && !failed && !small && (
        <div
          role="status"
          // The player root is ltr for its controls; this sentence and its buttons follow the UI language.
          dir={document.documentElement.dir || 'ltr'}
          // A pill that drops in from the top (player.css), once, when playback gets stuck.
          className="player-drop absolute left-1/2 top-16 z-20 flex max-w-[calc(100%-2rem)] flex-wrap items-center justify-center gap-2 rounded-full border border-white/20 bg-black/90 py-1.5 pe-1.5 ps-4 text-[13px] text-white shadow-pop"
        >
          <span>{t('videoPlayer.stuckTitle')}</span>
          <button
            type="button"
            onClick={() => {
              spendStallOffer();
              (onTryOtherServers ?? onOpenServers)();
            }}
            className="h-8 rounded-full bg-accent-600 px-3.5 font-semibold text-on-accent cursor-pointer transition-colors hover:bg-accent-500"
          >
            {onTryOtherServers ? <Meme spot="retry" plain={t('videoPlayer.tryOtherServers')} /> : t('videoPlayer.changeServer')}
          </button>
          {isMpv && (
            <button
              type="button"
              onClick={() => {
                spendStallOffer();
                onEngineFail(t('videoPlayer.stuckReason'));
              }}
              className="h-8 rounded-full bg-white/15 px-3.5 font-medium cursor-pointer transition-colors hover:bg-white/25"
            >
              {t('videoPlayer.useWebPlayer')}
            </button>
          )}
          <button
            type="button"
            onClick={spendStallOffer}
            className="h-8 rounded-full px-3 text-white/80 cursor-pointer transition-colors hover:bg-white/15 hover:text-white"
          >
            {t('common.close')}
          </button>
        </div>
      )}

      {skip.active && !failed && !small && !guest && (
        <div className={`absolute right-6 z-20 flex items-center gap-1 ${endCard.shown ? 'bottom-[17.5rem]' : 'bottom-28'}`}>
          <button
            type="button"
            onClick={skip.skipActive}
            onMouseDown={(e) => e.preventDefault()}
            title={
              skip.countdown !== null
                ? t('videoPlayer.skipNowWithKey')
                : skip.active.kind === 'intro'
                  ? t('videoPlayer.skipIntroWithKey')
                  : skip.active.kind === 'outro'
                    ? t('videoPlayer.skipEndingWithKey')
                    : t('playerEnd.skipRecapWithKey')
            }
            className="relative isolate h-10 overflow-hidden rounded-md border border-white/50 bg-black/70 px-4 text-[13px] font-semibold tabular-nums text-white cursor-pointer transition-colors hover:bg-black/90"
          >
            {skip.countdown !== null && (
              // Fills a third more at each of 3, 2, 1, in steps with no transition: nothing glides over the video.
              <span
                aria-hidden="true"
                className="absolute inset-y-0 left-0 -z-10 bg-accent-500/40"
                style={{ width: `${((SKIP_COUNTDOWN_SECONDS + 1 - countdownLabel(skip.countdown)) / SKIP_COUNTDOWN_SECONDS) * 100}%` }}
              />
            )}
            {skip.countdown !== null ? (
              <Meme
                spot="skipBtn"
                plain={t(SKIP_IN_KEY[skip.active.kind], {
                  seconds: countdownLabel(skip.countdown),
                })}
                vars={{ n: countdownLabel(skip.countdown) }}
              />
            ) : (
              t(SKIP_KEY[skip.active.kind])
            )}
          </button>
          {skip.countdown !== null && (
            <button
              type="button"
              onClick={skip.cancelCountdown}
              onMouseDown={(e) => e.preventDefault()}
              title={t('videoPlayer.keepWatchingWithKey')}
              className="h-10 rounded-md border border-white/20 bg-black/70 px-3 text-[13px] text-white cursor-pointer transition-colors hover:bg-black/90"
            >
              {t('common.cancel')}
            </button>
          )}
        </div>
      )}
      <span className="sr-only" aria-live="polite">
        {skip.countdown !== null && skip.active
          ? t(SKIP_ANNOUNCE_KEY[skip.active.kind])
          : ''}
      </span>
      {!skip.active && skip.fallbackShown && !failed && !small && !guest && (
        <button
          type="button"
          onClick={skip.skipFallback}
          onMouseDown={(e) => e.preventDefault()}
          title={t('playerEnd.fallbackSkipHint', { seconds: fallbackSeconds })}
          className={`absolute right-6 z-20 h-9 rounded-md border border-white/20 bg-black/70 px-4 text-[13px] font-medium text-white cursor-pointer transition-colors hover:bg-black/90 ${endCard.shown ? 'bottom-[17.5rem]' : 'bottom-28'}`}
        >
          {t('playerEnd.fallbackSkip', { seconds: fallbackSeconds })}
        </button>
      )}

      {endCard.shown && upNext && !failed && (
        <UpNextCard
          info={upNext}
          left={endCard.left}
          total={upNextSeconds}
          onPlay={upNext.play}
          onCancel={endCard.cancel}
          onWatchCredits={endCard.watchCredits}
        />
      )}

      {!guest && !small && (
        <ResumeToast
          videoRef={videoRef}
          savedSeconds={start.time}
          ready={engine.phase === 'ready'}
          onStartOver={() => seekTo(0)}
        />
      )}

      {pausedLong && !panelOpen && !small && (
        <PauseDetails
          title={animeTitle}
          episode={episodeNumber}
          episodeTitle={episodeTitle}
          meta={metaLine}
          // Read when the pause screen appears, which an `ended` pause leads to.
          cleared={fun && (videoRef.current?.ended === true || endedHere.current)}
          continued={fun && (videoRef.current?.ended === true || endedHere.current) && next !== null}
          extras={<PauseExtras anilistId={anilistId} malId={malId} />}
        />
      )}

      {miniPlayer.mini ? (
        <MiniPlayerChrome
          videoRef={videoRef}
          visible={chrome.visible}
          title={t('videoPlayer.titleWithEpisode', { title: animeTitle, number: episodeNumber })}
          playing={media.playing || engine.rebuffering}
          duration={media.duration}
          onTogglePlay={hostOnly(engine.togglePlay)}
          onSeek={hostOnly(seekTo)}
          next={guest ? null : next}
          onExit={miniPlayer.exit}
        />
      ) : corner ? null : (
        <>
          <PlayerTopBar title={animeTitle} meta={metaLine} onBack={onBack} onOpenAnime={onLeave} visible={chrome.visible}>
            <SleepChip timer={sleepTimer} onCancel={clearSleepTimer} />
            <PlayerClock videoRef={videoRef} />
            {!openExternally && (
              <IconButton
                label={inParty ? partyChip : t('party.title')}
                title={inParty ? partyChip : t('party.hint')}
                active={inParty}
                onClick={() => setPartyOpen(true)}
                className="gap-1.5"
              >
                <Users aria-hidden="true" className="h-4 w-4" />
                {inParty && <span aria-hidden="true">{partyChip}</span>}
              </IconButton>
            )}
            {guest && (
              <IconButton label={t('party.catchUp')} onClick={party.catchUp}>
                <RefreshCw aria-hidden="true" className="h-4 w-4" />
              </IconButton>
            )}
            <IconButton
              label={t('videoPlayer.download')}
              title={
                provider === 'local'
                  ? t('videoPlayer.downloadLocal')
                  : t('videoPlayer.downloadHint')
              }
              disabled={!hasStream || provider === 'local'}
              onClick={handleDownload}
            >
              <Download aria-hidden="true" className="h-4 w-4" />
            </IconButton>
            {!flatpak && (
              <IconButton
                label={t('videoPlayer.openIn', { player: externalPlayer === 'vlc' ? 'VLC' : 'mpv' })}
                disabled={!hasStream || inParty}
                onClick={handleOpenExternal}
              >
                <ExternalLink aria-hidden="true" className="h-4 w-4" />
              </IconButton>
            )}
          </PlayerTopBar>

          <PlayerControls
            videoRef={videoRef}
            visible={chrome.visible}
            playing={media.playing || engine.rebuffering}
            duration={media.duration}
            onTogglePlay={hostOnly(engine.togglePlay)}
            onSeek={hostOnly(seekTo)}
            ranges={seekRanges}
            chapters={extras.chapters}
            bookmarkTicks={seekTicks}
            onSeekBy={hostOnly(seekBy)}
            previous={guest ? null : previous}
            next={guest ? null : next}
            locked={guest}
            volume={volumeLevel}
            muted={media.muted}
            onVolumeChange={(level) => setVolume(level)}
            onToggleMute={toggleMute}
            subtitlesOn={subtitles.selectedId !== SUBTITLES_OFF}
            onOpenSubtitles={() => setSubtitleSettingsOpen(true)}
            onOpenEpisodes={hostOnly(onOpenEpisodes)}
            queuedCount={queuedCount}
            onOpenServers={onOpenServers}
            onOpenSettings={() => setSettingsOpen(true)}
            isFullscreen={isFullscreen}
            onToggleFullscreen={onToggleFullscreen}
            onToggleMiniPlayer={miniPlayer.toggle}
            onPictureInPicture={pictureInPicture && !isMpv ? handlePictureInPicture : undefined}
          />
        </>
      )}
      {!corner && <PlayerKeys actions={shortcutActions} />}

      {extras.statsOpen && !small && (
        <StatsOverlay
          engine={engineKind}
          videoRef={videoRef}
          server={providerName}
          levelBitrate={engine.levels.find((level) => level.id === engine.activeLevel)?.bitrate}
          onClose={extras.toggleStats}
        />
      )}
      {!small && <ScreenshotToast savedAt={extras.savedAt} onOpenFolder={extras.openShotFolder} onDismiss={extras.dismissSaved} />}

      {progressLine && !chrome.visible && !small && !failed && !loading && <PlayerProgressLine videoRef={videoRef} />}

      {menu && (
        <EpisodeActionsMenu
          at={menu.at}
          actions={menuActions}
          label={t('playerInput.menuLabel')}
          onClose={closeMenu}
          returnFocusTo={menu.returnTo}
          container={container}
        />
      )}

      <SubtitleSettingsModal
        isOpen={subtitleSettingsOpen && !corner}
        onClose={() => setSubtitleSettingsOpen(false)}
        subtitles={subtitles.options}
        selectedSubtitleId={subtitles.selectedId}
        onSelectSubtitle={handleSelectSubtitle}
        secondarySubtitles={secondaryOptions}
        selectedSecondaryId={secondaryId}
        onSelectSecondary={setSecondaryId}
        audioTracks={engine.audioTracks}
        selectedAudioTrackId={engine.audioTrack}
        onSelectAudioTrack={(id) => {
          engine.selectAudioTrack(id);
          showChoices.rememberAudio(id);
        }}
        category={category}
        onToggleCategory={hostOnly(onToggleCategory)}
        container={container}
        engine={engineKind}
        tools={
          <SubtitleTools
            onPickFile={pickSubtitleFile}
            onPreviousLine={() => lineBy(-1)}
            onNextLine={() => lineBy(1)}
            onSync={syncSubtitles}
            onForget={() => {
              showChoices.forget();
              notify({ text: t('playerTracks.forgot') });
            }}
            hasSaved={showChoices.hasSaved}
          />
        }
      />

      <WatchPartyDialog
        isOpen={partyOpen && !corner}
        onClose={() => setPartyOpen(false)}
        container={container}
        party={party}
        anilistId={anilistId}
        episodeNumber={episodeNumber}
        category={category}
        provider={provider}
        duration={media.duration}
      />

      <PlayerSettingsPanel
        isOpen={settingsOpen && !corner}
        onClose={() => setSettingsOpen(false)}
        container={container}
        engine={engineKind}
        anilistId={anilistId}
        sleepLocked={guest}
        rate={media.rate}
        onRateChange={hostOnly(chooseRate)}
        qualityOptions={qualityOptions}
        quality={String(engine.selectedLevel)}
        onQualityChange={(value) => engine.selectLevel(Number(value))}
        videoRef={videoRef}
        soundMode={extras.soundMode}
        onSoundModeChange={(mode) => {
          extras.setSoundMode(mode);
          notify({ text: t('playerPicture.soundChanged', { mode: t(`playerPicture.sound${mode[0].toUpperCase()}${mode.slice(1)}` as TKey) }) });
        }}
        extras={{ ...extras, onSeekChapter: hostOnly(seekTo) }}
        loopEpisode={loopEpisode}
        onLoopEpisodeChange={hostOnly(toggleLoopEpisode)}
        extraSections={
          <BookmarksSection
            bookmarks={bookmarkStore.bookmarks}
            onAdd={hostOnly(addBookmark)}
            onJump={hostOnly(seekTo)}
            onDelete={hostOnly((id: number) => bookmarkStore.remove.mutate(id))}
          />
        }
      />
    </div>
  );
};

/** The player's keys, mounted only while they may act (not in the corner, where the page is being browsed). */
const PlayerKeys: React.FC<{ actions: PlayerShortcutActions }> = ({ actions }) => {
  usePlayerShortcuts(actions);
  return null;
};

interface SubtitleTrackProps {
  src: string;
  onError: () => void;
}

/**
 * The one `<track>` of the selected subtitle file. It has no label on purpose: hls.js
 * manages every labelled text track on the element and would switch this one off.
 */
const SubtitleTrack: React.FC<SubtitleTrackProps> = ({ src, onError }) => {
  const ref = useRef<HTMLTrackElement>(null);
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;

  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const handleError = () => onErrorRef.current();
    element.addEventListener('error', handleError);
    // A track added after the media loads stays disabled until it is switched on.
    element.track.mode = 'showing';
    return () => element.removeEventListener('error', handleError);
  }, []);

  return <track ref={ref} kind="subtitles" src={src} default />;
};
