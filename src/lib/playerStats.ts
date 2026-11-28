export interface StatsInput {
  engine: 'mpv' | 'web';
  server?: string | null;
  width?: number | null;
  height?: number | null;
  videoCodec?: string | null;
  fps?: number | null;
  videoBitrate?: number | null;
  audioCodec?: string | null;
  audioBitrate?: number | null;
  cacheSeconds?: number | null;
  dropped?: number | null;
  hwdec?: string | null;
}

export type StatId = 'engine' | 'server' | 'size' | 'codec' | 'fps' | 'bitrate' | 'audio' | 'buffer' | 'dropped' | 'hwdec';

export function formatBitrate(bps: number | null | undefined): string | null {
  if (!bps || !Number.isFinite(bps) || bps <= 0) return null;
  return bps >= 1_000_000 ? `${(bps / 1_000_000).toFixed(1)} Mbit/s` : `${Math.round(bps / 1000)} kbit/s`;
}

export function formatSize(width: number | null | undefined, height: number | null | undefined): string | null {
  return width && height && width > 0 && height > 0 ? `${width}×${height}` : null;
}

/** The rows to show; what is not known is left out. */
export function statRows(s: StatsInput): { id: StatId; value: string }[] {
  const audio = [s.audioCodec, formatBitrate(s.audioBitrate)].filter(Boolean).join(' · ');
  const rows: [StatId, string | null | undefined][] = [
    ['engine', s.engine],
    ['server', s.server],
    ['size', formatSize(s.width, s.height)],
    ['codec', s.videoCodec],
    ['fps', s.fps && s.fps > 0 ? s.fps.toFixed(2) : null],
    ['bitrate', formatBitrate(s.videoBitrate)],
    ['audio', audio],
    ['buffer', s.cacheSeconds != null && Number.isFinite(s.cacheSeconds) ? s.cacheSeconds.toFixed(1) : null],
    ['dropped', s.dropped != null ? String(s.dropped) : null],
    ['hwdec', s.hwdec],
  ];
  return rows.filter((row): row is [StatId, string] => !!row[1]).map(([id, value]) => ({ id, value }));
}
