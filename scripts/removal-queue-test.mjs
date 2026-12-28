#!/usr/bin/env node
// Removals that wait for an Undo toast: nothing is deleted until the toast closes, Undo means nothing happened.
//   node --experimental-strip-types scripts/removal-queue-test.mjs
import assert from 'node:assert/strict';
import { createRemovalQueue } from '../src/lib/removalQueue.ts';

const calls = [];
const seen = [];
const q = createRemovalQueue((keys) => seen.push([...keys]));
const commit = (name) => async () => { calls.push(name); };

q.schedule('a', commit('a'));
assert.deepEqual(calls, [], 'scheduling deletes nothing');
assert.equal(q.has('a'), true);
assert.deepEqual([...q.keys()], ['a']);

assert.equal(q.cancel('a'), true, 'undo cancels');
assert.deepEqual(calls, [], 'undo: the backend was never called');
assert.equal(q.cancel('a'), false, 'a second undo does nothing');
assert.equal(await q.commitNow('a'), false, 'nothing left to commit after undo');

q.schedule('b', commit('b'));
assert.equal(await q.commitNow('b'), true);
assert.deepEqual(calls, ['b']);
assert.equal(q.has('b'), false);
assert.equal(await q.commitNow('b'), false, 'committed once only');

// Scheduling a key again replaces the first removal (only the last one runs).
q.schedule('c', commit('c1'));
q.schedule('c', commit('c2'));
await q.commitNow('c');
assert.deepEqual(calls, ['b', 'c2']);

// flush commits everything still waiting (window close, page hide).
q.schedule('d', commit('d'));
q.schedule('e', commit('e'));
await q.flush();
assert.deepEqual(calls.slice(2).sort(), ['d', 'e']);
assert.equal(q.keys().length, 0);

// A failed commit is reported and the key is free again; the other removals still run.
const failures = [];
const q2 = createRemovalQueue(() => {});
q2.schedule('x', async () => { throw new Error('disk'); }, (err) => failures.push(err.message));
q2.schedule('y', commit('y'));
await q2.flush();
assert.deepEqual(failures, ['disk']);
assert.equal(calls.at(-1), 'y');
assert.equal(q2.has('x'), false);

// A stale toast (older token) never acts on a newer removal of the same item.
{
  const log = [];
  const q3 = createRemovalQueue(() => {});
  const first = q3.schedule('z', async () => { log.push('first'); });
  assert.equal(q3.cancel('z', first), true, 'undo of the first');
  const second = q3.schedule('z', async () => { log.push('second'); });
  assert.notEqual(first, second);
  assert.equal(q3.cancel('z', first), false, 'stale undo does nothing');
  assert.equal(await q3.commitNow('z', first), false, 'the first toast closing does not commit the second');
  assert.equal(q3.has('z'), true);
  assert.equal(await q3.commitNow('z', second), true);
  assert.deepEqual(log, ['second']);
}

// A removal stays listed (rows stay hidden) until its commit has finished.
{
  let listed = [];
  let finish;
  const q4 = createRemovalQueue((keys) => (listed = keys));
  q4.schedule('batch', () => new Promise((resolve) => (finish = resolve)));
  const done = q4.commitNow('batch');
  assert.deepEqual(listed, ['batch']);
  assert.equal(q4.cancel('batch'), false, 'too late to undo');
  assert.equal(await q4.commitNow('batch'), false, 'not run twice');
  finish();
  await done;
  assert.deepEqual(listed, []);
}

assert.ok(seen.length >= 6, 'listeners hear every change');
assert.deepEqual(seen.at(-1), [], 'ends empty');
console.log('removal-queue-test ok');
