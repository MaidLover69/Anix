/**
 * This year's idea (2026): the two pills' lines and the red pill's pictures. Next year's idea
 * replaces this folder. The red lines mock watching habits only, never the person.
 * Type imports only, so `scripts/recap-test.mjs` can load it.
 */
import type { TKey } from '../../i18n';
import type { MemeImageName } from '../../lib/memeCatalogue';

export type Pill = 'blue' | 'red';
export const CARDS = ['episodes', 'hours', 'series', 'finished', 'genre', 'streak', 'busiest', 'night', 'summary'] as const;
export type CardId = (typeof CARDS)[number];

/** `[below, keys]`: the first row whose bound is above the card's number wins. */
type Buckets = readonly (readonly [number, readonly TKey[]])[];

const any = (key: TKey): Buckets => [[Infinity, [key]]];

export const LINES: Record<Pill, Record<CardId, Buckets>> = {
  blue: {
    episodes: any('recap.blue.episodes'),
    hours: any('recap.blue.hours'),
    series: [[3, ['recap.blue.seriesFew']], [Infinity, ['recap.blue.series']]],
    finished: [[1, ['recap.blue.finishedNone']], [Infinity, ['recap.blue.finished']]],
    genre: any('recap.blue.genre'),
    streak: [[3, ['recap.blue.streakShort']], [Infinity, ['recap.blue.streak']]],
    busiest: any('recap.blue.busiest'),
    // Minutes since 05:00: 22:00.
    night: [[17 * 60, ['recap.blue.nightEarly']], [Infinity, ['recap.blue.night']]],
    summary: any('recap.blue.summary'),
  },
  red: {
    // Episodes watched.
    episodes: [
      [30, ['recap.red.episodesFew', 'recap.red.episodesFewAlt']],
      [150, ['recap.red.episodesSome']],
      [400, ['recap.red.episodesMany']],
      [1000, ['recap.red.episodesLots', 'recap.red.episodesLotsAlt']],
      [Infinity, ['recap.red.episodesAbsurd']],
    ],
    // Hours.
    hours: [
      [10, ['recap.red.hoursFew']],
      [48, ['recap.red.hoursSome']],
      [200, ['recap.red.hoursMany']],
      [600, ['recap.red.hoursLots']],
      [Infinity, ['recap.red.hoursAbsurd']],
    ],
    series: [
      [3, ['recap.red.seriesFew']],
      [15, ['recap.red.seriesSome']],
      [50, ['recap.red.seriesMany']],
      [Infinity, ['recap.red.seriesAbsurd']],
    ],
    finished: [
      [1, ['recap.red.finishedNone']],
      [5, ['recap.red.finishedFew']],
      [Infinity, ['recap.red.finishedMany']],
    ],
    genre: [[Infinity, ['recap.red.genre', 'recap.red.genreAlt']]],
    // Days in a row.
    streak: [
      [2, ['recap.red.streakNone']],
      [7, ['recap.red.streakShort']],
      [30, ['recap.red.streakLong']],
      [Infinity, ['recap.red.streakMonth']],
    ],
    // Episodes in one day.
    busiest: [
      [4, ['recap.red.busiestCalm']],
      [12, ['recap.red.busiestBig']],
      [Infinity, ['recap.red.busiestAbsurd']],
    ],
    // Minutes since 05:00: 22:00, midnight and 03:00.
    night: [
      [17 * 60, ['recap.red.nightEarly']],
      [19 * 60, ['recap.red.nightLate']],
      [22 * 60, ['recap.red.nightPast']],
      [Infinity, ['recap.red.nightDawn']],
    ],
    summary: any('recap.red.summary'),
  },
};

/** Stable for one user (their first watch event) and one year. */
export const seedFor = (firstMs: number | null, year: number): number => hash(`${firstMs ?? 0}:${year}`);

function hash(text: string): number {
  let h = 2166136261;
  for (const char of text) h = Math.imul(h ^ char.charCodeAt(0), 16777619);
  return h >>> 0;
}

export function pickLine(pill: Pill, card: CardId, value: number, seed: number): TKey {
  const buckets = LINES[pill][card];
  const [, keys] = buckets.find(([below]) => value < below) ?? buckets[buckets.length - 1];
  return keys[hash(`${seed}:${card}`) % keys.length];
}

/** The red cards' pictures, from the meme pack. Decorative. */
export const RED_ART: Record<CardId, MemeImageName> = {
  episodes: 'vegeta-over-9000',
  hours: 'surprised-pikachu',
  series: 'zoro-lost',
  finished: 'shirou-now-what',
  genre: 'pigeon-is-this',
  streak: 'jojo-to-be-continued',
  busiest: 'saber-eating',
  night: 'anya-heh',
  summary: 'light-just-as-planned',
};
