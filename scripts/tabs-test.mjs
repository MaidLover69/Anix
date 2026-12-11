#!/usr/bin/env node
// Tests for the tab model (src/lib/tabs.ts) and the tab keys in the shortcut registry.
//   node --experimental-strip-types scripts/tabs-test.mjs
import assert from 'node:assert/strict';
import * as T from '../src/lib/tabs.ts';
import { GLOBAL_ACTIONS, lookupAction } from '../src/lib/shortcuts.ts';
import { ACTIONS, validCombo } from '../src/lib/shortcutsFull.ts';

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

console.log('tabs-test: ok');
