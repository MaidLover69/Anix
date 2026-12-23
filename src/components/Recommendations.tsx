import React from 'react';
import { HorizontalRail } from './HorizontalRail';
import { useSettings } from '../hooks/useSettings';
import { useWatchedSeries } from '../hooks/useWatchedSeries';
import { visibleTitles } from '../lib/discoverFilters';
import { t } from '../i18n';
import type { MemeSpot } from './meme/Meme';
import type { AnimeDetails, Media, RecommendationNode } from '../types';

/**
 * The recommendations of a details answer as cards: AniList's, or MyAnimeList's while AniList
 * is unavailable (the backend fills the same field). Adult titles follow the setting.
 */
export function recommendationMedia(details: AnimeDetails | null | undefined, hideAdult: boolean): Media[] {
  const seen = new Set<number>([0, details?.id ?? 0]);
  const picks: NonNullable<RecommendationNode['mediaRecommendation']>[] = [];
  for (const { mediaRecommendation: m } of details?.recommendations?.nodes ?? []) {
    if (!m || seen.has(m.id) || (hideAdult && m.isAdult)) continue;
    seen.add(m.id);
    picks.push(m);
  }
  return picks.map((m) => ({
    id: m.id,
    id_mal: m.idMal ?? null,
    title: {
      romaji: m.title.romaji,
      english: m.title.english,
      native: m.title.native,
      user_preferred: m.title.userPreferred,
    },
    cover_image: { large: m.coverImage.large, extra_large: m.coverImage.extraLarge, color: m.coverImage.color },
    banner_image: null,
    description: null,
    format: m.format,
    status: m.status,
    episodes: null,
    duration: null,
    season: null,
    season_year: m.seasonYear ?? null,
    average_score: m.averageScore,
    mean_score: null,
    popularity: null,
    favourites: null,
    genres: [],
    is_adult: !!m.isAdult,
    relations:
      m.relations?.edges.flatMap((e) => (e.node ? [{ relation_type: e.relationType, id: e.node.id, format: e.node.format }] : [])) ?? [],
  }));
}

/** A rail of recommended titles; nothing when there are none. */
export const Recommendations: React.FC<{ details: AnimeDetails | null | undefined; title?: string; titleSpot?: MemeSpot }> = ({
  details,
  title = t('recommendations.title'),
  titleSpot,
}) => {
  const { data: settings } = useSettings();
  const { data: completed } = useWatchedSeries({ completedOnly: true, enabled: false });
  const items = visibleTitles(recommendationMedia(details, settings?.hide_adult_content !== false), {
    hidden: completed,
    onePerSeries: settings?.one_entry_per_series !== false,
  });
  if (items.length === 0) return null;
  return <HorizontalRail title={title} titleSpot={titleSpot} items={items} />;
};
