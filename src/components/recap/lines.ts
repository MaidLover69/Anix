/**
 * This year's idea (2026): the two pills' lines and the red pill's pictures. Next year's idea
 * replaces this folder. The red lines mock watching habits only, never the person.
 * Type imports only, so `scripts/recap-test.mjs` can load it.
 */
import type { TKey } from '../../i18n';
import type { MemeImageName } from '../../lib/memeCatalogue';
import type { Recap, RecapSeries } from '../../lib/recap';

export type Pill = 'blue' | 'red';
export const CARDS = ['episodes', 'hours', 'month', 'series', 'finished', 'guess', 'genre', 'streak', 'busiest', 'night', 'type', 'summary'] as const;
export type CardId = (typeof CARDS)[number];

/** `[below, keys]`: the first row whose bound is above the card's number wins. */
type Buckets = readonly (readonly [number, readonly TKey[]])[];

const any = (key: TKey): Buckets => [[Infinity, [key]]];
/** One line per viewer type; the card's number is its place in `VIEWER_TYPES`. */
const perType = (...keys: TKey[]): Buckets => keys.map((key, i) => [i + 1, [key]] as const);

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
    month: any('recap.blue.month'),
    // 1 when the guess was right.
    guess: [[1, ['recap.blue.guessWrong']], [Infinity, ['recap.blue.guessRight']]],
    type: perType('recap.blue.owl', 'recap.blue.binger', 'recap.blue.weekend', 'recap.blue.loyal', 'recap.blue.explorer', 'recap.blue.steady', 'recap.blue.free'),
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
    month: any('recap.red.month'),
    guess: [[1, ['recap.red.guessWrong']], [Infinity, ['recap.red.guessRight']]],
    type: perType('recap.red.owl', 'recap.red.binger', 'recap.red.weekend', 'recap.red.loyal', 'recap.red.explorer', 'recap.red.steady', 'recap.red.free'),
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

/** The most watched series in an order that gives nothing away, the same for one user and year. */
export function mixedTop(recap: Recap, seed: number): RecapSeries[] {
  return recap.top.slice(0, 4).sort((a, b) => hash(`${seed}:${a.id}`) - hash(`${seed}:${b.id}`));
}

/** Whether "which one did you watch the most?" has choices and one right answer. */
export function canGuess({ top }: Recap): boolean {
  return top.length >= 3 && top[0].count > top[1].count && top.slice(0, 4).every((s) => s.title);
}

/** The red cards' pictures, from the meme pack. Decorative; the other cards have a picture of their own. */
export const RED_ART: Partial<Record<CardId, MemeImageName>> = {
  episodes: 'vegeta-over-9000',
  hours: 'surprised-pikachu',
  series: 'zoro-lost',
  finished: 'shirou-now-what',
  genre: 'pigeon-is-this',
  streak: 'jojo-to-be-continued',
  busiest: 'saber-eating',
  night: 'anya-heh',
  type: 'frieza-final-form',
  summary: 'light-just-as-planned',
};
