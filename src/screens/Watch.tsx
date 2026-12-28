import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useNavigate, useParams } from 'react-router';
import { PlayerPlaylistDrawer } from '../components/PlayerPlaylistDrawer';
import { ServerSelectDialog } from '../components/ServerSelectDialog';
import { PlayerFeedback } from '../components/player/PlayerFeedback';
import { StillWatchingDialog } from '../components/player/StillWatchingDialog';
import type { UpNextInfo } from '../components/player/UpNextCard';
import type { FeedbackMessage, PlayerFeedbackHandle } from '../components/player/PlayerFeedback';
import type { EpisodeStep } from '../components/player/PlayerControls';
import { PlayerStatus } from '../components/player/PlayerStatus';
import type { PlayerStatusAction, ProviderChip } from '../components/player/PlayerStatus';
import { PlayerTopBar } from '../components/player/PlayerTopBar';
import { VideoPlayer } from '../components/player/VideoPlayer';
import { CornerFrame } from '../components/player/CornerFrame';
import { dockPlayer, playerNode } from '../components/player/PlayerHost';
import type { PlayerHostLink } from '../components/player/PlayerHost';
import { ErrorBoundary } from '../components/ErrorBoundary';
import type { DockSession } from '../lib/playerDock';
import { useEmbeddedMpvStatus } from '../hooks/useEmbeddedMpv';
import { noPluginsDetail, noPluginsTitle } from '../components/NoPluginsNotice';
import { sameEpisode } from '../components/player/format';
import { errorMessage, localizeError, rawErrorMessage } from '../components/ui/ErrorState';
import { useAnimeDetails } from '../hooks/useAniList';
import { useEpisodeSession, useStreamIdle } from '../hooks/useDownloadAhead';
import { useFullscreen } from '../hooks/useFullscreen';
import { previousPath } from '../hooks/useNavHistory';
import { playerContainerClass } from '../lib/playerContainer';
import { isFinaleEpisode } from '../lib/finale';
import { seasonNumber, seasonNumbers, withRawNumbers } from '../lib/savedEpisodes';
import { useMiniPlayerSession } from '../hooks/useMiniPlayer';
import { useQueryClient } from '@tanstack/react-query';
import { episodeSourcesQuery, useAnimeCatalogEpisodes, useEpisodes, useEpisodeSources } from '../hooks/useProviders';
import { useFranchiseOrder } from '../hooks/useFranchise';
import { useEpisodeProgressList, useWatchedEpisodes } from '../hooks/useLibrary';
import { useSiteVerification } from '../hooks/useSiteVerification';
import { PLUGIN_SETTINGS_PATH, useStreamingProviders } from '../hooks/usePlugins';
import { AUTO_PROVIDER, DEFAULT_SETTINGS, useFunMode, useMemeLevel, usePlayful, useSettings } from '../hooks/useSettings';
import { watchPath } from '../hooks/watchProgress';
import { useStreamProxyBase } from '../lib/streamProxy';
import { describeStream, sourceLabel } from '../lib/languages';
import { retryStillWanted, type RetryPlace, type SeenSubtitles } from '../lib/serverGroups';
import { splitPlayFailure } from '../lib/playFailure';
import { playsFromFile } from '../lib/playSource';
import { episodeExists, parseAnimeId } from '../lib/routes';
import { useRememberedSource } from '../hooks/useRememberedSource';
import { useDesktopStatus } from '../hooks/useSystem';
import { invoke } from '@tauri-apps/api/core';
import {
  LOCAL_PROVIDER,
  localProviderLabel,
  useLocalEpisodeSource,
  useLocalMedia,
} from '../hooks/useLocalMedia';
import { usePlayerStore } from '../stores/playerStore';
import '../theme/player.css';
import { t } from '../i18n';
import { useHighModule } from '../components/meme/Meme';
import { listen } from '@tauri-apps/api/event';
import { applyProgress, progressSummary } from '../lib/sourceProgress';
import type { LookupProgress, ProgressList } from '../lib/sourceProgress';
import { askStillWatching, afterAutoAdvance } from '../lib/stillWatching';
import { fallbackSecondsFor, resolveSkipModes } from '../lib/skipMode';
import { sequelEntry } from '../lib/upNext';
import type { OrderDetails } from '../lib/watchOrder';
import type { AnimeDetails, CustomPlaylistItem, EpisodeItem, SourcesResult } from '../types';
import { canBack, leavesByGoingBack } from '../lib/tabs';
import { goBack, useTabsStore } from '../stores/tabsStore';

type Category = 'sub' | 'dub';

interface EpisodeTarget {
  anilistId: number;
  episode: number;
  /** Null keeps the current audio version. */
  category: Category | null;
  label: string;
  /** True when it comes from the episodes queued in the drawer. */
  queued?: boolean;
}

const NO_EPISODES: number[] = [];
/** The "embedded mpv did not start" notice is shown once per run of the app. */
let mpvStartNoticeShown = false;

function parseEpisodeNumber(value: string | undefined): number | null {
  if (!value || !/^\d+(\.\d+)?$/.test(value)) return null;
  const episode = Number(value);
  return Number.isFinite(episode) ? episode : null;
}

/** Position of the current episode in the playlist queue, or -1 when it is not part of it. */
function findQueuePosition(
  queue: CustomPlaylistItem[],
  preferredIndex: number,
  anilistId: number,
  episodeNumber: number
): number {
  const matches = (item: CustomPlaylistItem | undefined) =>
    !!item && item.anilist_id === anilistId && sameEpisode(item.episode_num, episodeNumber);
  if (matches(queue[preferredIndex])) return preferredIndex;
  for (let i = preferredIndex + 1; i < queue.length; i++) if (matches(queue[i])) return i;
  return queue.findIndex(matches);
}

function queueTarget(item: CustomPlaylistItem): EpisodeTarget {
  return {
    anilistId: item.anilist_id,
    episode: item.episode_num,
    category: item.category === 'dub' ? 'dub' : item.category === 'sub' ? 'sub' : null,
    label: t('watch.seriesEpisode', { title: item.series_title, number: item.episode_num }),
  };
}

interface Sequel {
  /** The anime the finale belongs to. */
  from: number;
  id: number;
  title: string;
  cover: string | null;
}

/**
 * Renders nothing; at a finale it reads the franchise order (a few detail lookups, so only
 * mounted there) and reports the entry after this one that is not a side story.
 */
const SequelProbe: React.FC<{ anilistId: number; details: AnimeDetails; onFound: (sequel: Sequel | null) => void }> = ({
  anilistId,
  details,
  onFound,
}) => {
  const { entries } = useFranchiseOrder(anilistId, details as unknown as OrderDetails);
  const next = sequelEntry(entries);
  const node = next?.node ?? null;
  useEffect(() => {
    onFound(
      node
        ? {
            from: anilistId,
            id: node.id,
            title: node.title?.english || node.title?.userPreferred || node.title?.romaji || '',
            cover: node.coverImage?.large || node.coverImage?.extraLarge || null,
          }
        : null
    );
    // Only the sequel's id decides: the node object is rebuilt whenever a lookup finishes.
  }, [anilistId, node?.id, onFound]);
  return null;
};

