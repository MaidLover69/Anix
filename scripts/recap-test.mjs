#!/usr/bin/env node
// The yearly recap's numbers, dates and lines (src/lib/recap.ts, src/components/recap/lines.ts). Run:
//   node --experimental-strip-types scripts/recap-test.mjs
import assert from 'node:assert/strict';

// A zone with daylight saving time, set before the first Date.
process.env.TZ = 'Europe/Berlin';
const R = await import('../src/lib/recap.ts');
const L = await import('../src/components/recap/lines.ts');
const { readFileSync } = await import('node:fs');
const en = JSON.parse(readFileSync(new URL('../src/i18n/locales/en.json', import.meta.url), 'utf8'));

const at = (y, m, d, h = 12, min = 0) => new Date(y, m - 1, d, h, min).getTime();
const ev = (id, episode, when, more = {}) => ({
  anilist_id: id, episode_number: episode, watched_at: when, title: `Show ${id}`, cover: null,
  duration_ms: 0, category: null, ...more,
});

// Window dates and year choice.
assert.equal(R.recapWindowYear(new Date(2026, 11, 19, 23, 59)), null);
assert.equal(R.recapWindowYear(new Date(2026, 11, 20)), 2026);
assert.equal(R.recapWindowYear(new Date(2026, 11, 31, 23, 59)), 2026);
assert.equal(R.recapWindowYear(new Date(2027, 0, 1)), 2026);
assert.equal(R.recapWindowYear(new Date(2027, 0, 15, 23, 59)), 2026);
assert.equal(R.recapWindowYear(new Date(2027, 0, 16)), null);
assert.equal(R.recapYear(new Date(2026, 11, 25)), 2026);
assert.equal(R.recapYear(new Date(2027, 0, 3)), 2026);
assert.equal(R.recapYear(new Date(2027, 2, 3)), 2026);
assert.equal(R.recapYear(new Date(2026, 10, 30)), 2025);
assert.deepEqual(R.yearRange(2026), [at(2026, 1, 1, 0), at(2027, 1, 1, 0)]);

// The partial-year note.
assert.equal(R.countedSince(at(2026, 10, 23), 2026), at(2026, 10, 23));
assert.equal(R.countedSince(at(2026, 1, 1, 22), 2026), null, 'from 1 January is the whole year');
assert.equal(R.countedSince(at(2026, 10, 23), 2027), null);
assert.equal(R.countedSince(null, 2026), null);

// Numbers.
const nothing = R.buildRecap([], 2026);
assert.equal(nothing.episodes, 0);
assert.equal(nothing.longestStreak, 0);
assert.equal(nothing.busiest, null);
assert.equal(nothing.latest, null);
assert.equal(nothing.subShare, null);
assert.equal(nothing.finished, null);

const events = [
  ev(1, 1, at(2026, 3, 1, 20), { duration_ms: 30 * 60000, category: 'sub' }),
  ev(1, 2, at(2026, 3, 1, 21), { category: 'sub' }),
  ev(1, 3, at(2026, 3, 1, 23, 30), { category: 'dub' }),
  ev(2, 1, at(2026, 3, 2, 4, 30), { category: 'sub' }),
  ev(3, 1, at(2026, 3, 3, 7)),
  ev(3, 1, at(2027, 3, 3, 7)), // another year
];
const stats = [
  { media_id: 1, genres: ['Action', 'Drama'], duration: 20, status: 'COMPLETED', completed_year: 2026 },
  { media_id: 2, genres: ['Drama'], duration: null, status: 'CURRENT', completed_year: null },
  { media_id: 9, genres: ['Horror'], duration: 24, status: 'COMPLETED', completed_year: 2026 },
];
const recap = R.buildRecap(events, 2026, stats);
assert.equal(recap.episodes, 5);
assert.equal(recap.minutes, 30 + 20 + 20 + 24 + 24, 'known length, else AniList, else 24');
assert.equal(recap.series, 3);
assert.deepEqual(recap.top.map((s) => [s.id, s.count]), [[1, 3], [2, 1], [3, 1]]);
assert.deepEqual(recap.genres, ['Drama', 'Action'], 'counted per watched series');
assert.equal(recap.finished, 2);
assert.equal(recap.longestStreak, 3);
assert.deepEqual([recap.busiest.count, recap.busiest.at], [3, at(2026, 3, 1, 0)]);
assert.equal(recap.latest.at, at(2026, 3, 2, 4, 30), 'a night runs until 05:00');
assert.equal(recap.latest.nightMinutes, 23 * 60 + 30);
assert.equal(recap.subShare, 75);
assert.equal(R.buildRecap(events, 2026).genres.length, 0);

