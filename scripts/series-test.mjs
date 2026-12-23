// Checks the "same series" rules (src/lib/series.ts).
// Run with: node --experimental-strip-types scripts/series-test.mjs
import assert from 'node:assert/strict';
import { airedEpisodes, buildSeriesIndex, seriesMembers } from '../src/lib/series.ts';

const node = (id, format = 'TV') => ({ id, format, title: { romaji: `#${id}` } });
const edge = (relationType, id, format) => ({ relationType, node: node(id, format) });
const details = (id, ...edges) => ({ ...node(id), relations: { edges } });

const s1 = details(1, edge('SEQUEL', 2), edge('SIDE_STORY', 10, 'OVA'), edge('SPIN_OFF', 50), edge('ADAPTATION', 90, 'MANGA'), edge('CHARACTER', 60), edge('ALTERNATIVE', 91, 'MANGA'));
const s2 = details(2, edge('PREQUEL', 1), edge('SEQUEL', 3));
const ova = details(10, edge('PARENT', 1));
const index = buildSeriesIndex([s2, s1, ova, details(7)]);

// Links are followed in both directions and across entries.
assert.ok(index.sameSeries(3, 10));
assert.equal(index.seriesKeyOf(3), index.seriesKeyOf(1));
// Spin-offs, shared characters and print entries do not join a series.
for (const other of [50, 60, 90, 91, 7]) assert.ok(!index.sameSeries(1, other), `${other}`);
// A title without relation data is a series of its own.
assert.equal(index.seriesKeyOf(999), 999);
assert.ok(index.sameSeries(999, 999));
// The first (best-ranked) entry of each series stays.
assert.deepEqual(
  index.collapseToOnePerSeries([{ id: 3 }, { id: 7 }, { id: 1 }, { id: 999 }]).map((e) => e.id),
  [3, 7, 999]
);

// The dialog's list: the watch order, then what the fetched entries link besides.
const members = seriesMembers([s1, s2], new Map([[1, details(1, edge('SUMMARY', 11, 'MOVIE'), edge('SEQUEL', 2), edge('SPIN_OFF', 50))]]));
assert.deepEqual(members.map((m) => m.id), [1, 2, 11]);

// Only episodes known to have aired.
assert.deepEqual(airedEpisodes({ status: 'FINISHED', episodes: 3 }), [1, 2, 3]);
assert.deepEqual(airedEpisodes({ status: 'RELEASING', episodes: 12, nextAiringEpisode: { episode: 3 } }), [1, 2]);
for (const unknown of [
  { status: 'FINISHED', episodes: null },
  { status: 'RELEASING', episodes: 12 },
  { status: 'HIATUS', episodes: 12 },
  { status: 'CANCELLED', episodes: 12 },
  { status: 'NOT_YET_RELEASED', episodes: 12 },
  null,
]) assert.deepEqual(airedEpisodes(unknown), []);

console.log('series: ok');
