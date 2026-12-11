#!/usr/bin/env node
// Tests for the shortcut registry, the history model behind back / forward, and the UI zoom steps.
//   node --experimental-strip-types scripts/nav-test.mjs
import assert from 'node:assert/strict';
import { GLOBAL_ACTIONS, comboOf, effectiveCombo as effective, lookupAction } from '../src/lib/shortcuts.ts';
import { ACTIONS, PLAYER_ACTIONS, cleanOverrides, conflictsFor, workingOverrides, formatCombo, resetAll, resetBinding, rowsFor, setBinding, validCombo } from '../src/lib/shortcutsFull.ts';
import { releasesHeldKey } from '../src/lib/playerKeys.ts';
import { canGoBack, leavesByGoingBack, canGoForward, startHistory, visit } from '../src/lib/navHistory.ts';
import { ZOOM_STEPS, parseZoom, stepZoom } from '../src/lib/zoom.ts';

const key = (k, mods = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });
const act = (scope, e, overrides = {}) => lookupAction(scope === 'global' ? GLOBAL_ACTIONS : PLAYER_ACTIONS, e, overrides)?.id ?? null;
const effectiveCombo = (id, o) => effective(ACTIONS, id, o);

// Registry: ids are unique, every default is valid and no scope uses one combo twice.
{
  const ids = new Set(ACTIONS.map((a) => a.id));
  assert.equal(ids.size, ACTIONS.length, 'ids are unique');
  for (const a of ACTIONS.filter((x) => !x.fixed)) assert.ok(validCombo(a.combo, a.scope), `${a.id} default ${a.combo} is valid`);
  const seen = new Set();
  for (const a of ACTIONS) {
    const k = `${a.scope}:${a.combo}`;
    assert.ok(!seen.has(k), `${k} used twice`);
    seen.add(k);
  }
}

// comboOf: letters keep Shift, punctuation and digits do not (the character already says it), Meta counts as Ctrl.
assert.equal(comboOf(key('K', { ctrlKey: true, shiftKey: true })), 'Ctrl+Shift+k');
assert.equal(comboOf(key('k', { metaKey: true })), 'Ctrl+k');
assert.equal(comboOf(key('?', { shiftKey: true })), '?');
assert.equal(comboOf(key(';', { shiftKey: true })), ';');
assert.equal(comboOf(key(' ')), 'Space');
assert.equal(comboOf(key('ArrowLeft', { shiftKey: true })), 'Shift+ArrowLeft');
assert.equal(comboOf(key('Shift', { shiftKey: true })), '', 'a modifier alone is no combo');
assert.equal(comboOf(key('+', { ctrlKey: true, shiftKey: true })), 'Ctrl++');

// Defaults keep the keys the player and the app always had.
assert.equal(act('global', key('k', { ctrlKey: true })), 'app.palette');
assert.equal(act('global', key('?', { shiftKey: true })), 'app.cheatSheet');
assert.equal(act('global', key('ArrowLeft', { altKey: true })), 'nav.back');
assert.equal(act('global', key('ArrowRight', { altKey: true })), 'nav.forward');
assert.equal(act('global', key('=', { ctrlKey: true })), 'zoom.in');
assert.equal(act('global', key('+', { ctrlKey: true, shiftKey: true })), 'zoom.in');
assert.equal(act('global', key('-', { ctrlKey: true })), 'zoom.out');
assert.equal(act('global', key('0', { ctrlKey: true })), 'zoom.reset');
assert.equal(act('player', key('k')), 'player.play');
assert.equal(act('player', key(' ')), 'player.holdPlay');
assert.equal(act('player', key(' ', { shiftKey: true })), null, 'Shift+Space was never play');
assert.equal(act('player', key('F', { shiftKey: true })), 'player.subSmaller');
assert.equal(act('player', key('f')), 'player.fullscreen');
assert.equal(act('player', key('g')), null, 'plain g does nothing');
assert.equal(act('player', key('z')), 'player.subEarlier');
assert.equal(act('player', key('Z', { shiftKey: true })), 'player.subLater');
assert.equal(act('player', key(';', { shiftKey: true })), 'player.lineBack', 'German layouts type ; with Shift');
assert.equal(act('player', key('N', { shiftKey: true })), 'player.nextEpisode');
assert.equal(act('player', key('n')), null);
assert.equal(act('player', key('ArrowLeft')), 'player.seekBack5');
assert.equal(act('player', key('ArrowLeft', { shiftKey: true })), 'player.seekBack30');
assert.equal(act('player', key('k', { ctrlKey: true })), null, 'the player stands down for Ctrl');
assert.equal(act('player', key('k', { ctrlKey: true }), {}), null);

