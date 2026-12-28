#!/usr/bin/env node
// Tests for the Settings › Plugins filters (src/lib/pluginFilters.ts).
//   node --experimental-strip-types scripts/plugin-filters-test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import * as F from '../src/lib/pluginFilters.ts';

const plugin = (id, sub = [], dub = [], regions = null, subtitles = null) => ({
  id,
  sub_languages: sub,
  dub_languages: dub,
  regions,
  subtitles,
});
const english = { de: 'German', en: 'English', es: 'Spanish', hi: 'Hindi', ja: 'Japanese' };
const nameOf = (code) => english[code] ?? code;

// Language tabs: every served language once, preferred first in the user's order, then by name.
{
  const plugins = [plugin('a', ['en', 'es'], ['en']), plugin('b', ['de'], ['hi']), plugin('c')];
  assert.deepEqual(F.languageTabs(plugins, [], nameOf, 'en'), ['en', 'de', 'hi', 'es']);
  assert.deepEqual(F.languageTabs(plugins, ['hi', 'ja', 'en', 'hi'], nameOf, 'en'), ['hi', 'en', 'de', 'es'], 'a preferred language nobody serves is left out');
  assert.deepEqual(F.languageTabs([], ['en'], nameOf, 'en'), []);
  assert.deepEqual(F.languageTabs([{ sub_languages: undefined, dub_languages: ['ja'] }], [], nameOf, 'en'), ['ja']);

  assert.ok(F.servesLanguage(plugins[0], null), 'All takes every plugin');
  assert.ok(F.servesLanguage(plugins[2], null));
  assert.ok(F.servesLanguage(plugins[1], 'hi'), 'a dub language counts');
  assert.ok(F.servesLanguage(plugins[1], 'de'), 'a sub language counts');
  assert.ok(!F.servesLanguage(plugins[0], 'de'));
  assert.ok(!F.servesLanguage(plugins[2], 'en'), 'a plugin with no languages is only under All');
}

// Country list: the same codes the backend accepts, so they cannot drift.
{
  const rust = readFileSync(new URL('../src-tauri/src/plugins/registry.rs', import.meta.url), 'utf8');
  const list = rust.match(/const ISO_3166_ALPHA2: &str = "([^"]*)"/)[1].replace(/\\\n/g, '').split(/\s+/);
  assert.equal(list.length, 249);
  assert.deepEqual(F.COUNTRY_CODES, list);
}

// Status line: VPN when regions excludes the country, else tested, else not tested.
{
  const make = (regions, tested_in) => ({ regions, tested_in });
  const vpn = (from) => ({ kind: 'vpn', from });
  assert.deepEqual(F.countryStatus(make({ only: ['DE', 'AT'] }, []), 'IN'), vpn(['DE', 'AT']), 'only: its list when nothing was tested');
  assert.deepEqual(F.countryStatus(make({ only: ['DE', 'AT'] }, ['AT', 'FR']), 'IN'), vpn(['AT']), 'a tested country that regions blocks is left out');
  assert.deepEqual(F.countryStatus(make({ except: ['IN'] }, ['NL', 'IN']), 'IN'), vpn(['NL']));
  assert.deepEqual(F.countryStatus(make({ except: ['IN'] }, []), 'IN'), vpn([]), 'no working country known');
  assert.deepEqual(F.countryStatus(make({ except: ['IN'] }, ['IN']), 'IN'), vpn([]), 'regions beats testedIn');
  assert.deepEqual(F.countryStatus(make({ except: ['IN'] }, ['NL']), 'NL'), { kind: 'plays' });
  assert.deepEqual(F.countryStatus(make(null, ['NL']), 'NL'), { kind: 'plays' });
  assert.deepEqual(F.countryStatus(make({ only: ['DE'] }, []), 'DE'), { kind: 'untested' }, 'allowed is not tested');
  assert.deepEqual(F.countryStatus(make(null, ['NL']), 'FR'), { kind: 'untested' });
  assert.deepEqual(F.countryStatus({}, 'FR'), { kind: 'untested' }, 'a plugin from an older backend without the fields');

  // Plugins that need a VPN go last; the order is otherwise kept, and unchanged with no country.
  const list = [
    { id: 'a', regions: { except: ['IN'] } },
    { id: 'b', regions: null },
    { id: 'c', regions: { only: ['DE'] } },
    { id: 'd', tested_in: ['IN'] },
  ];
  assert.deepEqual(F.vpnLast(list, 'IN').map((p) => p.id), ['b', 'd', 'a', 'c']);
  assert.deepEqual(F.vpnLast(list, '').map((p) => p.id), ['a', 'b', 'c', 'd']);
  assert.deepEqual(list.map((p) => p.id), ['a', 'b', 'c', 'd'], 'the input is not reordered');

  assert.equal(F.regionFromLocales(['en-IN', 'en-US']), 'IN');
  assert.equal(F.regionFromLocales(['de', 'pt_br.UTF-8']), 'BR');
  assert.equal(F.regionFromLocales(['zh-Hans-CN']), 'CN');
  assert.equal(F.regionFromLocales(['es-419', 'en', 'sr-Latn']), null, 'no two-letter region');
  assert.equal(F.regionFromLocales([]), null);
}

// Card line: the kind and the countries as one list in the app language; nothing when not known.
{
  assert.deepEqual(F.regionLine({ only: ['DE', 'AT'] }, 'en'), { kind: 'only', countries: 'Germany, Austria' });
  assert.deepEqual(F.regionLine({ except: ['IN'] }, 'en'), { kind: 'except', countries: 'India' });
  assert.equal(F.regionLine({ only: ['JP'] }, 'fr').countries, 'Japon');
  assert.equal(F.regionLine(null, 'en'), null);
  assert.equal(F.regionLine(undefined, 'en'), null);
  assert.equal(F.regionLine({ only: [] }, 'en'), null);
  assert.equal(F.regionName('XX', 'en'), 'XX', 'an unknown code stays as it is');
}

// Subtitle groups: burned-in, soft, both, not known; order kept inside a group; empty groups dropped.
{
  const list = [plugin('s1', [], [], null, 'soft'), plugin('u1'), plugin('h1', [], [], null, 'hard'), plugin('s2', [], [], null, 'soft'), { id: 'old' }];
  assert.deepEqual(
    F.groupBySubtitles(list).map((g) => [g.kind, g.plugins.map((p) => p.id)]),
    [['hard', ['h1']], ['soft', ['s1', 's2']], [null, ['u1', 'old']]]
  );
  assert.deepEqual(F.groupBySubtitles([]), []);
  assert.deepEqual(F.groupBySubtitles([plugin('b', [], [], null, 'both')]).map((g) => g.kind), ['both']);
}

console.log('plugin filters: ok');
