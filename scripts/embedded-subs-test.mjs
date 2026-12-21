#!/usr/bin/env node
// A local file's own subtitle tracks are shown by mpv itself, not through their WebVTT copies.
//   node --experimental-strip-types scripts/embedded-subs-test.mjs
import assert from 'node:assert/strict';
import { defaultIndexIgnoringEmbedded, subtitleAtLoad } from '../src/lib/mpvSubtitles.ts';

const pickFirst = (list) => (list.length ? 0 : -1);
const off = 'off';

// One embedded item and nothing else: mpv follows its own track.
const only = [{ language: 'eng [Full Subtitles]', embedded: true }];
const idx = defaultIndexIgnoringEmbedded(only, pickFirst);
assert.equal(idx, -1);
assert.deepEqual(subtitleAtLoad(undefined, off, only.length, idx, false), { kind: 'follow' });

// A sidecar after an embedded copy keeps its place in the full list (ext:1).
const mixed = [{ language: 'eng [x]', embedded: true }, { language: 'en', embedded: false }];
assert.equal(defaultIndexIgnoringEmbedded(mixed, pickFirst), 1);
assert.equal(defaultIndexIgnoringEmbedded([], pickFirst), -1);

// A remembered `ext:N` that points at an embedded copy follows mpv's own track instead.
const isEmb = (i) => mixed[i].embedded === true;
assert.deepEqual(subtitleAtLoad('ext:0', off, mixed.length, 1, false, isEmb), { kind: 'follow' });
assert.deepEqual(subtitleAtLoad('ext:1', off, mixed.length, 1, false, isEmb), { kind: 'add', index: 1 });
// (defaultSubtitleIndex itself is not imported: useSubtitleTracks pulls in React and the i18n directory import.)
console.log('embedded subs: ok');
