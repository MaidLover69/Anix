/**
 * Download ahead and delete after watching, while Anix is open. The player reports whether the
 * episode it streams is entirely loaded; until it is, every download waits (the backend pauses
 * them). Nothing here runs on a timer once the app is idle.
 */
import { useCallback, useEffect, useRef } from 'react';
import type { RefObject } from 'react';
import type { QueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { create } from 'zustand';
import { dueDeletions, episodesAhead, holdsDownloads, isEntirelyLoaded, mayDownloadAhead, watchedDownloads } from '../lib/downloadAhead';
import { WATCHED_FRACTION, hasPlayedEnough, playedStep, releasedEpisodeCount } from './watchProgress';
import { episodeDownloads } from './useDownloads';
import { useUIStore } from '../stores/uiStore';
import type { AppSettings, DownloadRecord, HistoryEntry } from '../types';
import { t } from '../i18n';

const MARKS_KEY = 'anix.deleteWatched';
/** After start, so it does not slow the start down. */
const START_DELAY_MS = 20_000;
/** A language change re-mounts the player at once; a delete waits past that. */
const SWEEP_DELAY_MS = 2000;
const TICK_MS = 500;
/** shortcut: the start check looks at this many recently watched series; raise it if users follow more at once. */
const START_SERIES = 10;

/** Whether downloads are waiting for the player (the Downloads page says so). */
export const useStreamHold = create<{ loading: boolean }>(() => ({ loading: false }));

interface Episode {
  anilistId: number;
  episodeNumber: number;
  category: 'sub' | 'dub';
}

let client: QueryClient | null = null;
/** The episode open in the player, as `anilistId:number`. */
let openEpisode: string | null = null;
let openIsLocal = false;
let loaded = false;
/** How many say that nothing is loading: an error screen, a closed external player. */
let idle = 0;
/** The open episode once it has been watched. */
let finished: Episode | null = null;

let sendQueued = false;
/** Sent only on a change, and once per commit, so switching episodes never releases in between. */
function report() {
  if (sendQueued) return;
  sendQueued = true;
  queueMicrotask(() => {
    sendQueued = false;
    const loading = holdsDownloads({ open: openEpisode !== null, local: openIsLocal, loaded, idle });
    if (loading === useStreamHold.getState().loading) return;
    useStreamHold.setState({ loading });
    invoke('set_stream_loading', { loading }).catch(() => undefined);
  });
}

const readMarks = (): { id: string; episode: string }[] => {
  try {
    const marks = JSON.parse(localStorage.getItem(MARKS_KEY) ?? '[]');
    return Array.isArray(marks) ? marks : [];
  } catch {
    return [];
  }
};
const writeMarks = (marks: { id: string; episode: string }[]) => localStorage.setItem(MARKS_KEY, JSON.stringify(marks));

/** Deletes the marked downloads whose episode is not open. A failed delete stays marked. */
async function sweep() {
  if (readMarks().length === 0) return;
  const settings = await invoke<AppSettings>('get_settings');
  if (settings.delete_after_watching !== true) return writeMarks([]);
  for (const id of dueDeletions(readMarks(), openEpisode)) {
    // It may have been opened while an earlier delete ran.
    if (!dueDeletions(readMarks(), openEpisode).includes(id)) continue;
    try {
      await invoke('delete_download', { id, deleteFile: true });
      writeMarks(readMarks().filter((mark) => mark.id !== id));
    } catch (err) {
      console.warn('Delete after watching:', err);
    }
  }
  client?.invalidateQueries({ queryKey: ['allDownloads'] });
  client?.invalidateQueries({ queryKey: ['localMedia'] });
}

/** Queues the episodes after `after`, if the setting is on and the series is in the list. */
async function queueAhead(anilistId: number, after: number, category: 'sub' | 'dub', trigger: 'watching' | 'start') {
  const settings = await invoke<AppSettings>('get_settings');
  const count = settings.download_ahead ?? 0;
  if (count <= 0 || !client) return;
  const { status } = await invoke<{ status: string | null }>('get_list_status', { anilistId });
  if (!mayDownloadAhead(trigger, status)) return;
  const details = await client.fetchQuery<any>({
    queryKey: ['animeDetails', anilistId],
    queryFn: () => invoke('fetch_anime_details', { id: anilistId }),
  });
  const episodes = episodesAhead(
    after,
    count,
    releasedEpisodeCount(details?.status, details?.episodes, details?.nextAiringEpisode?.episode)
  );
  if (episodes.length === 0) return;
  const title = details.title?.english || details.title?.userPreferred || details.title?.romaji || 'Anime'; // i18n-ignore: stored as the series title
  const records = episodeDownloads(
    { anilistId, title, cover: details.coverImage?.extraLarge || details.coverImage?.large || null },
    episodes,
    { provider: settings.preferred_provider || 'auto', category, quality: settings.download_quality || 'best' }
  );
  if ((await invoke<number>('queue_auto_downloads', { records })) > 0) {
    client.invalidateQueries({ queryKey: ['allDownloads'] });
  }
}

const quietly = (work: Promise<unknown>) => void work.catch((err) => console.warn('Download ahead:', err));

/** Once per app run: the low-space notice, and after a while the episodes of what is being watched. */
export function startDownloadAhead(queryClient: QueryClient) {
  if (client) return;
  client = queryClient;
  quietly(
    listen('download-ahead-low-space', () =>
      useUIStore.getState().showToast({
        type: 'info',
        title: t('downloadAhead.lowSpaceTitle'),
        message: t('downloadAhead.lowSpaceMessage'),
      })
    )
  );
  window.setTimeout(() => {
    quietly(sweep());
    quietly(
      (async () => {
        const settings = await invoke<AppSettings>('get_settings');
        if (!((settings.download_ahead ?? 0) > 0)) return;
        const history = await invoke<HistoryEntry[]>('get_watch_history');
        for (const entry of history.slice(0, START_SERIES)) {
          const category = entry.category === 'dub' ? 'dub' : 'sub';
          // One series that cannot be read must not stop the rest.
          await queueAhead(entry.anilist_id, entry.episode_number, category, 'start').catch((err) =>
            console.warn('Download ahead:', err)
          );
        }
      })()
    );
  }, START_DELAY_MS);
}

/**
 * The player session: from the moment an episode is opened its stream comes first. `local` is
 * undefined while it is not yet known whether it plays from a file.
 */
export function useEpisodeSession(anilistId: number, episodeNumber: number, local: boolean | undefined) {
  useEffect(() => {
    openEpisode = `${anilistId}:${episodeNumber}`;
    loaded = false;
    finished = null;
    return () => {
      // Leaving a watched episode: nothing of it is left to load.
      if (finished) quietly(queueAhead(finished.anilistId, finished.episodeNumber, finished.category, 'watching'));
      openEpisode = null;
      report();
      window.setTimeout(() => quietly(sweep()), SWEEP_DELAY_MS);
    };
  }, [anilistId, episodeNumber]);
  useEffect(() => {
    if (local === undefined) return;
    openIsLocal = local;
    report();
  }, [anilistId, episodeNumber, local]);
}

/** While `stopped`, nothing is loading the open episode, so downloads need not wait. */
export function useStreamIdle(stopped: boolean) {
  useEffect(() => {
    if (!stopped) return;
    idle += 1;
    report();
    return () => {
      idle -= 1;
      report();
    };
  }, [stopped]);
}

/** Follows the video: whether it is entirely loaded, and whether it has been watched.
 * Returns what to call when it was watched to the end somewhere else (the external player). */
export function useDownloadAhead(videoRef: RefObject<HTMLVideoElement>, target: Episode & { local: boolean }) {
  const targetRef = useRef(target);
  targetRef.current = target;
  const finishRef = useRef(() => {});

  useEffect(() => {
    let queued = false;
    let watched = false;
    let played = 0;
    let last: number | null = null;
    const queueNext = () => {
      if (queued) return;
      queued = true;
      const { anilistId, episodeNumber, category } = targetRef.current;
      quietly(queueAhead(anilistId, episodeNumber, category, 'watching'));
    };
    const markWatched = () => {
      if (watched) return;
      watched = true;
      const { anilistId, episodeNumber, category, local } = targetRef.current;
      finished = { anilistId, episodeNumber, category };
      quietly(invoke('drop_auto_download', { anilistId, episodeNum: episodeNumber, category }));
      quietly(
        (async () => {
          const settings = await invoke<AppSettings>('get_settings');
          if (settings.delete_after_watching !== true) return;
          const file = local
            ? (await invoke<{ file_path: string } | null>('get_local_episode_source', { anilistId, episodeNumber }))?.file_path
            : null;
          if (local && !file) return;
          const rows = await invoke<DownloadRecord[]>('get_all_downloads');
          const episode = `${anilistId}:${episodeNumber}`;
          const marks = watchedDownloads(rows, { anilistId, episodeNumber, category, localFile: file });
          writeMarks([...readMarks().filter((m) => !marks.includes(m.id)), ...marks.map((id) => ({ id, episode }))]);
        })()
      );
    };
    finishRef.current = () => {
      queueNext();
      markWatched();
    };
    const tick = () => {
      const video = videoRef.current;
      if (!video) return;
      const { local } = targetRef.current;
      const { currentTime, duration } = video;
      if (last !== null && !video.paused && !video.seeking) played += playedStep(last, currentTime);
      last = currentTime;

      loaded = local || video.ended || isEntirelyLoaded(video.buffered, currentTime, duration);
      report();
      if (loaded && (local || video.readyState > 0)) queueNext();

      if (hasPlayedEnough(played, duration) && currentTime / duration >= WATCHED_FRACTION) markWatched();
    };
    const interval = window.setInterval(tick, TICK_MS);
    return () => {
      window.clearInterval(interval);
      // Another server or engine for the same episode loads again.
      loaded = false;
      report();
    };
  }, [videoRef]);

  return useCallback(() => finishRef.current(), []);
}
