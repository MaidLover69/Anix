#!/usr/bin/env node
// Tests for the embedded mpv stand-in (MpvMedia) and the subtitle choice at load.
//   node --experimental-strip-types scripts/player-test.mjs
import { isSoundOutputFailure } from '../src/lib/mediaError.ts';
import { pauseMedia } from '../src/lib/pauseMedia.ts';
import assert from 'node:assert/strict';
import { backgroundCss, cueBottom, cuePixels, cueRule, DEFAULT_FONT_CSS, fontFamilyCss, isHexColor, migrateLegacyBackground, migrateOldLook, pictureHeight, rgbaCss, subtitleShadow } from '../src/lib/subtitleStyle.ts';
import { MpvMedia } from '../src/components/player/mpvMedia.ts';
import { END_STALL_MS, LOAD_STALL_MS, STALL_MS, watchStall } from '../src/lib/stall.ts';
import { addedTrackId, duplicatesFileTrack, fileSubtitleTracks, providerIndex, subtitleAtLoad, subtitleCorrection } from '../src/lib/mpvSubtitles.ts';

/** A stand-in with a record of what it sent to mpv and which events it fired. */
function player() {
  const sent = [];
  const fired = [];
  const media = new MpvMedia((action) => sent.push(action));
  for (const name of ['play', 'playing', 'pause', 'waiting', 'canplay', 'ended', 'seeking', 'seeked', 'loadedmetadata']) {
    media.addEventListener(name, () => fired.push(name));
  }
  return { media, sent, fired, clear: () => { sent.length = 0; fired.length = 0; } };
}
const loaded = (paused) => ({ kind: 'loaded', tracks: [], paused });

// A1: mpv is already playing when the file opens; it never reports `pause` again.
{
  const { media, fired } = player();
  assert.equal(media.paused, true, 'nothing open yet');
  media.handle(loaded(false));
  assert.equal(media.paused, false, 'the load reports that mpv plays');
  assert.ok(fired.includes('play') && fired.includes('playing'));
}
{
  const { media, fired } = player();
  media.handle(loaded(true));
  assert.equal(media.paused, true);
  assert.ok(!fired.includes('play'), 'no play event while mpv is paused');
}
{
  const { media } = player();
  media.handle(loaded(null));
  assert.equal(media.paused, true, 'an unknown state leaves the stand-in as it was');
}
// A1: play() and pause() take effect at once, so a set_pause that changes nothing in mpv
// (no property event follows) cannot leave the controls out of step.
{
  const { media, sent, fired, clear } = player();
  media.handle(loaded(true));
  clear();
  media.play();
  assert.equal(media.paused, false);
  assert.deepEqual(sent, [{ action: 'set_pause', paused: false }]);
  assert.deepEqual(fired, ['play', 'playing']);
  clear();
  media.pause();
  assert.equal(media.paused, true);
  assert.deepEqual(sent, [{ action: 'set_pause', paused: true }]);
  assert.deepEqual(fired, ['pause']);
  clear();
  media.handle({ kind: 'property', name: 'pause', value: true });
  assert.deepEqual(fired, [], "mpv's later report of the same state fires nothing");
  media.handle({ kind: 'property', name: 'pause', value: false });
  assert.equal(media.paused, false, 'a pause change from mpv (MPRIS, keys) still applies');
}

// A3: buffering is not a pause. The stand-in stays "playing" and reports waiting, then playing.
{
  const { media, fired, clear } = player();
  media.handle(loaded(false));
  clear();
  media.handle({ kind: 'property', name: 'paused-for-cache', value: true });
  assert.equal(media.paused, false, 'buffering keeps the play state');
  assert.deepEqual(fired, ['waiting']);
  media.pause();
  clear();
  media.play();
  assert.deepEqual(fired, ['play'], 'pressing play while buffering does not hide the spinner');
  clear();
  media.handle({ kind: 'property', name: 'paused-for-cache', value: false });
  assert.deepEqual(fired, ['playing']);
}

// A4: after the end mpv has unloaded the file, so play and seek open it again.
{
  const { media, sent, clear } = player();
  media.src = 'http://127.0.0.1:1/t/proxy?url=a';
  media.handle(loaded(false));
  media.handle({ kind: 'property', name: 'duration', value: 1400 });
  media.handle({ kind: 'end', reason: 'eof' });
  assert.equal(media.ended, true);
  assert.equal(media.paused, true);
  clear();
  media.play();
  assert.deepEqual(sent, [
    { action: 'set_pause', paused: false },
    { action: 'load', url: 'http://127.0.0.1:1/t/proxy?url=a', start: null },
  ]);
  assert.equal(media.paused, false);
  assert.equal(media.ended, false);
  assert.equal(media.currentTime, 0);
  assert.equal(media.replaying, true, 'the hook skips its resume check for this load');
  media.handle(loaded(false));
  assert.equal(media.replaying, false);
}
{
  const { media, sent, clear } = player();
  media.src = 'http://127.0.0.1:1/t/proxy?url=a';
  media.handle(loaded(false));
  media.handle({ kind: 'property', name: 'duration', value: 1400 });
  media.handle({ kind: 'end', reason: 'eof' });
  clear();
  media.currentTime = 600;
  assert.deepEqual(sent, [
    { action: 'set_pause', paused: true },
    { action: 'load', url: 'http://127.0.0.1:1/t/proxy?url=a', start: 600 },
  ], 'a seek after the end reopens the file there, paused like an element');
  assert.equal(media.currentTime, 600);
  clear();
  media.currentTime = 700;
  assert.deepEqual(sent, [{ action: 'seek', seconds: 700, absolute: true }], 'once open again, seeks are plain seeks');
}
{
  const { media, sent, clear } = player();
  media.handle(loaded(false));
  clear();
  media.currentTime = 30;
  assert.deepEqual(sent, [{ action: 'seek', seconds: 30, absolute: true }], 'before the end, a seek is a seek');
}

// A2: only the shown subtitle file is added when a video opens.
{
  const OFF = 'off';
  assert.deepEqual(subtitleAtLoad(undefined, OFF, 9, 2, false), { kind: 'add', index: 2 }, 'first load: the default file');
  assert.deepEqual(subtitleAtLoad(undefined, OFF, 9, 2, true), { kind: 'off' }, 'a dub starts with none');
  assert.deepEqual(subtitleAtLoad(undefined, OFF, 0, -1, false), { kind: 'follow' }, 'no files: what mpv shows');
  assert.deepEqual(subtitleAtLoad('ext:5', OFF, 9, 2, false), { kind: 'add', index: 5 }, 'a reload keeps the picked file');
  assert.deepEqual(subtitleAtLoad('ext:12', OFF, 9, 2, false), { kind: 'follow' }, 'an index past the list is not added');
  assert.deepEqual(subtitleAtLoad(OFF, OFF, 9, 2, false), { kind: 'off' });
  assert.deepEqual(subtitleAtLoad('mpv:3', OFF, 9, 2, false), { kind: 'follow' });
  assert.equal(providerIndex('ext:4'), 4);
  assert.equal(providerIndex('mpv:4'), null);
  assert.equal(providerIndex('ext:x'), null);

  const tracks = [
    { id: 1, type: 'video', lang: null, title: null, codec: 'h264', selected: true },
    { id: 1, type: 'sub', lang: 'jpn', title: null, codec: 'ass', selected: false, external_filename: null },
    { id: 2, type: 'sub', lang: null, title: 'English', codec: 'ass', selected: true, external_filename: 'http://p/s1' },
  ];
  assert.equal(addedTrackId(tracks, 'http://p/s1'), 2);
  assert.equal(addedTrackId(tracks, 'http://p/s2'), null, 'not added yet');
  assert.deepEqual(fileSubtitleTracks(tracks).map((t) => t.id), [1], "added files are listed from the extension's list");
{
  const own = [{ id: 1, type: 'sub', lang: 'eng', title: null, codec: 'subrip', selected: true }];
  const titled = (title) => [{ id: 1, type: 'sub', lang: 'eng', title, codec: 'subrip', selected: true }];
  assert.equal(duplicatesFileTrack('english', titled('English')), true, 'the side file the app writes');
  assert.equal(duplicatesFileTrack('spanish_(latin_america)', titled('Spanish (Latin America)')), true);
  assert.equal(duplicatesFileTrack('eng', own), true, 'a whole language code');
  assert.equal(duplicatesFileTrack('english_sdh', titled('English')), false);
  assert.equal(duplicatesFileTrack('portuguese', titled('Portuguese (Brazil)')), false);
  assert.equal(duplicatesFileTrack('spanish_(latin_america)', titled('Spanish')), false);
  assert.equal(duplicatesFileTrack('en', titled('English Signs & Songs')), false);
  assert.equal(duplicatesFileTrack('english', own), false, 'a name is not a code');
  assert.equal(duplicatesFileTrack('spanish', own), false);
  assert.equal(duplicatesFileTrack('Subtitles (SRT)', own), false);
  assert.equal(duplicatesFileTrack('english', []), false);
}
}

