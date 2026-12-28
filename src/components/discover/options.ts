/** The choices of Discover's filters and the words for an active one. */
import { bucketOf, type FilterChip } from '../../lib/discoverView';
import { mediaFormatLabel } from '../library/format';
import { t, type TKey } from '../../i18n';

export const GENRES = [
  'Action', 'Adventure', 'Comedy', 'Drama', 'Fantasy', 'Horror', 'Mahou Shoujo', 'Mecha', 'Music', 'Mystery',
  'Psychological', 'Romance', 'Sci-Fi', 'Slice of Life', 'Sports', 'Supernatural', 'Thriller',
];

// The genre values above go to AniList as they are; these are only the shown names.
const GENRE_LABELS: Record<string, TKey> = {
  Action: 'discover.genreAction',
  Adventure: 'discover.genreAdventure',
  Comedy: 'discover.genreComedy',
  Drama: 'discover.genreDrama',
  Fantasy: 'discover.genreFantasy',
  Horror: 'discover.genreHorror',
  'Mahou Shoujo': 'discover.genreMahouShoujo',
  Mecha: 'discover.genreMecha',
  Music: 'discover.genreMusic',
  Mystery: 'discover.genreMystery',
  Psychological: 'discover.genrePsychological',
  Romance: 'discover.genreRomance',
  'Sci-Fi': 'discover.genreSciFi',
  'Slice of Life': 'discover.genreSliceOfLife',
  Sports: 'discover.genreSports',
  Supernatural: 'discover.genreSupernatural',
  Thriller: 'discover.genreThriller',
};

export const genreLabel = (genre: string): string => (GENRE_LABELS[genre] ? t(GENRE_LABELS[genre]) : genre);

export const FORMATS = ['TV', 'MOVIE', 'TV_SHORT', 'OVA', 'ONA', 'SPECIAL'];

// Option lists are functions so their labels follow the current interface language.
export const statusOptions = () => [
  { label: t('discover.anyStatus'), value: '' },
  { label: t('discover.statusReleasing'), value: 'RELEASING' },
  { label: t('discover.statusFinished'), value: 'FINISHED' },
  { label: t('discover.statusNotYetReleased'), value: 'NOT_YET_RELEASED' },
  { label: t('discover.statusCancelled'), value: 'CANCELLED' },
];

export const sortOptions = () => [
  { label: t('discover.sortPopularity'), value: 'POPULARITY_DESC' },
  { label: t('discover.sortTrending'), value: 'TRENDING_DESC' },
  { label: t('discover.sortScore'), value: 'SCORE_DESC' },
  { label: t('discover.sortNewest'), value: 'START_DATE_DESC' },
  { label: t('discover.sortFavorites'), value: 'FAVOURITES_DESC' },
  { label: t('discover.sortTitle'), value: 'TITLE_ROMAJI' },
];

export const seasonOptions = () => [
  { label: t('discover.anySeason'), value: '' },
  { label: t('discover.seasonWinter'), value: 'WINTER' },
  { label: t('discover.seasonSpring'), value: 'SPRING' },
  { label: t('discover.seasonSummer'), value: 'SUMMER' },
  { label: t('discover.seasonFall'), value: 'FALL' },
];

export const EPISODE_LABELS: Record<string, TKey> = {
  short: 'discover.episodesShort',
  one: 'discover.episodesOneSeason',
  two: 'discover.episodesTwoSeasons',
  long: 'discover.episodesLong',
};

const FIRST_YEAR = 1970;
export function yearOptions(any: string, current: string) {
  const years = Array.from({ length: new Date().getFullYear() + 2 - FIRST_YEAR }, (_, i) => String(new Date().getFullYear() + 1 - i));
  // A year from a link stays visible even when the list does not reach it.
  if (current && !years.includes(current)) years.push(current);
  return [{ label: any, value: '' }, ...years.map((year) => ({ label: year, value: year }))];
}

const labelOf = (options: { label: string; value: string }[], value: string) =>
  options.find((o) => o.value === value)?.label ?? value;

export function chipLabel({ kind, value }: FilterChip): string {
  const [from, to] = value.split('-');
  switch (kind) {
    case 'genre':
      return genreLabel(value);
    case 'xgenre':
      return t('discover.chipLeftOut', { name: genreLabel(value) });
    case 'tag':
      return value;
    case 'xtag':
      return t('discover.chipLeftOut', { name: value });
    case 'format':
      return mediaFormatLabel(value);
    case 'status':
      return labelOf(statusOptions(), value);
    case 'season':
      return labelOf(seasonOptions(), value);
    case 'year':
      return value;
    case 'years':
      return !to ? t('discover.chipFromYear', { year: from }) : !from ? t('discover.chipToYear', { year: to }) : `${from}–${to}`;
    case 'episodes': {
      const bucket = bucketOf(from ? Number(from) : undefined, to ? Number(to) : undefined);
      return bucket ? t(EPISODE_LABELS[bucket]) : t('discover.chipEpisodes', { range: `${from || '1'}–${to || '∞'}` });
    }
    case 'score':
      return t('discover.scoreAtLeast', { score: Number(value) });
    case 'studio':
      return value;
    case 'popularity':
      return t('discover.hiddenGems');
    case 'unwatched':
      return value === '1' ? t('discover.hideWatched') : t('discover.showWatched');
    case 'mine':
      return t('discover.notInList');
  }
}