// Months, habits and the viewer type.
assert.deepEqual(recap.months, [0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
assert.equal(recap.activeDays, 3);
assert.equal(recap.nightShare, 40, '23:30 and 04:30 of five');
assert.equal(recap.weekendShare, 60, '1 March 2026 is a Sunday');
assert.deepEqual([nothing.nightShare, nothing.weekendShare, nothing.activeDays], [0, 0, 0]);
const viewer = (more) => R.viewerType({ ...nothing, episodes: 100, series: 10, activeDays: 50, top: [{ count: 20 }], ...more });
assert.equal(R.viewerType(recap), 'loyal', 'three of five');
assert.equal(viewer({}), 'free');
assert.equal(viewer({ top: [{ count: 60 }] }), 'loyal');
assert.equal(viewer({ nightShare: 40 }), 'owl');
assert.equal(viewer({ weekendShare: 65 }), 'weekend');
assert.equal(viewer({ activeDays: 20 }), 'binger');
assert.equal(viewer({ series: 25 }), 'explorer');
assert.equal(viewer({ longestStreak: 21 }), 'steady');
assert.equal(viewer({ longestStreak: 20 }), 'free');
// The guess needs three named shows and one clear winner; the order is stable and keeps every show.
const top = [[1, 9], [2, 5], [3, 4], [4, 1], [5, 1]].map(([id, count]) => ({ id, count, title: `Show ${id}`, cover: null }));
assert.equal(L.canGuess({ top }), true);
assert.equal(L.canGuess({ top: top.slice(0, 2) }), false);
assert.equal(L.canGuess({ top: [{ ...top[1], id: 9 }, ...top.slice(1)] }), false, 'a tie has no right answer');
assert.deepEqual(L.mixedTop({ top }, 7).map((s) => s.id), L.mixedTop({ top }, 7).map((s) => s.id));
assert.deepEqual(L.mixedTop({ top }, 7).map((s) => s.id).sort(), [1, 2, 3, 4]);
assert.ok(Array.from({ length: 20 }, (_, i) => L.mixedTop({ top }, i)[0].id).some((id) => id !== 1), 'the winner is not always first');
assert.equal(top[0].id, 1, 'the order of the numbers is untouched');
for (const [i, type] of R.VIEWER_TYPES.entries()) assert.equal(L.pickLine('red', 'type', i, 0), `recap.red.${type}`);

// A day watched across UTC midnight is one episode; a rewatch the next evening is another.
assert.equal(R.buildRecap([ev(1, 1, at(2026, 5, 1, 0, 50)), ev(1, 1, at(2026, 5, 1, 1, 10))], 2026).episodes, 1);
assert.equal(R.buildRecap([ev(1, 1, at(2026, 5, 1, 20)), ev(1, 1, at(2026, 5, 2, 20))], 2026).episodes, 2);
// Top five only.
assert.equal(R.buildRecap([1, 2, 3, 4, 5, 6, 7].map((id) => ev(id, 1, at(2026, 4, id))), 2026).top.length, 5);
// A streak across midnight, and across both daylight saving changes (29 March, 25 October 2026).
const streak = (...times) => R.buildRecap(times.map((t, i) => ev(1, i, t)), 2026).longestStreak;
assert.equal(streak(at(2026, 6, 1, 23, 59), at(2026, 6, 2, 0, 1)), 2);
assert.equal(streak(at(2026, 3, 28, 23, 30), at(2026, 3, 29, 23, 30), at(2026, 3, 30, 0, 30)), 3);
assert.equal(streak(at(2026, 10, 24, 0, 30), at(2026, 10, 25, 23, 30), at(2026, 10, 26, 0, 30)), 3);
assert.equal(streak(at(2026, 6, 1), at(2026, 6, 3)), 1);

// Lines: every one has English text, the choice is by number, stable per user and year.
for (const pill of ['blue', 'red']) {
  for (const card of L.CARDS) {
    for (const value of [0, 1, 5, 214, 1e9]) {
      const seed = L.seedFor(at(2026, 10, 23), 2026);
      const key = L.pickLine(pill, card, value, seed);
      assert.equal(typeof en[key], 'string', `${pill} ${card} ${value}: ${key}`);
      assert.equal(L.pickLine(pill, card, value, seed), key);
    }
  }
}
assert.equal(en[L.pickLine('red', 'episodes', 214, 0)], 'The grass outside has filed a missing person report.');
assert.notEqual(L.pickLine('red', 'hours', 9, 0), L.pickLine('red', 'hours', 10, 0));
assert.notEqual(L.pickLine('red', 'episodes', 29, 0), L.pickLine('red', 'episodes', 1000, 0));
assert.notEqual(L.pickLine('blue', 'finished', 0, 0), L.pickLine('blue', 'finished', 1, 0));
assert.equal(L.pickLine('blue', 'series', 1, 0), 'recap.blue.seriesFew');
assert.equal(L.pickLine('blue', 'night', 9 * 60, 0), 'recap.blue.nightEarly', 'an afternoon is nothing to stay up for');
assert.equal(L.pickLine('blue', 'night', 17 * 60, 0), 'recap.blue.night');
const variants = new Set(Array.from({ length: 40 }, (_, user) => L.pickLine('red', 'episodes', 5, L.seedFor(user, 2026))));
assert.equal(variants.size, 2, 'users differ where a bucket has two lines');
// Every recap line in the catalog is reachable.
const used = new Set();
for (const pill of ['blue', 'red']) for (const card of L.CARDS) for (const [, keys] of L.LINES[pill][card]) keys.forEach((k) => used.add(k));
assert.deepEqual([...used].sort(), Object.keys(en).filter((k) => /^recap\.(red|blue)\./.test(k)).sort());

console.log('recap-test: ok');
