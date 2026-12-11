#!/usr/bin/env node
// Tests for "On start, open: Last session" (src/lib/session.ts), with the real tab model.
//   node --experimental-strip-types scripts/session-test.mjs
import assert from 'node:assert/strict';
import { parseStartPage, parseSession, sessionWrite, planStart, mayOverwrite, tabsChanged } from '../src/lib/session.ts';
import * as T from '../src/lib/tabs.ts';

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

// The restore plan (a pure function of what is known once the restart route has been awaited).
const stored = { tabs: [{ path: "/" }, { path: "/schedule" }], active: 1 };
const facts = { startPage: 'last_session', safeMode: false, saved: stored, currentPath: "/", route: null, deepLinkPath: null };
const none = { kind: 'none' };
assert.deepEqual(planStart(facts), { restore: true, extra: none, routeHandled: false });
assert.equal(planStart({ ...facts, startPage: 'home' }).restore, false);
assert.equal(planStart({ ...facts, startPage: 'nonsense' }).restore, false);
assert.equal(planStart({ ...facts, saved: null }).restore, false, 'nothing saved: the first screen stays');
assert.equal(planStart({ ...facts, saved: { tabs: 'x' } }).restore, false);
// A restart route: restored, then a tab of its own; the dialog is told not to navigate.
assert.deepEqual(planStart({ ...facts, route: '/settings' }), { restore: true, extra: { kind: 'open', path: '/settings' }, routeHandled: true });
// A /watch route never resumes a video.
assert.deepEqual(planStart({ ...facts, route: '/watch/5/2' }).extra, { kind: 'open', path: '/detail/5' });
// A deep link at launch, or its page already shown.
assert.deepEqual(planStart({ ...facts, deepLinkPath: '/detail/9' }).extra, { kind: 'open', path: '/detail/9' });
assert.deepEqual(planStart({ ...facts, currentPath: '/detail/9' }).extra, { kind: 'open', path: '/detail/9' });
assert.equal(planStart({ ...facts, route: '/detail/1', deepLinkPath: '/detail/9' }).extra.path, '/detail/1', 'the restart route wins');
// Safe mode restores nothing.
assert.deepEqual(planStart({ ...facts, safeMode: true, route: '/settings' }), { restore: false, extra: none, routeHandled: false });
// A reload: the same page as the saved active tab restores only; another page gets its own tab.
assert.deepEqual(planStart({ ...facts, currentPath: '/schedule' }), { restore: true, extra: none, routeHandled: false });
assert.deepEqual(planStart({ ...facts, currentPath: '/library' }).extra, { kind: 'open', path: '/library' });
// Ten tabs already: the active tab shows it instead.
const full = { tabs: Array.from({ length: 10 }, (_, i) => ({ path: `/detail/${i + 1}` })), active: 3 };
assert.deepEqual(planStart({ ...facts, saved: full, route: '/settings' }).extra, { kind: 'replace', path: '/settings' });
assert.deepEqual(planStart({ ...facts, saved: { ...full, tabs: [...full.tabs, { path: '/library' }] }, route: '/settings' }).extra, { kind: 'replace', path: '/settings' });

// Safe mode: the stored session is not overwritten until the user opens, closes or switches a tab.
const base = { tabs: [{ path: '/' }], active: 0 };
assert.equal(tabsChanged(base, { tabs: [{ path: '/other' }], active: 0 }), false, 'a page change is not a tab change');
assert.equal(tabsChanged(base, { tabs: [{ path: '/' }, { path: '/' }], active: 1 }), true);
assert.equal(mayOverwrite(true, true, base, base), false);
assert.equal(mayOverwrite(true, true, base, { tabs: [{ path: '/' }, { path: '/' }], active: 0 }), true);
assert.equal(mayOverwrite(true, false, base, base), true);
assert.equal(mayOverwrite(false, false, base, base), false, 'not before the decision');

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
