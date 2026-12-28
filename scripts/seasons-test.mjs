// Checks the season arithmetic of Schedule's Seasons view (src/lib/seasons.ts).
// Run with: node --experimental-strip-types scripts/seasons-test.mjs
import assert from 'node:assert/strict';
import { FIRST_SEASON_YEAR, defaultSeason, latestSeason, readSeason, seasonAt, stepSeason } from '../src/lib/seasons.ts';

const s = (year, season) => ({ year, season });
const at = (year, month, day = 15) => new Date(year, month - 1, day);

// Broadcast seasons: January–March is Winter, and so on, as MyAnimeList names them.
assert.deepEqual(seasonAt(at(2026, 1, 1)), s(2026, 'WINTER'));
assert.deepEqual(seasonAt(at(2026, 3, 31)), s(2026, 'WINTER'));
assert.deepEqual(seasonAt(at(2026, 4, 1)), s(2026, 'SPRING'));
assert.deepEqual(seasonAt(at(2026, 7)), s(2026, 'SUMMER'));
assert.deepEqual(seasonAt(at(2026, 12, 31)), s(2026, 'FALL'));

assert.deepEqual(stepSeason(s(2026, 'WINTER'), -1), s(2025, 'FALL'));
assert.deepEqual(stepSeason(s(2026, 'FALL'), 1), s(2027, 'WINTER'));
assert.deepEqual(stepSeason(s(2026, 'SPRING'), 6), s(2027, 'FALL'));

assert.deepEqual(defaultSeason(at(2026, 12)), s(2026, 'SUMMER'));
assert.deepEqual(defaultSeason(at(2026, 2)), s(2025, 'FALL'));
assert.deepEqual(latestSeason(at(2026, 12)), s(2027, 'WINTER'));

// From the URL: missing or junk parts come from the default, and the range is clamped.
const now = at(2026, 12);
assert.deepEqual(readSeason(null, null, now), s(2026, 'SUMMER'));
assert.deepEqual(readSeason('2019', 'SPRING', now), s(2019, 'SPRING'));
assert.deepEqual(readSeason('2019', 'junk', now), s(2019, 'SUMMER'));
assert.deepEqual(readSeason('abc', 'FALL', now), s(2026, 'FALL'));
assert.deepEqual(readSeason('2027', 'FALL', now), s(2027, 'WINTER'));
assert.deepEqual(readSeason('1900', 'FALL', now), s(FIRST_SEASON_YEAR, 'WINTER'));

console.log('seasons: ok');
