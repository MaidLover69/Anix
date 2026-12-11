#!/usr/bin/env node
// Tests for the tab model (src/lib/tabs.ts) and the tab keys in the shortcut registry.
//   node --experimental-strip-types scripts/tabs-test.mjs
import assert from 'node:assert/strict';
import * as T from '../src/lib/tabs.ts';
import { GLOBAL_ACTIONS, lookupAction, resolveGlobalKey } from '../src/lib/shortcuts.ts';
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

// Ctrl+1…9: the digit typed, else the key's position when nothing is bound to what it types; a bound key wins.
{
  const e = (k, code, mods = {}) => ({ ...key(k, { ctrlKey: true, ...mods }), code });
  const r = (ev) => {
    const hit = resolveGlobalKey(ev, {});
    return hit === null ? null : 'tab' in hit ? `tab${hit.tab}` : hit.action.id;
  };
  assert.equal(r(e('1', 'Digit1')), 'tab1');
  assert.equal(r(e('1', 'Digit1', { shiftKey: true })), 'tab1', 'Shift is ignored');
  assert.equal(r(e('&', 'Digit1')), 'tab1', 'AZERTY');
  assert.equal(r(e('!', 'Digit1', { shiftKey: true })), 'tab1', 'QWERTY Ctrl+Shift+1');
  assert.equal(r(e('1', 'Numpad1')), 'tab1');
  assert.equal(r(e('9', 'Numpad9')), 'tab9');
  assert.equal(r(e('-', 'Digit6')), 'zoom.out', 'AZERTY Ctrl+-');
  assert.equal(r(e('+', 'Digit7')), 'zoom.in', 'BÉPO Ctrl++');
  assert.equal(r(e('=', 'Digit8')), 'zoom.in');
  assert.equal(r(e('0', 'Digit0')), 'zoom.reset');
  assert.equal(r(e('3', 'Digit3', { altKey: true })), null);
  assert.equal(r({ ...key('3'), code: 'Digit3' }), null, 'needs Ctrl');
  assert.equal(r(e('t', 'KeyT')), 'tabs.new');
  assert.deepEqual(conflictsFor('zoom.in', 'Ctrl+5', {}).map((a) => a.id), ['tabs.jump']);
  assert.deepEqual(conflictsFor('zoom.in', 'Ctrl+0', {}).map((a) => a.id), ['zoom.reset']);
  assert.equal('zoom.in' in workingOverrides({ 'zoom.in': 'Ctrl+5' }), false, 'Ctrl+5 stays the tab key');
  assert.equal(workingOverrides({ 'zoom.in': 'Ctrl+q' })['zoom.in'], 'Ctrl+q');
}

// The router glue, with a fake router that answers at once: same-page entries of different tabs still move the router.
{
  let shown;
  const c = T.createTabsController((t) => (shown = t));
  const log = [];
  const scroll = new Map();
  const here = () => T.currentEntry(c.get()).id;
  c.setNavigator((path) => log.push(`${path} restored=${c.routerMoved(path, 'REPLACE')}`));
  scroll.set(here(), 900);
  c.act((s) => T.openTab(s, '/', true)); // Ctrl+T on Home
  assert.deepEqual(log, ['/ restored=true'], 'a new tab on the same page still moves the router');
  assert.equal(shown, c.get());
  assert.equal(scroll.get(here()) ?? 0, 0, 'the new tab starts at the top');
  scroll.set(here(), 100);
  c.act((s) => T.switchTab(s, 0));
  assert.equal(log.length, 2);
  assert.equal(scroll.get(here()), 900, 'switching back restores the first tab\'s scroll');
  c.act((s) => s);
  assert.equal(log.length, 2, 'nothing to show: no second move');
  assert.equal(c.routerMoved('/discover', 'PUSH'), false, 'a link click is the tab\'s own push');
  assert.equal(T.canBack(c.get()), true);
  c.act(T.goBack);
  assert.deepEqual([T.currentPath(c.get()), log.length], ['/', 3]);
  const id = here();
  assert.equal(c.routerMoved('/library', 'REPLACE'), false, 'a replace by the app changes the entry in place');
  assert.equal(here(), id);
}

// Tab keys in the strip, mirrored in right to left; mouse back / forward.
{
  assert.equal(T.tabKeyTarget('ArrowRight', false, 1, 3), 2);
  assert.equal(T.tabKeyTarget('ArrowLeft', false, 1, 3), 0);
  assert.equal(T.tabKeyTarget('ArrowLeft', true, 1, 3), 2, 'RTL: left is next');
  assert.equal(T.tabKeyTarget('ArrowRight', true, 1, 3), 0);
  assert.equal(T.tabKeyTarget('ArrowRight', false, 2, 3), -1, 'no wrap');
  assert.equal(T.tabKeyTarget('Home', true, 2, 3), 0);
  assert.equal(T.tabKeyTarget('End', false, 0, 3), 2);
  assert.equal(T.tabKeyTarget('a', false, 0, 3), -1);
  const up = (button) => ({ button, type: 'mouseup' });
  assert.deepEqual(T.mouseNavDecision(up(3), false, false), { prevent: true, go: 'back' });
  assert.deepEqual(T.mouseNavDecision(up(4), false, false), { prevent: true, go: 'forward' });
  assert.deepEqual(T.mouseNavDecision(up(3), true, false), { prevent: true, go: null }, 'in the player: nothing, never the webview');
  assert.deepEqual(T.mouseNavDecision(up(3), false, true), { prevent: true, go: null }, 'dialog open');
  assert.deepEqual(T.mouseNavDecision({ button: 3, type: 'mousedown' }, false, false), { prevent: true, go: null });
  assert.deepEqual(T.mouseNavDecision(up(0), false, false), { prevent: false, go: null });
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
