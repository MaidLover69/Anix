#!/usr/bin/env node
// Tests for the player's track menus and the single-quality label (src/lib/tracks.ts).
//   node --experimental-strip-types scripts/tracks-test.mjs
import assert from 'node:assert/strict';
import { onlyQuality, splitTracks, tagName, trackName } from '../src/lib/tracks.ts';

// A few rows of the app's language table (`exactLanguage` in src/lib/languages.ts).
const TABLE = {
  en: ['en', 'eng', 'english', 'inglés'],
  ja: ['ja', 'jpn', 'japanese'],
  pt: ['pt', 'por', 'portuguese', 'português'],
  es: ['es', 'spa', 'spanish', 'español'],
  de: ['de', 'ger', 'deu', 'german', 'deutsch'],
  fr: ['fr', 'fre', 'fra', 'french'],
};
const exact = (label) => {
  const text = (label ?? '').trim().toLowerCase();
  return Object.keys(TABLE).find((code) => TABLE[code].includes(text)) ?? null;
};

// Language names: 639-1, 639-2/B and /T, regions, undetermined and garbage.
assert.equal(tagName('ja', 'en', exact), 'Japanese');
assert.equal(tagName('jpn', 'en', exact), 'Japanese');
assert.equal(tagName('ger', 'en', exact), 'German');
assert.equal(tagName('fre', 'en', exact), 'French');
assert.equal(tagName('pt-BR', 'en', exact), 'Portuguese (Brazil)');
assert.equal(tagName('pt_BR', 'en', exact), 'Portuguese (Brazil)', 'an underscore is read as a dash');
assert.equal(tagName('es-419', 'en', exact), 'Spanish (Latin America)');
assert.equal(tagName('pt-BR', 'fr', exact), 'Portugais (Brésil)', 'the app language, with a capital');
assert.equal(tagName('und', 'en', exact), null);
assert.equal(tagName('mul', 'en', exact), null);
assert.equal(tagName('zxx', 'en', exact), null);
assert.equal(tagName('', 'en', exact), null);
assert.equal(tagName('xx', 'en', exact), null, 'a well-formed code with no language');
assert.equal(tagName('English', 'en', exact), null, 'not a tag');
assert.equal(tagName('en-!!', 'en', exact), null);

// Track names: the language, then the own title when it says more.
const name = (lang, title, label = 'raw label') => trackName({ lang, title, label }, 'en', exact);
assert.equal(name('eng', 'English'), 'English', 'a title that only names the language adds nothing');
assert.equal(name('eng', 'Signs & Songs'), 'English — Signs & Songs');
assert.equal(name('jpn', null), 'Japanese');
assert.equal(name('en', 'en'), 'English');
assert.equal(name('pt-BR', 'Português'), 'Portuguese (Brazil)');
assert.equal(name('Español', null), 'Spanish', "an extension's label that is only a language's name");
assert.equal(name('English [CC]', null, 'English [CC]'), 'English [CC]', 'a label with more in it stays');
assert.equal(name('und', 'Commentary', 'Commentary · und'), 'Commentary · und', 'undetermined keeps the raw label');
assert.equal(name('qqq', null, 'qqq'), 'qqq', 'an unknown code keeps the raw label');
assert.equal(name(null, 'Track 2', 'Track 2'), 'Track 2');
assert.equal(name('', null, 'Track 1'), 'Track 1');

// Which tracks show first: wanted languages in rank order, the selected one, the rest behind "+N more".
const tracks = [
  { id: 'a', code: 'fr' },
  { id: 'b', code: 'en' },
  { id: 'c', code: 'de' },
  { id: 'd', code: null },
  { id: 'e', code: 'es' },
  { id: 'f', code: 'en' },
];
const codeOf = (t) => t.code;
const ids = (list) => list.map((t) => t.id);
{
  const { shown, more } = splitTracks(tracks, ['es', 'en'], 'off', codeOf);
  assert.deepEqual(ids(shown), ['e', 'b', 'f'], 'rank order, stream order within a language');
  assert.deepEqual(ids(more), ['a', 'c', 'd']);
}
{
  const { shown, more } = splitTracks(tracks, ['en'], 'c', codeOf);
  assert.deepEqual(ids(shown), ['b', 'f', 'c'], 'the selected track always shows');
  assert.deepEqual(ids(more), ['a', 'd', 'e']);
}
{
  const { shown, more } = splitTracks(tracks, ['ja'], 'a', codeOf);
  assert.deepEqual(ids(shown), ids(tracks), 'nothing in a wanted language: all show');
  assert.deepEqual(more, []);
}
{
  const { shown, more } = splitTracks(tracks, ['fr', 'en', 'de', 'es'], 'd', codeOf);
  assert.deepEqual(ids(shown), ['a', 'b', 'f', 'c', 'e', 'd']);
  assert.deepEqual(more, [], 'nothing left: no "+N more"');
}
{
  const audio = [{ id: 1, code: 'ja' }, { id: 2, code: 'en' }];
  const { shown, more } = splitTracks(audio, ['en'], 1, codeOf);
  assert.deepEqual(ids(shown), [2, 1], 'numeric ids (audio tracks)');
  assert.deepEqual(more, []);
}
assert.deepEqual(splitTracks([], ['en'], 'off', codeOf), { shown: [], more: [] });

// The one quality of a stream without a choice.
assert.equal(onlyQuality(720), '720p');
assert.equal(onlyQuality(1079.6), '1080p');
assert.equal(onlyQuality(0), null);
assert.equal(onlyQuality(null), null);
assert.equal(onlyQuality(undefined), null);
assert.equal(onlyQuality(Number.NaN), null);
assert.equal(onlyQuality(-1), null);

console.log('tracks-test: ok');
