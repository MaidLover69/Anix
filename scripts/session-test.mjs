#!/usr/bin/env node
// Tests for "On start, open: Last session" (src/lib/session.ts), with the real tab model.
//   node --experimental-strip-types scripts/session-test.mjs
import assert from 'node:assert/strict';
import { parseStartPage, parseSession, sessionWrite, shouldRestore } from '../src/lib/session.ts';
import * as T from '../src/lib/tabs.ts';

const facts = { startPage: 'last_session', safeMode: false, movedAway: false, restartRoute: false, deepLink: false };

// Unknown values are Home.
assert.equal(parseStartPage('last_session'), 'last_session');
for (const v of ['home', 'Last_Session', '', null, undefined, 3, {}]) assert.equal(parseStartPage(v), 'home');

// Stored JSON: corrupt, missing or the wrong shape is ignored.
assert.equal(parseSession(null), null);
assert.equal(parseSession(''), null);
assert.equal(parseSession('{not json'), null);
assert.equal(parseSession('[1]'), null);
assert.equal(parseSession('{"tabs":"x"}'), null);
const saved = { tabs: [{ path: '/' }, { path: '/detail/5' }], active: 1 };
assert.deepEqual(parseSession(JSON.stringify(saved)), saved);

// The decision.
assert.equal(shouldRestore(facts), true);
assert.equal(shouldRestore({ ...facts, startPage: 'home' }), false);
assert.equal(shouldRestore({ ...facts, startPage: 'nonsense' }), false);
assert.equal(shouldRestore({ ...facts, safeMode: true }), false);
assert.equal(shouldRestore({ ...facts, movedAway: true }), false);
assert.equal(shouldRestore({ ...facts, deepLink: true }), false);
assert.equal(shouldRestore({ ...facts, restartRoute: true }), false, 'an engine restart route wins');

// The saving gate: nothing before the restore decision, the key removed for Home, the tabs after.
const snap = { tabs: [{ path: '/' }], active: 0 };
assert.equal(sessionWrite('last_session', false, snap), null);
assert.deepEqual(sessionWrite('last_session', true, snap), { save: JSON.stringify(snap) });
assert.deepEqual(sessionWrite('home', true, snap), { remove: true });
assert.deepEqual(sessionWrite('home', false, snap), { remove: true });
assert.deepEqual(sessionWrite('bogus', true, snap), { remove: true });

// A saved snapshot round-trips through the tab model; a playing video is never resumed.
const tabs = T.restoreSnapshot(parseSession(JSON.stringify({ tabs: [{ path: '/detail/5' }, { path: '/watch/5/2' }], active: 1 })));
assert.ok(tabs);
assert.equal(T.snapshotOf(tabs).tabs.length, 2);
assert.ok(!T.snapshotOf(tabs).tabs.some((t) => t.path.startsWith('/watch')));
assert.equal(T.restoreSnapshot(parseSession('{"tabs":[]}')), null);
console.log('session-test: ok');
