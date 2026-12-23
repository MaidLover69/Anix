// Checks how numbers saved before renumbering (site numbers 49..60 for a 12-episode season) are read.
// Run with: node --experimental-strip-types scripts/saved-episodes-test.mjs
import assert from 'node:assert/strict';
import { getContinueTarget } from '../src/hooks/watchProgress.ts';
import { readWithFallback, seasonNumber, seasonNumbers, withRawNumbers } from '../src/lib/savedEpisodes.ts';

const season = Array.from({ length: 12 }, (_, i) => ({ number: i + 1, raw_number: i + 49 }));
assert.equal(seasonNumber(50, season), 2, 'a saved site number maps to its season episode');
assert.equal(seasonNumber(2, season), 2, 'a season number stays');
assert.equal(seasonNumber(99, season), 99, 'an unknown number stays');
assert.deepEqual(seasonNumbers([49, 50, 2, 60], season), [1, 2, 12], 'repeats collapse');

// A list without site numbers (an ordinary one, or the catalogue) is read as it is.
const plain = [{ number: 1 }, { number: 2 }, { number: 3, raw_number: null }];
assert.equal(seasonNumber(50, plain), 50);
assert.deepEqual(seasonNumbers([1, 3], plain), [1, 3]);

// Overlap: site numbers 3..14. Season numbers win, so a saved 5 stays season 5.
const overlap = Array.from({ length: 12 }, (_, i) => ({ number: i + 1, raw_number: i + 3 }));
assert.equal(seasonNumber(5, overlap), 5);
assert.equal(seasonNumber(14, overlap), 12);
// The catalogue (season numbers only) learns the site numbers from a renumbered provider list;
// a provider that lists 1..60 as they are adds nothing, so a saved 50 is not taken for a season number.
const catalogue = Array.from({ length: 12 }, (_, i) => ({ number: i + 1 }));
const asProvider = Array.from({ length: 60 }, (_, i) => ({ number: i + 1 }));
const learned = withRawNumbers(catalogue, [asProvider, season]);
assert.equal(seasonNumber(50, learned), 2);
assert.equal(seasonNumber(50, withRawNumbers(catalogue, [asProvider])), 50);
assert.equal(withRawNumbers(season, [season]), season);
// A number inside the season is never a site number: a partial dub list 13..20 of a
// 24-episode season shares the sub's offset, and dub 13 stays 13.
const partial = Array.from({ length: 8 }, (_, i) => ({ number: i + 1, raw_number: i + 13 }));
assert.equal(seasonNumber(13, partial, 24), 13);
assert.equal(seasonNumber(13, partial), 1, 'without a total there is nothing else to go by');
assert.equal(seasonNumber(50, season, 12), 2, 'past the total it is a site number');
assert.deepEqual(seasonNumbers([49, 50], season, 12), [1, 2]);

// A position saved under the site's number is found when none is saved under the season's.
const store = new Map([[50, [600000, 1400000]]]);
const read = async (n) => store.get(n) ?? null;
assert.deepEqual(await readWithFallback(read, 2, 50), [600000, 1400000]);
assert.deepEqual(await readWithFallback(read, 50, 50), [600000, 1400000]);
assert.equal(await readWithFallback(read, 3, 3), null);
assert.equal(await readWithFallback(read, 3, null), null);
store.set(2, [1000, 1400000]);
assert.deepEqual(await readWithFallback(read, 2, 50), [1000, 1400000], 'the season number wins when saved');
// Continue: a finished site number past the season's end is not clamped to the finale (the
// player resolves it); a number inside the season still stops at the last released episode.
const done = (n) => ({ episode_number: n, position_ms: 1400000, duration_ms: 1400000, category: 'sub', provider: 'p' });
assert.equal(getContinueTarget({ latest: done(50), released: 12 }).episode, 51);
assert.equal(getContinueTarget({ latest: done(12), released: 12 }).episode, 12);
assert.equal(getContinueTarget({ latest: done(5), released: 12 }).episode, 6);
// With the history read as the season's (Detail does this) the next episode follows.
assert.equal(getContinueTarget({ latest: done(2), watched: [1], episodeNumbers: [1, 2, 3], released: 12 }).episode, 3);
console.log('saved-episodes-test: ok');
