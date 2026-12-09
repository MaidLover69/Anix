#!/usr/bin/env node
// Where the next stream starts after one failed in the embedded player.
//   node --experimental-strip-types scripts/mpv-resume-test.mjs
import assert from 'node:assert/strict';
import { startAfterFailure } from '../src/lib/mpvResume.ts';

// The saved start is used when nothing played.
assert.equal(startAfterFailure(30, 0), 30);
assert.equal(startAfterFailure(0, Number.NaN), 0);
// A stream that died at 12:30 hands over its position, not the position the episode opened at.
assert.equal(startAfterFailure(30, 750), 750);
assert.equal(startAfterFailure(0, 750), 750);
// A failed position that lies before the saved start (a seek back) still wins: it is where playback was.
assert.equal(startAfterFailure(600, 20), 20);
console.log('mpv resume: ok');
