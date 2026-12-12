#!/usr/bin/env node
// Tests for the Settings › Plugins filters (src/lib/pluginFilters.ts).
//   node --experimental-strip-types scripts/plugin-filters-test.mjs
import assert from 'node:assert/strict';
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

// Country filter: unknown regions always shown; only / except decide otherwise; Any shows all.
{
  const only = plugin('o', [], [], { only: ['DE', 'AT'] });
  const except = plugin('x', [], [], { except: ['IN'] });
  const unknown = plugin('u');
  for (const p of [only, except, unknown]) assert.ok(F.worksIn(p, null), `${p.id}: Any`);
  assert.deepEqual([only, except, unknown].filter((p) => F.worksIn(p, 'DE')).map((p) => p.id), ['o', 'x', 'u']);
  assert.deepEqual([only, except, unknown].filter((p) => F.worksIn(p, 'IN')).map((p) => p.id), ['u']);
  assert.deepEqual([only, except, unknown].filter((p) => F.worksIn(p, 'FR')).map((p) => p.id), ['x', 'u']);
  assert.ok(F.worksIn({}, 'DE'), 'a plugin from an older backend without the field');

  // Choices: countries named anywhere plus the user's own, once each, sorted by name in the locale.
  const options = F.countryOptions([only, except, unknown, plugin('d', [], [], { only: ['DE'] })], 'FR', 'en');
  assert.deepEqual(options.map((o) => o.code), ['AT', 'FR', 'DE', 'IN']);
  assert.deepEqual(options.map((o) => o.name), ['Austria', 'France', 'Germany', 'India']);
  assert.deepEqual(F.countryOptions([unknown], 'FR', 'en'), [], 'no plugin says where it works: no choices');
  assert.deepEqual(F.countryOptions([only], null, 'de').map((o) => o.name), ['Deutschland', 'Österreich']);
  assert.deepEqual(F.countryOptions([except], 'IN', 'en').map((o) => o.code), ['IN']);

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
