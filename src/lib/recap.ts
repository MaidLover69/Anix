/**
 * The yearly recap's numbers and dates; the same every year. Pure, so `scripts/recap-test.mjs`
 * can check them. All days and hours are local time.
 */

/** One watch event (`get_recap_events`). */
export interface RecapEvent {
  anilist_id: number;
  episode_number: number;
  /** Unix milliseconds. */
  watched_at: number;
  title: string;
  cover: string | null;
  duration_ms: number;
  category: string | null;
}

export interface RecapData {
  events: RecapEvent[];
  first_watched_at: number | null;
}

/** What the recap takes from an AniList list entry. */
export interface RecapListEntry {
  media_id: number;
  genres: string[];
  duration: number | null;
  status: string;
  completed_year: number | null;
}

export interface RecapSeries {
  id: number;
  title: string;
  cover: string | null;
  count: number;
}

export interface Recap {
  episodes: number;
  minutes: number;
  series: number;
  top: RecapSeries[];
  /** Empty without an AniList account. */
  genres: string[];
  /** Series finished that year by the AniList list; null without an account. */
  finished: number | null;
  longestStreak: number;
  busiest: { at: number; count: number } | null;
  latest: { at: number; nightMinutes: number } | null;
  /** Percent of the episodes with a known language that were subbed. */
  subShare: number | null;
  /** Episodes per month, January first. */
  months: number[];
  /** Days with at least one episode. */
  activeDays: number;
  /** Percent of the episodes watched from 22:00 until the night ends. */
  nightShare: number;
  /** Percent of the episodes watched on a Saturday or Sunday. */
  weekendShare: number;
}

/** In the order the recap's lines are listed. */
export const VIEWER_TYPES = ['owl', 'binger', 'weekend', 'loyal', 'explorer', 'steady', 'free'] as const;
export type ViewerType = (typeof VIEWER_TYPES)[number];

/** What kind of viewer the numbers describe: the most telling habit first. */
export function viewerType(r: Recap): ViewerType {
  if (r.top[0] && r.top[0].count / r.episodes >= 0.6) return 'loyal';
  if (r.nightShare >= 40) return 'owl';
  if (r.weekendShare >= 65) return 'weekend';
  if (r.episodes / r.activeDays >= 5) return 'binger';
  if (r.series >= 8 && r.episodes / r.series <= 4) return 'explorer';
  if (r.longestStreak >= 10) return 'steady';
  return 'free';
}

/** Fewer watched episodes than this and there is no recap to show. */
export const MIN_EPISODES = 5;
const FALLBACK_EPISODE_MINUTES = 24;
/** A night runs until this hour. */
const NIGHT_END_HOUR = 5;
/** Late evening, in minutes since the night's end: 22:00. */
const LATE_MINUTES = (22 - NIGHT_END_HOUR) * 60;
/** Two events of one episode this close are one watch (the day in the database is UTC). */
const SAME_WATCH_MS = 6 * 60 * 60 * 1000;

/** The year the recap is offered for (20 December to 15 January), or null outside those weeks. */
export function recapWindowYear(now: Date): number | null {
  if (now.getMonth() === 11 && now.getDate() >= 20) return now.getFullYear();
  if (now.getMonth() === 0 && now.getDate() <= 15) return now.getFullYear() - 1;
  return null;
}

/** The year `/recap` is about: the running one in December, else the one that ended. */
export function recapYear(now: Date): number {
  return now.getMonth() === 11 ? now.getFullYear() : now.getFullYear() - 1;
}

/** Start of the year and start of the next one, in milliseconds. */
export function yearRange(year: number): [number, number] {
  return [new Date(year, 0, 1).getTime(), new Date(year + 1, 0, 1).getTime()];
}

/** The first event's time when counting began after 1 January of `year`, else null. */
export function countedSince(firstMs: number | null, year: number): number | null {
  return firstMs !== null && firstMs >= new Date(year, 0, 2).getTime() ? firstMs : null;
}

/** The local calendar day as a whole number, unaffected by daylight saving time. */
function dayNumber(at: number): number {
  const d = new Date(at);
  return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86_400_000;
}

export function buildRecap(all: readonly RecapEvent[], year: number, list?: readonly RecapListEntry[]): Recap {
  const [from, to] = yearRange(year);
  const lastOf = new Map<string, number>();
  const events = [...all]
    .sort((a, b) => a.watched_at - b.watched_at)
    .filter((e) => {
      if (e.watched_at < from || e.watched_at >= to) return false;
      const key = `${e.anilist_id}:${e.episode_number}`;
      const last = lastOf.get(key);
      lastOf.set(key, e.watched_at);
      return last === undefined || e.watched_at - last >= SAME_WATCH_MS;
    });
  const entries = new Map((list ?? []).map((e) => [e.media_id, e]));

  let minutes = 0;
  let subbed = 0;
  let dubbed = 0;
  let latest: Recap['latest'] = null;
  const series = new Map<number, RecapSeries>();
  const days = new Map<number, { at: number; count: number }>();
  const months = new Array<number>(12).fill(0);
  let late = 0;
  let weekend = 0;
  for (const e of events) {
    minutes += e.duration_ms > 1000 ? e.duration_ms / 60000 : (entries.get(e.anilist_id)?.duration ?? FALLBACK_EPISODE_MINUTES);
    const category = e.category?.toLowerCase();
    if (category === 'sub') subbed++;
    if (category === 'dub') dubbed++;

    const known = series.get(e.anilist_id);
    series.set(e.anilist_id, {
      id: e.anilist_id,
      title: e.title || known?.title || '',
      cover: e.cover ?? known?.cover ?? null,
      count: (known?.count ?? 0) + 1,
    });

    const d = new Date(e.watched_at);
    const day = dayNumber(e.watched_at);
    const at = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    days.set(day, { at, count: (days.get(day)?.count ?? 0) + 1 });

    const nightMinutes = (d.getHours() * 60 + d.getMinutes() + (24 - NIGHT_END_HOUR) * 60) % 1440;
    if (nightMinutes >= LATE_MINUTES) late++;
    if (d.getDay() === 0 || d.getDay() === 6) weekend++;
    months[d.getMonth()]++;
    if (!latest || nightMinutes > latest.nightMinutes) latest = { at: e.watched_at, nightMinutes };
  }

  let longestStreak = 0;
  let run = 0;
  let previous = Number.NaN;
  for (const day of [...days.keys()].sort((a, b) => a - b)) {
    run = day === previous + 1 ? run + 1 : 1;
    previous = day;
    longestStreak = Math.max(longestStreak, run);
  }

  const genreCounts = new Map<string, number>();
  for (const id of series.keys()) {
    for (const genre of entries.get(id)?.genres ?? []) genreCounts.set(genre, (genreCounts.get(genre) ?? 0) + 1);
  }

  const share = (part: number) => (events.length > 0 ? Math.round((part / events.length) * 100) : 0);
  return {
    episodes: events.length,
    minutes,
    series: series.size,
    top: [...series.values()].sort((a, b) => b.count - a.count || a.title.localeCompare(b.title)).slice(0, 5),
    genres: [...genreCounts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, 3).map(([genre]) => genre),
    finished: list ? list.filter((e) => e.status === 'COMPLETED' && e.completed_year === year).length : null,
    longestStreak,
    busiest: [...days.values()].reduce<Recap['busiest']>((best, day) => (!best || day.count > best.count ? day : best), null),
    latest,
    subShare: subbed + dubbed > 0 ? Math.round((subbed / (subbed + dubbed)) * 100) : null,
    months,
    activeDays: days.size,
    nightShare: share(late),
    weekendShare: share(weekend),
  };
}
