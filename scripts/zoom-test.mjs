import assert from 'node:assert/strict';
import { maxZoomFor, stepZoom, effectiveZoom, parseZoom } from '../src/lib/zoom.ts';
import { nextPollMs, pollBudgetMs } from '../src/lib/thumbPoll.ts';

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
console.log('zoom-test ok');