// Review follow-ups: a seek that ends during a stall keeps the spinner; a load or an end clears the stall.
{
  const { media, fired, clear } = player();
  media.handle(loaded(false));
  media.handle({ kind: 'property', name: 'paused-for-cache', value: true });
  clear();
  media.handle({ kind: 'seeked' });
  assert.deepEqual(fired, ['seeked', 'waiting'], 'still filling the cache after the seek');
  media.handle(loaded(false));
  clear();
  media.handle({ kind: 'seeked' });
  assert.deepEqual(fired, ['seeked', 'playing'], 'a new file starts without the old stall');
}
// A replay after the end shows buffering until mpv opened the file again.
{
  const { media, fired, clear } = player();
  media.src = 'http://p/v.m3u8';
  media.handle(loaded(false));
  media.handle({ kind: 'end', reason: 'eof', error: null });
  clear();
  media.play();
  assert.equal(fired[fired.length - 1], 'waiting');
  assert.equal(media.readyState, 0);
  assert.equal(media.replaying, true);
  media.handle({ kind: 'end', reason: 'error', error: 'gone' });
  assert.equal(media.replaying, false, 'a failed reopen is over');
}
// A file that finished downloading after the user chose something else is switched back.
{
  const urlOf = (i) => `http://p/s${i}`;
  const t = (selected) => [
    { id: 1, type: 'sub', selected: selected === 1, external_filename: null },
    { id: 2, type: 'sub', selected: selected === 2, external_filename: 'http://p/s0' },
    { id: 3, type: 'sub', selected: selected === 3, external_filename: 'http://p/s1' },
  ];
  assert.equal(subtitleCorrection(t(2), 'off', urlOf), null, 'Off picked while s0 was downloading');
  assert.equal(subtitleCorrection(t(null), 'off', urlOf), undefined, 'already off');
  assert.equal(subtitleCorrection(t(2), 'ext:1', urlOf), 3, 'the later pick wins');
  assert.equal(subtitleCorrection(t(3), 'ext:1', urlOf), undefined, 'already shown');
  assert.equal(subtitleCorrection(t(2), 'ext:5', urlOf), undefined, 'still downloading: its own select shows it');
  assert.equal(subtitleCorrection(t(2), 'mpv:1', urlOf), 1, "the video file's own track");
}

{
  const mk = (paused) => ({ paused, pause() { this.paused = true; } });
  const list = [mk(false), mk(true), mk(false)];
  assert.equal(pauseMedia({ querySelectorAll: () => list }), 2);
  assert.ok(list.every((m) => m.paused));
}
console.log('player tests passed');

// S4: the stall watchdog. Runs the rule second by second over a list of samples.
{
  const run = (samples) => {
    let watch = null;
    return samples.map((s, i) => {
      const next = watchStall(watch, { now: i * 1000, phase: 'ready', wantsPlay: true, paused: false, rebuffering: false, ...s });
      watch = next.watch;
      return next.stuck;
    });
  };
  const still = (n, s = {}) => Array.from({ length: n }, () => ({ time: 4, ...s }));
  const limit = STALL_MS / 1000;
  // Playing, position frozen: stuck once the limit has passed, not before.
  const frozen = run(still(limit + 1));
  assert.equal(frozen[limit - 1], false);
  assert.equal(frozen[limit], true);
  // Moving playback is never stuck.
  assert.ok(!run(Array.from({ length: 30 }, (_, i) => ({ time: i }))).some(Boolean));
  // A pause by the user never counts, however long.
  assert.ok(!run(still(40, { paused: true, wantsPlay: false })).some(Boolean));
  // The player's own refill pause (rebuffering) does count.
  assert.equal(run(still(limit + 1, { paused: true, rebuffering: true }))[limit], true);
  // Loading gets the longer limit.
  const loading = run(still(LOAD_STALL_MS / 1000 + 1, { phase: 'loading', time: 0 }));
  assert.equal(loading[limit], false);
  assert.equal(loading[LOAD_STALL_MS / 1000], true);
  // A new phase restarts the clock: 9 s loading then 2 s ready is not stuck.
  assert.ok(!run([...still(9, { phase: 'loading', time: 0 }), ...still(2, { time: 0 })]).some(Boolean));
  // A failed load is the error screen's job, not the watchdog's.
  assert.ok(!run(still(40, { phase: 'error' })).some(Boolean));
  // A stall that clears itself, then a later freeze: the watchdog flags the second one too.
  const twice = run([...still(limit + 1), ...Array.from({ length: 5 }, (_, i) => ({ time: 5 + i })), ...still(limit + 1, { time: 60 })]);
  assert.equal(twice[limit], true);
  assert.equal(twice[limit + 1 + 5 + limit], true);
  assert.equal(twice[limit + 1 + 2], false, 'moving again is not stuck');
}
// A web stream seeked into its last segment can stop a hair before its end without firing
// `ended` (hls.js never closes the stream): that is the end of the episode, not a stall.
{
  const run = (samples) => {
    let watch = null;
    return samples.map((s, i) => {
      const next = watchStall(watch, { now: i * 500, phase: 'ready', wantsPlay: true, paused: false, rebuffering: false, duration: 1560, mayMissEnd: true, ...s });
      watch = next.watch;
      return next;
    });
  };
  const atEnd = run(Array.from({ length: 30 }, () => ({ time: 1559.99 })));
  const firstEnd = atEnd.findIndex((r) => r.ended);
  assert.equal(firstEnd, END_STALL_MS / 500, 'ends once it has sat at the end for END_STALL_MS');
  assert.ok(!atEnd.some((r) => r.stuck), 'never offered as stuck');
  // Frozen mid-episode is a stall, never an end.
  assert.ok(!run(Array.from({ length: 30 }, () => ({ time: 700 }))).some((r) => r.ended));
  // Paused by the user at the end, or no known length: not an end.
  assert.ok(!run(Array.from({ length: 30 }, () => ({ time: 1559.99, paused: true, wantsPlay: false }))).some((r) => r.ended));
  assert.ok(!run(Array.from({ length: 30 }, () => ({ time: 1559.99, duration: NaN }))).some((r) => r.ended));
  // Still moving towards the end is not an end yet.
  assert.ok(!run(Array.from({ length: 4 }, (_, i) => ({ time: 1558.5 + i * 0.5 }))).some((r) => r.ended));
  // Embedded mpv reports its own end: a freeze in its last second is a stall (with the offer), never an end.
  const mpvEnd = run(Array.from({ length: STALL_MS / 500 + 2 }, () => ({ time: 1559.99, mayMissEnd: false })));
  assert.ok(!mpvEnd.some((r) => r.ended), 'mpv: no synthetic end');
  assert.equal(mpvEnd[STALL_MS / 500].stuck, true, 'mpv: stuck at the end after STALL_MS');
}
console.log('stall watchdog: ok');

// S4: per-extension progress under the spinner.
{
  const { applyProgress, progressSummary, MAX_NAMES } = await import('../src/lib/sourceProgress.ts');
  const key = { anilistId: 21, episode: 2, category: 'sub' };
  const ev = (provider, state, over = {}) => ({ anilist_id: 21, episode: 2, category: 'sub', provider, state, ...over });
  let list = [];
  for (const e of [ev('a', 'asking'), ev('b', 'asking'), ev('c', 'asking'), ev('b', 'failed')]) list = applyProgress(list, e, key);
  assert.deepEqual(list, [['a', 'asking'], ['b', 'failed'], ['c', 'asking']], 'order of first ask, latest state');
  assert.equal(applyProgress(list, ev('a', 'asking'), key), list, 'no change, same list');
  assert.equal(applyProgress(list, ev('z', 'asking', { episode: 3 }), key), list, 'another episode is ignored');
  assert.equal(applyProgress(list, ev('z', 'asking', { category: 'dub' }), key), list, 'another audio is ignored');
  assert.equal(applyProgress(list, ev('z', 'asking', { anilist_id: 1 }), key), list, 'another title is ignored');
  assert.deepEqual(progressSummary(list), { asking: ['a', 'c'], more: 0, failed: 1 });
  const many = Array.from({ length: MAX_NAMES + 3 }, (_, i) => [`p${i}`, 'asking']);
  assert.deepEqual(progressSummary(many).more, 3);
  assert.equal(progressSummary(many).asking.length, MAX_NAMES);
  console.log('lookup progress: ok');
}

// R1: what the engine starts with is read when loading first begins, not when it was mounted:
// the saved position arrives after the first render.
{
  const { latchStart } = await import('../src/lib/startLatch.ts');
  const before = latchStart(null, { startAt: 0 }, false);
  assert.deepEqual(before, { value: { startAt: 0 }, latched: false }, 'still waiting for the saved position');
  const fresh = latchStart(before, { startAt: 754 }, false);
  assert.equal(fresh.value.startAt, 754, 'the position that arrives while loading has not begun is taken');
  const begun = latchStart(fresh, { startAt: 754 }, true);
  assert.equal(begun.latched, true, 'loading begins');
  const later = latchStart(begun, { startAt: 12 }, true);
  assert.equal(later.value.startAt, 754, 'a later position (a stream retry) does not replace it');
  console.log('resume start latch: ok');
}

// F1: the player's container keeps the fullscreen class whenever its other classes change. With
// embedded mpv the background class flips at every episode change; React then rewrites the whole
// `class` attribute, so a class added by hand was lost and everything on the page stayed hidden.
{
  const { playerContainerClass, FULLSCREEN_CLASS } = await import('../src/lib/playerContainer.ts');
  for (const mpvPlaying of [true, false]) {
    for (const mini of [true, false]) {
      assert.ok(playerContainerClass({ mpvPlaying, mini, fullscreen: true }).split(' ').includes(FULLSCREEN_CLASS), `fullscreen class stays (mpv playing ${mpvPlaying}, mini ${mini})`);
      assert.ok(!playerContainerClass({ mpvPlaying, mini, fullscreen: false }).split(' ').includes(FULLSCREEN_CLASS), 'no fullscreen class when not fullscreen');
    }
  }
  assert.ok(!playerContainerClass({ mpvPlaying: true, mini: false, fullscreen: false }).includes('bg-black'), 'mpv shows through while it plays');
  assert.ok(playerContainerClass({ mpvPlaying: false, mini: false, fullscreen: false }).includes('bg-black'), 'a loading screen is black');
  console.log('player container class: ok');
}

