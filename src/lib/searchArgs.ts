/** The exact `search_anime` arguments for a set of filters, shared by Discover, the home rows
 *  and smart collections so one rule gives one query (and one saved copy). Empty means null. */
export interface SearchArgsInput {
  query?: string;
  genres?: string[];
  format?: string;
  status?: string;
  sort?: string;
  page?: number;
  perPage?: number;
  excludeGenres?: string[];
  /** Lowest average score, 0–100. */
  minScore?: number;
  year?: number;
  /** WINTER, SPRING, SUMMER or FALL. */
  season?: string;
  studio?: string;
  /** Overrides the adult-content setting for this search. */
  hideAdult?: boolean;
  /** Any of these formats (instead of the single `format`). */
  formats?: string[];
  /** AniList tags ("Isekai", "Time Manipulation"): every wanted one, none of the left-out ones. */
  tags?: string[];
  excludeTags?: string[];
  /** First and last release year, both included. */
  yearFrom?: number;
  yearTo?: number;
  /** Fewest and most episodes, both included. */
  minEpisodes?: number;
  maxEpisodes?: number;
  /** Most AniList users that may have it listed ("hidden gems"). */
  maxPopularity?: number;
}

/** Filters sent only when set, so older searches keep their exact arguments. */
const OPTIONAL = ['formats', 'tags', 'excludeTags', 'yearFrom', 'yearTo', 'minEpisodes', 'maxEpisodes', 'maxPopularity'] as const;

export function searchInvokeArgs(params: SearchArgsInput): Record<string, unknown> {
  return {
    query: params.query || null,
    genres: params.genres && params.genres.length > 0 ? params.genres : null,
    format: params.format || null,
    status: params.status || null,
    sort: params.sort || 'POPULARITY_DESC',
    page: params.page || 1,
    perPage: params.perPage || 24,
    excludeGenres: params.excludeGenres && params.excludeGenres.length > 0 ? params.excludeGenres : null,
    minScore: params.minScore || null,
    year: params.year || null,
    season: params.season || null,
    studio: params.studio?.trim() || null,
    ...(params.hideAdult === undefined ? {} : { hideAdult: params.hideAdult }),
    ...Object.fromEntries(
      OPTIONAL.map((key) => [key, params[key]]).filter(([, value]) => (Array.isArray(value) ? value.length > 0 : value !== undefined))
    ),
  };
}
