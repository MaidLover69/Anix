// Checks Library › My List (src/lib/myList.ts): the merge, filter, sort, play rule and old links.
// Run with: node --experimental-strip-types scripts/my-list-test.mjs
import assert from 'node:assert/strict';
import { filterMyList, libraryView, mergeMyList, parseSort, parseStatus, resumeEntry } from '../src/lib/myList.ts';

const local = (anilist_id, title, status, extra = {}) => ({
  anilist_id, title, cover: null, format: 'TV', average_score: null, added_at: anilist_id, status, synced: true, episodes: 12, ...extra,
});
const remote = (id, title, status, extra = {}) => ({
  id, title, status, progress: 0, score: 0, cover: null, format_str: 'TV', total_episodes: null, average_score: null, ...extra,
});
const comick = (hid, title, status, extra = {}) => ({
  hid, title, status, progress: null, rating: null, cover_url: null, total_units: null, url: `https://example.test/${hid}`, ...extra,
});
const seen = (anilist_id, episode_number, updated_at, position_ms = 10) => ({
  anilist_id, title: `#${anilist_id}`, cover: null, episode_number, position_ms, duration_ms: 100, updated_at, category: 'sub', provider: 'p',
});

const freeze = (rows) => Object.freeze(rows.map((r) => Object.freeze(r)));
const watchlist = freeze([
  local(1, 'Alpha', 'PLANNING'),
  local(2, 'Beta: The Second!', 'CURRENT'),
  local(3, 'Gamma', 'DROPPED', { synced: false }),
]);
const anilist = freeze([
  remote(1, 'Alpha', 'CURRENT', { progress: 4, score: 7, total_episodes: 24 }),
  remote(3, 'Gamma', 'CURRENT', { progress: 2 }),
  remote(4, 'Delta', 'REPEATING', { score: 9 }),
]);
const comicks = freeze([
  comick('a', 'beta the second', 1),
  comick('b', 'Epsilon', 5, { progress: { number: '3' }, rating: 8 }),
]);
const history = freeze([seen(2, 5, 500), seen(1, 3, 900)]);

const all = mergeMyList(watchlist, anilist, comicks, history);
const by = (key) => all.find((e) => e.key === key);

// One card per AniList id; a Comick title already listed is not added again.
assert.deepEqual(all.map((e) => e.key).sort(), ['1', '2', '3', '4', 'comick-b']);
// The tracker's status, progress and score win...
assert.deepEqual([by('1').status, by('1').progress, by('1').score, by('1').total], ['CURRENT', 4, 7, 24]);
// ...except over a status changed here and not sent yet. A rewatch is Watching.
assert.equal(by('3').status, 'DROPPED');
assert.equal(by('4').status, 'CURRENT');
// Without a tracker entry, progress comes from the watch history, or stays unknown.
assert.deepEqual([by('2').progress, by('2').total], [5, 12]);
assert.equal(mergeMyList(watchlist, [], [], []).find((e) => e.key === '2').progress, null);
// A Comick card keeps its link and has no AniList id.
assert.deepEqual([by('comick-b').id, by('comick-b').status, by('comick-b').progress, by('comick-b').url], [null, 'PLANNING', 3, 'https://example.test/b']);

const keys = (status, query, sort) => filterMyList(all, { status, query, sort }).map((e) => e.key);
assert.deepEqual(keys('CURRENT', '', 'added'), ['2', '1', '4']);
assert.deepEqual(keys('CURRENT', '', 'watched'), ['1', '2', '4']);
assert.deepEqual(keys('ALL', '', 'title'), ['1', '2', '4', 'comick-b', '3']);
assert.deepEqual(keys('ALL', '', 'score').slice(0, 3), ['4', 'comick-b', '1']);
assert.deepEqual(keys('ALL', '  ALPH ', 'added'), ['1']);
assert.deepEqual(all.map((e) => e.key)[0], '1', 'sorting does not reorder the input');

// The play button: resumes an unfinished history entry, else the anime page (null).
const finished = (h) => h.position_ms / h.duration_ms >= 0.9;
assert.equal(resumeEntry(by('2'), finished).episode_number, 5);
assert.equal(resumeEntry(by('1'), finished), null, 'the tracker is ahead of this device');
assert.equal(resumeEntry(by('4'), finished), null);
assert.equal(resumeEntry(mergeMyList(watchlist, [], [], [seen(2, 5, 1, 99)])[1], finished), null);

assert.equal(parseStatus(null), 'CURRENT');
assert.equal(parseStatus('ALL'), 'ALL');
assert.equal(parseStatus('nonsense'), 'CURRENT');
assert.equal(parseSort('score'), 'score');
assert.equal(parseSort('x'), 'added');

// Old links keep working.
const view = (tab, extra = '') => libraryView(new URLSearchParams(tab === null ? extra : `tab=${tab}${extra}`));
for (const tab of [null, 'watchlist', 'anilist', 'comick', 'junk']) assert.equal(view(tab), 'list', String(tab));
assert.equal(view('playlists', '&playlist=x'), 'playlists');
assert.equal(view('history'), 'history');
assert.equal(view('history', '&view=stats'), 'stats');
assert.equal(view('stats'), 'stats');
assert.equal(view('local'), 'local');
assert.equal(view('downloads'), 'downloads');

console.log('my-list-test: ok');
