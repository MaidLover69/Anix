import React, { useEffect, useState } from 'react';
import type { RefObject } from 'react';
import { X } from 'lucide-react';
import { fetchMpvStats } from '../../hooks/useEmbeddedMpv';
import { statRows } from '../../lib/playerStats';
import type { StatId, StatsInput } from '../../lib/playerStats';
import { t } from '../../i18n';
import type { TKey } from '../../i18n';

const LABELS: Record<StatId, TKey> = {
  engine: 'playerPicture.statsEngine',
  server: 'playerPicture.statsServer',
  size: 'playerPicture.statsSize',
  codec: 'playerPicture.statsCodec',
  fps: 'playerPicture.statsFps',
  bitrate: 'playerPicture.statsBitrate',
  audio: 'playerPicture.statsAudio',
  buffer: 'playerPicture.statsBuffer',
  dropped: 'playerPicture.statsDropped',
  hwdec: 'playerPicture.statsHwdec',
};

const REFRESH_MS = 1000;

interface StatsOverlayProps {
  engine: 'mpv' | 'web';
  videoRef: RefObject<HTMLVideoElement>;
  /** The extension / server that serves the stream. */
  server: string | null;
  /** The picked HLS level's declared bits per second (web), when known. */
  levelBitrate?: number;
  onClose: () => void;
}

/** What the web player's `<video>` knows (it has no codec or frame-rate readout). */
function webStats(video: HTMLVideoElement, base: StatsInput, bitrate: number | undefined): StatsInput {
  let cacheSeconds: number | null = null;
  for (let i = 0; i < video.buffered.length; i++) {
    if (video.buffered.start(i) <= video.currentTime && video.buffered.end(i) >= video.currentTime) {
      cacheSeconds = video.buffered.end(i) - video.currentTime;
    }
  }
  return {
    ...base,
    width: video.videoWidth,
    height: video.videoHeight,
    videoBitrate: bitrate,
    cacheSeconds,
    dropped: video.getVideoPlaybackQuality?.().droppedVideoFrames ?? null,
  };
}

/** "Stats for nerds": a small read-out that refreshes every second while it is open. */
export const StatsOverlay: React.FC<StatsOverlayProps> = ({ engine, videoRef, server, levelBitrate, onClose }) => {
  const [rows, setRows] = useState<{ id: StatId; value: string }[]>([]);

  useEffect(() => {
    let alive = true;
    const base: StatsInput = { engine, server };
    const refresh = async () => {
      const video = videoRef.current;
      if (!video) return;
      try {
        if (engine === 'web') return alive && setRows(statRows(webStats(video, base, levelBitrate)));
        const s = await fetchMpvStats();
        if (!alive) return;
        setRows(
          statRows({
            ...base,
            width: s.width,
            height: s.height,
            videoCodec: s.video_codec,
            fps: s.fps,
            videoBitrate: s.video_bitrate,
            audioCodec: s.audio_codec,
            audioBitrate: s.audio_bitrate,
            cacheSeconds: s.cache_seconds,
            dropped: s.dropped_frames,
            hwdec: s.hwdec,
          })
        );
      } catch {
        if (alive) setRows(statRows(base));
      }
    };
    void refresh();
    const timer = window.setInterval(refresh, REFRESH_MS);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [engine, videoRef, server, levelBitrate]);

  const show = (row: { id: StatId; value: string }) =>
    row.id === 'engine' ? t(row.value === 'mpv' ? 'playerPicture.statsEngineMpv' : 'playerPicture.statsEngineWeb') : row.id === 'buffer' ? `${row.value} s` : row.value;

  return (
    <div
      role="region"
      aria-label={t('playerPicture.statsTitle')}
      // The player root is left to right; the text in this card follows the page.
      dir={document.documentElement.dir || 'ltr'}
      className="absolute left-4 top-20 z-30 max-w-[min(22rem,80%)] rounded-md bg-black/80 px-3 py-2 text-xs text-white [text-shadow:none]"
    >
      <div className="mb-1 flex items-center justify-between gap-3">
        <p className="font-medium">{t('playerPicture.statsTitle')}</p>
        <button
          type="button"
          onClick={onClose}
          aria-label={t('playerPicture.statsClose')}
          className="cursor-pointer rounded-sm p-0.5 text-white/80 transition-colors hover:text-white"
        >
          <X aria-hidden="true" className="h-3.5 w-3.5" />
        </button>
      </div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 tabular-nums">
        {rows.map((row) => (
          <React.Fragment key={row.id}>
            <dt className="text-white/70">{t(LABELS[row.id])}</dt>
            <dd className="min-w-0 break-words">{show(row)}</dd>
          </React.Fragment>
        ))}
      </dl>
    </div>
  );
};