// Overrides: a rebound key replaces the default, an unbound one frees it.
{
  const o = setBinding({}, 'player.mute', 'q');
  assert.equal(act('player', key('q'), o), 'player.mute');
  assert.equal(act('player', key('m'), o), null, 'the old key no longer mutes');
  assert.equal(effectiveCombo('player.mute', o), 'q');
  const cleared = setBinding({}, 'player.mute', null);
  assert.equal(act('player', key('m'), cleared), null);
  assert.equal(effectiveCombo('player.mute', cleared), null);
  assert.deepEqual(setBinding(o, 'player.mute', 'm'), {}, 'back to the default drops the override');
  assert.deepEqual(resetBinding(o, 'player.mute'), {});
  assert.deepEqual(resetAll(), {});
  // setBinding does not change what it was given.
  assert.deepEqual(o, { 'player.mute': 'q' });
}

// Conflicts: the same combo in the same scope only.
{
  assert.deepEqual(conflictsFor('player.mute', 'f', {}).map((a) => a.id), ['player.fullscreen']);
  assert.deepEqual(conflictsFor('player.mute', 'm', {}), [], 'its own key is no conflict');
  assert.deepEqual(conflictsFor('player.mute', 'Ctrl+k', {}).map((a) => a.id), ['app.palette'], 'the app\'s key counts too');
  assert.deepEqual(conflictsFor('player.mute', '?', {}).map((a) => a.id), ['app.cheatSheet']);
  const o = setBinding({}, 'player.mute', 'x');
  assert.deepEqual(conflictsFor('player.skip', 'x', o).map((a) => a.id), ['player.mute']);
  assert.deepEqual(conflictsFor('player.skip', 'm', o), [], 'the freed key is free');
}

// Loading: unknown ids, invalid combos and a fixed action are ignored; a default is not kept.
{
  const clean = cleanOverrides({
    'player.mute': 'Q',
    'no.such.action': 'x',
    'player.fullscreen': 'Ctrl+f',
    'player.skip': 5,
    'player.play': null,
    'player.mini': 'i',
    'player.skipNow': 'x',
    'nav.back': 'Alt+ArrowUp',
    'zoom.in': 'z',
  });
  assert.deepEqual(clean, { 'player.mute': 'q', 'player.play': null, 'nav.back': 'Alt+ArrowUp' });
  assert.deepEqual(cleanOverrides(undefined), {});
  assert.deepEqual(cleanOverrides('x'), {});
  assert.deepEqual(cleanOverrides([1]), {});
}

// validCombo: no digits, Enter or Escape in the player; the app needs a modifier.
assert.ok(!validCombo('5', 'player'));
assert.ok(!validCombo('Escape', 'player'));
assert.ok(!validCombo('Enter', 'player'));
assert.ok(!validCombo('Ctrl+q', 'player'));
assert.ok(!validCombo('q', 'global'));
assert.ok(validCombo('Ctrl+Shift+q', 'global'));
assert.ok(validCombo('Shift+q', 'player'));
assert.ok(!validCombo('', 'player'));
assert.ok(!validCombo('Shift', 'player'));

