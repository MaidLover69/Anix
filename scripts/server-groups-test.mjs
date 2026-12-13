#!/usr/bin/env node
// Wave 9 D: the player's server list grouped by subtitle kind (pure rules).
//   node --experimental-strip-types scripts/server-groups-test.mjs
import assert from 'node:assert/strict';
import { groupBySubtitles, hasOwnSubtitleTracks, manifestSubtitles, retryStillWanted, serverKind } from '../src/lib/serverGroups.ts';

// The manifest field: only hard, soft and both count; anything else is unknown.
for (const value of ['hard', 'soft', 'both']) assert.equal(manifestSubtitles(value), value);
for (const value of [undefined, null, '', 'HARD', 'burned', 1, {}, ['hard']]) assert.equal(manifestSubtitles(value), null, String(value));

// A stream with subtitle files is soft, whatever the manifest says.
assert.deepEqual(serverKind('sub', { tracks: true }, 'hard'), { kind: 'soft', guess: false });
assert.deepEqual(serverKind('sub', { tracks: false, variant: 's-sub' }, undefined), { kind: 'soft', guess: false });
// Without subtitle files: burned-in, a guess unless the plugin or its manifest says so.
assert.deepEqual(serverKind('sub', { tracks: false }, undefined), { kind: 'hard', guess: true });
assert.deepEqual(serverKind('sub', { tracks: false }, 'soft'), { kind: 'hard', guess: true });
assert.deepEqual(serverKind('sub', { tracks: false }, 'junk'), { kind: 'hard', guess: true });
assert.deepEqual(serverKind('sub', { tracks: false }, 'hard'), { kind: 'hard', guess: false });
assert.deepEqual(serverKind('sub', { tracks: false }, 'both'), { kind: 'hard', guess: false });
assert.deepEqual(serverKind('sub', { tracks: false, variant: 'h-sub' }, undefined), { kind: 'hard', guess: false });
// Not played in this visit: the manifest alone, "both" and nothing are not known.
assert.deepEqual(serverKind('sub', undefined, 'hard'), { kind: 'hard', guess: false });
assert.deepEqual(serverKind('sub', undefined, 'soft'), { kind: 'soft', guess: false });
assert.deepEqual(serverKind('sub', undefined, 'both'), { kind: 'unknown', guess: false });
assert.deepEqual(serverKind('sub', undefined, undefined), { kind: 'unknown', guess: false });
// Dubs keep the list as it was.
assert.equal(serverKind('dub', { tracks: false }, 'hard'), null);
assert.equal(serverKind('dub', { tracks: true }, 'soft'), null);

// Grouping: burned-in, soft, not known; order kept inside a group; empty groups left out.
const kinds = {
  a: { kind: 'soft', guess: false },
  b: { kind: 'hard', guess: true },
  c: { kind: 'unknown', guess: false },
  d: { kind: 'hard', guess: false },
  e: { kind: 'soft', guess: false },
};
assert.deepEqual(groupBySubtitles(Object.keys(kinds), (name) => kinds[name]), [
  { kind: 'hard', items: [{ item: 'b', guess: true }, { item: 'd', guess: false }] },
  { kind: 'soft', items: [{ item: 'a', guess: false }, { item: 'e', guess: false }] },
  { kind: 'unknown', items: [{ item: 'c', guess: false }] },
]);
assert.deepEqual(groupBySubtitles(['a', 'e'], (name) => kinds[name]), [
  { kind: 'soft', items: [{ item: 'a', guess: false }, { item: 'e', guess: false }] },
]);
// Nothing known, or a dub: no grouping, the list stays as it was.
assert.equal(groupBySubtitles(['x', 'y'], () => ({ kind: 'unknown', guess: false })), null);
assert.equal(groupBySubtitles(['x', 'y'], () => null), null);
assert.equal(groupBySubtitles([], () => null), null);

// The stream's own subtitle tracks: hls.js renditions or mpv's tracks; provider files, dropped files and Off are not.
assert.equal(hasOwnSubtitleTracks([{ id: 'off' }, { id: 'hls:0' }]), true);
assert.equal(hasOwnSubtitleTracks([{ id: 'mpv:3' }]), true);
assert.equal(hasOwnSubtitleTracks([{ id: 'off' }, { id: 'ext:0' }, { id: 'file:0' }]), false);
assert.equal(hasOwnSubtitleTracks([]), false);

// "Try all servers again": the answer is dropped once the player closed, moved or changed server.
const place = { open: true, route: '/watch/21/1?cat=sub#sub', serving: 'a' };
assert.equal(retryStillWanted(place, { ...place }), true);
assert.equal(retryStillWanted(place, { ...place, open: false }), false, 'closed (Back, corner closed)');
assert.equal(retryStillWanted(place, { ...place, route: '/watch/21/1?cat=sub&prov=b#sub' }), false, 'a server picked by hand');
assert.equal(retryStillWanted(place, { ...place, route: '/watch/21/2?cat=sub#sub' }), false, 'another episode');
assert.equal(retryStillWanted(place, { ...place, route: '/watch/21/1?cat=sub#dub' }), false, 'another audio');
assert.equal(retryStillWanted(place, { ...place, serving: 'c' }), false, 'another server took over');
assert.equal(retryStillWanted({ ...place, serving: null }, { ...place, serving: null }), true, 'nothing played before or after');

console.log('server-groups-test: ok');