/**
 * The Watch screen. The player itself is kept by `PlayerHost` in the app shell and moved into this
 * box, so it can go on playing in a corner when the screen goes (#12).
 */
export const Watch: React.FC = () => {
  const { id, episodeNum } = useParams<{ id: string; episodeNum: string }>();
  const navigate = useNavigate();

  if (parseAnimeId(id) === null || parseEpisodeNumber(episodeNum) === null) {
    return (
      <div className="dark-scope relative h-full w-full overflow-hidden bg-black">
        <PlayerStatus
          kind="error"
          title={t('watch.episodeNotFound')}
          detail={t('watch.episodeNotFoundDetail')}
          actions={[{ label: t('watch.goHome'), onClick: () => navigate('/', { replace: true }), primary: true }]}
        />
      </div>
    );
  }

  return <div ref={dockPlayer} className="h-full w-full" />;
};

interface PlayerSessionProps {
  session: DockSession;
  playing: boolean;
  link: PlayerHostLink;
  onTogglePlay: () => void;
  onExpand: () => void;
}

/**
 * The session `PlayerHost` keeps: rendered into the host element, which sits in the Watch
 * screen's box or, in the corner, in the corner frame's. In the corner the player is inert: the
 * frame's own buttons play, pause, close and expand it, and the player's keys stand down.
 */
export const PlayerSession: React.FC<PlayerSessionProps> = ({ session, playing, link, onTogglePlay, onExpand }) => {
  const [pathname, query = ''] = session.path.split('?');
  const [, , id, episodeNum] = pathname.split('/');
  const anilistId = parseAnimeId(id);
  const episodeNumber = parseEpisodeNumber(episodeNum);
  const playful = usePlayful();
  const details = useAnimeDetails(anilistId).data;
  const node = playerNode();
  useLayoutEffect(() => {
    node.toggleAttribute('inert', link.corner);
  }, [node, link.corner]);

  if (anilistId === null || episodeNumber === null) return null;
  const title = details?.title?.english || details?.title?.userPreferred || details?.title?.romaji || '';
  return (
    <>
      {createPortal(
        <ErrorBoundary resetKey={pathname} playful={playful}>
          <WatchSession
            key={session.generation}
            anilistId={anilistId}
            episodeNumber={episodeNumber}
            pathname={pathname}
            search={query}
            link={link}
          />
        </ErrorBoundary>,
        node
      )}
      {link.corner && (
        <CornerFrame
          playing={playing}
          title={title ? t('videoPlayer.titleWithEpisode', { title, number: episodeNumber }) : t('common.episodeNumber', { number: episodeNumber })}
          onTogglePlay={onTogglePlay}
          onClose={link.close}
          onExpand={onExpand}
        >
          <div ref={dockPlayer} className="h-full w-full" />
        </CornerFrame>
      )}
    </>
  );
};

interface WatchSessionProps {
  anilistId: number;
  episodeNumber: number;
  /** The session's own place (the router's while docked; the corner keeps its own). */
  pathname: string;
  search: string;
  link: PlayerHostLink;
}

/**
 * Everything around the video: what to play (from the URL, with settings as defaults),
 * resolving it, moving between episodes, and the dialogs. The element rendered here is the
 * one shown fullscreen, so it outlives the per-episode `VideoPlayer` inside it.
 */