assert.deepEqual(formatCombo('Ctrl+k'), ['Ctrl', 'K']);
assert.deepEqual(formatCombo('Shift+ArrowLeft'), ['Shift', '←']);
assert.deepEqual(formatCombo('Space'), ['Space']);

// The cheat sheet rows: pairs share a row, the hold note follows the Space key, a rebound key shows.
{
  const rows = rowsFor('player', setBinding({}, 'player.mute', 'q'));
  assert.deepEqual(rows.find((r) => r.label === 'hotkeyCheatSheet.playPause').combos, ['Space', 'k']);
  assert.deepEqual(rows.find((r) => r.hold).combos, ['Space']);
  assert.deepEqual(rows.find((r) => r.label === 'hotkeyCheatSheet.mute').combos, ['q']);
  assert.deepEqual(rows.find((r) => r.label === 'hotkeyCheatSheet.seek5').combos, ['ArrowLeft', 'ArrowRight']);
  assert.deepEqual(rowsFor('global', setBinding({}, 'zoom.in', null)).find((r) => r.label === 'zoom.in').combos, []);
}

// History: forward is possible only after going back; a new visit cuts the forward entries.
{
  let h = startHistory('a');
  assert.ok(!canGoBack(h) && !canGoForward(h));
  h = visit(h, 'b', 'PUSH');
  h = visit(h, 'c', 'PUSH');
  assert.ok(canGoBack(h) && !canGoForward(h));
  h = visit(h, 'b', 'POP');
  assert.ok(canGoBack(h) && canGoForward(h));
  h = visit(h, 'a', 'POP');
  assert.ok(!canGoBack(h) && canGoForward(h));
  h = visit(h, 'd', 'PUSH');
  assert.ok(!canGoForward(h), 'a new page cuts the forward entries');
  assert.deepEqual(h.keys, ['a', 'd']);
  h = visit(h, 'e', 'REPLACE');
  assert.deepEqual(h.keys, ['a', 'e']);
  assert.equal(h.index, 1);
  assert.equal(visit(h, 'e', 'PUSH'), h, 'the same entry again changes nothing');
  const lost = visit(h, 'zzz', 'POP');
  assert.deepEqual(lost.keys, ['zzz'], 'an unknown entry starts over');
}

// Zoom: steps 80 to 150, the next one up or down, never past the ends; stored junk falls back to 100.
{
  assert.deepEqual([...ZOOM_STEPS], [80, 90, 100, 110, 125, 150]);
  assert.equal(stepZoom(100, 1), 110);
  assert.equal(stepZoom(110, 1), 125);
  assert.equal(stepZoom(150, 1), 150);
  assert.equal(stepZoom(80, -1), 80);
  assert.equal(stepZoom(100, -1), 90);
  assert.equal(stepZoom(115, 1), 125, 'between steps, the next step up');
  assert.equal(stepZoom(115, -1), 110, 'between steps, the next step down');
  assert.equal(parseZoom(125), 125);
  assert.equal(parseZoom('125'), 125);
  assert.equal(parseZoom(113), 110, 'the nearest step');
  assert.equal(parseZoom(500), 150);
  assert.equal(parseZoom(1), 80);
  assert.equal(parseZoom(undefined), 100);
  assert.equal(parseZoom('abc'), 100);
  assert.equal(parseZoom(NaN), 100);
}

// 5: keys that always ignored Shift still do; an explicit Shift combo wins.
assert.equal(act('player', key('J', { shiftKey: true })), 'player.seekBack10');
assert.equal(act('player', key('ArrowUp', { shiftKey: true })), 'player.volUp');
assert.equal(act('player', key('Backspace', { shiftKey: true })), 'player.resetSpeed');
assert.equal(act('player', key('Home', { shiftKey: true })), 'player.start');
assert.equal(act('player', key('End', { shiftKey: true })), 'player.end');
assert.equal(act('player', key('m', { shiftKey: true })), null, 'M never worked with Shift');
assert.equal(act('player', key('.', { shiftKey: true })), 'player.frameNext');
assert.equal(act('player', key('J', { shiftKey: true }), { 'player.mute': 'Shift+j' }), 'player.mute');

