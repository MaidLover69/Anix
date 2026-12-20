// Checks Continue watching tidying (src/lib/continueHidden.ts) and Discover's per-tab memory.
// Run with: node --experimental-strip-types scripts/continue-test.mjs
import assert from 'node:assert/strict';
import { visibleContinue } from '../src/lib/continueHidden.ts';
import { filtersToRestore, rememberFilters } from '../src/lib/discoverMemory.ts';

const entry = (id, updated_at) => ({ anilist_id: id, updated_at });
const entries = [entry(1, 100), entry(2, 200), entry(3, 300)];
const never = () => false;
const none = () => null;

assert.deepEqual(visibleContinue(entries, {}, none, never).map((e) => e.anilist_id), [1, 2, 3]);
// A removed entry stays away, until the anime is played again (a newer update time).
assert.deepEqual(visibleContinue(entries, { 2: 200 }, none, never).map((e) => e.anilist_id), [1, 3]);
assert.deepEqual(visibleContinue([entry(2, 250)], { 2: 200 }, none, never).map((e) => e.anilist_id), [2]);
// Finished and Completed goes; finished but still on another list, or Completed but not finished, stays.
const status = (id) => (id === 1 || id === 2 ? 'COMPLETED' : 'CURRENT');
const finished = (e) => e.anilist_id !== 2;
assert.deepEqual(visibleContinue(entries, {}, status, finished).map((e) => e.anilist_id), [2, 3]);

// Filters come back for the tab that had them, only when the link carries none.
rememberFilters(7, '?genre=Action');
assert.equal(filtersToRestore(7, ''), '?genre=Action');
assert.equal(filtersToRestore(7, '?q=x'), null);
assert.equal(filtersToRestore(8, ''), null);
rememberFilters(7, '');
assert.equal(filtersToRestore(7, ''), null);
console.log('continue-test: ok');
