import assert from 'node:assert/strict';
import { maxZoomFor, maxZoomNow, stepZoom, effectiveZoom, parseZoom } from '../src/lib/zoom.ts';
import { nextPollMs, pollBudgetMs } from '../src/lib/thumbPoll.ts';
import { tvModeActive, tvZoomFor, pickSpatial } from '../src/lib/tvMode.ts';
import { inputKeepsArrow, opensList, sliderKeepsArrow, backAction } from '../src/lib/tvKeys.ts';

// The layout stays at least 960 CSS px wide.
assert.equal(maxZoomFor(960), 100);
assert.equal(maxZoomFor(1100), 110);
assert.equal(maxZoomFor(1200), 125);
assert.equal(maxZoomFor(1440), 150);
assert.equal(maxZoomFor(3000), 150);
assert.equal(maxZoomFor(700), 80);
assert.equal(maxZoomNow(1066, 90), 100, '960 px window at 90 %: innerWidth lost the fraction');
assert.equal(maxZoomFor((1066 * 90) / 100), 90, 'without the pixel it sticks at 90');
assert.equal(maxZoomNow(960, 100), 100);
assert.equal(maxZoomNow(1199, 100), 110, 'exact at 100 %: no extra pixel');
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
assert.equal(pickSpatial(header, all, 'down'), 0, 'a wide control over the row goes to its first item');
assert.equal(pickSpatial(header, all, 'up'), -1);
// A sidebar item moves right to the content in line with it, not the nearest corner.
const side = box(-200, 380, 150, 30);
assert.equal(pickSpatial(side, all, 'right'), 3);
// A button over the poster's corner (its watchlist chip) is reached going up from the poster.
const chip = box(8, 208, 32, 32);
assert.equal(pickSpatial(grid[0], [...all, chip], 'up'), 7);
assert.equal(pickSpatial(chip, [...all, chip], 'down'), 0);
// Left / Right go past controls lying on the poster (its open quick look) to the next poster.
const peekButton = box(70, 320, 24, 24);
assert.equal(pickSpatial(grid[0], [peekButton, grid[1]], 'right'), 1);
assert.equal(pickSpatial(grid[1], [peekButton, grid[0]], 'left'), 1);
assert.equal(pickSpatial(grid[0], [peekButton, grid[1]], 'down'), 0);
assert.equal(pickSpatial(grid[0], [], 'down'), -1);
// Settings: each row's control is right-aligned with its own width; Down and Up go row by row.
const contrast = box(530, 224, 80, 32);
const tvSwitch = box(697, 295, 53, 30);
const zoomRadio = box(504, 387, 59, 32);
assert.equal(pickSpatial(contrast, [tvSwitch, zoomRadio], 'down'), 0, 'the next row, not the better aligned one after it');
assert.equal(pickSpatial(zoomRadio, [contrast, tvSwitch], 'up'), 1);
// A rail: Up from its first poster goes to the rail above, not to the scroll button far to the right.
const firstPoster = box(0, 200);
const scrollButton = box(900, 170, 32, 20);
const posterAbove = box(0, 0);
assert.equal(pickSpatial(firstPoster, [scrollButton, posterAbove], 'up'), 1);
// The player: Down from the full-width seek bar goes to the first button, not the volume slider in the middle.
const seekBar = box(0, 500, 1000, 16);
const playerRow = [box(0, 530, 48, 48), box(56, 530, 48, 48), box(400, 546, 80, 16), box(900, 530, 48, 48)];
assert.equal(pickSpatial(seekBar, playerRow, 'down'), 0);
const shortSeekBar = box(30, 500, 900, 16);
assert.equal(pickSpatial(shortSeekBar, [box(-30, 530, 48, 48), ...playerRow], 'down'), 1, 'the first button under the bar, even when it only partly is');
assert.equal(pickSpatial(playerRow[0], [seekBar, ...playerRow.slice(1)], 'up'), 0);
assert.equal(pickSpatial(playerRow[1], playerRow, 'right'), 2);
// In line only: Left from a grid's first column finds nothing further up (the caller then tries the sidebar).
const subButton = box(0, 20, 48, 32);
assert.equal(pickSpatial(box(10, 200), [subButton], 'left', true), -1);
assert.equal(pickSpatial(box(100, 200), [subButton], 'left'), 0, 'without the limit a control up-left counts');
assert.equal(pickSpatial(box(100, 200), [subButton], 'left', true), -1);
assert.equal(pickSpatial(grid[0], all, 'right', true), 1);

// TV mode keys: a single-line field lets Up / Down out; one with suggestions, a number or a multi-line one keeps them.
assert.equal(inputKeepsArrow('search', 'down', false), false);
assert.equal(inputKeepsArrow('text', 'up', false), false);
assert.equal(inputKeepsArrow('text', 'left', false), true, 'Left / Right still move the caret');
assert.equal(inputKeepsArrow('text', 'down', true), true, 'a combobox picks with Down');
assert.equal(inputKeepsArrow('number', 'up', false), true);
assert.equal(inputKeepsArrow('checkbox', 'right', false), false);
// A combobox suggests only while its list is open.
assert.equal(opensList(false, 'combobox', 'true'), true);
assert.equal(opensList(false, 'combobox', 'false'), false);
assert.equal(opensList(true, null, null), true, 'a datalist');
assert.equal(opensList(false, null, null), false);
// Player sliders: the seek bar seeks with Left / Right, the bar's volume uses Up / Down, a side panel's slider Left / Right.
assert.equal(sliderKeepsArrow('seek', 'left'), true);
assert.equal(sliderKeepsArrow('seek', 'down'), false);
assert.equal(sliderKeepsArrow('bar', 'up'), true);
assert.equal(sliderKeepsArrow('bar', 'right'), false);
assert.equal(sliderKeepsArrow('panel', 'right'), true);
assert.equal(sliderKeepsArrow('panel', 'down'), false);
// Esc / Back: one step back per press, an empty field is left, a field with text keeps its Esc.
assert.equal(backAction({ repeat: false, field: 'none', busy: false }), 'back');
assert.equal(backAction({ repeat: true, field: 'none', busy: false }), null, 'a held key does not keep going back');
assert.equal(backAction({ repeat: false, field: 'empty', busy: false }), 'blur');
assert.equal(backAction({ repeat: false, field: 'filled', busy: false }), null);
assert.equal(backAction({ repeat: false, field: 'none', busy: true }), null);

console.log('zoom-test ok');
