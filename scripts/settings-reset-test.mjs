import assert from 'node:assert/strict';
import { SECTION_RESET_KEYS, resetChanges } from '../src/lib/settingsReset.ts';

const defaults = { preferred_sub_languages: ['en'], theme: 'dark', shortcuts: {}, autoplay: true, ui_zoom: 100, player_engine: 'mpv' };
const r = resetChanges('appearance', defaults);
assert.equal(r.theme, 'dark');
assert.ok('time_format' in r && r.time_format === undefined, 'no default: key is removed');
assert.equal(resetChanges('account', defaults), null);
assert.equal(resetChanges('plugins', defaults), null);
const copy = resetChanges('sources', defaults);
assert.notEqual(copy.preferred_sub_languages, defaults.preferred_sub_languages, 'defaults are never shared');
const all = Object.values(SECTION_RESET_KEYS).flat();
for (const key of all) assert.ok(!/^(anilist|mal|comick)_|token|plugin|download_dir|remembered/.test(key), key);
assert.ok(!all.includes('player_engine'));
import fs from 'node:fs';
const src = fs.readFileSync(new URL('../src/hooks/useSettings.ts', import.meta.url), 'utf8');
const block = src.slice(src.indexOf('DEFAULT_SETTINGS'), src.indexOf('};', src.indexOf('DEFAULT_SETTINGS')));
const defaultKeys = new Set([...block.matchAll(/^\s{2}(\w+):/gm)].map((m) => m[1]));
// Settings that have no default: resetting removes them.
const noDefault = new Set(['time_format', 'accent_color', 'contrast', 'ui_size', 'background_art', 'blur_unwatched_art', 'fewer_effects', 'home_row_order', 'home_rows_hidden', 'provider_order']);
for (const key of all) assert.ok(defaultKeys.has(key) || noDefault.has(key), `unknown key ${key}`);
assert.equal(new Set(all).size, all.length, 'a key is in two sections');
console.log('settings reset ok');
