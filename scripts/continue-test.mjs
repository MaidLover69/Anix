// Checks Continue watching tidying (src/lib/continueHidden.ts) and Discover's per-tab memory.
// Run with: node --experimental-strip-types scripts/continue-test.mjs
import assert from 'node:assert/strict';
import { visibleContinue } from '../src/lib/continueHidden.ts';
import { onFiltersChange, rememberFilters } from '../src/lib/discoverMemory.ts';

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

// Filters come back once for the tab that had them, only when the link carries none.
rememberFilters(7, '?genre=Action');
let step = onFiltersChange(7, '', null);
assert.deepEqual(step, { restore: '?genre=Action', restoredFor: 7 });
// Clearing them afterwards stays cleared (and is what the tab remembers).
step = onFiltersChange(7, '', step.restoredFor);
assert.equal(step.restore, null);
step = onFiltersChange(7, '', step.restoredFor);
assert.equal(step.restore, null);
// A link with filters is kept as it is; another tab has its own.
assert.equal(onFiltersChange(8, '?q=x', null).restore, null);
assert.equal(onFiltersChange(9, '', null).restore, null);
// A rewatch of an early episode keeps its card; the last episode of a finished show goes.
const done = (e) => e.anilist_id === 5;
const ep = (n) => ({ anilist_id: 5, updated_at: 1, episode_number: n });
const completed = () => 'COMPLETED';
assert.equal(visibleContinue([ep(2)], {}, completed, done, () => 12).length, 1);
assert.equal(visibleContinue([ep(12)], {}, completed, done, () => 12).length, 0);
assert.equal(visibleContinue([ep(2)], {}, completed, done, () => null).length, 0);
console.log('continue-test: ok');