{
  assert.equal(rgbaCss('#000000', 50), 'rgba(0, 0, 0, 0.5)');
  assert.equal(rgbaCss('#ff8000', 150), 'rgba(255, 128, 0, 1)', 'opacity is clamped');
  assert.equal(rgbaCss('red', 50), 'rgba(0, 0, 0, 0.5)', 'a bad colour falls back');
  assert.equal(backgroundCss(false, '#ffffff', 80), 'transparent');
  assert.ok(isHexColor('#AbCdEf') && !isHexColor('#fff') && !isHexColor('red; x') && !isHexColor(undefined));
  assert.equal(fontFamilyCss(''), DEFAULT_FONT_CSS);
  // `inherit` is a whole-value keyword: in a list it makes the browser drop the declaration.
  assert.equal(fontFamilyCss('Noto Sans JP'), '"Noto Sans JP", sans-serif');
  const hostile = fontFamilyCss('A"; } </style><script>x\\\n{');
  assert.ok(!/["\\<>{};\n]/.test(hostile.slice(1, hostile.lastIndexOf('"'))), `no break-out characters left: ${hostile}`);
  const rule = cueRule({ fontSize: 20, color: 'red;}', background: 'transparent', fontFamily: 'inherit' });
  assert.ok(rule.includes('color: #ffffff'), 'a bad text colour falls back');
  assert.equal(migrateLegacyBackground('rgba(0, 0, 0, 0.5)'), null);
  assert.equal(migrateLegacyBackground('transparent').subtitleBackgroundOn, false);
  assert.equal(migrateLegacyBackground('#000000').subtitleBackgroundOpacity, 100);
  // The text grows with the picture, not with the window around it.
  assert.equal(cuePixels(20, 1080), 60);
  assert.equal(cuePixels(20, 540), 30);
  assert.equal(cuePixels(20, 0), 10, 'never too small to read');
  assert.equal(pictureHeight(1600, 1200, 16 / 9), 900, 'letterboxed');
  assert.equal(pictureHeight(1600, 1200, Number.NaN), 1200, 'before the video is known');
  assert.equal(cueBottom(1200, 900), 195, 'the black bar, then 5 % of the picture');
  assert.equal(cueBottom(1080, 1080), 54);
  assert.ok(subtitleShadow(60, false).includes('6px 0px 0 #000'), 'an outline of 4 on 720 lines is 6 on 1080');
  assert.ok(!subtitleShadow(60, true).includes('6px'), 'a box needs no outline');
  // Old settings: the untouched grey box goes, a changed one stays, a chosen size keeps its height.
  const box = { subtitleBackgroundOn: true, subtitleBackgroundColor: '#000000', subtitleBackgroundOpacity: 50, subtitleColor: '#ffffff', subtitleFontSize: 20 };
  assert.deepEqual(migrateOldLook(box), { ...box, subtitleBackgroundOn: false });
  assert.equal(migrateOldLook({ ...box, subtitleBackgroundOpacity: 80 }).subtitleBackgroundOn, true);
  assert.equal(migrateOldLook({ ...box, subtitleFontSize: 30 }).subtitleFontSize, 24);
  assert.equal(migrateOldLook({ ...box, subtitleFontSize: 12 }).subtitleFontSize, 12);
  assert.deepEqual(migrateOldLook({ showChoices: { b: { speed: 2 }, a: { subtitleSize: 30, speed: 1 } } }).showChoices, { b: { speed: 2 }, a: { subtitleSize: 24, speed: 1 } });
  console.log('subtitle style: ok');
}

// D1: seek pills add up: same direction within the window sums, a direction change or a pause starts over.
{
  const { stackSeek, SEEK_STACK_MS } = await import('../src/lib/seekStack.ts');
  const a = stackSeek(null, 5, 1000);
  assert.deepEqual(a, { total: 5, at: 1000 });
  const b = stackSeek(a, 5, 1000 + SEEK_STACK_MS - 1);
  assert.equal(b.total, 10, 'a second press inside the window adds up');
  assert.equal(stackSeek(b, 5, b.at + 10).total, 15);
  assert.equal(stackSeek(b, -5, b.at + 10).total, -5, 'the other direction starts a new sum');
  assert.equal(stackSeek(b, 5, b.at + SEEK_STACK_MS + 1).total, 5, 'after the window it starts over');
  assert.equal(stackSeek(stackSeek(null, 10, 0), 5, 100).total, 15, 'steps of different sizes add up');
  console.log('seek pills add up: ok');
}

// D2: OP/ED ranges on the seek bar and the part name under the pointer.
{
  const { timelineRanges, rangeAt } = await import('../src/lib/timelineRanges.ts');
  const skip = { intro_start: 90, intro_end: 180, outro_start: 1300, outro_end: 1500 };
  const ranges = timelineRanges(skip, 1440);
  assert.deepEqual(ranges, [
    { kind: 'intro', start: 90, end: 180 },
    { kind: 'outro', start: 1300, end: 1440 },
  ], 'an ending past the duration is cut to it');
  assert.deepEqual(timelineRanges(null, 1440), []);
  assert.deepEqual(timelineRanges(skip, 0), [], 'nothing is drawn while the duration is unknown');
  assert.deepEqual(timelineRanges({ intro_start: 10, intro_end: 10, outro_start: null, outro_end: null }, 100), [], 'empty or half ranges are dropped');
  assert.equal(rangeAt(ranges, 100)?.kind, 'intro');
  assert.equal(rangeAt(ranges, 180), null, 'the end is outside');
  assert.equal(rangeAt(ranges, 90)?.kind, 'intro', 'the start is inside');
  assert.equal(rangeAt(ranges, 5), null);
  assert.deepEqual(
    timelineRanges({ intro_start: 90, intro_end: 180, outro_start: null, outro_end: null, recap_start: 0, recap_end: 60 }, 1440).map((r) => r.kind),
    ['recap', 'intro'],
    'the recap is drawn too, in time order'
  );
  console.log('timeline ranges: ok');
}

// D3: A-B loop: one key sets A, then B, then clears; playback jumps back from B to A.
{
  const { NO_LOOP, cycleAbLoop, loopJump } = await import('../src/lib/abLoop.ts');
  const a = cycleAbLoop(NO_LOOP, 30);
  assert.deepEqual(a, { a: 30, b: null });
  assert.equal(loopJump(a, 100), null, 'only A set: nothing loops yet');
  assert.deepEqual(cycleAbLoop(a, 30.2), a, 'B too close to A is ignored');
  assert.deepEqual(cycleAbLoop(a, 10), a, 'B before A is ignored');
  const ab = cycleAbLoop(a, 50);
  assert.deepEqual(ab, { a: 30, b: 50 });
  assert.equal(loopJump(ab, 49.9), null);
  assert.equal(loopJump(ab, 50), 30, 'at B it jumps to A');
  assert.equal(loopJump(ab, 70), 30, 'past B (a seek out of the loop) jumps to A as well');
  assert.deepEqual(cycleAbLoop(ab, 60), NO_LOOP, 'the third press clears it');
  console.log('a-b loop: ok');
}

// D4: wheel over the picture: small touchpad deltas add up, a notch moves one step.
{
  const { wheelSteps, WHEEL_STEP, WHEEL_IDLE_MS } = await import('../src/lib/wheelVolume.ts');
  let s = { sum: 0, at: 0 };
  let r = wheelSteps(s, -3, 0, 0);
  assert.equal(r.steps, 0, 'a small delta does nothing yet');
  let steps = 0;
  s = r.state;
  for (let i = 1; i <= 30; i++) {
    r = wheelSteps(s, -3, 0, i * 10);
    s = r.state;
    steps += r.steps;
  }
  assert.equal(steps, Math.floor((31 * 3) / WHEEL_STEP), 'touchpad deltas sum to whole steps (up is positive)');
  r = wheelSteps({ sum: 0, at: 0 }, 100, 0, 5);
  assert.ok(r.steps <= -1, 'a mouse notch down lowers the volume');
  r = wheelSteps({ sum: 0, at: 0 }, -3, 1, 5);
  assert.ok(r.steps >= 1, 'line-mode deltas are scaled up');
  r = wheelSteps({ sum: WHEEL_STEP - 1, at: 0 }, -1, 0, WHEEL_IDLE_MS + 10);
  assert.equal(r.steps, 0, 'an old partial sum is dropped after a pause');
  r = wheelSteps({ sum: -(WHEEL_STEP - 1), at: 0 }, 5, 0, 10);
  assert.equal(r.steps, 0, 'a reversed direction starts over');
  // One mouse notch is one step (2 %), however fast: WebKitGTK sends 148.5 px, other wheels 100 or 120.
  for (const notch of [148.5, 120, 100]) {
    s = { sum: 0, at: 0 };
    steps = 0;
    for (let i = 0; i < 8; i++) {
      r = wheelSteps(s, -notch, 0, i * 30);
      s = r.state;
      steps += r.steps;
    }
    assert.equal(steps, 8, `8 fast notches of ${notch} px are 8 steps`);
  }
  // A touchpad still needs a notch's worth of small deltas for one step.
  s = { sum: 0, at: 0 };
  steps = 0;
  for (let i = 0; i < 60; i++) {
    r = wheelSteps(s, -3, 0, i * 10);
    s = r.state;
    steps += r.steps;
  }
  assert.equal(steps, 1, '180 px of touchpad deltas is one step');
  console.log('wheel volume: ok');
}

// D5: small key helpers.
{
  const { digitFraction, signedSeconds, nudge } = await import('../src/lib/playerKeys.ts');
  assert.equal(digitFraction('0'), 0);
  assert.equal(digitFraction('9'), 0.9);
  assert.equal(digitFraction('a'), null);
  assert.equal(digitFraction('10'), null);
  const { sanitizeSearchHistory, SEARCH_HISTORY_LIMIT } = await import('../src/hooks/useSearchHistory.ts');
  assert.deepEqual(sanitizeSearchHistory(['a', 3, ' ', 'b']), ['a', 'b']);
  assert.deepEqual(sanitizeSearchHistory('x'), []);
  assert.equal(sanitizeSearchHistory(Array.from({ length: 30 }, (_, i) => `q${i}`)).length, SEARCH_HISTORY_LIMIT);
  const { keyJumpFraction } = await import('../src/lib/playerKeys.ts');
  assert.equal(keyJumpFraction({ key: '1', repeat: false }), 0.1, 'AZERTY Shift+& gives key 1');
  assert.equal(keyJumpFraction({ key: '!', repeat: false }), null);
  assert.equal(keyJumpFraction({ key: '1', repeat: true }), null, 'no repeat');
  const { isFinaleEpisode } = await import('../src/lib/finale.ts');
  assert.equal(isFinaleEpisode(8, 12), false, 'a short provider list is not the end of the show');
  assert.equal(isFinaleEpisode(12, 12), true);
  assert.equal(isFinaleEpisode(3, null), true, 'total unknown: trust the missing next episode');
  assert.equal(isFinaleEpisode(3, 0), true);
  assert.equal(signedSeconds(300), '+0.3');
  assert.equal(signedSeconds(-100), '-0.1');
  assert.equal(signedSeconds(0), '0');
  assert.equal(signedSeconds(1500), '+1.5');
  assert.equal(nudge(4900, 100, -5000, 5000), 5000);
  assert.equal(nudge(5000, 100, -5000, 5000), 5000, 'stays at the limit');
  assert.equal(nudge(0.1 * 3 * 1000, -100, -5000, 5000), 200, 'float noise is rounded away');
  console.log('player key helpers: ok');
}

// c-endflow: the end of an episode (up next, still watching, sleep timer, resume toast, skip modes).
{
  const up = await import('../src/lib/upNext.ts');
  const at = (input) => up.upNextStart(input)?.at ?? null;
  assert.equal(at({ duration: 1440 }), 1420, 'no ED times: the last 20 s');
  assert.equal(at({ duration: 1440, edStart: 1180, edEnd: 1440 }), 1296, 'never before 90 %, so the episode still counts as watched');
  assert.equal(at({ duration: 1440, edStart: 1330, edEnd: 1430 }), 1330, 'the card comes with the ending');
  assert.equal(at({ duration: 1440, edStart: 1330, edEnd: 1440 }), 1330, 'an ending to the very end');
  assert.equal(at({ duration: 1440, edStart: 1200, edEnd: 1260 }), 1420, 'post-credits scene: wait for the real end');
  assert.equal(at({ duration: 1440, edStart: 300, edEnd: 390 }), 1420, 'an ending far from the end is not trusted');
  assert.equal(at({ duration: 1440, edStart: 1330, edEnd: 1430, mixedEdEnd: 1380 }), 1380, 'not over story content');
  assert.equal(at({ duration: 1440, edStart: 1330, edEnd: 1430, mixedEdEnd: 1000 }), 1330, 'a mixed ending that ended earlier changes nothing');
  assert.equal(at({ duration: 0 }), null, 'no length known');
  assert.equal(at({ duration: 40 }), null, 'a clip has no end card');
  assert.equal(up.hasPostCredits(1440, 1260), true);
  const credits = up.upNextStart({ duration: 1440, edStart: 1200, edEnd: 1260 });
  assert.equal(credits.postCredits, true, 'post-credits scene: the card waits, no countdown cuts the scene');
  assert.equal(credits.lookAt, 1200, 'the next episode is looked up while the ending plays');
  assert.equal(up.upNextStart({ duration: 1440, edStart: 1330, edEnd: 1430 }).postCredits, false);
  assert.equal(up.upNextStart({ duration: 1440, edStart: 300, edEnd: 390 }).postCredits, false, 'a wrong ending match is no post-credits scene');
  assert.equal(up.upNextStart({ duration: 1440, edStart: 300, edEnd: 390 }).lookAt, 1420, 'nor a time to look up');
  assert.equal(up.upNextStart({ duration: 1440, edStart: 1180, edEnd: 1440 }).lookAt, 1180, 'an ending before the 90 % floor: look up at its start');
  assert.equal(up.upNextStart({ duration: 1440, edStart: 1330, edEnd: 1430, mixedEdEnd: 1380 }).lookAt, 1330);
  assert.equal(up.upNextStart({ duration: 1440 }).lookAt, 1420, 'no ending times: look up with the card');
  assert.equal(up.hasPostCredits(1440, 1430), false);
  assert.equal(up.hasPostCredits(1440, null), false);
  assert.equal(up.upNextLeft(0, 3000, 10), 7);
  assert.equal(up.upNextLeft(0, 99000, 10), 0, 'never below zero');
  assert.deepEqual([up.normalizeUpNextSeconds(5), up.normalizeUpNextSeconds(15), up.normalizeUpNextSeconds(7), up.normalizeUpNextSeconds('x')], [5, 15, 10, 10]);
  const order = [
    { node: { id: 1 }, side: false, current: false },
    { node: { id: 2 }, side: false, current: true },
    { node: { id: 3 }, side: true, current: false },
    { node: { id: 4 }, side: false, current: false },
  ];
  assert.equal(up.sequelEntry(order)?.node.id, 4, 'a side story is not the sequel');
  assert.equal(up.sequelEntry(order.slice(0, 2)), null, 'no sequel');
  assert.equal(up.sequelEntry([]), null);
  const announced = [
    { node: { id: 2 }, side: false, current: true },
    { node: { id: 5, status: 'NOT_YET_RELEASED' }, side: false, current: false },
  ];
  assert.equal(up.sequelEntry(announced), null, 'an announced sequel that has not aired is not offered');
  assert.equal(up.sequelEntry([...announced, { node: { id: 6, status: 'FINISHED' }, side: false, current: false }])?.node.id, 6);

  const sw = await import('../src/lib/stillWatching.ts');
  assert.equal(sw.askStillWatching(2, 3), false);
  assert.equal(sw.askStillWatching(3, 3), true, 'after 3 auto-advances the 4th boundary asks');
  assert.equal(sw.askStillWatching(99, 0), false, 'off never asks');
  assert.equal(sw.afterAutoAdvance(1, false), 2);
  assert.equal(sw.afterAutoAdvance(1, true), 1, 'queued episodes do not count');
  assert.deepEqual([sw.normalizeStillWatching(0), sw.normalizeStillWatching(5), sw.normalizeStillWatching(4), sw.normalizeStillWatching(undefined)], [0, 5, 3, 3]);

  const sl = await import('../src/lib/sleepTimer.ts');
  const timer = sl.startSleepMinutes(15, 1000);
  assert.deepEqual(timer, { kind: 'minutes', endsAt: 1000 + 15 * 60_000 });
  assert.equal(sl.sleepLeftMs(timer, 1000 + 60_000), 14 * 60_000);
  assert.equal(sl.sleepLeftMs({ kind: 'episode' }, 0), null);
  assert.equal(sl.sleepLeftMs(null, 0), null);
  assert.equal(sl.sleepDue(timer, timer.endsAt - 1), false);
  assert.equal(sl.sleepDue(timer, timer.endsAt), true);
  assert.equal(sl.sleepDue({ kind: 'episode' }, 1e12), false, 'the end-of-episode timer fires at the boundary, not by the clock');
  assert.equal(sl.formatSleepLeft(61_000), '1:01');
  assert.equal(sl.formatSleepLeft(59_001), '1:00');
  assert.equal(sl.formatSleepLeft(0), '0:00');
  assert.equal(sl.formatSleepLeft(60 * 60_000), '60:00');

  const rt = await import('../src/lib/resumeToast.ts');
  assert.equal(rt.showResumeToast(754, 755), true);
  assert.equal(rt.showResumeToast(0, 0), false, 'nothing was resumed');
  assert.equal(rt.showResumeToast(3, 3), false, 'a few seconds is not a resume');
  assert.equal(rt.showResumeToast(754, 0), false, 'the engine started from the beginning');

  const sm = await import('../src/lib/skipMode.ts');
  assert.deepEqual(sm.resolveSkipModes(undefined, { intro: true, outro: false }), { intro: 'auto', outro: 'button', recap: 'button' }, 'old on/off values carry over');
  assert.deepEqual(sm.resolveSkipModes({ intro: 'off', recap: 'auto' }, { intro: true, outro: true }), { intro: 'off', outro: 'auto', recap: 'auto' }, 'a chosen mode wins over the old switch');
  assert.equal(sm.resolveSkipModes({ intro: 'bogus' }, { intro: false, outro: false }).intro, 'button', 'a bad stored value is ignored');
  assert.equal(sm.clampFallbackSeconds(85), 85);
  assert.equal(sm.clampFallbackSeconds(10), 60);
  assert.equal(sm.clampFallbackSeconds(500), 120);
  assert.equal(sm.clampFallbackSeconds(87), 85, 'steps of 5');
  assert.equal(sm.clampFallbackSeconds('x'), 85);
  assert.equal(sm.fallbackSecondsFor({ 5: 100 }, 5), 100);
  assert.equal(sm.fallbackSecondsFor({ 5: 100 }, 6), 85);
  assert.equal(sm.fallbackSecondsFor(undefined, 6), 85);
  assert.deepEqual(sm.withFallbackSeconds({ 5: 100 }, 5, 85), {}, 'the default is not stored');
  assert.deepEqual(sm.withFallbackSeconds({}, 7, 95), { 7: 95 });
  let big = {};
  for (let i = 1; i <= 205; i++) big = sm.withFallbackSeconds(big, i, 90);
  assert.equal(Object.keys(big).length, 200, 'the map stays bounded');
  assert.ok(205 in big, 'the show just set is kept');
  let full = {};
  for (let i = 1; i <= 200; i++) full = sm.withFallbackSeconds(full, 1000 + i, 90);
  full = sm.withFallbackSeconds(full, 5, 95);
  assert.equal(full[5], 95, 'a low id set on a full map is not the one dropped');
  assert.equal(Object.keys(full).length, 200);

  const ep = await import('../src/lib/episodeProgress.ts');
  const rows = [[1, 720_000, 1_440_000], [2.5, 1_440_000, 1_440_000]];
  assert.equal(ep.progressFor(rows, 1), 0.5);
  assert.equal(ep.progressFor(rows, 2.5), 1);
  assert.equal(ep.progressFor(rows, 3), 0);
  assert.equal(ep.progressFor([[1, 5, 0]], 1), 0, 'no length known');
  assert.equal(ep.progressFor(undefined, 1), 0);

  console.log('end of episode: ok');
}

// ---- e-mpv: volume past 100 %, sound modes, picture, screenshots, stats, chapters ----
{
  const v = await import('../src/lib/volumeBoost.ts');
  assert.equal(v.MAX_LEVEL, 1.3);
  assert.equal(v.stepLevel(1, 0.05), 1.05, 'goes past 100 %');
  assert.equal(v.stepLevel(1.28, 0.05), 1.3, 'stops at 130 %');
  assert.equal(v.stepLevel(0.02, -0.05), 0, 'stops at 0');
  assert.equal(v.stepLevel(0.1 + 0.2, 0.05), 0.35, 'float noise is rounded away');
  assert.equal(v.elementVolume(1.2), 1, 'an element never takes more than 1');
  assert.equal(v.elementVolume(0.4), 0.4);
  assert.equal(v.extraGain(0.4), 1, 'no gain below 100 %');
  assert.equal(v.extraGain(1.2), 1.2);
  assert.equal(v.levelFromElement(0.5, 1.2), 0.5, 'an element below 1 is the level');
  assert.equal(v.levelFromElement(1, 1.2), 1.2, 'at 1 the boost stays');
  assert.equal(v.levelFromElement(1, 0.7), 1, 'a stale lower level cannot pull it down');
  assert.equal(v.clampLevel(Number.NaN), 1);
  assert.equal(v.clampLevel(9), 1.3);
  assert.equal(v.BOOST_FROM, 1);
  const { media, sent } = player();
  media.volume = 1.2;
  assert.equal(media.volume, 1.2, 'the stand-in goes past 100 %');
  assert.deepEqual(sent.at(-1), { action: 'set_volume', value: 120 });
  media.volume = 5;
  assert.equal(media.volume, 1.3);
  media.handle({ kind: 'property', name: 'volume', value: 90 });
  assert.equal(media.volume, 0.9);
  console.log('volume boost: ok');
}
{
  const s = await import('../src/lib/soundMode.ts');
  assert.deepEqual([...s.SOUND_MODES], ['normal', 'dialogue', 'night']);
  assert.equal(s.migrateSoundMode(null, 'boost'), 'dialogue', 'the old dialogue boost switch');
  assert.equal(s.migrateSoundMode(null, 'normal'), 'normal');
  assert.equal(s.migrateSoundMode(null, null), 'normal');
  assert.equal(s.migrateSoundMode('night', 'boost'), 'night', 'a new choice wins');
  assert.equal(s.migrateSoundMode('nonsense', 'boost'), 'dialogue');
  assert.equal(s.mpvPreset('night'), 'night');
  assert.equal(s.mpvPreset('normal'), 'none');
  assert.equal(s.webBoost('dialogue'), true);
  assert.equal(s.webBoost('night'), false, 'Night is mpv only');
  console.log('sound modes: ok');
}
{
  const p = await import('../src/lib/pictureAdjust.ts');
  assert.equal(p.cssFilter(p.NO_ADJUST), 'none');
  assert.equal(p.cssFilter({ ...p.NO_ADJUST, brightness: 50 }), 'brightness(1.5)');
  assert.equal(p.cssFilter({ brightness: -100, contrast: 20, saturation: -50, gamma: 80 }), 'brightness(0) contrast(1.2) saturate(0.5)', 'gamma has no CSS filter');
  assert.equal(p.clampAdjust({ brightness: 500, contrast: -500, saturation: Number.NaN, gamma: 3.4 }).brightness, 100);
  assert.deepEqual(p.clampAdjust({ brightness: 500, contrast: -500, saturation: Number.NaN, gamma: 3.4 }), { brightness: 100, contrast: -100, saturation: 0, gamma: 3 });
  assert.equal(p.isNeutral(p.NO_ADJUST), true);
  assert.equal(p.isNeutral({ ...p.NO_ADJUST, gamma: 1 }), false);
  const z = p.NO_VIEW;
  assert.deepEqual(z, { zoom: 1, panX: 0, panY: 0, aspect: 'original' });
  assert.equal(p.stepZoom(1, 1), 1.25);
  assert.equal(p.stepZoom(4, 1), 4, 'stops at 4');
  assert.equal(p.stepZoom(1, -1), 1, 'zoom out stops at the normal size');
  assert.equal(p.stepZoom(1.25, -1), 1);
  assert.deepEqual(p.panBy({ ...z, zoom: 2 }, 0.1, 0), { ...z, zoom: 2, panX: 0.1 });
  assert.equal(p.panBy({ ...z, zoom: 2, panX: 0.95 }, 0.1, 0).panX, 1, 'limited');
  assert.deepEqual(p.panBy(z, 0.1, 0), z, 'no panning at the normal size');
  assert.equal(p.viewTransform(z, 16 / 9), 'none');
  assert.equal(p.viewTransform({ ...z, zoom: 2, panX: 0.1 }, 16 / 9), 'translate(10%, 0%) scale(2, 2)');
  // 4:3 for a 16:9 picture: narrower, same height.
  assert.equal(p.viewTransform({ ...z, aspect: '4_3' }, 16 / 9), 'scale(0.75, 1)');
  // 21:9 for a 4:3 picture: wider than the box allows, so the height shrinks.
  assert.equal(p.viewTransform({ ...z, aspect: '21_9' }, 4 / 3), 'scale(1, 0.5714)');
  assert.equal(p.viewTransform({ ...z, aspect: '16_9' }, Number.NaN), 'none', 'unknown size: no change');
  // The subtitle area gets the inverse, so the cues keep their size and place while the
  // picture is zoomed, moved or reshaped: applying it after the picture's own transform
  // (centre origin) brings every point of a 1000x500 player back where it was.
  assert.equal(p.cueTransform(z, 16 / 9, 1000, 500), 'none');
  assert.equal(p.cueTransform({ ...z, zoom: 2 }, 16 / 9, 0, 0), 'none', 'size not known yet');
  const back = (view, ratio, [x, y]) => {
    const m = /^matrix\((.+)\)$/.exec(p.cueTransform(view, ratio, 1000, 500))[1].split(',').map(Number);
    const [cx, cy] = [m[0] * x + m[4], m[3] * y + m[5]];
    const move = /translate\((-?[\d.]+)%, (-?[\d.]+)%\)/.exec(p.viewTransform(view, ratio)) ?? [0, 0, 0];
    const scale = /scale\(([\d.]+), ([\d.]+)\)/.exec(p.viewTransform(view, ratio)) ?? [0, 1, 1];
    return [500 + (move[1] / 100) * 1000 + scale[1] * (cx - 500), 250 + (move[2] / 100) * 500 + scale[2] * (cy - 250)];
  };
  for (const view of [{ ...z, zoom: 2 }, { ...z, zoom: 3, panX: 0.4, panY: -0.6 }, { ...z, aspect: '4_3' }]) {
    for (const point of [[0, 0], [500, 460], [1000, 500]]) {
      const [x, y] = back(view, 16 / 9, point);
      assert.ok(Math.abs(x - point[0]) < 0.5 && Math.abs(y - point[1]) < 0.5, `${JSON.stringify(view)} ${point} -> ${x},${y}`);
    }
  }
  console.log('picture helpers: ok');
}
{
  const n = await import('../src/lib/screenshotName.ts');
  assert.equal(n.screenshotHint('Frieren', 3), 'Frieren - Episode 3');
  assert.equal(n.screenshotHint('', 3), 'Episode 3');
  assert.equal(n.screenshotHint('Frieren', null), 'Frieren');
  assert.equal(n.screenshotHint('', null), '');
  assert.equal(n.base64Payload('data:image/png;base64,QUJD'), 'QUJD');
  assert.equal(n.base64Payload('data:image/jpeg;base64,QUJD'), null, 'only PNG');
  assert.equal(n.base64Payload('nope'), null);
  console.log('screenshot helpers: ok');
}
{
  const f = await import('../src/lib/playerStats.ts');
  assert.equal(f.formatBitrate(2_500_000), '2.5 Mbit/s');
  assert.equal(f.formatBitrate(640_000), '640 kbit/s');
  assert.equal(f.formatBitrate(0), null);
  assert.equal(f.formatBitrate(undefined), null);
  assert.equal(f.formatSize(1920, 1080), '1920×1080');
  assert.equal(f.formatSize(0, 1080), null);
  const rows = f.statRows({ engine: 'mpv', server: 'Demo', width: 1280, height: 720, videoCodec: 'h264', fps: 23.976, videoBitrate: 1_200_000, cacheSeconds: 12.34, dropped: 2, hwdec: 'no' });
  assert.deepEqual(rows.map((r) => r.id), ['engine', 'server', 'size', 'codec', 'fps', 'bitrate', 'buffer', 'dropped', 'hwdec']);
  assert.equal(rows.find((r) => r.id === 'fps').value, '23.98');
  assert.equal(rows.find((r) => r.id === 'buffer').value, '12.3');
  assert.deepEqual(f.statRows({ engine: 'web' }).map((r) => r.id), ['engine'], 'unknown values are left out');
  console.log('stats rows: ok');
}
{
  const { chapterTicks, chapterAt } = await import('../src/lib/timelineRanges.ts');
  const chapters = [{ title: 'Intro', time: 0 }, { title: 'Part A', time: 90 }, { title: 'Part B', time: 600 }, { title: 'Late', time: 5000 }];
  assert.deepEqual(chapterTicks(chapters, 1400), [90, 600], 'the start and anything past the end are no ticks');
  assert.deepEqual(chapterTicks(chapters, 0), []);
  assert.deepEqual(chapterTicks([], 1400), []);
  assert.equal(chapterAt(chapters, 100), 1);
  assert.equal(chapterAt(chapters, 0), 0);
  assert.equal(chapterAt(chapters, 599.9), 1);
  assert.equal(chapterAt([], 5), -1);
  console.log('chapter ticks: ok');
}
// f-tracks: Signs & Songs, subtitle lines, per-show choices, rewind subtitles, bookmarks.
{
  const ss = await import('../src/lib/signsSongs.ts');
  for (const label of ['Signs & Songs', 'English (Signs/Songs)', 'Signs and Songs', 'S&S', 'English [Forced]', 'Karaoke', 'Lyrics', 'OP/ED', 'Songs', 'Signs', 'en - signs']) {
    assert.equal(ss.isSignsAndSongs(label), true, label);
  }
  for (const label of ['English', 'Spanish (Latin America)', 'Japanese', 'Portuguese', 'Full subtitles', 'Design', 'Assassins', '', null]) {
    assert.equal(ss.isSignsAndSongs(label), false, String(label));
  }

  // The automatic pick skips them, still allows them by hand (they stay in the list).
  const tracks = (...labels) => labels.map((language) => ({ url: language, language, format: 'srt' }));
  // A small stand-in for normalizeLanguage: the first word, as a code.
  const norm = (label) => ({ english: 'en', eng: 'en', french: 'fr', fre: 'fr', spanish: 'es', 'español': 'es' })[(label ?? '').trim().toLowerCase().split(/[\s(]/)[0]] ?? null;
  const defaultSubtitleIndex = (subs, wanted) => ss.defaultSubtitleIndex(subs, wanted, norm);
  assert.equal(defaultSubtitleIndex(tracks('English (Signs & Songs)', 'English'), ['en']), 1, 'the full track wins over S&S of the same language');
  assert.equal(defaultSubtitleIndex(tracks('Signs & Songs', 'Spanish'), ['en']), 1, 'no wanted language: the first track that is not S&S');
  assert.equal(defaultSubtitleIndex(tracks('Signs & Songs', 'Forced'), ['en']), -1, 'only S&S tracks: none is picked');
  assert.equal(defaultSubtitleIndex(tracks('English', 'French'), ['fr']), 1, 'unchanged without S&S');
  assert.equal(ss.defaultSubtitleIndex([{ language: 'English' }, { language: 'French', is_default: true }], ['de'], norm), 1, 'no wanted language: the provider default');
  assert.equal(ss.defaultSubtitleIndex([], ['en'], norm), -1);

  const track = (id, title, lang, selected = false) => ({ id, type: 'sub', title, lang, codec: 'ass', selected, external_filename: null });
  const embedded = [track(1, 'Signs & Songs', 'eng', true), track(2, 'Full', 'eng'), track(3, 'Dialogue', 'fre')];
  assert.equal(ss.avoidSignsSongs(embedded, ['en'], norm), 2, 'mpv showed S&S: the full track of the wanted language');
  assert.equal(ss.avoidSignsSongs(embedded, ['fr'], norm), 3);
  assert.equal(ss.avoidSignsSongs(embedded, [], norm), 2, 'no wanted language: the first track that is not S&S');
  assert.equal(ss.avoidSignsSongs([track(1, 'Full', 'eng', true), track(2, 'Signs', 'eng')], ['en'], norm), null, 'a good track is already shown');
  assert.equal(ss.avoidSignsSongs([track(1, 'Signs & Songs', 'eng', true)], ['en'], norm), null, 'nothing better exists');
  assert.equal(ss.avoidSignsSongs([track(1, 'Full', 'eng')], ['en'], norm), null, 'nothing shown');
}
{
  const sl = await import('../src/lib/subtitleLines.ts');
  const starts = [10, 20, 30, 40];
  assert.equal(sl.nextLineStart(starts, 25), 30);
  assert.equal(sl.nextLineStart(starts, 30), 40, 'a line that starts now is not the next one');
  assert.equal(sl.nextLineStart(starts, 40), null);
  assert.equal(sl.lastLineStart(starts, 25), 20);
  assert.equal(sl.lastLineStart(starts, 30), 30, 'a line starting now is the last one');
  assert.equal(sl.lastLineStart(starts, 5), null);
  assert.equal(sl.previousLineStart(starts, 25), 20);
  assert.equal(sl.previousLineStart(starts, 20.5), 10, 'just after a start, the one before it');
  assert.equal(sl.previousLineStart(starts, 10.5), null);
  assert.equal(sl.previousLineStart([], 5), null);
  assert.equal(sl.linesFrom([30, 10, 10, 20, NaN]).join(), '10,20,30', 'sorted, without repeats or junk');

  // The shifted cue starts at 20 s; it is 25 s now: the delay grows by 5 s so it starts now.
  assert.equal(sl.syncedDelayMs(0, 20, 25), 5000);
  assert.equal(sl.syncedDelayMs(-1500, 20, 19), -2500);
  assert.equal(sl.syncedDelayMs(0, 20, 400), 5000, 'kept inside the delay limit');
  assert.equal(sl.syncedDelayMs(4000, 20, 19), 3000);
  assert.equal(sl.syncedDelayMs(0, 20, 20.0004), 0);
}
{
  const sc = await import('../src/lib/showChoices.ts');
  const opts = [{ id: 'ext:0', label: 'English' }, { id: 'ext:1', label: 'Español' }, { id: 'mpv:4', label: 'Full · eng' }];
  const norm = (label) => ({ english: 'en', 'español': 'es', spanish: 'es' })[(label ?? '').trim().toLowerCase()] ?? null;
  assert.equal(sc.matchOption(opts, 'english', norm), 'ext:0', 'case does not matter');
  assert.equal(sc.matchOption(opts, ' Español ', norm), 'ext:1');
  assert.equal(sc.matchOption(opts, 'Spanish', norm), 'ext:1', 'the same language by another name');
  assert.equal(sc.matchOption(opts, 'German', norm), null);
  assert.equal(sc.matchOption(opts, '', norm), null);
  assert.equal(sc.matchOption([], 'English', norm), null);
  assert.equal(sc.matchOption([{ id: 'a', label: 'Dub' }, { id: 'b', label: 'Dub' }], 'dub', norm), 'a', 'the first of equal labels');

  let map = sc.withChoice({}, 7, { subtitle: 'English' });
  map = sc.withChoice(map, 7, { audio: 'Japanese' });
  map = sc.withChoice(map, 7, { delayMs: -500 });
  assert.deepEqual(sc.choicesFor(map, 7), { subtitle: 'English', audio: 'Japanese', delayMs: -500 }, 'choices are kept next to each other');
  const before = map;
  sc.withChoice(map, 7, { subtitle: 'Off' });
  assert.deepEqual(map, before, 'the old map is not changed');
  assert.deepEqual(sc.choicesFor(sc.withChoice(map, 7, { delayMs: 0 }), 7).delayMs, undefined, 'no delay is not stored');
  assert.equal(sc.choicesFor(map, 7).audio, 'Japanese');
  assert.deepEqual(sc.choicesFor(map, 8), {}, 'nothing saved: no change');
  assert.deepEqual(sc.choicesFor(undefined, 8), {});
  assert.deepEqual(sc.forgetChoices(map, 7), {}, 'forgotten');
  assert.equal(sc.forgetChoices(map, 99), map, 'nothing to forget keeps the same map');
  assert.deepEqual(sc.withChoice({}, 7, { delayMs: 0 }), {}, 'nothing to store');

  let big = {};
  for (let i = 1; i <= sc.MAX_SHOW_CHOICES + 5; i++) big = sc.withChoice(big, i, { audio: 'x' });
  assert.equal(Object.keys(big).length, sc.MAX_SHOW_CHOICES, 'the map stays bounded');
  assert.ok(!sc.choicesFor(big, 1).audio && sc.choicesFor(big, sc.MAX_SHOW_CHOICES + 5).audio, 'the oldest make room');
  big = sc.withChoice(big, 6, { audio: 'y' });
  big = sc.withChoice(big, 999999, { audio: 'z' });
  assert.equal(sc.choicesFor(big, 6).audio, 'y', 'a show used again is not the oldest');
  assert.ok(!sc.choicesFor(big, 7).audio, 'the one after it was the oldest');
  assert.equal(sc.choicesFor(sc.withChoice({}, 5, { subtitle: 'x'.repeat(500) }), 5).subtitle.length, sc.MAX_CHOICE_LABEL, 'long names are cut');
  assert.deepEqual(sc.choicesFor(sc.withChoice({}, 5, { delayMs: 99999 }), 5), { delayMs: 5000 }, 'the delay stays inside its limit');
  assert.deepEqual(sc.withChoice({}, Number.NaN, { audio: 'x' }), {}, 'no id, no entry');

  // The speed is kept per show too, inside the player's range.
  assert.deepEqual(sc.choicesFor(sc.withChoice({}, 5, { speed: 1.25 }), 5), { speed: 1.25 });
  assert.equal(sc.choicesFor(sc.withChoice({}, 5, { speed: 9 }), 5).speed, 4, 'capped at 4x');
  assert.equal(sc.choicesFor(sc.withChoice({}, 5, { speed: 0.01 }), 5).speed, 0.25, 'raised to 0.25x');
  assert.deepEqual(sc.withChoice({}, 5, { speed: Number.NaN }), {}, 'a bad speed is not stored');
  assert.equal(sc.choicesFor(sc.withChoice({ 'show-5-sub': { speed: 2 } }, 5, { audio: 'x' }), 5).speed, 2, 'other choices keep the speed');
  assert.equal(sc.startSpeed({ speed: 1.5 }), 1.5);
  assert.equal(sc.startSpeed({}), null, 'nothing saved: the default speed stays');
}
{
  const rw = await import('../src/lib/rewindSubs.ts');
  assert.equal(rw.REWIND_SUBS_MS, 10000);
  const ids = ['ext:0', 'ext:1'];
  assert.equal(rw.rewindTarget('ext:1', 'ext:0', ids), 'ext:1', 'the track last used');
  assert.equal(rw.rewindTarget(null, 'ext:0', ids), 'ext:0', 'a dub: the wanted subtitle language');
  assert.equal(rw.rewindTarget('ext:9', 'ext:0', ids), 'ext:0', 'a track that is gone');
  assert.equal(rw.rewindTarget(null, null, ids), null);
  assert.equal(rw.rewindTarget('off', 'off', ids), null, 'off is no track');
  assert.equal(rw.rewindOffDue('ext:1', 'ext:1'), true, 'still what the rewind switched on: off again');
  assert.equal(rw.rewindOffDue('ext:1', 'ext:0'), false, 'the viewer changed it meanwhile');
  assert.equal(rw.rewindOffDue('ext:1', 'off'), false, 'already off');
}
{
  const bm = await import('../src/lib/bookmarks.ts');
  const list = [{ id: 1, position_ms: 30000, label: '' }, { id: 2, position_ms: 600000, label: 'duel' }, { id: 3, position_ms: 9_999_000, label: 'late' }];
  assert.deepEqual(bm.bookmarkTicks(list, 1200).map((tick) => [tick.id, tick.fraction]), [[1, 0.025], [2, 0.5]], 'beyond the length: no tick');
  assert.deepEqual(bm.bookmarkTicks(list, 0), [], 'no length yet');
  assert.equal(bm.bookmarkSeconds(list[1]), 600);
  assert.equal(bm.bookmarkTitle({ id: 1, position_ms: 90000, label: '' }, '1:30'), '1:30');
  assert.equal(bm.bookmarkTitle(list[1], '10:00'), 'duel');
  assert.equal(bm.nearBookmark(list, 30.5), list[0], 'within a second of one');
  assert.equal(bm.nearBookmark(list, 50), null);
  assert.equal(bm.MAX_LABEL, 60);
  // mpv moved the subtitles itself (sub-step): the stand-in tells the page.
  const { media } = player();
  let changes = 0;
  media.addEventListener('subdelaychange', () => changes++);
  media.handle({ kind: 'property', name: 'sub-delay', value: -1.5 });
  assert.equal(media.subtitleDelay, -1.5);
  assert.equal(changes, 1);
  media.handle({ kind: 'property', name: 'sub-delay', value: null });
  assert.equal(changes, 1, 'an unknown value changes nothing');
  const pe = await import('../src/lib/pauseExtras.ts');
  const edge = (role, id, full, medium = `https://img/${id}.jpg`) => ({ role, node: { id, name: { full }, image: { medium } } });
  const edges = [edge('SUPPORTING', 1, 'Side'), edge('MAIN', 2, 'Hero'), edge('MAIN', 3, 'Heroine'), edge('MAIN', 4, 'Rival'), edge('MAIN', 5, 'Friend'), edge('MAIN', 6, 'Sixth'), edge('MAIN', 7, 'No picture', null), { role: 'MAIN', node: null }];
  assert.deepEqual(pe.mainCharacters(edges).map((c) => c.name), ['Hero', 'Heroine', 'Rival', 'Friend'], 'main characters, at most four, with a picture');
  assert.deepEqual(pe.mainCharacters([edge('SUPPORTING', 1, 'Side')]), [], 'none when nobody is main');
  assert.deepEqual(pe.mainCharacters(null), []);
  assert.deepEqual(pe.mainCharacters(undefined), []);
  const theme = (slug, theme_type, song_title, artist_name = null) => ({ slug, theme_type, song_title, artist_name });
  assert.deepEqual(
    pe.themeSongs([theme('ED1', 'ED', 'Calm'), theme('OP1', 'OP', 'Blaze', 'Band'), theme('OP1', 'OP', 'Blaze', 'Band'), theme('OP2', 'OP', 'Second'), theme('ED2', 'ED', null)]),
    [{ slug: 'OP1', title: 'Blaze', artist: 'Band' }, { slug: 'ED1', title: 'Calm', artist: null }],
    'the first opening and ending that have a song name, once each'
  );
  assert.deepEqual(pe.themeSongs(undefined), []);
  assert.deepEqual(pe.themeSongs([theme('OP1', 'OP', '  ')]), []);
  console.log('tracks: ok');
}
// fix-d: per-show choices split by sub/dub, Signs & Songs in other languages and in the fallback.
{
  const ss = await import('../src/lib/signsSongs.ts');
  for (const label of ['Надписи', 'Надписи и песни', 'Песни', 'Carteles', 'Letreros', 'Letreiros', 'Panneaux', 'Schilder', 'SignsSongs', 'SignsAndSongs', 'English [SignsSongs]']) {
    assert.equal(ss.isSignsAndSongs(label), true, label);
  }
  for (const label of ['Русский', 'Español', 'Português', 'Français', 'Deutsch', 'Signsongless']) {
    assert.equal(ss.isSignsAndSongs(label), false, label);
  }

  const sc = await import('../src/lib/showChoices.ts');
  const norm = (label) => ((label ?? '').toLowerCase().startsWith('english') ? 'en' : null);
  const signsFirst = [{ id: 'ext:0', label: 'English [Signs]' }, { id: 'ext:1', label: 'English' }];
  assert.equal(sc.matchOption(signsFirst, 'English [Full]', norm), 'ext:1', 'the language fallback skips Signs & Songs');
  assert.equal(sc.matchOption([{ id: 'ext:0', label: 'English [Signs]' }], 'English [Full]', norm), null, 'only Signs & Songs left: nothing');
  assert.equal(sc.matchOption(signsFirst, 'English (Signs & Songs)', norm), 'ext:0', 'a saved Signs & Songs choice may match one');
  assert.equal(sc.matchOption(signsFirst, 'English [Signs]', norm), 'ext:0', 'the exact name still wins');

  // Sub and dub keep their own choices; a dub keeps no subtitle choice (it starts with subtitles off).
  let map = sc.withChoice({}, 7, { subtitle: 'English [Full]', audio: 'Japanese' }, 'sub');
  assert.deepEqual(sc.choicesFor(map, 7, 'dub'), {}, 'a choice made on the sub is not the dub one');
  map = sc.withChoice(map, 7, { subtitle: 'English', audio: 'English', delayMs: 300 }, 'dub');
  assert.deepEqual(sc.choicesFor(map, 7, 'dub'), { audio: 'English', delayMs: 300 });
  assert.deepEqual(sc.choicesFor(map, 7, 'sub'), { subtitle: 'English [Full]', audio: 'Japanese' });
  assert.deepEqual(sc.forgetChoices(map, 7), {}, 'forgetting a show forgets both');

  // A show with no saved delay starts at none, so one show's delay never runs into the next.
  assert.equal(sc.startDelayMs({ delayMs: 2000 }), 2000);
  assert.equal(sc.startDelayMs({}), 0);
  console.log('fix-d tracks: ok');
}

// Seek-bar thumbnails: tile math and placement.
{
  const { thumbFrame, thumbTile, tileCss, isLocalStream, localSource } = await import('../src/lib/seekThumbs.ts');
  const thumbs = { interval_s: 5, tile_width: 160, tile_height: 90, columns: 10, rows: 10, count: 230, sheets: ['a', 'b', 'c'] };
  assert.equal(thumbFrame(thumbs, 0), 0);
  assert.equal(thumbFrame(thumbs, 12), 2, 'rounds down to the frame');
  assert.equal(thumbFrame(thumbs, -4), 0, 'clamped at the start');
  assert.equal(thumbFrame(thumbs, 99999), 229, 'clamped at the last frame');
  assert.equal(thumbFrame(thumbs, Number.NaN), 0);
  assert.deepEqual(thumbTile(thumbs, 0), { sheet: 'a', column: 0, row: 0 });
  assert.deepEqual(thumbTile(thumbs, 5 * 37), { sheet: 'a', column: 7, row: 3 });
  assert.deepEqual(thumbTile(thumbs, 5 * 100), { sheet: 'b', column: 0, row: 0 });
  assert.deepEqual(thumbTile(thumbs, 5 * 229), { sheet: 'c', column: 9, row: 2 });
  assert.equal(thumbTile({ ...thumbs, sheets: ['a'] }, 5 * 150), null, 'sheet missing');
  assert.deepEqual(tileCss(thumbs, { sheet: 'a', column: 7, row: 3 }), {
    backgroundImage: 'url("a")', backgroundSize: '1600px 900px', backgroundPosition: '-1120px -270px',
  });
  assert.equal(isLocalStream('http://127.0.0.1:1234/tok/local/abc'), true);
  assert.equal(isLocalStream('http://127.0.0.1:1234/tok/stream/abc'), false);
  assert.equal(isLocalStream(''), false);
  const { buildProxyUrl } = await import('../src/lib/streamProxy.ts');
  const bare = 'http://127.0.0.1:4321/tok/local/abc123';
  assert.equal(localSource(bare), bare, 'bare form');
  assert.equal(localSource(buildProxyUrl('http://127.0.0.1:4321/tok', { url: bare })), bare, 'wrapped like the players do');
  assert.equal(localSource(buildProxyUrl('http://127.0.0.1:4321/tok', { url: 'https://cdn.example/v.m3u8', referer: 'https://x' })), null, 'wrapped stream');
  assert.equal(localSource('http://127.0.0.1:4321/tok/proxy'), null, 'no url param');
  assert.equal(localSource('http://127.0.0.1:4321/tok/proxy?url=' + encodeURIComponent('not a url')), null);
  assert.equal(localSource('not a url'), null);
  assert.equal(localSource(''), null);
  assert.equal(localSource('https://cdn.example/v.mp4'), null);
}

// Corner player (#12): where the playback session goes when the router moves.
{
  const { movedTo, nextDock, watchPathOf } = await import('../src/lib/playerDock.ts');
  assert.equal(watchPathOf('/watch/21/3', '?cat=dub'), '/watch/21/3?cat=dub');
  assert.equal(watchPathOf('/watch/-100000021/12.5', ''), '/watch/-100000021/12.5', 'stand-in ids and half episodes');
  assert.equal(watchPathOf('/watch/abc/3', ''), null, 'not an anime id');
  assert.equal(watchPathOf('/watch/21/x', ''), null, 'not an episode');
  assert.equal(watchPathOf('/detail/21', ''), null);
  assert.equal(watchPathOf('/watch/21/3/', '?cat=sub'), '/watch/21/3?cat=sub', 'one trailing slash, as the router allows');
  assert.equal(watchPathOf('/watch/21/3//', ''), null, 'not two');

  const at = (watchPath, playing = true, cornerAllowed = true, pushed = true) => ({ watchPath, playing, cornerAllowed, pushed });
  const back = (path, playing = false) => at(path, playing, true, false); // Back, Forward, a hash set by hand (POP), a tab switch
  const docked = nextDock(null, at('/watch/21/3?cat=sub'));
  assert.deepEqual(docked, { path: '/watch/21/3?cat=sub', corner: false, generation: 1 }, 'opening Watch docks a new session');
  assert.equal(nextDock(null, at(null)), null, 'nothing plays on other pages');

  // Moving inside the player (next episode, other server): the session takes the path, then the router follows.
  const moved = movedTo(docked, '/watch/21/4?cat=sub');
  assert.deepEqual(moved, { path: '/watch/21/4?cat=sub', corner: false, generation: 1, own: ['/watch/21/3?cat=sub'] }, 'its old path stays its own');
  assert.equal(nextDock(moved, at('/watch/21/4?cat=sub')), moved, 'its own replace keeps the same session');
  assert.equal(movedTo(docked, docked.path), docked, 'no move');
  const many = Array.from({ length: 30 }, (_, i) => `/watch/21/${i + 2}`).reduce(movedTo, docked);
  assert.equal(many.own.length, 20, 'only the last 20 paths are kept');
  assert.equal(many.own.at(-1), '/watch/21/30');

  // Leaving Watch: the corner only while playing and allowed; otherwise playback stops as before.
  const corner = nextDock(docked, at(null));
  assert.deepEqual(corner, { ...docked, corner: true }, 'leaving while playing goes to the corner');
  assert.equal(nextDock(docked, at(null, false)), null, 'leaving while paused or loading stops');
  assert.equal(nextDock(docked, at(null, true, false)), null, 'the setting is off: leaving stops');

  // In the corner: browsing keeps it, paused or not.
  assert.equal(nextDock(corner, at(null, false)), corner, 'browsing keeps the corner');
  // Expand, or a URL without audio or extension, docks the same player with its own choices.
  assert.deepEqual(nextDock(corner, at('/watch/21/3?cat=sub')), docked, 'Expand: same player');
  assert.deepEqual(nextDock(corner, at('/watch/21/3')), docked, 'no cat or prov in the URL: no preference');
  assert.deepEqual(nextDock(corner, back('/watch/21/3?hint=x')), docked, 'other parameters do not count');
  assert.deepEqual(nextDock(movedTo(corner, '/watch/21/3?cat=sub&prov=x'), at('/watch/21/3?cat=sub&prov=auto')).generation, 1, 'prov=auto (a Detail link): no preference');
  // Another anime, episode, audio or extension starts a new player.
  assert.deepEqual(nextDock(corner, at('/watch/21/3?cat=dub&prov=x')), { path: '/watch/21/3?cat=dub&prov=x', corner: false, generation: 2 }, 'other audio: new player');
  assert.deepEqual(nextDock(corner, at('/watch/99/1')), { path: '/watch/99/1', corner: false, generation: 2 });
  assert.deepEqual(nextDock(corner, at('/watch/21/4?cat=sub')), { path: '/watch/21/4?cat=sub', corner: false, generation: 2 }, 'another episode of the same title');

  // The corner moved on (auto-advance, party follow, server) while the tab still names the page it left.
  const advanced = movedTo(corner, '/watch/21/4?cat=sub');
  assert.equal(advanced.corner, true, 'an auto-advance in the corner keeps it there');
  assert.equal(nextDock(advanced, at(null, false)), advanced, 'and keeps it while browsing');
  const advancedDocked = { ...advanced, corner: false };
  assert.deepEqual(nextDock(advanced, back('/watch/21/3?cat=sub')), advancedDocked, 'Back to the page it left: same player, its episode');
  assert.deepEqual(nextDock(advanced, at('/watch/21/3?cat=sub')), { path: '/watch/21/3?cat=sub', corner: false, generation: 2 }, 'that episode opened anew from a link: a new player');
  assert.deepEqual(nextDock(advanced, at('/watch/21/4?cat=sub')), advancedDocked, 'Expand: its own episode');
  assert.deepEqual(nextDock(advanced, back('/watch/21/5')), { path: '/watch/21/5', corner: false, generation: 2 }, 'Back to another Watch page: a new player');
  assert.equal(nextDock(advancedDocked, back('/watch/21/3?cat=sub')), advancedDocked, 'Forward/Back to its own stale entry while docked: same player');

  // Hash moves (POP) to another anime, audio or extension (the ext-lab repros): a new player.
  const extA = nextDock(null, at('/watch/113415/1?cat=sub&prov=ext-a'));
  const left = nextDock(extA, at(null));
  assert.deepEqual(nextDock(left, back('/watch/113415/1?cat=dub&prov=ext-b')), { path: '/watch/113415/1?cat=dub&prov=ext-b', corner: false, generation: 2 }, 'from the corner: dub + ext-b plays');
  assert.deepEqual(nextDock(extA, back('/watch/113415/1?cat=sub&prov=ext-b')), { path: '/watch/113415/1?cat=sub&prov=ext-b', corner: false, generation: 2 }, 'docked: another extension');
  assert.equal(nextDock(nextDock(extA, at(null, false)), back('/watch/113415/1?cat=dub&prov=ext-b')).path, '/watch/113415/1?cat=dub&prov=ext-b', 'left paused (or corner off): a fresh player');
  const frieren = nextDock(null, at('/watch/154587/1?cat=sub'));
  assert.deepEqual(nextDock(frieren, back('/watch/182255/1?cat=sub', true)), { path: '/watch/182255/1?cat=sub', corner: false, generation: 2 }, 'docked: another anime');
  assert.deepEqual(nextDock(frieren, back('/watch/154587/2?cat=dub', true)), { path: '/watch/154587/2?cat=dub', corner: false, generation: 2 }, 'docked: another episode');
}

// Corner player (#12): a watch party guest follows the host into the corner, not back to Watch.
{
  const { partyFollow } = await import('../src/lib/playerDock.ts');
  const target = '/watch/21/4?cat=sub&prov=auto';
  assert.deepEqual(partyFollow('/detail/9', '/watch/21/3?cat=sub&prov=x', target), { kind: 'corner' }, 'corner: its episode changes, the tab stays');
  assert.deepEqual(partyFollow('/detail/9', '/watch/21/4?cat=sub&prov=x', target), { kind: 'stay' }, 'corner already on it');
  assert.deepEqual(partyFollow('/detail/9', '/watch/21/4?cat=dub', target), { kind: 'corner' }, 'other audio');
  assert.deepEqual(partyFollow('/watch/21/3?cat=sub', null, target), { kind: 'route', replace: true }, 'from Watch: replaced');
  assert.deepEqual(partyFollow('/detail/9', null, target), { kind: 'route', replace: false }, 'from another page: a new entry');
  assert.deepEqual(partyFollow('/watch/21/4?cat=sub&hint=x', null, target), { kind: 'stay' }, 'already there');
}

// Corner player (#12): every router move is seen, also between entries hash history keys "default".
{
  const { routeMark } = await import('../src/lib/playerDock.ts');
  assert.notEqual(routeMark('default', '/watch/1/1', '?prov=local'), routeMark('default', '/library', ''), 'reload, then a hash set by hand');
  assert.notEqual(routeMark('a1', '/library', ''), routeMark('b2', '/library', ''), 'a push to the same page is still a move');
  assert.equal(routeMark('a1', '/library', ''), routeMark('a1', '/library', ''), 'a re-render is not');
}

// A lost sound server is not a network error (WebKit reports it as MEDIA_ERR_NETWORK).
assert.equal(isSoundOutputFailure('Media failed to load: pa_stream_writable_size() failed: Connection terminated'), true);
assert.equal(isSoundOutputFailure('PipeWire stream error'), true);
assert.equal(isSoundOutputFailure('ALSA: underrun'), true);
assert.equal(isSoundOutputFailure('Media failed to load: HTTP 403'), false);
assert.equal(isSoundOutputFailure('papa_bear(1)'), false);
assert.equal(isSoundOutputFailure(''), false);
assert.equal(isSoundOutputFailure(undefined), false);
console.log('sound output errors: ok');

// A hand-set hash (`dev app go`, a typed address) is a new page even when the session once played that episode.
{
  const { isNewPage, movedTo, nextDock } = await import('../src/lib/playerDock.ts');
  const first = nextDock(null, { watchPath: '/watch/21/1', playing: true, cornerAllowed: true, pushed: true });
  const advanced = movedTo(first, '/watch/21/2'); // auto-advance: episode 1 is now one of its own
  const input = (pushed) => ({ watchPath: '/watch/21/1', playing: true, cornerAllowed: true, pushed });
  assert.equal(nextDock(advanced, input(false)), advanced, 'Back to its own entry keeps the session');
  const handSet = nextDock(advanced, input(isNewPage('POP', 'default')));
  assert.equal(handSet.path, '/watch/21/1', 'a hand-set hash opens the episode in the route');
  assert.equal(handSet.generation, advanced.generation + 1);
  assert.equal(isNewPage('POP', 'k3x9a'), false, 'Back or Forward to a router entry');
  assert.equal(isNewPage('PUSH', 'k3x9a'), true);
  console.log('hand-set hash opens the route episode: ok');
}
