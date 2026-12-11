#!/usr/bin/env node
// Tests for the tab model (src/lib/tabs.ts) and the tab keys in the shortcut registry.
//   node --experimental-strip-types scripts/tabs-test.mjs
import assert from 'node:assert/strict';
import * as T from '../src/lib/tabs.ts';
import { GLOBAL_ACTIONS, lookupAction, tabNumberOf } from '../src/lib/shortcuts.ts';
import { ACTIONS, conflictsFor, validCombo, workingOverrides } from '../src/lib/shortcutsFull.ts';

const paths = (s) => s.tabs.map((t) => t.stack[t.index].path);
const key = (k, mods = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });

// Start, open (foreground and background), limit.
{
  let s = T.startTabs();
  assert.deepEqual(paths(s), ['/']);
  s = T.openTab(s, '/library', false);
  assert.deepEqual([paths(s), s.active], [['/', '/library'], 0]);
  s = T.openTab(s, '/discover', true);
  assert.equal(s.active, 2);
  while (T.canOpen(s)) s = T.openTab(s, '/', false);
  assert.equal(s.tabs.length, T.MAX_TABS);
  assert.equal(T.openTab(s, '/x', true), s, 'at the limit nothing opens');
}

// Close: neighbour becomes active; last tab leaves a Home tab; ids stay unique.
{
  let s = T.startTabs(['/', '/library', '/discover'], 1);
  s = T.closeTab(s, 1);
  assert.deepEqual([paths(s), s.active], [['/', '/discover'], 1]);
  s = T.closeTab(s, 0);
  assert.deepEqual([paths(s), s.active], [['/discover'], 0]);
  s = T.closeTab(s, 0);
  assert.deepEqual([paths(s), s.active], [['/'], 0]);
  assert.equal(T.closeTab(s, 5), s);
  const b = T.startTabs(['/', '/library', '/discover'], 2);
  assert.equal(T.closeTab(b, 0).active, 1, 'closing a tab before the active one keeps it');
  assert.equal(T.closeTab(b, 2).active, 1, 'closing the last active tab selects the new last');
}

// Switch, cycle, number keys.
{
  const s = T.startTabs(['/', '/library', '/discover'], 0);
  assert.equal(T.cycleTab(s, -1).active, 2);
  assert.equal(T.cycleTab(T.switchTab(s, 2), 1).active, 0);
  assert.equal(T.tabByKey(s, 2).active, 1);
  assert.equal(T.tabByKey(s, 9).active, 2, '9 is the last tab');
  assert.equal(T.tabByKey(s, 7).active, 0, 'a number past the end does nothing');
}

// Per-tab history: push cuts forward, back / forward stay in the tab, replace keeps the entry id.
{
  let s = T.startTabs(['/', '/library']);
  s = T.pushPath(s, '/discover');
  s = T.pushPath(s, '/schedule');
  assert.equal(T.previousPathOf(s), '/discover');
  s = T.goBack(s);
  assert.deepEqual([T.currentPath(s), T.canBack(s), T.canForward(s)], ['/discover', true, true]);
  const id = T.currentEntry(s).id;
  s = T.replacePath(s, '/settings');
  assert.equal(T.currentEntry(s).id, id);
  s = T.pushPath(s, '/downloads');
  assert.equal(T.canForward(s), false, 'a push cuts the entries after it');
  s = T.switchTab(s, 1);
  assert.deepEqual([T.currentPath(s), T.canBack(s)], ['/library', false], 'the other tab has its own stack');
  assert.equal(T.goBack(s), s);
  assert.equal(T.pushPath(s, '/library'), s, 'the same page is no new entry');
}

// Known paths and restore.
{
  assert.equal(T.knownPath('/'), '/');
  assert.equal(T.knownPath('/settings?section=plugins'), '/settings?section=plugins');
  assert.equal(T.knownPath('/detail/154587'), '/detail/154587');
  assert.equal(T.knownPath('/detail/-300000099'), '/detail/-300000099');
  assert.equal(T.knownPath('/watch/154587/3'), '/detail/154587');
  assert.equal(T.knownPath('/watch/154587/3?x=1', true), '/watch/154587/3?x=1');
  for (const bad of ['/detail/abc', '/detail/0', '/watch/1/x', '/nope', 'library', '//evil.example', '/detail/1/2', 5, null, '/a b', `/${'a'.repeat(400)}`]) {
    assert.equal(T.knownPath(bad), null, String(bad));
  }
  const s = T.restoreSnapshot({ tabs: [{ path: '/library' }, { path: '/bogus' }, { path: '/watch/5/2' }, 'x', null], active: 2 });
  assert.deepEqual([paths(s), s.active], [['/library', '/detail/5'], 1]);
  assert.equal(T.canBack(s), false, 'restored tabs start with a fresh stack');
  assert.equal(T.restoreSnapshot({ tabs: [] }), null);
  assert.equal(T.restoreSnapshot('x'), null);
  assert.equal(T.restoreSnapshot({ tabs: [{ path: '/nope' }] }), null);
  const many = T.restoreSnapshot({ tabs: Array.from({ length: 25 }, () => ({ path: '/library' })), active: 20 });
  assert.deepEqual([many.tabs.length, many.active], [T.MAX_TABS, 0]);
  const snap = T.snapshotOf(T.pushPath(T.startTabs(['/', '/library'], 1), '/discover'));
  assert.deepEqual(snap, { tabs: [{ path: '/' }, { path: '/discover' }], active: 1 });
}

