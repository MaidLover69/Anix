/** Anime broadcast seasons: Winter is January–March, as MyAnimeList names them (`mal::current_season`).
 *  Pure; `scripts/seasons-test.mjs` checks it. */
export const SEASONS = ['WINTER', 'SPRING', 'SUMMER', 'FALL'] as const;
export type Season = (typeof SEASONS)[number];
export interface SeasonOf {
  year: number;
  season: Season;
}

export const FIRST_SEASON_YEAR = 1960;

/** Seasons counted from year 0, for stepping and comparing. */
const index = ({ year, season }: SeasonOf) => year * 4 + SEASONS.indexOf(season);
const fromIndex = (i: number): SeasonOf => ({ year: Math.floor(i / 4), season: SEASONS[i % 4] });

export const seasonAt = (date: Date): SeasonOf => ({ year: date.getFullYear(), season: SEASONS[Math.floor(date.getMonth() / 3)] });

export const stepSeason = (from: SeasonOf, by: number): SeasonOf => fromIndex(index(from) + by);

/** The season the view opens on: the one before the current one. */
export const defaultSeason = (now: Date): SeasonOf => stepSeason(seasonAt(now), -1);

/** One season ahead of the current one. */
export const latestSeason = (now: Date): SeasonOf => stepSeason(seasonAt(now), 1);

export const clampSeason = (wanted: SeasonOf, now: Date): SeasonOf =>
  fromIndex(Math.min(index(latestSeason(now)), Math.max(FIRST_SEASON_YEAR * 4, index(wanted))));

/** The season of the URL's `year` and `season`. */
export function readSeason(year: string | null, season: string | null, now: Date): SeasonOf {
  const fallback = defaultSeason(now);
  return clampSeason(
    {
      year: /^\d{4}$/.test(year ?? '') ? Number(year) : fallback.year,
      season: SEASONS.find((s) => s === season) ?? fallback.season,
    },
    now
  );
}
