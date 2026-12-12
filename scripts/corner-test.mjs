#!/usr/bin/env node
// Tests for the corner player geometry (src/lib/corner.ts).
//   node --experimental-strip-types scripts/corner-test.mjs
import assert from 'node:assert/strict';
import * as C from '../src/lib/corner.ts';

// Content area of a 1280x800 window: 32 px title bar, 224 px sidebar.
const area = { left: 224, top: 32, right: 1280, bottom: 800 };

// Start corner is the bottom end: right in LTR, left in RTL.
{
  assert.equal(C.START_CORNER, 'bottom-end');
  const ltr = C.cornerBox(C.START_CORNER, area, 1280, false);
  assert.deepEqual(ltr, { x: 1280 - 16 - 320, y: 800 - 16 - 180, width: 320, height: 180 });
  const rtl = C.cornerBox(C.START_CORNER, { ...area, left: 0, right: 1056 }, 1280, true);
  assert.equal(rtl.x, 16, 'RTL bottom end is the left edge');
}

// Every corner stays inside the area and clear of the title bar and the sidebar.
for (const corner of ['bottom-end', 'bottom-start', 'top-end', 'top-start']) {
  for (const rtl of [false, true]) {
    const a = rtl ? { left: 0, top: 32, right: 1056, bottom: 800 } : area;
    const b = C.cornerBox(corner, a, 1280, rtl);
    assert.ok(b.x >= a.left + 16 && b.x + b.width <= a.right - 16, `${corner} rtl=${rtl} horizontal`);
    assert.ok(b.y >= 32 + 16 && b.y + b.height <= 800 - 16, `${corner} rtl=${rtl} vertical`);
  }
}

// Size: full from 1280 px, 0.75 at the 960 px minimum, linear in between, never below.
{
  assert.deepEqual(C.cornerSize(1920), { width: 320, height: 180 });
  assert.deepEqual(C.cornerSize(960), { width: 240, height: 135 });
  assert.equal(C.cornerSize(1120).width, 280);
  assert.equal(C.cornerSize(500).width, 240);
}

// Snap: nearest corner from the box centre; mirrored in RTL.
{
  assert.equal(C.snapCorner({ x: 1200, y: 700 }, area, false), 'bottom-end');
  assert.equal(C.snapCorner({ x: 300, y: 100 }, area, false), 'top-start');
  assert.equal(C.snapCorner({ x: 1200, y: 100 }, area, false), 'top-end');
  assert.equal(C.snapCorner({ x: 300, y: 700 }, area, true), 'bottom-end', 'left edge is the end in RTL');
}

// Next corner cycles through all four and comes back.
{
  let c = C.START_CORNER;
  const seen = [];
  for (let i = 0; i < 4; i++) { seen.push(c); c = C.nextCorner(c); }
  assert.equal(new Set(seen).size, 4);
  assert.equal(c, C.START_CORNER);
}

// Shrinking window: the box is clamped into the new area; a too small area keeps the top-left.
{
  const small = { left: 64, top: 32, right: 700, bottom: 400 };
  const b = C.clampBox({ x: 1000, y: 700, width: 240, height: 135 }, small);
  assert.deepEqual([b.x, b.y], [700 - 240, 400 - 135]);
  const tiny = C.clampBox({ x: 500, y: 500, width: 240, height: 135 }, { left: 0, top: 0, right: 100, bottom: 50 });
  assert.deepEqual([tiny.x, tiny.y], [0, 0]);
}

{
  assert.equal(C.subtitleSizeFor(20, true), 10);
  assert.equal(C.subtitleSizeFor(20, false), 20);
}

console.log('corner tests passed');