// 6: a release matches the held key by name in any case, or by its place.
assert.ok(releasesHeldKey({ key: ' ', code: 'Space' }, { key: ' ', code: 'Space' }));
assert.ok(releasesHeldKey({ key: 'K', code: 'KeyK' }, { key: 'k', code: 'KeyK' }));
assert.ok(releasesHeldKey({ key: 'Q', code: 'Quote' }, { key: 'q', code: 'KeyP' }));
assert.ok(!releasesHeldKey({ key: 'j', code: 'KeyJ' }, { key: 'k', code: 'KeyK' }));

// 7: the keys in force are the valid ones; one that another action already has falls back to its default.
{
  const w = workingOverrides({ 'player.mute': 'f', 'player.skip': 'x', 'player.mini': 'Ctrl+q', 'nobody': 'z', 'player.mini2': 1 });
  assert.deepEqual(w, { 'player.skip': 'x' });
  assert.deepEqual(workingOverrides({ 'player.mute': '?' }), {}, 'the app owns ?');
  assert.deepEqual(workingOverrides({ 'player.fullscreen': null, 'player.mute': 'f' }), { 'player.fullscreen': null, 'player.mute': 'f' }, 'a freed key can be taken');
  assert.deepEqual(workingOverrides({ 'player.mute': 'x', 'player.skip': 'x' }), { 'player.mute': 'x' }, 'two on one key: the first keeps it');
  assert.deepEqual(workingOverrides('junk'), {});
}

// 8: text-editing combos cannot be bound.
for (const c of ['Ctrl+c', 'Ctrl+v', 'Ctrl+x', 'Ctrl+a', 'Ctrl+z', 'Ctrl+y']) assert.ok(!validCombo(c, 'global'), c);
assert.ok(validCombo('Ctrl+Shift+q', 'global'));

// 9: Esc goes back only when the entry before is that anime's page.
assert.ok(leavesByGoingBack('/detail/12', 12));
assert.ok(!leavesByGoingBack('/detail/13', 12));
assert.ok(!leavesByGoingBack('/', 12));
assert.ok(!leavesByGoingBack(undefined, 12));
assert.ok(leavesByGoingBack('/detail/-100000042', -100000042), 'a stand-in id');

// Round 2: what the screens show is what the handlers use; a clashing bind is refused, not stored.
{
  const stored = { 'player.mute': 'f', 'nav.back': 'Ctrl+k', 'player.skip': 'x' };
  const working = workingOverrides(stored);
  const shown = (scope) => rowsFor(scope, working);
  assert.deepEqual(shown('player').find((r) => r.label === 'hotkeyCheatSheet.mute').combos, ['m'], 'Mute shows M, not F');
  assert.deepEqual(shown('global').find((r) => r.label === 'nav.back').combos, ['Alt+ArrowLeft']);
  assert.equal(act('player', key('f'), working), 'player.fullscreen');
  assert.equal(act('player', key('m'), working), 'player.mute');
  assert.equal(act('player', key('x'), working), 'player.skip');
  assert.deepEqual(shown('player').find((r) => r.label === 'hotkeyCheatSheet.skip').combos, ['x']);
  // Settings: a key another action has is refused (nothing to store); once that one is freed it can be taken.
  assert.equal(conflictsFor('player.mute', 'f', working).length, 1);
  assert.equal(conflictsFor('player.mute', 'f', { ...working, 'player.fullscreen': null }).length, 0);
  assert.equal(conflictsFor('nav.back', 'Ctrl+k', working).length, 1);
}

console.log('nav-test: ok');
