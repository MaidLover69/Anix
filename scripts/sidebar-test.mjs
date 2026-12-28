import assert from 'node:assert/strict';
import { parseSidebarChoice, sidebarExpandedAt, toggledSidebar } from '../src/lib/sidebarChoice.ts';

// Nothing stored (every 1.5.1 user): wide starts expanded, narrow (and TV mode) collapsed.
const fresh = parseSidebarChoice(null);
assert.equal(sidebarExpandedAt(fresh, false), true);
assert.equal(sidebarExpandedAt(fresh, true), false);

// Each width keeps its own choice.
const narrowOpen = toggledSidebar(fresh, true);
assert.deepEqual(narrowOpen, { wide: true, narrow: true });
assert.deepEqual(toggledSidebar(narrowOpen, false), { wide: false, narrow: true });
assert.deepEqual(parseSidebarChoice(JSON.stringify(narrowOpen)), narrowOpen);

// A damaged value falls back to the defaults.
for (const raw of ['', 'nope', 'null', '7', '{"wide":"no"}']) assert.deepEqual(parseSidebarChoice(raw), fresh, raw);

console.log('sidebar-test: ok');
