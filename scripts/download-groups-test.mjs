#!/usr/bin/env node
// Saved downloads grouped by series, and the rows a single or batch removal hides.
//   node --experimental-strip-types scripts/download-groups-test.mjs
import assert from 'node:assert/strict';
import { groupBySeries, hiddenDownloads } from '../src/components/downloads/groups.ts';

const row = (id, anilist_id, episode_num, series_cover = null) => ({ id, anilist_id, episode_num, series_cover, series_title: `S${anilist_id}` });
const groups = groupBySeries([row('a', 2, 3), row('b', 1, 1), row('c', 2, 1, 'x.jpg')]);
assert.deepEqual(groups.map((g) => g.id), [2, 1]);
assert.deepEqual(groups[0].episodes.map((e) => e.id), ['c', 'a']);
assert.equal(groups[0].cover, 'x.jpg');
assert.equal(groups[1].title, 'S1');

assert.deepEqual([...hiddenDownloads(['download:a', 'download:b,c', 'library:d'])], ['a', 'b', 'c']);
const sized = (id, anilist_id, file_size) => ({ ...row(id, anilist_id, 1), file_size });
const library = [sized('s', 1, 10), sized('b', 2, 30), sized('n', 3, null)];
assert.deepEqual(groupBySeries(library, true).map((g) => [g.id, g.bytes]), [[2, 30], [1, 10], [3, 0]]);
assert.deepEqual(groupBySeries(library).map((g) => g.id), [1, 2, 3]);
console.log('download-groups-test: ok');