// Registry: the tab keys are there, valid and found by the key handler.
{
  const act = (e) => lookupAction(GLOBAL_ACTIONS, e, {})?.id ?? null;
  assert.equal(act(key('t', { ctrlKey: true })), 'tabs.new');
  assert.equal(act(key('w', { ctrlKey: true })), 'tabs.close');
  assert.equal(act(key('Tab', { ctrlKey: true })), 'tabs.next');
  assert.equal(act(key('Tab', { ctrlKey: true, shiftKey: true })), 'tabs.prev');
  assert.equal(act(key('Tab')), null);
  assert.equal(validCombo('Tab', 'global'), false);
  assert.equal(validCombo('Ctrl+Tab', 'global'), true);
  assert.ok(ACTIONS.some((a) => a.id === 'tabs.jump' && a.fixed));
}

// Ctrl+1…9 by physical key: AZERTY needs Shift for digits; a rebound key cannot take Ctrl+N.
{
  const e = (code, mods = {}) => ({ ...key('&', { ctrlKey: true, ...mods }), code });
  assert.equal(tabNumberOf(e('Digit1')), 1);
  assert.equal(tabNumberOf(e('Digit9', { shiftKey: true })), 9, 'Shift is ignored');
  assert.equal(tabNumberOf(e('Digit0')), null);
  assert.equal(tabNumberOf(e('Digit3', { altKey: true })), null);
  assert.equal(tabNumberOf({ ...key('3'), code: 'Digit3' }), null, 'needs Ctrl');
  assert.deepEqual(conflictsFor('zoom.in', 'Ctrl+5', {}).map((a) => a.id), ['tabs.jump']);
  assert.deepEqual(conflictsFor('zoom.in', 'Ctrl+0', {}).map((a) => a.id), ['zoom.reset']);
  assert.equal('zoom.in' in workingOverrides({ 'zoom.in': 'Ctrl+5' }), false, 'Ctrl+5 stays the tab key');
  assert.equal(workingOverrides({ 'zoom.in': 'Ctrl+q' })['zoom.in'], 'Ctrl+q');
}

// The router glue, with a fake router: same-page entries of different tabs still move the router.
{
  let tabs = T.startTabs();
  let glue = T.startGlue(tabs);
  const log = [];
  const moved = (path, type) => {
    const r = T.applyRouterMove(tabs, glue, path, type);
    tabs = r.tabs;
    glue = r.glue;
    return r.restored;
  };
  const show = () => {
    const plan = T.planShow(tabs, glue);
    glue = plan.glue;
    if (plan.to !== null) log.push(`${plan.to} restored=${moved(plan.to, 'REPLACE')}`); // the fake router answers at once
  };
  const scroll = new Map();
  const here = () => T.currentEntry(tabs).id;
  scroll.set(here(), 900);
  tabs = T.openTab(tabs, '/', true); // Ctrl+T on Home
  show();
  assert.deepEqual(log, ['/ restored=true'], 'a new tab on the same page still moves the router');
  assert.equal(scroll.get(here()) ?? 0, 0, 'the new tab starts at the top');
  scroll.set(here(), 100);
  tabs = T.switchTab(tabs, 0);
  show();
  assert.equal(log.length, 2);
  assert.equal(scroll.get(here()), 900, 'switching back restores the first tab\'s scroll');
  show();
  assert.equal(log.length, 2, 'nothing to show: no second move');
  // A link click is the tab's own push; back goes through the tab, not the router.
  assert.equal(moved('/discover', 'PUSH'), false);
  assert.equal(T.canBack(tabs), true);
  tabs = T.goBack(tabs);
  show();
  assert.deepEqual([T.currentPath(tabs), log.length], ['/', 3]);
  assert.equal(moved('/library', 'REPLACE'), false, 'a replace by the app changes the entry in place');
  assert.equal(T.currentEntry(tabs).id, here());
}

// Restore: new entry ids never reuse old ones (their saved scroll would come back).
{
  const old = T.startTabs(['/', '/library']);
  const fresh = T.restoreSnapshot({ tabs: [{ path: '/' }] }, old.next);
  const ids = new Set(old.tabs.flatMap((t) => t.stack.map((e) => e.id)));
  assert.ok(fresh.tabs.every((t) => t.stack.every((e) => !ids.has(e.id))));
  assert.ok(T.startTabs(['/'], 0, 7).tabs[0].stack[0].id === 7);
}

// Which clicks open a background tab.
{
  const ev = (type, button, mods = {}) => ({ type, button, ctrlKey: false, metaKey: false, ...mods });
  assert.equal(T.linkTabTarget(ev('auxclick', 1), '#/detail/12'), '/detail/12');
  assert.equal(T.linkTabTarget(ev('click', 0, { ctrlKey: true }), '#/watch/12/3'), '/watch/12/3');
  assert.equal(T.linkTabTarget(ev('click', 0, { metaKey: true }), '#/library'), '/library');
  assert.equal(T.linkTabTarget(ev('click', 0), '#/library'), null, 'a plain click navigates');
  assert.equal(T.linkTabTarget(ev('auxclick', 2), '#/library'), null, 'right button');
  assert.equal(T.linkTabTarget(ev('click', 1, { ctrlKey: true }), '#/library'), null);
  assert.equal(T.linkTabTarget(ev('auxclick', 1), 'https://example.com/'), null, 'external link');
  assert.equal(T.linkTabTarget(ev('auxclick', 1), '#/nope'), null);
  assert.equal(T.linkTabTarget(ev('auxclick', 1), null), null);
}

// Esc in the player goes back only when the entry before is that anime's page.
assert.ok(T.leavesByGoingBack('/detail/12', 12));
assert.ok(!T.leavesByGoingBack('/detail/13', 12));
assert.ok(!T.leavesByGoingBack('/', 12));
assert.ok(!T.leavesByGoingBack(undefined, 12));
assert.ok(T.leavesByGoingBack('/detail/-100000042', -100000042), 'a stand-in id');

console.log('tabs-test: ok');
