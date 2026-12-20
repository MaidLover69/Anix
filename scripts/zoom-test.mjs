import assert from 'node:assert/strict';
import { maxZoomFor, stepZoom, effectiveZoom, parseZoom } from '../src/lib/zoom.ts';
import { nextPollMs, pollBudgetMs } from '../src/lib/thumbPoll.ts';
import { tvModeActive, tvZoomFor, pickSpatial } from '../src/lib/tvMode.ts';

// The layout stays at least 960 CSS px wide.
assert.equal(maxZoomFor(960), 100);
assert.equal(maxZoomFor(1100), 110);
assert.equal(maxZoomFor(1200), 125);
assert.equal(maxZoomFor(1440), 150);
assert.equal(maxZoomFor(3000), 150);
assert.equal(maxZoomFor(700), 80);
assert.equal(stepZoom(100, 1, 100), 100);
assert.equal(stepZoom(100, 1, 125), 110);
assert.equal(stepZoom(150, 1), 150);
assert.equal(stepZoom(80, -1), 80);
assert.equal(stepZoom(125, -1, 110), 110);
assert.equal(effectiveZoom(150, 110), 110);
assert.equal(effectiveZoom(90, 110), 90);
assert.equal(parseZoom('125'), 125);

// Thumbnail polling: backs off, covers max(120 s, duration / 4), then stops.
assert.equal(nextPollMs(1, 1400), 4000);
assert.equal(nextPollMs(2, 1400), 6000);
assert.equal(nextPollMs(40, 1400), false);
assert.equal(pollBudgetMs(1400), 440_000);
assert.equal(pollBudgetMs(4 * 3600), (3600 + 90) * 1000);
let waited = 0;
for (let n = 1, w; (w = nextPollMs(n, 1400)) !== false; n++) waited += w;
assert.ok(waited <= pollBudgetMs(1400) && waited > pollBudgetMs(1400) - 20_000);
// TV mode: the setting, or --tv for one start (the flag wins; anything but true is off).
assert.equal(tvModeActive(true, false), true);
assert.equal(tvModeActive(false, true), true);
assert.equal(tvModeActive(undefined, undefined), false);
assert.equal(tvModeActive('true', 1), false);

// TV zoom: the largest step that leaves a 960 × 580 layout.
assert.equal(tvZoomFor(1920, 1080), 175);
assert.equal(tvZoomFor(1920, 1040), 175, 'maximised under a panel');
assert.equal(tvZoomFor(3840, 2160), 350);
assert.equal(tvZoomFor(2560, 1440), 200);
assert.equal(tvZoomFor(1280, 780), 125);
assert.equal(tvZoomFor(960, 600), 100);
assert.equal(tvZoomFor(700, 500), 80);
for (const [w, h] of [[1920, 1080], [3840, 2160], [2560, 1440], [1366, 768], [1280, 780]]) {
  const z = tvZoomFor(w, h) / 100;
  assert.ok(w / z >= 960 && h / z >= 580, `layout fits at ${w}×${h}`);
}

// Spatial focus: a 3 × 2 poster grid (100 × 150, 20 apart) and a wide button above it.
const box = (left, top, w = 100, h = 150) => ({ left, top, right: left + w, bottom: top + h });
const grid = [box(0, 200), box(120, 200), box(240, 200), box(0, 370), box(120, 370), box(240, 370)];
const header = box(0, 100, 340, 40);
const all = [...grid, header];
assert.equal(pickSpatial(grid[0], all, 'right'), 1);
assert.equal(pickSpatial(grid[1], all, 'down'), 4, 'straight down, not the nearer diagonal');
assert.equal(pickSpatial(grid[4], all, 'up'), 1);
assert.equal(pickSpatial(grid[2], all, 'right'), -1, 'nothing further right');
assert.equal(pickSpatial(grid[3], all, 'left'), -1);
assert.equal(pickSpatial(grid[5], all, 'left'), 4, 'the same row before the row above');
assert.equal(pickSpatial(grid[1], all, 'up'), 6, 'the wide button above');
assert.equal(pickSpatial(header, all, 'down'), 1, 'the item under the button centre');
assert.equal(pickSpatial(header, all, 'up'), -1);
// A sidebar item moves right to the content in line with it, not the nearest corner.
const side = box(-200, 380, 150, 30);
assert.equal(pickSpatial(side, all, 'right'), 3);
// A button over the poster's corner (its watchlist chip) is reached going up from the poster.
const chip = box(8, 208, 32, 32);
assert.equal(pickSpatial(grid[0], [...all, chip], 'up'), 7);
assert.equal(pickSpatial(chip, [...all, chip], 'down'), 0);
assert.equal(pickSpatial(grid[0], [], 'down'), -1);

console.log('zoom-test ok');