const WatchSession: React.FC<WatchSessionProps> = React.memo(function WatchSession({ anilistId, episodeNumber, pathname, search, link }) {
  const navigate = useNavigate();
  const corner = link.corner;
  // Moves within the session go through the host: the tab follows while docked, only the corner otherwise.
  const hostNavigate = link.navigate;
  const closeSession = link.close;
  const searchParams = useMemo(() => new URLSearchParams(search), [search]);
  const setSearchParams = useCallback(
    (update: (prev: URLSearchParams) => URLSearchParams) => {
      const params = update(new URLSearchParams(search)).toString();
      hostNavigate(params ? `${pathname}?${params}` : pathname);
    },
    [hostNavigate, pathname, search]
  );

  const [container, setContainer] = useState<HTMLDivElement | null>(null);
  const { isFullscreen, toggle: toggleFullscreen } = useFullscreen(container);
  // The mini-player shows only the video, over the rest of the app's window.
  const miniPlayer = useMiniPlayerSession();

  const feedbackRef = useRef<PlayerFeedbackHandle>(null);
  const notify = useCallback((message: FeedbackMessage) => feedbackRef.current?.show(message), []);

  const [serversOpen, setServersOpen] = useState(false);
  const [episodesOpen, setEpisodesOpen] = useState(false);
  // The corner shows only the video: no dialog or drawer of the screen, no fullscreen.
  const fullscreenNow = useRef(isFullscreen);
  fullscreenNow.current = isFullscreen;
  useEffect(() => {
    if (!corner) return;
    setServersOpen(false);
    setEpisodesOpen(false);
    if (fullscreenNow.current) toggleFullscreen();
  }, [corner, toggleFullscreen]);

  const settingsQuery = useSettings();
  // The Flatpak cannot start mpv or VLC, so "External player" plays here instead.
  const desktopStatus = useDesktopStatus();
  const flatpak = desktopStatus.data?.flatpak === true;
  // Medium keeps its game wording; High keeps plain words where its picture is the meme.
  const fun = useFunMode();
  const medium = useMemeLevel() === 'medium';
  const high = useHighModule();
  const settings = settingsQuery.data ?? DEFAULT_SETTINGS;
  const settingsReady = !settingsQuery.isPending;
  // Embedded mpv when this run started it; a stream it cannot play falls back to the web player.
  // A change of the engine setting applies after a restart, so the running engine decides.
  const mpvStatus = useEmbeddedMpvStatus();
  const [mpvFailed, setMpvFailed] = useState(false);
  const useMpv = mpvStatus.data?.available === true && !mpvFailed;
  const handleMpvFail = useCallback(
    (message: string) => {
      setMpvFailed(true);
      const text = t('watch.switchedToWebPlayer', { message });
      notify({ text: high ? high.memeText('webFallback', text) : text, tone: 'error' });
    },
    [notify, high]
  );
  // Embedded mpv was wanted but did not start (libmpv missing, GL failed): say why, once a run.
  const mpvStartError = mpvStatus.data?.requested && !mpvStatus.data.available && !mpvStatus.data.quiet ? mpvStatus.data.error : null;
  useEffect(() => {
    if (!mpvStartError || mpvStartNoticeShown) return;
    mpvStartNoticeShown = true;
    const text = t('watch.usingWebPlayer', { message: mpvStartError });
    notify({ text: high ? high.memeText('webFallback', text) : text, tone: 'error' });
  }, [mpvStartError, notify, high]);

  // Provider keys are plugin ids; which ones exist, and their names, come from the plugin list.
  const providers = useStreamingProviders();
  const providerLabel = providers.label;
  const noPlugins = providers.none;

  const detailsQuery = useAnimeDetails(anilistId);
  const details = detailsQuery.data ?? null;
  const malId: number | null = details?.idMal ?? null;
  const titleRomaji: string | null = details?.title?.romaji ?? null;
  const animeCover: string | null =
    details?.coverImage?.extraLarge || details?.coverImage?.large || null;

  // Category and provider come from the URL on every render; settings fill in what the URL
  // leaves open. `prov=auto`, a missing `prov` and an unknown key all mean "no choice".
  const urlCategory = searchParams.get('cat');
  // The server last picked for this anime goes first, with its audio, until the URL says otherwise.
  const { remembered } = useRememberedSource(anilistId);
  const rememberedUsable = !!remembered && providers.accepts(remembered.provider);
  const category: Category =
    urlCategory === 'sub' || urlCategory === 'dub'
      ? urlCategory
      : rememberedUsable
      ? remembered.category
      : settings.prefer_dub
      ? 'dub'
      : 'sub';

  // Provider keys picked in the server dialog during this visit, which may be newer than
  // the plugin list this render has.
  const pickedProviders = useRef(new Set<string>());
  const knownProvider = (key: string | null | undefined): string | null =>
    key && key !== AUTO_PROVIDER && (providers.accepts(key) || pickedProviders.current.has(key))
      ? key
      : null;
  const explicitProvider = knownProvider(searchParams.get('prov'));
  // A server its repository paused is not asked first on its own; picking it by hand (`prov`) still works.
  const unpaused = (key: string | null): string | null =>
    key && providers.usable.some((plugin) => plugin.id === key && plugin.paused) ? null : key;
  // `hint` is the server a Continue link last used: a default, never a pick.
  const preferredProvider =
    unpaused(knownProvider(searchParams.get('hint'))) ??
    unpaused(remembered?.category === category ? knownProvider(remembered.provider) : null) ??
    unpaused(knownProvider(settings.preferred_provider));
  const requestedProvider = explicitProvider ?? preferredProvider;
  // "Your files": the episode plays from a file linked to the title, through the proxy.
  const localMedia = useLocalMedia(anilistId);
  const localEpisodes = localMedia.episodes;
  // A downloaded or linked episode plays from its file unless the URL names another server.
  const localChosen = searchParams.get('prov') === LOCAL_PROVIDER;
  const localRequested =
    localChosen ||
    playsFromFile({
      hasLocalFile: localMedia.hasEpisode(episodeNumber),
      explicitProvider,
      rememberedProvider: remembered?.provider,
      preferredProvider: settings.preferred_provider,
    });
  const localQuery = useLocalEpisodeSource(anilistId, episodeNumber, localRequested);
  // While this episode streams, downloads wait.
  useEpisodeSession(anilistId, episodeNumber, localMedia.isPending ? undefined : localRequested);
  // What the URL keeps when only the audio or the episode changes.
  const routeProvider = localChosen ? LOCAL_PROVIDER : explicitProvider;

  const catalogQuery = useAnimeCatalogEpisodes(
    anilistId,
    malId,
    details?.episodes,
    titleRomaji,
    details?.status,
    details?.nextAiringEpisode?.episode,
    { enabled: !!details }
  );
  const catalogEpisodes = catalogQuery.data;

  // /watch/<id>/0 or /9999: say the episode does not exist instead of asking every extension.
  // A number any list has counts (some shows have an episode 0 or 12.5), so a doubtful one
  // waits for the catalogue's list before it is refused.
  const knownEpisodes = useMemo(() => {
    if (!details || localRequested) return null;
    const nextAiring: number | null = details.nextAiringEpisode?.episode ?? null;
    return {
      total: details.episodes ?? null,
      aired: nextAiring && nextAiring > 0 ? nextAiring - 1 : null,
      airing: details.status === 'RELEASING' || !!nextAiring,
      listed: [...(catalogEpisodes ?? []).map((ep) => ep.number), ...localEpisodes],
    };
  }, [details, localRequested, catalogEpisodes, localEpisodes]);
  const notInCatalogue = knownEpisodes !== null && !episodeExists(episodeNumber, knownEpisodes);
  // A whole number above the catalogue's count may be an extra episode an extension lists
  // (episode 13 of a 12-episode entry), so the extensions' lists are read before refusing it.
  const checkExtensionLists =
    notInCatalogue && !catalogQuery.isPending && Number.isInteger(episodeNumber) && episodeNumber >= 1;

  // The all-providers listing is otherwise only fetched for the server dialog. Whatever is
  // already cached (the detail page loads it) is used right away.
  const episodesQuery = useEpisodes(anilistId, malId, titleRomaji, {
    enabled: !!details && (serversOpen || checkExtensionLists),
  });
  const episodesData = episodesQuery.data;

  const episodeMissing = useMemo(() => {
    if (!notInCatalogue || !knownEpisodes) return false;
    const fromExtensions = Object.values(episodesData ?? {}).flatMap((p) =>
      // A site number saved by an older version still counts (it plays through the backend).
      [...(p?.sub ?? []), ...(p?.dub ?? [])].flatMap((ep) => (ep.raw_number != null ? [ep.number, ep.raw_number] : [ep.number]))
    );
    return !episodeExists(episodeNumber, { ...knownEpisodes, listed: [...knownEpisodes.listed, ...fromExtensions] });
  }, [notInCatalogue, knownEpisodes, episodesData, episodeNumber]);
  const episodeCheckPending = catalogQuery.isPending || (checkExtensionLists && episodesQuery.isPending);

  const sourcesQuery = useEpisodeSources({
    anilistId,
    malId,
    episodeNumber,
    category,
    titleRomaji,
    provider: requestedProvider,
    // A provider from settings is a preference: if it has nothing, every provider is asked.
    fallbackToAny: explicitProvider === null && preferredProvider !== null,
    // Which provider to ask is not known before the plugin list is, and with no usable
    // plugin there is nobody to ask.
    // The files are looked up first: a downloaded episode must not wake the extensions.
    enabled:
      !!details &&
      settingsReady &&
      providers.settled &&
      !localMedia.isPending &&
      !noPlugins &&
      !localRequested &&
      !episodeMissing,
  });
  const sources = localRequested ? localQuery.data?.sources : sourcesQuery.data;
  // Which extensions are still being asked, from the backend's progress events. Listening
  // all the time on this screen, so the first events of a lookup are not missed.
  const [lookup, setLookup] = useState<ProgressList>([]);
  const lookingUp = sourcesQuery.isFetching;
  useEffect(() => {
    if (lookingUp) setLookup([]);
  }, [lookingUp, anilistId, episodeNumber, category]);
  useEffect(() => {
    const key = { anilistId, episode: episodeNumber, category };
    const stop = listen<LookupProgress>('sources-progress', (event) => setLookup((list) => applyProgress(list, event.payload, key)));
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [anilistId, episodeNumber, category]);
  const lookupSummary = progressSummary(lookup);
  const lookupLines = [
    lookupSummary.asking.length > 0
      ? lookupSummary.more > 0
        ? t('watch.stillAskingMore', {
            names: lookupSummary.asking.map(providerLabel).join(', '),
            count: lookupSummary.more,
          })
        : t('watch.stillAsking', { names: lookupSummary.asking.map(providerLabel).join(', ') })
      : null,
    lookupSummary.failed > 0 ? t('watch.foundNothing', { count: lookupSummary.failed }) : null,
  ].filter((line): line is string => line !== null);
  // The same lookup as chips, the extensions still being asked first so the cap never hides them.
  const lookupChips: ProviderChip[] = lookup
    .filter(([, state]) => state !== 'found')
    .map(([id, state]): ProviderChip => ({ label: providerLabel(id), state: state === 'asking' ? 'asking' : 'failed' }))
    .sort((a, b) => Number(b.state === 'asking') - Number(a.state === 'asking'));
  const servingProvider = sources?.provider || null;
  // What each server's stream was like when it played in this visit, for the server list.
  const seenStreams = useRef<Record<string, string>>({});
  const servingDescription = servingProvider && !localRequested ? describeStream(sources, category) : null;
  if (servingProvider && servingDescription) seenStreams.current[`${servingProvider}:${category}`] = servingDescription;
  // Whether it came with subtitles (files, or tracks of the stream's own the player found), for
  // the server list's burned-in / soft groups.
  const seenSubtitles = useRef<Record<string, SeenSubtitles>>({});
  const withOwnTracks = useRef(new Set<string>());
  const servingKey = servingProvider && sources && !localRequested ? `${servingProvider}:${category}` : null;
  if (servingKey && sources) {
    seenSubtitles.current[servingKey] = {
      tracks: sources.subtitles.length > 0 || withOwnTracks.current.has(servingKey),
      variant: sources.streams[0]?.subtitle_variant,
    };
  }
  const handleOwnSubtitles = useCallback(
    (has: boolean) => {
      const entry = servingKey ? seenSubtitles.current[servingKey] : undefined;
      if (!has || !servingKey || !entry) return;
      withOwnTracks.current.add(servingKey);
      seenSubtitles.current[servingKey] = { ...entry, tracks: true };
    },
    [servingKey]
  );

  const proxyQuery = useStreamProxyBase();
  // The episode drawer's watched marks and progress bars, from the watch history.
  const watchedEpisodes = useWatchedEpisodes(anilistId).data;
  const progressRows = useEpisodeProgressList(episodesOpen ? anilistId : null).data;


  // The serving provider's own list when it is known, otherwise the catalogue, otherwise
  // the released episode count from AniList.
  const episodes = useMemo<EpisodeItem[]>(() => {
    const listProvider = servingProvider ?? explicitProvider;
    const providerList = listProvider ? episodesData?.[listProvider]?.[category] ?? [] : [];
    let list: EpisodeItem[] = providerList;
    if (list.length === 0) list = catalogEpisodes ?? [];
    if (list.length === 0) {
      const nextAiring: number | null = details?.nextAiringEpisode?.episode ?? null;
      const released = nextAiring && nextAiring > 0 ? nextAiring - 1 : details?.episodes ?? 0;
      list = Array.from({ length: Math.max(0, released) }, (_, index) => ({
        number: index + 1,
        pipe_id: `${anilistId}-${index + 1}`,
        title: null,
        image: null,
        filler: false,
      }));
    }
    if (localRequested) {
      const missing = localEpisodes
        .filter((n) => !list.some((ep) => sameEpisode(ep.number, n)))
        .map((n) => ({ number: n, pipe_id: `local-${n}`, title: null, image: null, filler: false }));
      list = [...list, ...missing];
    }
    return [...list].sort((a, b) => a.number - b.number);
  }, [
    servingProvider,
    explicitProvider,
    episodesData,
    category,
    catalogEpisodes,
    details,
    anilistId,
    localRequested,
    localEpisodes,
  ]);

  // A number saved by an older version (Continue, history) can be the site's own number of a
  // list that is now shown with this season's; read it as the season's, and save under that.
  const listed = useMemo(
    () =>
      withRawNumbers(
        episodes,
        Object.values(episodesData ?? {}).map((p) => (category === 'dub' ? p?.dub : p?.sub) ?? [])
      ),
    [episodes, episodesData, category]
  );
  const seasonTotal = details?.episodes ?? null;
  const shownNumber = useMemo(() => seasonNumber(episodeNumber, listed, seasonTotal), [episodeNumber, listed, seasonTotal]);
  const watchedInSeason = useMemo(
    () => (watchedEpisodes ? seasonNumbers(watchedEpisodes, listed, seasonTotal) : watchedEpisodes),
    [watchedEpisodes, listed, seasonTotal]
  );
  const progressInSeason = useMemo(
    () => progressRows?.map(([n, position, duration]) => [seasonNumber(n, listed, seasonTotal), position, duration] as [number, number, number]),
    [progressRows, listed, seasonTotal]
  );

  const currentEpisode = useMemo(
    () => episodes.find((ep) => sameEpisode(ep.number, shownNumber)) ?? null,
    [episodes, shownNumber]
  );
  const episodeTitle = currentEpisode?.title?.trim() || null;

  // Playlist queue from the Library. It only applies while the episode on screen is part of it.
  const customQueue = usePlayerStore((s) => s.customQueue);
  const customQueueIndex = usePlayerStore((s) => s.customQueueIndex);
  const activePlaylistName = usePlayerStore((s) => s.activePlaylistName);
  const queuePosition = useMemo(
    () => findQueuePosition(customQueue, customQueueIndex, anilistId, episodeNumber),
    [customQueue, customQueueIndex, anilistId, episodeNumber]
  );
  const inPlaylist = queuePosition !== -1;

  useEffect(() => {
    if (customQueue.length === 0) return;
    const store = usePlayerStore.getState();
    if (queuePosition === -1) store.clearCustomQueue();
    else if (queuePosition !== customQueueIndex) store.jumpToCustomQueueIndex(queuePosition);
  }, [customQueue, customQueueIndex, queuePosition]);

  // Leaving the player ends the playlist. The hash check keeps React's development-only
  // remount from doing the same.
  useEffect(
    () => () => {
      if (!window.location.hash.startsWith('#/watch/')) usePlayerStore.getState().clearCustomQueue();
    },
    []
  );

  // Episodes queued in the drawer, for this anime only.
  const [drawerQueue, setDrawerQueue] = useState<{ animeId: number; episodes: number[] }>({
    animeId: anilistId,
    episodes: [],
  });
  const queuedEpisodes = drawerQueue.animeId === anilistId ? drawerQueue.episodes : NO_EPISODES;
  const pendingQueue = useMemo(
    () => queuedEpisodes.filter((n) => !sameEpisode(n, episodeNumber)),
    [queuedEpisodes, episodeNumber]
  );

  const animeTitle: string =
    details?.title?.english ||
    details?.title?.userPreferred ||
    details?.title?.romaji ||
    (inPlaylist ? customQueue[queuePosition].series_title : '');

  const previousTarget = useMemo<EpisodeTarget | null>(() => {
    if (inPlaylist) return queuePosition > 0 ? queueTarget(customQueue[queuePosition - 1]) : null;
    const before = episodes.filter((ep) => ep.number < shownNumber - 0.001); // i18n-ignore
    const ep = before[before.length - 1];
    return ep ? { anilistId, episode: ep.number, category: null, label: t('common.episodeNumber', { number: ep.number }) } : null;
  }, [inPlaylist, queuePosition, customQueue, episodes, shownNumber, anilistId]);

  const nextTarget = useMemo<EpisodeTarget | null>(() => {
    if (inPlaylist) {
      return queuePosition < customQueue.length - 1 ? queueTarget(customQueue[queuePosition + 1]) : null;
    }
    if (pendingQueue.length > 0) {
      const episode = pendingQueue[0];
      return { anilistId, episode, category: null, label: t('watch.queuedEpisode', { number: episode }), queued: true };
    }
    const ep = episodes.find((candidate) => candidate.number > shownNumber + 0.001);
    return ep ? { anilistId, episode: ep.number, category: null, label: t('common.episodeNumber', { number: ep.number }) } : null;
  }, [inPlaylist, queuePosition, customQueue, pendingQueue, episodes, shownNumber, anilistId]);

  // Set when an episode ended and the next one was started for the user: that one plays
  // even if "autoplay on open" is off.
  const continuingRef = useRef(false);

  // Moving around inside the player replaces the history entry, so Back leaves the player.
  const goTo = useCallback(
    (target: EpisodeTarget, continuing: boolean = false) => {
      continuingRef.current = continuing;
      if (target.queued) {
        setDrawerQueue((prev) => ({
          animeId: target.anilistId,
          episodes: (prev.animeId === target.anilistId ? prev.episodes : []).filter(
            (n) => !sameEpisode(n, target.episode)
          ),
        }));
      }
      const provider = target.anilistId === anilistId ? routeProvider : null;
      // Within the same title the server serving now is the next episode's default (a hint, not a pick).
      const sameAudio = (target.category ?? category) === category;
      const hint = target.anilistId === anilistId && !localRequested && sameAudio ? servingProvider : null;
      hostNavigate(watchPath(target.anilistId, target.episode, target.category ?? category, provider, hint ?? 'auto'));
    },
    [anilistId, category, routeProvider, servingProvider, localRequested, hostNavigate]
  );

  // In the corner the tab is another page: Back there only ends playback.
  const handleBack = useCallback(() => {
    if (corner) closeSession();
    else if (canBack(useTabsStore.getState().state)) goBack();
    else navigate(`/detail/${anilistId}`, { replace: true });
  }, [anilistId, navigate, corner, closeSession]);

  // Esc with nothing left to close: the anime's page (the same unmount as Back, so the resume point is saved).
  const handleLeave = useCallback(() => {
    if (corner) closeSession();
    // Back to the anime's page when it is the entry before, so it is not in the history twice.
    else if (leavesByGoingBack(previousPath(), anilistId)) goBack();
    else navigate(`/detail/${anilistId}`, { replace: true });
  }, [anilistId, navigate, corner, closeSession]);

  const setRouteChoice = useCallback(
    (nextCategory: Category, provider: string) => {
      setSearchParams(
        (prev) => {
          const params = new URLSearchParams(prev);
          params.set('cat', nextCategory);
          params.set('prov', provider);
          return params;
        }
      );
    },
    [setSearchParams]
  );

  const handleToggleCategory = useCallback(
    (nextCategory: Category) => {
      if (nextCategory !== category) setRouteChoice(nextCategory, routeProvider ?? AUTO_PROVIDER);
    },
    [category, routeProvider, setRouteChoice]
  );

  const handleSelectServer = useCallback(
    (provider: string, nextCategory: Category) => {
      pickedProviders.current.add(provider);
      setRouteChoice(nextCategory, provider);
    },
    [setRouteChoice]
  );

  const { refetch: refetchSources } = sourcesQuery;
  const { refetch: refetchLocal } = localQuery;
  const handleReload = useCallback(() => {
    if (localRequested) refetchLocal();
    else refetchSources();
  }, [localRequested, refetchLocal, refetchSources]);
  // A site that wants the user to pass its check is offered for verification next to Retry;
  // the lookup is repeated by itself once the site answers.
  const verification = useSiteVerification({
    enabled: sourcesQuery.isError && !sourcesQuery.isFetching,
    attempt: sourcesQuery.errorUpdatedAt,
    provider: explicitProvider,
    onVerified: handleReload,
  });
  const handleTryOtherServers =
    explicitProvider && !localRequested ? () => setRouteChoice(category, AUTO_PROVIDER) : undefined;
  const streamInstead = !noPlugins ? () => setRouteChoice(category, AUTO_PROVIDER) : undefined;
  const localFile = localQuery.data?.file_path ?? null;
  const externalPlayerName = settings.external_player === 'vlc' ? 'VLC' : 'mpv';
  const openLocalExternally = useCallback(() => {
    if (!localFile) return;
    invoke('open_file_in_player', {
      filePath: localFile,
      player: settings.external_player === 'vlc' ? 'vlc' : 'mpv',
    })
      .then(() => notify({ text: t('watch.openedIn', { player: externalPlayerName }) }))
      .catch((err) =>
        notify({ text: t('watch.couldNotOpenExternal', { message: errorMessage(err) }), tone: 'error' })
      );
  }, [localFile, settings.external_player, externalPlayerName, notify]);
  const localErrorActions: PlayerStatusAction[] = localRequested
    ? [
        ...(localFile && !flatpak ? [{ label: t('watch.openIn', { player: externalPlayerName }), onClick: openLocalExternally }] : []),
        ...(streamInstead ? [{ label: t('watch.streamInstead'), onClick: streamInstead }] : []),
      ]
    : [];
  const openServers = useCallback(() => setServersOpen(true), []);
  const openEpisodes = useCallback(() => setEpisodesOpen(true), []);

  const autoPlayNext = usePlayerStore((s) => s.autoPlayNext);
  const stillWatchingAfter = usePlayerStore((s) => s.stillWatchingAfter);
  const storedSkipModes = usePlayerStore((s) => s.skipModes);
  const fallbackMap = usePlayerStore((s) => s.fallbackSeconds);
  const skipModes = useMemo(
    () => resolveSkipModes(storedSkipModes, { intro: settings.skip_intro, outro: settings.skip_outro }),
    [storedSkipModes, settings.skip_intro, settings.skip_outro]
  );
  const sleepEpisode = usePlayerStore((s) => s.sleepTimer?.kind === 'episode');
  // Meme mode Medium and up: the episode auto-play moves on to gets "EPISODE CLEAR / To be continued" on its loading screen,
  // since the end screen of the one that ended never shows.
  const [clearedKey, setClearedKey] = useState<string | null>(null);
  const cleared = fun && clearedKey === `${anilistId}:${episodeNumber}`;

  // "Still watching?": episodes that went on by themselves since the last key, mouse or touch input.
  const autoAdvances = useRef(0);
  const [asking, setAsking] = useState<EpisodeTarget | null>(null);
  // Another way to a new episode (a media key, the list) leaves no question behind.
  useEffect(() => setAsking(null), [anilistId, episodeNumber]);
  useEffect(() => {
    const reset = () => {
      autoAdvances.current = 0;
    };
    const events = ['keydown', 'pointerdown', 'pointermove', 'wheel'] as const;
    events.forEach((name) => window.addEventListener(name, reset, { passive: true }));
    return () => events.forEach((name) => window.removeEventListener(name, reset));
  }, []);

  const startNext = (target: EpisodeTarget) => {
    setClearedKey(`${target.anilistId}:${target.episode}`);
    goTo(target, true);
  };
  /** The episode is over (or its end card ran out). True when it stopped to ask "Still watching?". */
  const handleEnded = (): boolean => {
    // "Stop after this episode": it ends here, and the timer is spent.
    if (sleepEpisode) {
      usePlayerStore.getState().setSleepTimer(null);
      notify({ text: t('playerEnd.sleepStopped') });
      return false;
    }
    // Queued episodes always continue; otherwise the auto-play-next preference decides.
    // At the last episode there is no target and nothing happens.
    if (!nextTarget || !(nextTarget.queued || autoPlayNext)) return false;
    if (!nextTarget.queued && askStillWatching(autoAdvances.current, stillWatchingAfter)) {
      setAsking(nextTarget);
      return true;
    }
    autoAdvances.current = afterAutoAdvance(autoAdvances.current, !!nextTarget.queued);
    startNext(nextTarget);
    return false;
  };

  // Look-ahead: while the ending plays the next episode's streams are asked for, with the key and
  // function the next screen reads them with, so Play now starts the video instead of a loading
  // screen. Once per episode and audio; not for a title other than this one (a playlist), a local
  // file or a screen with no extension to ask.
  const queryClient = useQueryClient();
  const lookedAhead = useRef(new Set<string>());
  const lookAhead = () => {
    const target = nextTarget;
    if (!target || target.anilistId !== anilistId || !details || !settingsReady || !providers.settled || noPlugins) return;
    if (routeProvider === LOCAL_PROVIDER) return;
    const nextCategory = target.category ?? category;
    const marker = `${anilistId}:${target.episode}:${nextCategory}`;
    if (lookedAhead.current.has(marker)) return;
    if (
      playsFromFile({
        hasLocalFile: localMedia.hasEpisode(target.episode),
        explicitProvider,
        rememberedProvider: remembered?.provider,
        preferredProvider: settings.preferred_provider,
      })
    ) {
      return;
    }
    lookedAhead.current.add(marker);
    // What the next screen will ask: the server serving now becomes its hint (as in `goTo`).
    const hint = !localRequested && nextCategory === category ? servingProvider : null;
    const preferred =
      unpaused(knownProvider(hint)) ??
      unpaused(remembered?.category === nextCategory ? knownProvider(remembered.provider) : null) ??
      unpaused(knownProvider(settings.preferred_provider));
    const provider = explicitProvider ?? preferred;
    queryClient
      .prefetchQuery(
        episodeSourcesQuery({
          anilistId,
          malId,
          episodeNumber: target.episode,
          category: nextCategory,
          titleRomaji,
          provider,
          fallbackToAny: explicitProvider === null && preferred !== null,
        })
      )
      .catch(() => lookedAhead.current.delete(marker));
  };

  // "Try all servers again" in the server list: every server but the one playing, sites cooling
  // down included, under the language preferences. A server that answers takes over through the
  // same route change as a pick, so the player starts again at the saved place.
  const [retryState, setRetryState] = useState<{ key: string; running: boolean; result: string | null } | null>(null);
  const retryKey = `${anilistId}:${episodeNumber}:${category}`;
  // Where the player is now; an answer for another place (closed, other route or server) is dropped.
  const place = (open: boolean): RetryPlace => ({ open, route: `${pathname}?${search}#${category}`, serving: servingProvider });
  const placeNow = useRef(place(true));
  placeNow.current = place(placeNow.current.open);
  useEffect(() => {
    placeNow.current = { ...placeNow.current, open: true };
    return () => {
      placeNow.current = { ...placeNow.current, open: false };
    };
  }, []);
  const retry = retryState?.key === retryKey ? retryState : null;
  const retryBusy = !!retry?.running || sourcesQuery.isFetching;
  const retryAll = () => {
    if (retryBusy) return;
    const key = retryKey;
    const started = placeNow.current;
    setRetryState({ key, running: true, result: null });
    setLookup([]);
    invoke<SourcesResult>('get_episode_sources', {
      anilistId,
      malId,
      episodeNumber,
      category,
      titleRomaji,
      provider: null,
      retryAll: true,
      exclude: servingProvider && !localRequested ? [servingProvider] : [],
    })
      .then((found) => {
        const provider = found.provider;
        if (!placeNow.current.open) return;
        if (!retryStillWanted(started, placeNow.current)) {
          setRetryState(null);
          return;
        }
        if (!provider || found.streams.length === 0) {
          setRetryState({ key, running: false, result: t('serverSelectDialog.retryNone') });
          return;
        }
        // The answer is the entry the new route reads, so the server is not asked twice.
        const request = { anilistId, malId, episodeNumber, category, titleRomaji, provider, fallbackToAny: false };
        queryClient.setQueryData(episodeSourcesQuery(request).queryKey, found);
        pickedProviders.current.add(provider);
        setRouteChoice(category, provider);
        setRetryState({ key, running: false, result: t('serverSelectDialog.retryNew', { name: providerLabel(provider) }) });
      })
      .catch(() => {
        if (!placeNow.current.open) return;
        setRetryState(retryStillWanted(started, placeNow.current) ? { key, running: false, result: t('serverSelectDialog.retryNone') } : null);
      });
  };
  const retryStatus = retry?.running ? [t('serverSelectDialog.askingEveryProvider'), ...lookupLines].join(' ') : retry?.result ?? null;

  // What the end card offers: the next episode, or at a finale (not an airing show) the sequel's first.
  const [sequel, setSequel] = useState<Sequel | null>(null);
  const finale = !nextTarget && !!details && details.status !== 'RELEASING' && !details.nextAiringEpisode && isFinaleEpisode(episodeNumber, details.episodes);
  const upNext = ((): UpNextInfo | null => {
    if (nextTarget) {
      const episode = nextTarget.anilistId === anilistId ? episodes.find((ep) => sameEpisode(ep.number, nextTarget.episode)) : null;
      const title = episode?.title?.trim();
      return {
        kind: 'episode',
        label: nextTarget.label,
        title: title && !/^episode\s+[\d.]+$/i.test(title) ? title : null,
        image: episode?.image ?? null,
        auto: nextTarget.queued === true || autoPlayNext,
        play: () => startNext(nextTarget),
      };
    }
    if (finale && sequel && sequel.from === anilistId) {
      return {
        kind: 'sequel',
        label: sequel.title,
        title: t('playerEnd.sequelFirst'),
        image: sequel.cover,
        auto: false,
        play: () => {
          continuingRef.current = true;
          hostNavigate(watchPath(sequel.id, 1, category, null, 'auto'));
        },
      };
    }
    return null;
  })();

  const previousStep: EpisodeStep | null = previousTarget && {
    label: t('watch.previousStep', { label: previousTarget.label }),
    onClick: () => goTo(previousTarget),
  };
  const nextStep: EpisodeStep | null = nextTarget && {
    label: t('watch.nextStep', { label: nextTarget.label }),
    onClick: () => goTo(nextTarget),
  };

  const shownProvider = servingProvider ?? (sourcesQuery.isFetching ? explicitProvider : null);
  const metaLine = [
    t('common.episodeNumber', { number: episodeNumber }),
    localRequested
      ? null
      : sources?.language
      ? sourceLabel(sources.language, category)
      : category === 'dub'
      ? t('common.dub')
      : t('common.sub'),
    localRequested ? localProviderLabel() : shownProvider ? providerLabel(shownProvider) : null,
    inPlaylist
      ? t('watch.playlistPosition', {
          name: activePlaylistName ?? t('watch.playlist'),
          position: queuePosition + 1,
          total: customQueue.length,
        })
      : null,
  ]
    .filter(Boolean)
    .join(' · ');

  const sourceErrorActions: PlayerStatusAction[] = [
    ...verification.sites.map((site) => ({
      label: high ? high.memeText('verify', t('watch.verifySite', { site: site.label })) : t('watch.verifySite', { site: site.label }),
      onClick: () => verification.verify(site.site),
      primary: true,
    })),
    { label: t(medium ? 'fun.retry' : 'common.retry'), onClick: handleReload, primary: verification.sites.length === 0 },
    { label: t('watch.changeServer'), onClick: openServers },
    ...(handleTryOtherServers ? [{ label: t('watch.tryOtherServers'), onClick: handleTryOtherServers }] : []),
  ];

  let status: React.ReactNode = null;
  let playable = false;
  // A screen that is not loading and not playing is an error: downloads stop waiting until a retry.
  let loading = false;
  if (!details && detailsQuery.isError) {
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.animeLoadFailed')}
        detail={errorMessage(detailsQuery.error)}
        actions={[{ label: t('common.retry'), onClick: () => detailsQuery.refetch(), primary: true }]}
      />
    );
  } else if (!details || !settingsReady || !providers.settled || (episodeMissing && episodeCheckPending)) {
    loading = true;
    status = <PlayerStatus kind="loading" cleared={cleared} title={t('common.loading')} medium={t('fun.poweringUp')} />;
  } else if (episodeMissing) {
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.episodeNotFound')}
        detail={t('watch.episodeNotFoundDetail')}
        actions={[{ label: t('router.openAnime'), onClick: () => navigate(`/detail/${anilistId}`, { replace: true }), primary: true }]}
      />
    );
  } else if (localRequested && localQuery.isPending) {
    loading = true;
    status = <PlayerStatus kind="loading" cleared={cleared} title={t('watch.openingLocalFile', { number: episodeNumber })} />;
  } else if (localRequested && localQuery.isError) {
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.localFileFailed', { number: episodeNumber })}
        detail={errorMessage(localQuery.error)}
        actions={[
          { label: t('common.retry'), onClick: handleReload, primary: true },
          ...(streamInstead ? [{ label: t('watch.streamInstead'), onClick: streamInstead }] : []),
          { label: t('common.back'), onClick: handleBack },
        ]}
      />
    );
  } else if (localRequested && !localQuery.data) {
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.notInFiles', { number: episodeNumber })}
        detail={t('watch.notInFilesDetail')}
        actions={[
          ...(streamInstead ? [{ label: t('watch.streamInstead'), onClick: streamInstead, primary: true }] : []),
          { label: t('common.back'), onClick: handleBack, primary: !streamInstead },
        ]}
      />
    );
  } else if (noPlugins && !sources) {
    // A stream that is already playing is left alone if the plugins go away under it.
    status = (
      <PlayerStatus
        kind="setup"
        title={noPluginsTitle(providers.installed)}
        meme={providers.installed === 0 ? 'noPlugins' : undefined}
        detail={t('watch.noPluginsEpisode', { detail: noPluginsDetail(providers.installed), number: episodeNumber })}
        actions={[
          { label: t('watch.openPluginSettings'), onClick: () => navigate(PLUGIN_SETTINGS_PATH), primary: true },
          { label: t('common.back'), onClick: handleBack },
        ]}
      />
    );
  } else if (!localRequested && (sourcesQuery.isFetching || sourcesQuery.isPending)) {
    loading = true;
    status = (
      <PlayerStatus
        kind="loading" cleared={cleared}
        title={t('watch.findingStream', { number: episodeNumber })}
        medium={t('fun.findingStream', { number: episodeNumber })}
        meme="finding"
        detail={
          sourcesQuery.fetchStatus === 'paused'
            ? t('watch.waitingForNetwork')
            : requestedProvider
            ? t('watch.askingProvider', { provider: providerLabel(requestedProvider) })
            : t('watch.askingProviders')
        }
        progress={lookupLines}
        chips={lookupChips}
      />
    );
  } else if (!localRequested && sourcesQuery.isError) {
    // The reason in plain words; the list per server only under Details. A reason with that
    // list comes in the interface language already, and its English list must not decide the
    // error code (a "timed out" there would swap the whole message for a network one).
    const failure = splitPlayFailure(rawErrorMessage(sourcesQuery.error, t('watch.noStreamFallback')));
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.noStreamFound', { number: episodeNumber })}
        medium={t('fun.noStreamFound', { number: episodeNumber })}
        meme="noStream"
        detail={failure.details ? failure.reason : localizeError(failure.reason)}
        moreDetail={failure.details}
        chips={lookupChips}
        actions={sourceErrorActions}
      />
    );
  } else if (!sources || sources.streams.length === 0) {
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.noStreamFound', { number: episodeNumber })}
        medium={t('fun.noStreamFound', { number: episodeNumber })}
        meme="noStream"
        detail={t('watch.noStreamInAnswer')}
        actions={sourceErrorActions}
      />
    );
  } else if (proxyQuery.isPending) {
    loading = true;
    status = <PlayerStatus kind="loading" cleared={cleared} title={t('watch.preparingPlayback')} />;
  } else if (!proxyQuery.data) {
    status = (
      <PlayerStatus
        kind="error"
        title={t('watch.proxyUnavailable')}
        detail={errorMessage(proxyQuery.error, t('watch.proxyNoAddress'))}
        actions={[{ label: t('common.retry'), onClick: () => proxyQuery.refetch(), primary: true }]}
      />
    );
  } else {
    playable = true;
  }
  useStreamIdle(!playable && !loading);
  // Once the episode plays (or another one is opened) a later loading screen is no end card.
  useEffect(() => {
    if (playable) setClearedKey(null);
  }, [playable, anilistId, episodeNumber]);

  return (
    <div
      ref={setContainer}
      className={playerContainerClass({ mpvPlaying: useMpv && playable, mini: !!miniPlayer, fullscreen: isFullscreen })}
    >
      {playable && sources && proxyQuery.data ? (
        <VideoPlayer
          key={`${anilistId}:${episodeNumber}:${category}:${
            localRequested ? LOCAL_PROVIDER : requestedProvider ?? AUTO_PROVIDER
          }:${localRequested ? localQuery.dataUpdatedAt : sourcesQuery.dataUpdatedAt}:${useMpv ? 'mpv' : 'web'}`}
          anilistId={anilistId}
          malId={malId}
          animeTitle={animeTitle || `Anime ${anilistId}` /* i18n-ignore: stored as the series title in history */}
          animeCover={animeCover}
          episodeNumber={shownNumber}
          askedEpisodeNumber={episodeNumber}
          episodeTitle={episodeTitle}
          category={category}
          metaLine={metaLine}
          sources={sources}
          provider={localRequested ? LOCAL_PROVIDER : servingProvider ?? requestedProvider ?? AUTO_PROVIDER}
          providerName={
            localRequested ? localProviderLabel() : servingProvider ? providerLabel(servingProvider) : null
          }
          proxyBase={proxyQuery.data}
          loadKey={localRequested ? localQuery.dataUpdatedAt : sourcesQuery.dataUpdatedAt}
          autoplay={settings.autoplay || continuingRef.current}
          skipModes={skipModes}
          fallbackSeconds={fallbackSecondsFor(fallbackMap, anilistId)}
          externalPlayer={settings.external_player === 'vlc' ? 'vlc' : 'mpv'}
          corner={corner}
          onPlayback={link.report}
          onOwnSubtitles={handleOwnSubtitles}
          engineKind={useMpv ? 'mpv' : 'web'}
          onEngineFail={handleMpvFail}
          // Waits for the desktop status, so the Flatpak never tries to start mpv or VLC.
          openExternally={settings.player_engine === 'external' && desktopStatus.isSuccess && !flatpak}
          previous={previousStep}
          next={nextStep}
          queuedCount={pendingQueue.length}
          onEnded={handleEnded}
          upNext={upNext}
          onLookAhead={lookAhead}
          onBack={handleBack}
          onLeave={handleLeave}
          onOpenEpisodes={openEpisodes}
          onOpenServers={openServers}
          onReload={handleReload}
          onTryOtherServers={handleTryOtherServers}
          extraErrorActions={localErrorActions}
          onToggleCategory={handleToggleCategory}
          isFullscreen={isFullscreen}
          onToggleFullscreen={toggleFullscreen}
          overlayOpen={serversOpen || episodesOpen}
          container={container}
          notify={notify}
        />
      ) : (
        <>
          {!corner && (
            <PlayerTopBar
              title={animeTitle || (detailsQuery.isError ? t('watch.anime') : t('common.loading'))}
              meta={metaLine}
              onBack={handleBack}
              onOpenAnime={handleLeave}
            />
          )}
          {status}
        </>
      )}

      <PlayerFeedback ref={feedbackRef} />

      {!nextTarget && finale && playable && details && (
        <SequelProbe key={anilistId} anilistId={anilistId} details={details} onFound={setSequel} />
      )}

      <StillWatchingDialog
        // In the corner the episode stops at its end and the question waits for Expand: a dialog
        // inside the inert corner could be neither seen nor answered, and would hold the app's keys.
        isOpen={asking !== null && !corner}
        label={asking?.label ?? ''}
        onContinue={() => {
          const target = asking;
          autoAdvances.current = 0;
          setAsking(null);
          if (target) startNext(target);
        }}
        onStop={() => setAsking(null)}
        container={container}
      />

      <PlayerPlaylistDrawer
        isOpen={episodesOpen && !corner}
        onClose={() => setEpisodesOpen(false)}
        episodes={episodes}
        watchedEpisodes={watchedInSeason}
        progressRows={progressInSeason}
        currentEpisodeNumber={shownNumber}
        onSelectEpisode={(episode) =>
          goTo({ anilistId, episode, category: null, label: t('common.episodeNumber', { number: episode }) })
        }
        queuedEpisodes={queuedEpisodes}
        onToggleQueueEpisode={(episode) =>
          setDrawerQueue((prev) => {
            const current = prev.animeId === anilistId ? prev.episodes : [];
            return {
              animeId: anilistId,
              episodes: current.some((n) => sameEpisode(n, episode))
                ? current.filter((n) => !sameEpisode(n, episode))
                : [...current, episode],
            };
          })
        }
        onPlayQueue={() => {
          if (pendingQueue.length > 0) {
            goTo({
              anilistId,
              episode: pendingQueue[0],
              category: null,
              label: t('common.episodeNumber', { number: pendingQueue[0] }),
              queued: true,
            });
          }
        }}
        onClearQueue={() => setDrawerQueue({ animeId: anilistId, episodes: [] })}
        container={container}
      />

      <ServerSelectDialog
        isOpen={serversOpen && !corner}
        onClose={() => setServersOpen(false)}
        anilistId={anilistId}
        animeTitle={animeTitle}
        episode={
          currentEpisode ?? {
            number: episodeNumber,
            pipe_id: `${anilistId}-${episodeNumber}`,
            title: null,
            image: null,
            filler: false,
          }
        }
        episodesData={episodesData}
        isLoading={episodesQuery.isFetching && !episodesData}
        errorMessage={episodesQuery.isError && !episodesData ? errorMessage(episodesQuery.error) : null}
        initialCategory={category}
        activeProvider={servingProvider}
        streamFacts={seenStreams.current}
        seenSubtitles={seenSubtitles.current}
        retry={noPlugins ? undefined : { onRetry: retryAll, busy: retryBusy, status: retryStatus }}
        onSelectServer={handleSelectServer}
        container={container}
      />
    </div>
  );
});
