// Checks the Discover / Home / Surprise me filters (src/lib/discoverFilters.ts).
// Run with: node --experimental-strip-types scripts/discover-test.mjs
import assert from 'node:assert/strict';
import { hidesWatched, linkedSeries, surpriseDraw, surprisePool, visibleTitles, SURPRISE_SORTS } from '../src/lib/discoverFilters.ts';
import {
  activeChips, bucketOf, chipToFocus, cycleValue, DEFAULT_SORT, isBrowsing, MAX_HIDDEN_PAGES, nextPage, removeChip, searchFromParams,
  setEpisodes, setYears,
} from '../src/lib/discoverView.ts';
import { ruleFromSearch, searchFromRule } from '../src/lib/smartRule.ts';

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

// The screen's URL: chips, the search it stands for, and what each change writes.
const url = (text) => new URLSearchParams(text);
const chips = (text) => activeChips(url(text)).map((c) => (c.value ? `${c.kind}:${c.value}` : c.kind));
assert.deepEqual(chips('q=a&sort=SCORE_DESC&page=3'), [], 'text, order and the old page are not filters');
assert.deepEqual(
  chips('genre=Action&xgenre=Drama&tag=Isekai&xtag=School&format=TV&format=OVA&status=FINISHED&season=FALL&year=2020&score=75&studio=MAPPA&maxpop=30000&unwatched=0&mine=0'),
  ['genre:Action', 'xgenre:Drama', 'tag:Isekai', 'xtag:School', 'format:TV', 'format:OVA', 'status:FINISHED', 'season:FALL', 'year:2020', 'score:75', 'studio:MAPPA', 'popularity:30000', 'unwatched:0', 'mine']
);
assert.deepEqual(chips('yfrom=2010&yto=2015&epmin=27'), ['years:2010-2015', 'episodes:27-']);
assert.deepEqual(chips('score=abc&format=tv&year=12&mine=1&unwatched=x'), [], 'values that filter nothing show nothing');

// Removing a chip removes only that filter.
const without = (text, kind) => {
  const params = url(text);
  const next = removeChip(params, activeChips(params).find((c) => c.kind === kind));
  assert.equal(params.toString(), url(text).toString(), 'the input is left alone');
  return next.toString();
};
assert.equal(without('q=a&genre=Action&genre=Drama', 'genre'), 'q=a&genre=Drama');
assert.equal(without('yfrom=2010&yto=2015&sort=SCORE_DESC', 'years'), 'sort=SCORE_DESC');
assert.equal(without('epmin=1&epmax=6&mine=0', 'episodes'), 'mine=0');
assert.equal(without('maxpop=30000&score=75', 'popularity'), 'score=75');

// Genres and themes go off, wanted, left out, off.
let at = url('');
for (const want of ['tag=Isekai', 'xtag=Isekai', '']) {
  at = cycleValue(at, 'tag', 'xtag', 'Isekai');
  assert.equal(at.toString(), want);
}

// A full list stays as it is: the value is neither dropped from one side nor added to the other.
const twelve = (key) => Array.from({ length: 12 }, (_, i) => `${key}=g${i}`).join('&');
assert.equal(cycleValue(url(twelve('genre')), 'genre', 'xgenre', 'New').toString(), twelve('genre'));
assert.equal(cycleValue(url(`genre=New&${twelve('xgenre')}`), 'genre', 'xgenre', 'New').toString(), `genre=New&${twelve('xgenre')}`);
assert.equal(cycleValue(url(twelve('genre')), 'genre', 'xgenre', 'g0').getAll('xgenre').join(), 'g0');

// After a chip is removed: the one now in its place, else the one before, else none (-1).
assert.equal(chipToFocus(0, 2), 0);
assert.equal(chipToFocus(2, 2), 1);
assert.equal(chipToFocus(0, 0), -1);

// Episode buckets.
assert.equal(setEpisodes(url(''), 'short').toString(), 'epmin=1&epmax=6');
assert.equal(setEpisodes(url('epmax=6'), 'long').toString(), 'epmin=27');
assert.equal(setEpisodes(url('epmin=7&epmax=13'), '').toString(), '');
assert.equal(bucketOf(14, 26), 'two');
assert.equal(bucketOf(27, undefined), 'long');
assert.equal(bucketOf(3, 9), '');
assert.equal(bucketOf(undefined, undefined), '');

// One year stays the old `year` filter; a range is yfrom and yto, in order.
assert.equal(setYears(url('year=2001'), '2020', '2020').toString(), 'year=2020');
assert.equal(setYears(url('year=2001'), '2015', '2010').toString(), 'yfrom=2010&yto=2015');
assert.equal(setYears(url('yfrom=2001&yto=2002'), '2010', '').toString(), 'yfrom=2010');
assert.equal(setYears(url('year=2001'), '', '').toString(), '');

// Old links search as their saved rules do; an unknown order falls back.
const old = 'q=frieren&genre=Action&xgenre=Drama&format=TV&status=FINISHED&season=FALL&year=2023&score=70&studio=Madhouse';
assert.deepEqual(searchFromParams(url(old + '&page=4')), { ...searchFromRule(old), sort: DEFAULT_SORT });
assert.equal(searchFromParams(url('sort=NOPE')).sort, DEFAULT_SORT);
assert.equal(searchFromParams(url('sort=SCORE_DESC')).sort, 'SCORE_DESC');

// The hidden-gems row's link is the same search, and it can be saved.
assert.equal(searchFromParams(url('maxpop=30000')).maxPopularity, 30000);
assert.equal(searchFromRule(ruleFromSearch(url('score=75&maxpop=30000'))).maxPopularity, 30000);

// Browse rows only with nothing typed, filtered or ordered.
assert.equal(isBrowsing(url('')), true);
assert.equal(isBrowsing(url('page=2')), true);
for (const text of ['q=a', 'sort=SCORE_DESC', 'genre=Action', 'mine=0', 'unwatched=0']) assert.equal(isBrowsing(url(text)), false, text);

// Endless scrolling: when there is a next catalogue page.
const full = Array(50).fill(0);
const plainPages = { perPage: 50 };
assert.equal(nextPage([full], plainPages), 2);
assert.equal(nextPage([full, full.slice(1)], plainPages), undefined);
assert.equal(nextPage([[0]], { ...plainPages, loose: true }), 2, 'fallback and studio pages can be short');
assert.equal(nextPage([[]], { ...plainPages, loose: true }), undefined);
assert.equal(nextPage([[]], { ...plainPages, loose: true, emptyEnds: false }), 2);
// Studio pages cut down after the catalogue answered: two empty ones in a row end it.
const cut = { ...plainPages, loose: true, emptyEnds: false };
assert.equal(nextPage([[], []], cut), undefined);
assert.equal(nextPage([[0], []], cut), 3);
assert.equal(nextPage([[], [0]], cut), 3);
// Hidden titles never make it read more than the guard allows.
assert.equal(nextPage(Array(MAX_HIDDEN_PAGES).fill(full), { ...plainPages, cap: MAX_HIDDEN_PAGES }), undefined);
assert.equal(nextPage(Array(MAX_HIDDEN_PAGES - 1).fill(full), { ...plainPages, cap: MAX_HIDDEN_PAGES }), MAX_HIDDEN_PAGES);

console.log('discover: ok');
