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

console.log('embedded subs: ok');
