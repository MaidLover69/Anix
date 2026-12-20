#!/usr/bin/env node
// Per-show volume and subtitle size (showChoices.ts).
//   node --experimental-strip-types scripts/show-levels-test.mjs
import assert from 'node:assert/strict';
import { choicesFor, withChoice, startVolume, startSubtitleSize, MAX_SHOW_CHOICES } from '../src/lib/showChoices.ts';

let map = withChoice({}, 7, { volume: 0.4, subtitleSize: 30 });
assert.deepEqual(choicesFor(map, 7), { volume: 0.4, subtitleSize: 30 });
assert.deepEqual(choicesFor(map, 8), {}, 'another show has nothing saved');
assert.equal(startVolume(choicesFor(map, 8), 0.9), 0.9, 'other shows use the default');
assert.equal(startVolume(choicesFor(map, 7), 0.9), 0.4);
assert.equal(startSubtitleSize(choicesFor(map, 7), 20), 30);
assert.equal(startSubtitleSize({}, 20), 20);
// merges, keeps other choices, clamps
map = withChoice(map, 7, { speed: 2, volume: 5, subtitleSize: 99 });
assert.deepEqual(choicesFor(map, 7), { speed: 2, volume: 1.3, subtitleSize: 40 });
map = withChoice(map, 7, { subtitleSize: 1 });
assert.equal(choicesFor(map, 7).subtitleSize, 12);
assert.equal(withChoice({}, 1, { volume: NaN }) && Object.keys(withChoice({}, 1, { volume: NaN })).length, 0);
// dub and sub are separate
map = withChoice(map, 7, { volume: 0.2 }, 'dub');
assert.equal(choicesFor(map, 7, 'sub').volume, 1.3);
assert.equal(choicesFor(map, 7, 'dub').volume, 0.2);
// capped, oldest dropped
let big = {};
for (let i = 1; i <= MAX_SHOW_CHOICES + 5; i++) big = withChoice(big, i, { volume: 0.5 });
assert.equal(Object.keys(big).length, MAX_SHOW_CHOICES);
assert.deepEqual(choicesFor(big, 1), {});
assert.deepEqual(choicesFor(big, MAX_SHOW_CHOICES + 5), { volume: 0.5 });
console.log('show-levels ok');
