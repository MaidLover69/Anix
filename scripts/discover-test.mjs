// Checks the Discover / Home / Surprise me filters (src/lib/discoverFilters.ts).
// Run with: node --experimental-strip-types scripts/discover-test.mjs
import assert from 'node:assert/strict';
import { collectPages, hidesWatched, linkedSeries, surpriseDraw, surprisePool, visibleTitles, SURPRISE_SORTS } from '../src/lib/discoverFilters.ts';

const rel = (relation_type, id) => ({ relation_type, id, format: 'TV' });
const media = (id, extra = {}) => ({ id, relations: [], average_score: 80, is_adult: false, status: 'FINISHED', ...extra });
const ids = (list) => list.map((m) => m.id);

const s1 = media(1, { relations: [rel('SEQUEL', 2)] });
const s2 = media(2, { relations: [rel('PREQUEL', 1), rel('SEQUEL', 3)] });
const s3 = media(3, { relations: [rel('PREQUEL', 2)] });
const other = media(7, { relations: [rel('SPIN_OFF', 1)] });

// A title is hidden by its own id or by one of its relation ids; spin-offs are not the series.
assert.deepEqual(ids(visibleTitles([s1, s2, s3, other], { hidden: new Set([2]) })), [7]);
// One entry per series keeps the first; off keeps all but repeated ids.
assert.deepEqual(ids(visibleTitles([s3, s1, other, s2], { onePerSeries: true })), [3, 7]);
assert.deepEqual(ids(visibleTitles([s1, s2, s1], {})), [1, 2]);
assert.deepEqual(ids(visibleTitles([s1, other], { limit: 1 })), [1]);
// No relation data (a fallback catalogue): a title is its own series.
assert.deepEqual(ids(visibleTitles([{ id: 8 }, { id: 9 }], { onePerSeries: true, hidden: new Set([9]) })), [8]);

// Hide watched reads on until the page is full, plus one so "Next" is known.
const pages = [[media(1), media(2)], [media(3), media(4)], [media(5), media(6)], []];
const read = [];
const fetchPage = async (page) => (read.push(page), pages[page - 1] ?? []);
const keep = (list) => visibleTitles(list, { hidden: new Set([1, 2, 3]) });
let got = await collectPages(fetchPage, keep, 1, 10);
assert.equal(got.read, 6);
assert.deepEqual([ids(got.items), got.ended, read], [[4, 5, 6], false, [1, 2, 3]]);
got = await collectPages(fetchPage, keep, 10, 10);
assert.deepEqual([ids(got.items), got.ended], [[4, 5, 6], true]);
got = await collectPages(fetchPage, keep, 10, 2);
assert.deepEqual([ids(got.items), got.ended], [[4], false]);
// A later page that fails keeps what was read, marked partial (Discover retries it soon, offline too).
const flaky = async (page) => {
  if (page > 1) throw new Error('rate limited');
  return pages[0];
};
got = await collectPages(flaky, (l) => l, 10, 5);
assert.deepEqual([ids(got.items), got.ended, got.partial], [ids(pages[0]), false, true]);
assert.equal((await collectPages(fetchPage, keep, 10, 10)).partial, false);
// Nothing kept yet: the failure is the answer.
await assert.rejects(collectPages(flaky, () => [], 10, 5), /rate limited/);
// With a post-filter (studio) an empty page is not the end.
const holes = [[media(1)], [], [media(2)]];
got = await collectPages(async (page) => holes[page - 1] ?? [], (l) => l, 10, 3, { emptyEnds: false });
assert.deepEqual([ids(got.items), got.ended], [[1, 2], false]);

// The series index is built from the whole list: a hidden entry still joins the ones it links.
const middle = media(20, { relations: [rel('SEQUEL', 100), rel('PREQUEL', 21), rel('SEQUEL', 22)] });
assert.deepEqual(ids(visibleTitles([middle, media(21), media(22)], { hidden: new Set([100]), onePerSeries: true })), [21]);

// Browsing hides watched series, a typed search shows them; the switch overrides both.
assert.equal(hidesWatched(null, ''), true);
assert.equal(hidesWatched(null, '  '), true);
assert.equal(hidesWatched(null, 'frieren'), false);
assert.equal(hidesWatched('0', ''), false);
assert.equal(hidesWatched('1', 'frieren'), true);

// Watched series: local details are read first, network fetches are capped and stop at a rate limit.
const sequel = (id) => ({ id, relations: { edges: [{ relationType: 'SEQUEL', node: { id: id + 100, format: 'TV' } }] } });
const fetched = [];
const reader = (over = {}) => ({
  local: async () => undefined,
  fetch: async (id) => (fetched.push(id), sequel(id)),
  maxFetches: 3,
  ...over,
});
let linked = await linkedSeries([1], reader({ local: async (id) => (id === 1 ? sequel(1) : undefined) }));
assert.deepEqual(fetched, [101, 201, 301]);
assert.deepEqual([...linked], [1, 101, 201, 301, 401]);
for (const [error, calls] of [['Rate limited — retry after 60s', 1], ['Parse error: not found', 3]]) {
  let count = 0;
  linked = await linkedSeries([1, 2, 3, 4], reader({ fetch: async () => (count++, Promise.reject(error)) }));
  assert.deepEqual([count, linked.size], [calls, 4], error);
}

// Surprise me.
const batch = [
  s2,
  s3,
  media(10, { average_score: 40 }),
  media(11, { average_score: null }),
  media(12, { is_adult: true }),
  media(13, { status: 'NOT_YET_RELEASED' }),
  media(14),
  // Watched only through a relation: its own id is not in the set.
  media(15, { relations: [rel('PREQUEL', 99)] }),
];
const base = { mode: 'normal', hideAdult: true, watched: new Set([14, 99]), shown: [] };
assert.deepEqual(ids(surprisePool(batch, base)), [2]);
assert.deepEqual(ids(surprisePool(batch, { ...base, mode: 'random' })), [2, 10, 11, 14, 15]);
// Normal is high rated: unscored titles (11) stay out.
assert.deepEqual(ids(surprisePool(batch, { ...base, hideAdult: false })), [2, 12]);
// Never a second entry of a series already shown, in either mode.
assert.deepEqual(ids(surprisePool([s3, media(11)], { ...base, mode: 'random', shown: [s2] })), [11]);
assert.deepEqual(ids(surprisePool([s1, media(30)], { ...base, shown: [s1] })), [30]);

// Draws vary the sort and reach deep into the catalogue.
assert.ok(SURPRISE_SORTS.length >= 4);
assert.deepEqual(surpriseDraw(100, () => 0), { sort: SURPRISE_SORTS[0], page: 1 });
assert.deepEqual(surpriseDraw(100, () => 0.999), { sort: SURPRISE_SORTS.at(-1), page: 100 });

console.log('discover: ok');
