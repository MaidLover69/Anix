#!/usr/bin/env node
// A stale search reply must not replace a confirmed local-library match.
//   node --experimental-strip-types scripts/merge-matches-test.mjs
import assert from 'node:assert/strict';
import { mergeMatches } from '../src/lib/mergeMatches.ts';

const m = (key, status, id) => ({ key, status, media: { id }, candidates: [], updated_at: 1 });
const current = { a: m('a', 'confirmed', 1), b: m('b', 'auto', 2) };
const next = mergeMatches(current, [m('a', 'auto', 9), m('b', 'confirmed', 3), m('c', 'none', 4)]);
assert.equal(next.a.media.id, 1, 'confirmed stays');
assert.equal(next.b.status, 'confirmed', 'auto becomes confirmed');
assert.equal(next.c.status, 'none');
assert.equal(mergeMatches(current, [m('a', 'confirmed', 5)]).a.media.id, 5, 'a new confirmation replaces');
assert.equal(current.a.media.id, 1, 'input untouched');
console.log('merge-matches-test: ok');
