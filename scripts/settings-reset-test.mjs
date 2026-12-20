import assert from 'node:assert/strict';
import { SECTION_RESET_KEYS, resetChanges } from '../src/lib/settingsReset.ts';

const defaults = { theme: 'dark', shortcuts: {}, autoplay: true, ui_zoom: 100, player_engine: 'mpv' };
const r = resetChanges('appearance', defaults);
assert.equal(r.theme, 'dark');
assert.ok('time_format' in r && r.time_format === undefined, 'no default: key is removed');
assert.equal(resetChanges('account', defaults), null);
assert.equal(resetChanges('plugins', defaults), null);
const copy = resetChanges('shortcuts', defaults);
assert.notEqual(copy.shortcuts, defaults.shortcuts, 'defaults are never shared');
const all = Object.values(SECTION_RESET_KEYS).flat();
for (const key of all) assert.ok(!/^(anilist|mal|comick)_|token|plugin|download_dir|remembered/.test(key), key);
assert.ok(!all.includes('player_engine'));
console.log('settings reset ok');
