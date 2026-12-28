#!/usr/bin/env node
// Download ahead and delete after watching: which episodes, and when.
//   node --experimental-strip-types scripts/download-ahead-test.mjs
import assert from 'node:assert/strict';
import { dueDeletions, episodesAhead, holdsDownloads, isEntirelyLoaded, mayDownloadAhead, watchedDownloads } from '../src/lib/downloadAhead.ts';

// K episodes after N, never more, never past what has aired.
assert.deepEqual(episodesAhead(1, 3, 12), [2, 3, 4]);
assert.deepEqual(episodesAhead(4.5, 2, 12), [5, 6]);
assert.deepEqual(episodesAhead(10, 5, 11), [11]);
assert.deepEqual(episodesAhead(11, 2, 11), []);
assert.deepEqual(episodesAhead(1, 2, null), []); // not known to have aired
assert.deepEqual(episodesAhead(1, 0, 12), []); // off

// Only series in the list; at start only the ones being watched.
assert.equal(mayDownloadAhead('watching', null), false);
for (const status of ['CURRENT', 'PLANNING', 'COMPLETED', 'PAUSED', 'DROPPED']) assert.equal(mayDownloadAhead('watching', status), true);
assert.equal(mayDownloadAhead('start', 'CURRENT'), true);
assert.equal(mayDownloadAhead('start', 'PLANNING'), false);
assert.equal(mayDownloadAhead('start', null), false);

// Entirely loaded: the range holding the position reaches the end.
const ranges = (...list) => ({ length: list.length, start: (i) => list[i][0], end: (i) => list[i][1] });
assert.equal(isEntirelyLoaded(ranges([0, 100]), 40, 1400), false);
assert.equal(isEntirelyLoaded(ranges([1300, 1399]), 1360, 1400), true);
assert.equal(isEntirelyLoaded(ranges([0, 100], [1300, 1400]), 50, 1400), false); // another range reaches it
assert.equal(isEntirelyLoaded(ranges(), 0, 1400), false);
assert.equal(isEntirelyLoaded(ranges([0, 10]), 5, NaN), false);

// Delete after watching: finished downloads of that episode only; a file the user added is no row.
const rows = [
  { id: 'a', anilist_id: 1, episode_num: 2, category: 'sub', status: 'COMPLETED', file_path: '/d/a.mkv' },
  { id: 'b', anilist_id: 1, episode_num: 2, category: 'dub', status: 'COMPLETED', file_path: '/d/b.mkv' },
  { id: 'c', anilist_id: 1, episode_num: 3, category: 'sub', status: 'COMPLETED', file_path: '/d/c.mkv' },
  { id: 'q', anilist_id: 1, episode_num: 2, category: 'sub', status: 'QUEUED', file_path: null },
];
const episode = { anilistId: 1, episodeNumber: 2, category: 'sub' };
assert.deepEqual(watchedDownloads(rows, episode), ['a']); // streamed
assert.deepEqual(watchedDownloads(rows, { ...episode, localFile: '/d/b.mkv' }), ['b']); // played from the file
assert.deepEqual(watchedDownloads(rows, { ...episode, localFile: '/home/me/own.mkv' }), []);

// Never the episode that is open (playing or being resumed).
const marks = [{ id: 'a', episode: '1:2' }, { id: 'c', episode: '1:3' }];
assert.deepEqual(dueDeletions(marks, '1:2'), ['c']);
assert.deepEqual(dueDeletions(marks, null), ['a', 'c']);
// Downloads wait only while an episode is being streamed and something still loads.
const streaming = { open: true, local: false, loaded: false, idle: 0 };
assert.equal(holdsDownloads(streaming), true);
assert.equal(holdsDownloads({ ...streaming, idle: 1 }), false); // error screen, or the external player closed
for (const off of [{ open: false }, { local: true }, { loaded: true }]) assert.equal(holdsDownloads({ ...streaming, ...off }), false);
console.log('download-ahead-test: ok');
