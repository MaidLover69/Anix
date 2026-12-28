# Changelog

## 1.5.2

A yearly recap, a simpler Library, a better search, past seasons in the Schedule, and downloads that stay out of the way of what you are watching.

> **Updating from 1.5.1 or older:** the "Install update" button in those versions gives up after 30 seconds, which is too short on many connections. If it fails, download the 1.5.2 file from the website once. Your list, history and settings stay as they are. From 1.5.2 on, updates install normally.

### What's new and changed

**Your year in anime**
- New: a recap of what you watched, from 20 December to 15 January. Press Play recap and pick a pill: blue is friendly, red judges you.
- It plays by itself like a story, with a pause button. Guess which series you watched the most, see your biggest month and find out what type of viewer you are.
- At the end, take the other pill to see it again with the other comments.
- Save it as a picture to share. It is made on your computer, and nothing is sent anywhere.
- Find it on Home (with Playful touches on) or in Library › History. Episodes you only marked as watched by hand are not counted.

**Library**
- Four tabs instead of a long row: My List, Collections, History (with your stats) and My Files. Downloads have their own page in the sidebar.
- My List shows your own list and your connected trackers together. Filter by status, sort, search inside your list, see "Ep 5 of 12" and continue from the cover.
- Going back from an anime page returns to the same tab, filter and place.
- You can give a score while editing an entry. AniList and MyAnimeList receive it.

**Discover**
- Search suggests titles while you type, and "Did you mean…" helps with typos.
- One panel for all filters: include or leave out genres and themes, pick several formats, a range of years, the number of episodes, a score and a studio. You can also leave out what is already in your list.
- New rows to browse from, such as This season and Hidden gems. Results load as you scroll.

**Schedule**
- New: **Seasons** shows what came out in any past season and year.

**Downloads**
- New: **Download ahead** (Settings › Downloads, off by default). While Anix is open it downloads the next 1, 2, 3 or 5 episodes of a series in your list, and it stops before your disk has less free space than you chose.
- What you are watching comes first: downloads wait until the episode you are streaming is fully loaded, then go on from where they were.
- New: select several episodes, everything, or a whole series and delete them together.
- New: **Delete after watching** (off by default).
- See how much space each series takes, and sort by it.
- The quality you choose now comes before the kind of subtitles, so choosing 1080p no longer ends in a 720p file.
- Episodes you delete from your disk disappear from Anix.

**Plugins**
- Tell Anix your country (Settings › Plugins; it stays on your computer) and each plugin shows whether it plays there, or which country's VPN it needs.
- Verify windows also open on connections that block or cut off some sites, and a page that only says "blocked" is explained as such.

**Subtitles**
- New default look: larger white text with a black outline instead of a grey box, so subtitles look like part of the picture. They grow and shrink with the video, also in the corner player.
- If you had changed the box, it stays as you set it. A text size you chose keeps its size in the default player. You can turn the box on in Settings or in the player.
- Files that bring their own subtitle style still show that style.

**Home and sidebar**
- New: a TV mode button on Home.
- The sidebar stays open or collapsed as you set it, at any window size.

**Fixes**
- Installing an update from inside the app works on slower connections. It used to stop after 30 seconds.
- You can close the update window while it installs. Anix tells you when it is done.
- When Anix cannot update itself, it says why and what to do.
- Backups now include the days you watched, so your streak and recap come back after a restore.
- The offer to switch to the build for newer systems is only shown to AppImage users.
- The Library no longer says a change is waiting to be sent when no tracker is connected.
- After too many requests in a short time, AniList is used again as soon as it allows it, not three minutes later.
- The download folder is shown correctly in Arabic.

New texts are translated into the other languages by AI, so some wording may be imperfect.

### Technical changes

- **Downloads**: one hold for the app's queue while an online stream is loading (partial files are kept, the user's own pause wins, command-line downloads are not affected). Automatic rows are marked by their id, so the database is unchanged. A row whose file is gone is removed only when its folder is known to be there.
- **Web player**: reads up to 150 MB ahead, like the embedded player.
- **Search**: `search_anime` takes excluded genres, tags, formats, year and episode ranges and a studio; new `suggest_title` and `anime_tags`. Saved collections and cached searches keep working.
- **Site windows** use a local proxy with the app's DNS-over-HTTPS lookup and retry cut connections; private addresses are refused.
- **Plugin manifests**: optional `testedIn`, the countries where playback was checked.
- **Trackers**: scores are sent to AniList with one decimal and to MyAnimeList as whole numbers.
- **Updater**: the download uses the client without a total time limit. An `APPIMAGE` variable inherited from another app no longer makes an installed package look like an AppImage.
- **Recap**: counted from the dated watch events that exist since 1.3.0, plus AniList's own statistics for genres and finished series when connected.
- **Security**: zbus 5.19.1 (RUSTSEC-2026-0724). Another program on the same computer could cut off Anix's notifications and media keys.
- **Testing**: new Node and Rust tests for the changes above.

## 1.5.1

TV mode, a calmer Home and Discover that skip what you have seen, whole-series completion, and many fixes.

### What's new and changed

**TV mode**
- New: a bigger interface for a TV or a large screen seen from the couch (Settings › Appearance › TV mode, or `anix --tv` for one start). It has a clear focus ring, a bigger player bar, and you can move around with arrow keys or a remote: <kbd>Enter</kbd> opens, <kbd>Esc</kbd> goes back.

**Home**
- The New episodes row scrolls like the other rows, and you can add all or selected new episodes to a playlist.
- A picture opens the anime's page and the play button starts the episode.
- Scrolling is steadier, and a poster's menu no longer closes by itself.
- Continue watching: you can remove an entry (it comes back when you play that anime again), and finished anime you marked Completed are no longer offered.

**Discover, search and Surprise me**
- When you browse Discover, series you have already watched are now hidden by default. Searching by name still shows them, and the Hide watched switch now fills the page instead of often leaving it empty.
- Popular and recommendation rows leave out series you have finished.
- New: **One entry per series** (Settings › Sources, on by default) shows a series once instead of every season and special.
- Surprise me has two ways to pick, Normal and Full random, and a "Leave out 18+" switch.
- Discover remembers your filters for each tab.

**Anime page and Library**
- Choosing Completed on an anime page now shows the whole series (seasons, OVAs, movies), so you can pick which entries to mark and give each its own status. The aired episodes are marked as watched.
- New: "Mark all episodes as watched" in the episode list.
- Episodes you only mark by hand no longer count towards your watch streak.
- In History, a row opens the anime's page; Continue still resumes where you stopped.
- Edits made on the AniList tab are now also sent to Comick when it is connected, and Anix tells you if a service did not take the change.
- Empty Library screens have a button that takes you to browse anime.

**Player**
- New: a button at the top of the player opens the page of the anime you are watching.
- Anix remembers the volume and subtitle size for each show.
- Video and trailers pause when the window is hidden to the tray.
- Files on your computer: subtitles stored inside MKV files now show in the web player.

**Downloads and settings**
- New: hold and resume the download queue (running downloads finish), and open the folder of a download.
- New: "Reset this section" in Settings puts that section back to its defaults. Accounts, plugins, library and downloads are not touched.

**Fixes**
- Shows whose episodes are numbered on from earlier seasons now show the right numbers for the season, and your saved progress still matches.
- New-episode checks are fairer: reminders are no longer held up, and a slow plugin no longer stops other episodes from being checked.
- Some site check pages are now recognised, and a site that refuses automated access is reported as such.
- Choosing "search again" for a local file keeps a match you had confirmed.
- A hardware-decoding change made while the embedded player is starting is now applied.
- On a narrow window, the zoom is no longer rounded down by one step.

New texts are translated into the other languages by AI, so some wording may be imperfect.

### Technical changes

- **Database** (migrations only add; 1.5.0 data keeps working): `watch_history.hand_marked` (default 0) keeps marked-only episodes out of watch days; the sync queue gains `sync_done`, `sync_failed_since` and an attempt count; new indexes for the watched list and unread notices; `PRAGMA optimize` at start; old notified-episode records are pruned.
- **List sync**: status and progress are mirrored to Comick. Services that already took a status are not asked again. A Comick 5xx, or three 403s in a row, rests Comick for that run; 403/5xx give up only after 10 attempts and 24 hours, 400/404/422 at once. Explicit lower episode counts are sent; watched progress still never lowers. An edit waits at most 10 s for a running sync.
- **Plugin runtime**: plugins start after the first seconds; a lookup and the delayed load share one runtime per plugin; idle script garbage is collected and freed memory trimmed, never during a call. A runtime that is only busy is no longer marked broken. The script engine is updated to rquickjs 0.15 (fixes RUSTSEC-2026-0709, memory bugs in the bundled QuickJS); a plugin that runs out of memory now fails its own calls and is restarted, without waiting for its timeout.
- **Plugin network**: an empty `Origin` header means none is sent (also for downloads); check pages served with status 200 are matched by their whole title; refused automated access has its own failure kind, also in the CLI.
- **Release checks**: reminders run before probes; probes have a time budget per step and finish a search they started; the watched track is searched first and the starting plugin rotates per track.
- **Numbering**: continuous lists are renumbered once, when the listing is read, keeping the site's own number so older history, downloads and the CLI still resolve.
- **Catalogue**: list queries now ask for relations, used to group series. Hide watched reads further pages (capped), does at most 10 linked-series lookups, stops at a rate limit and shows a partial page when a later page fails.
- **Performance**: the English catalog loads as its own chunk, together with the chosen language, and a failed English load is retried.
- **Testing**: `anix --cli dev app player [state|play|pause|seek]` drives both players; new Node and Rust tests for the changes above.

## 1.5.0

Watch from a terminal with `anix --cli`, keep a video playing in a corner while you browse, tabs, and many fixes.

### Command line
- **`anix --cli`** works without a window, also next to an open Anix. With no command it asks what to watch: search, pick a title, an episode and sub or dub, and the episode plays in mpv or VLC. Playback comes from your enabled plugins in your language order, like in the app.
- Commands: `play <title> -e <list>` (episode lists like `1`, `1-5`, `1-3,7` or `all`; `--id` for an AniList id), `continue`, `history`, `watching`, `ne` (new episodes of the titles you have the bell on), `d <title> -e <list>` (download), `downloads [retry|cancel <n>]`, `mark <title> -e <list> watched|unwatched`, `bell <title> on|off`, `schedule [--today|--week]`, `ext list|on|off|refresh|add|remove|test|verify` and `completions fish|bash|zsh`. `--help` works on every level, `--json` gives machine-readable output.
- Progress is saved like in the app: with mpv as it plays, with VLC by a "Mark episode watched?" question at the end (`--yes` / `--no` answer it). List updates for AniList, MyAnimeList and Comick are sent the next time Anix starts.
- Pickers use fzf when it is installed (`--no-fzf` or `ANIX_CLI_FZF=0` turns it off), numbered menus otherwise. The prompts are translated like the app.
- Downloads from the command line show up in Anix › Downloads; Ctrl+C stops them and leaves them there to retry.
- Inside the Flatpak the command line cannot start a player on your system, so it prints the player command instead.
- A site that needs a check cannot be used from the terminal: `ext verify <id>` opens the check in Anix, and those titles play in Anix.
- Exit codes: 0 ok, 1 failed, 2 usage, 3 nothing found, 4 site needs Verify, 5 no plugin enabled, 6 player not installed.

### Testing tools
- **`anix --cli dev …`** for testing and bug reports: `--profile <dir>` keeps every folder inside a scratch folder, `dev selftest` runs offline checks in a temporary profile, `dev doctor` shows versions, folders and tools, `dev bundle <file>` writes a redacted report, `dev seed` fills a scratch profile with sample data, and `dev app` starts and drives the real app in a scratch profile. These commands only read, or write inside a scratch profile, and never print logins.

### Browsing
- **Tabs** in the title bar: <kbd>Ctrl</kbd> + <kbd>T</kbd> opens one, <kbd>Ctrl</kbd> + <kbd>W</kbd> closes it, <kbd>Ctrl</kbd> + <kbd>Tab</kbd> / <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Tab</kbd> and <kbd>Ctrl</kbd> + <kbd>1</kbd>–<kbd>9</kbd> switch between them, and a middle-click or <kbd>Ctrl</kbd>-click on a link opens it in a new tab. Up to 10 tabs, each with its own back and forward.
- **Back and forward** buttons in the title bar, <kbd>Alt</kbd> + <kbd>←</kbd> / <kbd>→</kbd>, and the mouse's back and forward buttons outside the player. The scroll position comes back with the page.
- **On start, open** (Settings › System): Home, or your last session (your tabs and their pages, not a playing video). Home stays the default.
- **UI zoom** from 80 % to 150 % (<kbd>Ctrl</kbd> + <kbd>=</kbd> / <kbd>Ctrl</kbd> + <kbd>-</kbd> / <kbd>Ctrl</kbd> + <kbd>0</kbd>, or Settings › Appearance). A narrow window lowers it so the layout always fits.
- **Editable shortcuts** (Settings › Shortcuts): change, clear or reset any key of the app and the player. A key that is already used is refused with the action that uses it, and the <kbd>?</kbd> list shows your keys.
- **Undo** after removing a title from your list or a download: the removal waits for the toast.
- **New episodes on Home**: with episode bells on, a row under the banner shows the followed shows that have episodes you have not watched yet.
- <kbd>Esc</kbd> in the player cancels the skip countdown, closes a panel, leaves fullscreen, then goes to the anime's page.

### Player
- **Corner player**: leave the player while an episode plays and it keeps playing in a small box in a corner of the window, in both players. Drag it to another corner or use its buttons (play or pause, next corner, back to the full player, close). Its subtitles get smaller, a dialog hides it, and a watch party goes on. Settings › Playback › "Keep playing in a corner when I leave the player" (on by default).
- **Seek-bar previews** for local files: a picture of the moment under the pointer. They need ffmpeg and are made once per file in the background (cache folder, 300 MB at most).
- Anix also remembers the **playback speed** per show, next to the audio track, subtitle track and subtitle delay.
- **Track menus** list your preferred languages first, with the rest under "+N more", and show full language names (Japanese, English) instead of codes, for the audio track, the subtitles and the second subtitles.
- A stream with **one quality** shows the resolution it plays at.
- The **server list** groups servers by burned-in subtitles (part of the picture) and switchable subtitles. When a plugin does not say, a sub stream without subtitle tracks is marked "Probably burnt in". **Try all servers again** asks every server once more, also the ones that failed a moment ago.
- **Verify links**: `anix://verify/<plugin id>` asks Anix to open a plugin's site check. It always asks you first and only works for an installed plugin that is switched on.

### Plugins
- **Settings › Plugins** has a tab per language, a "Works in" choice that hides plugins known not to work in your country, and a badge for burned-in or switchable subtitles, also in Settings › Sources. Plugins can say where they work (`regions`) and what subtitles they have (`subtitles`) in their manifest.

### Fixes
- No more camera or microphone prompt: every Anix window refuses camera and microphone access.
- Plugins work again when a proxy is set in `HTTP_PROXY`, `HTTPS_PROXY` or `ALL_PROXY`, also when they all ask at once.
- A plugin with deeply nested TypeScript no longer crashes Anix, and one that loads many pages has a memory limit; the error says why.
- The in-app browser used for site checks no longer opens addresses on your own network, and opens only for a request the site refused.
- With embedded mpv, the black-picture safety net fires again, and the next stream after a failed one starts where the failed one stopped.
- A second launch of Anix no longer answers the running one's open questions (the player check, the fast drawing trial) or resets its crash count; this also works in the Flatpak.
- A busy AniList week is read in full and in order; when that takes too long, the part read so far is shown, marked as partial, instead of an error. A cached schedule is used only under the "hide adult content" setting it was made with.
- Local files: an empty rescan (for example of an unmounted drive) keeps your hand-numbered files, an unreadable folder is reported as an error, and a match you confirmed is kept when a search finishes later.
- Backups are written through a temporary file, readable only by you.
- Signing out of MyAnimeList while a token refresh runs no longer signs you back in, and a failed settings save after a Comick refresh is no longer treated as a refused login, which could drop queued list updates.
- Changing the catalogue source reloads the pages at once; the search palette no longer opens a result of an older query on <kbd>Enter</kbd>; a restored search history shows at once.
- Player: the next episode starts after a replay, the sequel is offered only after the last episode, "Still watching?" closes when the episode changes, the sleep timer shows the right time from the first second, a typed bookmark label is kept when adding fails, <kbd>Shift</kbd> + digit jumps (AZERTY), and subtitle lines with missing fields are skipped.
- The tray's "tomorrow" is right across New Year, an external mpv started with episode sync no longer reads Anix's keyboard input, and the subtitle font list is read with your system's own libraries.
- Playlists whose address redirects play the right variants, and bookmarks are no longer doubled when a title's id mapping changes back.
- `serde_json` 1.0.157 fixes three advisories (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659), one of them a stack overflow on deeply nested JSON from a site or plugin list.
- React Router 7 replaces React Router 6, which had four published advisories (GHSA-wrjc-x8rr-h8h6, GHSA-337j-9hxr-rhxg, GHSA-7m2v-44vx-v55w, GHSA-x8j4-g9rr-8j87) and no fixed 6.x release. The update window, a card's quick look, the poster menu and added Home rows now load when first used, so start-up loads slightly less than before.

## 1.4.4

A big player update: more control over subtitles, the end of an episode, the picture and the sound, in both the embedded mpv player and the web player.

### Fixes
- With embedded mpv, the next episode in fullscreen no longer hides the rest of the player, and going from one episode to the next in fullscreen plays again instead of staying on "Finding".
- With embedded mpv, an episode started from Continue, History or the episode list resumes at its saved position instead of the beginning.
- A web stream that stops a hair before its end now counts as ended, so the next episode starts instead of "Playback seems stuck".

### Subtitles
- More subtitle style options: text colour (also a custom colour), background on or off with its own colour and opacity, and any font installed on your system. In the embedded player they apply to SRT and WebVTT subtitles, and ASS subtitles keep their own look; the web player shows every subtitle as plain text, so they apply to all.
- **Subtitle kind for Japanese audio** (Settings › Sources): prefer switchable subtitles, prefer burnt-in subtitles, or no preference. Streams of the kind you pick are tried first, also across plugins; your languages still come first and nothing is left out.
- Load a subtitle file (.srt, .vtt, .ass, .ssa) from the subtitle menu.
- Jump to the previous or next subtitle line (<kbd>;</kbd> / <kbd>'</kbd>), and fix the timing in one press: "This line starts now" (<kbd>Y</kbd>) or "Next line starts now" (<kbd>Shift</kbd> + <kbd>Y</kbd>).
- <kbd>C</kbd> turns subtitles on or off, <kbd>Z</kbd> / <kbd>Shift</kbd> + <kbd>Z</kbd> moves them 0.1 s, <kbd>Shift</kbd> + <kbd>F</kbd> / <kbd>Shift</kbd> + <kbd>G</kbd> changes their size and <kbd>R</kbd> / <kbd>T</kbd> their height.
- Anix remembers the audio track, subtitle track and subtitle delay per show, separately for sub and dub. "Forget my choices for this show" clears them.
- A "Signs & Songs" track is not picked as the main subtitles when a full dialogue track exists.
- **Rewind shows subtitles**: with subtitles off, jumping back turns them on for 10 seconds.

### The end of an episode
- An **Up next** card appears at the ending with the next episode (or the next season) and a countdown when autoplay is on: Play now (<kbd>Enter</kbd>), Stop the countdown or hide the card (<kbd>Esc</kbd>), or Watch credits. A scene after the credits stops the countdown.
- **Still watching?** pauses after several episodes played on by themselves with nothing touched.
- **Sleep timer**: pause after a number of minutes, or stop at the end of the episode. It is not kept when Anix closes.
- "Resumed at" shows for a moment when an episode continues where you left it, with Start over.
- Skip settings per part (intro, ending, recap): Off, Button or Automatic (after a 3-second countdown).
- Without known skip times, <kbd>S</kbd> near the start of an episode jumps ahead by the show's own jump length (85 s unless you change it, 60 to 120 s).
- Loop the episode, or loop a part of it with an A-B loop (<kbd>A</kbd>: start, end, clear).
- Bookmarks inside an episode (<kbd>B</kbd>, with an optional label), kept in backups.
- The episode list shows how much of each episode you watched.
- While paused, the pause screen shows the episode's characters and its opening and ending songs.

### Seek bar, keys and mouse
- The seek bar marks the opening and ending, and the time under the pointer says which part it is in.
- Click the time at the end of the seek bar to switch between the total length and the time left. An optional thin progress line shows while the controls are hidden.
- Seek messages add up when you press a key several times.
- New keys: <kbd>0</kbd>–<kbd>9</kbd> jump to 0–90 %, <kbd>Home</kbd> / <kbd>End</kbd> to the start or the end, <kbd>Backspace</kbd> back to normal speed.
- Mouse: double-click for fullscreen, the wheel for the volume, the back and forward buttons for the previous and next episode, and a right-click menu (play, fullscreen, subtitles, loops, bookmark, copy the time, screenshot, stats, settings).
- Press <kbd>?</kbd> for the full list.

### Picture and sound
- Sound modes: Normal, Dialogue and Night (evens out loud and quiet scenes; embedded player only).
- Volume up to 130 %, and an audio delay for Bluetooth speakers and the like (embedded player only).
- Zoom, move and reshape the picture for one episode, and adjust brightness, contrast and saturation (gamma too in the embedded player).
- Smooth colour banding (deband) in the embedded player.
- Step one frame forward or back while paused (<kbd>.</kbd> / <kbd>,</kbd>).
- Screenshots into Pictures/Anix (<kbd>Shift</kbd> + <kbd>S</kbd>), with or without subtitles in the embedded player.
- **Stats for nerds** (<kbd>Shift</kbd> + <kbd>I</kbd>): picture size, codec, bitrate, buffer, dropped frames, hardware decoding.
- Chapters of local files show on the seek bar and in the player settings (embedded player).

## 1.4.3

A milder safe mode after crashes, and a newer SQLite library.

### Safe mode
- After two starts in a row that did not exit cleanly, safe mode now turns off only WebKit's DMA-BUF renderer (`WEBKIT_DISABLE_DMABUF_RENDERER=1`). Compositing is turned off only after three or more in a row. The web player, the skipped plugin refresh at start and the screen that is not reopened work as before.
- Settings › System says when the DMA-BUF renderer is off because of safe mode.
- A variable you set yourself is never changed, and a normal start removes only what safe mode set.

### Note for NVIDIA users
- Safe mode was tested on six distributions (Ubuntu 22.04 and 24.04, Debian 12 and 13, Fedora, Arch) with software drawing, but **not on NVIDIA hardware**.
- With NVIDIA's own driver, the DMA-BUF renderer is usually off already (unless you use embedded mpv or Fast drawing), so the first safe-mode step changes nothing there. If Anix still does not start cleanly, the next start also turns compositing off.
- With embedded mpv on NVIDIA, Settings › System shows the NVIDIA tip instead of the note that safe mode turned the renderer off.
- If Anix keeps crashing on an NVIDIA machine, please open an issue and say which driver you use.

### Under the hood
- The database library is now sqlx 0.9.1 with the SQLite bundled by libsqlite3-sys 0.40 (SQLite 3.54.1), which has the fix for RUSTSEC-2026-0459. Existing data is kept as it is; no migration changed.
- The unused `rsa` crate is no longer in the lock file (RUSTSEC-2023-0071), so the dependency audit runs without exceptions.
- `cookie` 0.18.3 and `url` 2.5.9 fix two new advisories (RUSTSEC-2026-0594, RUSTSEC-2026-0592).
- The release smoke test now starts each AppImage in both safe-mode steps and checks which WebKit settings it really uses.

## 1.4.2

Faster, sturdier downloads, more player and download settings, and more ways to build collections.

### Downloads
- Episodes download several pieces at a time, and a piece that fails is tried again by itself (waiting as long as the host asks), so a season downloads with no manual Try again. A host that refuses too many connections gets fewer, and Anix remembers that.
- An expired stream link is renewed from the plugin and the download carries on with the pieces it already has. Every piece is checked before the episode is put together, so an error page or a cut-off file is fetched again instead of ending up in the video.
- Large single files download in parts and resume where they stopped, also after a restart.
- The download list shows the speed and the time left. New in Settings › Downloads: **Downloads at once** (1 to 3, 1 by default) and a **Speed limit** for all downloads together.
- A queued download that fails is tried again by itself, up to three times in all (after half a minute, then after two minutes), each time with another stream: first the other servers of the same plugin, then the next plugin, always in the same sub or dub and your language order. While it waits it shows "Trying another stream (2 of 3)" and frees its place for other episodes. A full disk or a folder that cannot be written is not tried again.
- The player's Download button now queues the episode like every other download.
- When a download ends up on a stream of another quality (a retry, or the closest one to your choice), the file name and the download list show the quality that was saved.
- A host that cannot be reached is looked up through DNS over HTTPS when that is on Automatic.

### Downloads and playing
- Downloads are saved in a folder per title with a folder per episode (`Title/Episode 03`), and an empty folder left by a cancelled or failed download is tidied away. Downloads that were already queued or finished keep working where they are.
- Subtitles: a download keeps the subtitle languages you prefer (Settings › Language) instead of every language, in your order, each as a file next to the video; a new switch in Settings › Downloads brings back "all languages".
- Downloaded episodes play from their file, also from Continue, History and the Home banners; a server only wins when you pick it yourself.
- RPM and DEB: the embedded mpv player now uses the system's mpv library (libmpv) when there is one, whatever its licence, and quietly uses the web player when there is none. The AppImage still carries its own.

### Player and settings
- **Streaming resolution** (Settings › Playback) and **Download resolution** (Settings › Downloads): Auto, 1080p, 720p, 480p or 360p. A source that lacks the size you picked uses the closest lower one, then the closest higher one.
- **Default playback speed** (Settings › Playback): every episode starts at it. The speed menu keeps its steps from 0.5× to 3×, and **Custom** sets any speed from 0.5× to 4×. A speed changed while watching applies to that episode only, in both players and in the external mpv.
- Drop-down menus open above the control when there is no room below, and no longer get cut off inside the sticky bar or dialogs.
- Right-clicking an empty spot no longer opens the web page menu (Back, Reload, Inspect Element); Reload there restarted the app mid-episode. Text fields and selected text keep Cut, Copy and Paste.
- In safe mode, or with WebKit's compositing turned off (`WEBKIT_DISABLE_COMPOSITING_MODE=1`), opening a title no longer crashes the page.

### Collections
- Discover has a **Studio** filter, and **Save as collection** keeps it. It also works while AniList is down.
- A franchise can be saved as a collection in watch order.
- Collections show a collage of their covers.
- When no catalogue can be reached, smart collections show their last result, library entries keep their title, cover and episode count, and saved pages say where and how long ago they came from. Covers and banners are kept on disk for this, up to a limit you set in Settings › System (200 MB by default, the oldest dropped first). List changes made offline are counted and sent when you are back online.

## 1.4.1

A small update for stability, speed and interface fixes.

### Performance
- Smooth scrolling again: on most systems the app scrolled at about 1–2 frames per second with the web player (always the case for the RPM and DEB). The cause was a WebKitGTK setting meant only for NVIDIA's proprietary driver, which Anix had switched on for everyone. It now applies only when that driver is loaded, and scrolling on Home and Discover runs at about 56–59 frames per second in our tests. A value you set yourself in `WEBKIT_DISABLE_DMABUF_RENDERER` is still respected.
- Home rows you add load only when they scroll near the screen, so any number of rows keeps Home fast.

### NVIDIA's proprietary driver
- **Fast drawing** (Settings › System, shown only with NVIDIA's own driver): an opt-in switch for smooth scrolling with the web player. Anix restarts, then asks whether everything looks right; without an answer within 15 seconds it switches back and restarts again. If the window is blank and you cannot answer, start Anix with `--safe-graphics` to turn it off.
- The embedded mpv player in the AppImage now gets the fast drawing path on NVIDIA too (the bundled WebKitGTK used to turn it off for that driver). The first start afterwards asks again whether the video shows correctly, with the same 15-second fallback to the web player.
- The diagnostics report lists `WEBKIT_FORCE_DMABUF_RENDERER`.

### Packages
- The RPM runs on Fedora 45, which ships only OpenSSL 4: the DEB and RPM now make HTTPS connections with rustls and the system's certificates instead of needing the system's `libssl.so.3`.
- The AppImage starts on systems without OpenGL ES (`libGLESv2.so.2`), such as minimal Debian installs: there, the web player draws the way 1.4.0 did instead of the web view stopping at start.
- Updated tokio and rustix past two security advisories (RUSTSEC-2026-0386, RUSTSEC-2026-0486).

### Interface fixes
- Italic text uses the real italic font instead of a slanted copy, so Meme mode captions are no longer smeared.
- The player's speed menu lines up its captioned and plain options, and wraps instead of overflowing when the labels are long.

### Home rows (Settings › Appearance)
- Hide or show any row on Home.
- Add rows: anime airing this week, one of your list statuses (Watching, Plan to watch, On hold), or any playlist or collection. Added rows can be moved and removed like the others.

### Playlists and collections (Library › Playlists)
- Export a playlist or collection to a file, and import one back. An import always creates a new playlist (a name already in use gets a number), and entries the file cannot describe are listed and left out instead of failing the whole file. The file holds titles, episode numbers and sub/dub only: no covers, links or personal data.
- Smart collections: in Discover, **Save as collection** keeps the current filters (genres, left-out genres, format, status, season, year, minimum score, sort and search text). The collection shows whatever those filters find, so it stays up to date by itself, and can be added to Home as a row.

## 1.4.0

### Local Watch Together (Beta)
- Local network watch parties: synchronize playback with up to 8 peers over your local Wi-Fi or LAN. The host manages play, pause, seeking, and episode progression while guest clients stay locked in step.
- Peer-to-peer local synchronization: sync coordination occurs strictly peer-to-peer over your local network without external cloud relays or telemetry. Each participant resolves media independently from their own local library or configured plugins.
- Beta status: currently validated in multi-instance local environments; community feedback and reports for multi-device network setups are welcome via GitHub and Codeberg issue trackers.

### User Interface & Visual Design
- Fluid navigation & reactive highlights: dynamic sliding highlight bars in sidebars and tabs, cards featuring elevation animations and adaptive ambient cover glow, and smooth peek previews over media cards.
- Comprehensive UI overhaul: refined views across Catalogue, Media Details, Player, Library, Schedule, Transfers, Notification Center (grouped into Today and Earlier), and Settings.
- Modular plugin health indicators: installed plugins display latency and operational status indicators derived from the latest diagnostics.
- Clear player controls: primary video player action controls include descriptive text labels, and initial application onboarding is streamlined into a 3-step walkthrough.
- Configurable visual style layers: introduced Meme Mode (Settings › Appearance) with three discrete tiers: Low (standard clean UI, default), Medium (gamified progression indicators, watch streak counters, and contextual notifications), and High (thematic anime character artwork and quotes across views, retaining full accessibility tooltips, semantic screen-reader text, and comprehensive rights attributions in Settings › About). Assets are bundled locally with zero remote fetches.
- Accessibility & motion preferences: full support for reduced-motion system preferences, right-to-left (RTL) locales, and a new "Fewer effects" toggle to disable blur and background glow on low-power devices.
- Code-split view loading: secondary screens load on-demand, reducing initial application footprint and launch overhead.

### Player Engine & Hardware Acceleration
- NVIDIA hardware decoding (NVDEC): integrated NVDEC decoding support in the embedded mpv engine for accelerated video playback on supported NVIDIA hardware.
- Safe Mode recovery: if two consecutive application starts terminate abnormally, Anix automatically launches in Safe Mode (using the web-based player engine, disabling hardware acceleration, and clearing previous route state). Normal clean termination resets Safe Mode.
- Native window fullscreen: fullscreen switching transitions through the parent desktop window, preventing WebKitGTK 2.50 fullscreen crashes on Ubuntu 22.04 and 24.04 while keeping embedded mpv rendering intact.
- Stream fallback & plugin diagnostics: media loading displays real-time resolution feedback across active plugins, with automatic fallback options if a connection fails.
- Trailing index MP4 playback: local MP4 files with trailing metadata atoms/index tables play directly in the embedded engine without falling back to the web player.
- Startup race condition resolution: opening a player immediately upon application launch no longer falls back to the web engine while embedded mpv initializes.

### Multi-Distribution Packaging & Platform Support
- Dual AppImage architecture:
  - Classic AppImage: built against Ubuntu 22.04 (glibc 2.35+), guaranteeing broad backwards compatibility with Ubuntu 22.04 LTS, Debian 12 (Bookworm), Linux Mint 21, Fedora 36+, openSUSE Leap 15.6, and derivative distributions.
  - Modern AppImage: built against Ubuntu 24.04 (glibc 2.39+) with newer WebKitGTK libraries for bleeding-edge desktop environments.
  - Intelligent self-updater: automatically detects system glibc capabilities and preserves or upgrades the AppImage build accordingly.
- Distribution packaging:
  - RPM package improvements: full dependency compatibility on openSUSE (supporting openSUSE package naming conventions for WebKitGTK and GStreamer plugins) alongside Fedora and RHEL.
  - Flatpak preview: standalone sandbox build with native file-portal integration.
  - Unified update guides: in-app update dialogues provide distribution-specific instructions for DEB, RPM, Flatpak, and AUR installations.
- Rollback capability: AppImage installations archive the previous working version, allowing instant one-click rollbacks via Settings › System. Critical upstream releases can be blacklisted remotely to prevent regressions.

### Performance & Energy Efficiency
- Home view idle optimizations: suppressed unneeded background re-renders when catalogue data is static, cutting active idle CPU consumption in half and dropping to 0% when minimized or unfocused.
- Low-power mode: "Fewer effects" setting completely eliminates blur, backdrop filters, and continuous glow effects for resource-constrained systems.

### Accounts & Tracker Integration
- Dedicated OAuth client registrations: AniList and MyAnimeList authentication flows now utilize official Anix application credentials.
- Web authentication guidance: streamlined re-authentication prompts and session restoration for external tracker services.
- Backup resilience: restoring local database backups preserves existing account credentials not included in the archive.

### Security & System Resilience
- SSRF prevention in transfer managers: hardened media download routines strictly reject private, loopback, and local network IPs across requests, HTTP redirects, and playlist manifests.
- Process lifecycle management: terminating Anix from a terminal shell cleanly reaps all child worker processes and active downloads.
- Storage monitoring: proactive disk space checks provide actionable low-storage warnings instead of opaque write failures.
- Plugin registry safeguards: repository maintainers can flag unstable plugin revisions as paused, preventing broken updates from interrupting client environments while preserving working local installs.

## 1.3.2

### Video Player & Playback Engine
- Embedded mpv state synchronization: resolved playback control states for play, pause, and Spacebar toggles; playback controls accurately reflect playback status and watch progress timestamps are saved reliably across sessions.
- Lazy subtitle loading: the embedded player prioritizes loading the primary selected subtitle track on stream start, deferring secondary and alternative subtitle tracks until explicitly selected, preventing initial buffering stalls.
- Playback buffering indicators: video buffering and seeking display a dedicated loading indicator instead of a paused frame; episodes can be replayed or seeked immediately upon reaching the end.
- WebView crash recovery: automatic recovery detects failed render processes and restores the active view with notification center alerts; web-player rendering failures in AppImage builds fall back gracefully to the embedded mpv engine, and crash loops are prevented after three rapid restarts.
- Tray integration: minimizing or hiding the main window to the system tray automatically pauses active video playback.

### Library, Watch History & Trackers
- Minimum watch threshold: episodes are added to History and Continue Watching only after crossing a minimum threshold (10 seconds or 2% duration), preventing completed episodes from resetting on accidental clicks.
- Complete watch history: the Library History tab presents the full history archive with accurate counters, while the Home view preserves its concise 20-item layout.
- Rewatching status support: added full support for the "Rewatching" status in AniList sync views and list-editing dialogs.
- Resilient offline tracker sync queue: watch progress updates are queued locally and retried if AniList, MyAnimeList, or Comick services encounter downtime or network stalls.
- Statistics and completion accuracy: unmarking watched episodes updates statistics and streaks accurately, and episode counts exceeding the published total no longer prematurely trigger completed status.
- Catalogue identifier reconciliation: titles discovered via secondary catalogues during upstream outages automatically merge watch history, custom notifications, and linked local files once matched with their primary AniList entry.

### Offline Media & Downloads
- Active transfer cancellation: in-progress downloads can be cancelled cleanly, stopping active subprocesses and pruning temporary `.part` files without affecting finished media.
- Resilient download resumption: interrupted downloads resume from their verified downloaded offset upon retry without spawning duplicate jobs.
- Expanded media container support: both local library scanning and download workflows now recognize `.m4v`, `.mov`, `.ts`, and `.flv` video containers alongside `.mp4`, `.mkv`, and `.webm`.
- Process lifecycle management: cleanly reaps external media player (mpv/VLC) and file-manager child processes upon termination to eliminate zombie processes.

### Modular Plugin System & Security
- Plugin retention during network failures: failed repository syncs no longer uninstall plugins; existing local versions and user configurations remain active and are marked as update-pending in Settings › Plugins.
- Strict language matching fallback: plugins with unspecified languages are evaluated after explicitly matched language providers when strict language filtering is enabled.
- Instant plugin state updates: enabling, disabling, or adding plugin repositories applies immediately without requiring an application restart.
- Adaptive provider timeouts: plugins respect declared execution budgets, and endpoints that repeatedly timeout enter a temporary cooldown to preserve UI responsiveness.
- Web session recycling: in-app webview verification sessions use LRU (least-recently-used) recycling, ensuring session verification remains responsive across numerous providers.
- Local network isolation (SSRF protection): plugin-provided URLs and stream links are strictly validated to prevent resolving to private, loopback, or local network addresses, protecting the local environment.

### Catalogue & User Interface
- Precise catalogue availability status: unlisted titles display clear "Not Found" notices rather than generic offline warnings, and offline views only trigger when all catalogue sources are unreachable (displaying cached data when available).
- Attributed score ratings: review scores clearly attribute their originating database or community source.
- Deep links and missing episode routing: invalid episode links display helpful fallback navigation to the series detail view, and deep links seamlessly support titles indexed across all supported catalogues.
- Multilingual diagnostic messaging: localized error messages, playback failure descriptions, download notices, file dialogs, and database alerts across all 12 supported languages.

### Desktop & System Integration
- Clean restart behavior: manual in-app restarts no longer minimize to tray unexpectedly or re-trigger previous deep links.
- Notification action dispatch: clicking desktop notification alerts for newly released episodes opens the corresponding series directly.
- Background scheduler optimization: airing reminders run without delay when no custom series alerts are configured.
- Desktop URL scheme integration: AppImage builds register `anix://` and `anilili://` protocol handlers on launch for deep-linking support.
- Atomic update safety: interrupted or aborted updates no longer risk leaving corrupted AppImage binaries on disk.

### Packaging & Distribution
- Native DEB and RPM packages: automated CI release pipeline now produces verified `.deb` (Debian, Ubuntu, Linux Mint) and `.rpm` (Fedora, openSUSE) packages that utilize system WebKitGTK and GStreamer dependencies.
- Arch User Repository (AUR): added official `anix-bin` PKGBUILD packaging in `packaging/aur/` for Arch Linux and CachyOS.

## 1.3.1

### Languages
- Italian interface: the app, its notifications, tray menu and reminders are now available in Italian (Settings › Appearance › Language, or the first-start setup). Like the other languages, it was translated by AI.

### Application Updates
- Automatic update notification: when a newer release is detected, the update window opens automatically once after start-up (safely scheduled so it never interrupts the video player or appears over other active dialogs).

### Downloads & Offline Media
- Direct disk deletion on download removal: deleting a completed download now offers an option (enabled by default) to remove the video file and its companion subtitle files (`.vtt`, `.ass`, `.srt`) directly from disk.
- Safe path validation: strict checks ensure only downloaded video files and their associated subtitle side files within the download directory can be deleted.

### Video Player & System Integration
- Crash on click fixed: with the embedded mpv player on, a left click in the window could close Anix at once (the window's resize handling expected a different widget layout). The mpv layer now sits where it expects.
- Focused window verification: the "Is the video player showing correctly?" countdown only elapses while the application window is visible, unminimized, and actively focused, preventing unexpected fallbacks to the web player when multitasking across other windows or workspaces.
- In-app notification on fallback: if the player confirmation prompt expires without user interaction, a notice is added to the Notification Centre explaining the switch and indicating where to re-enable the embedded mpv engine (Settings › Playback › Player engine).
- Host environment sanitization: external links, system browser OAuth sign-ins (such as Comick), and host media players now launch with sanitized environment variables, preventing AppImage bundle library paths (`GTK_PATH`, `GIO_EXTRA_MODULES`, etc.) from interfering with system applications.

### Catalogue & Performance
- Resilient episode metadata fetching: reduced MyAnimeList/Jikan request timeout from 10s to 5s, with an automatic temporary cooldown when the service is unreachable or timing out, preventing catalogue pages from stalling.
- Diagnostics logging: OAuth sign-in windows log sanitized page URLs (host and path only, strictly omitting query parameters and sensitive credentials) to assist with troubleshooting.

### Documentation & Packaging
- Packaging documentation: updated README with distribution-specific FUSE 2 package requirements across Arch, Debian/Ubuntu, openSUSE, and Fedora, along with `--appimage-extract-and-run` guidance.
- AppImage build script: anchored the `/dist` exclusion rule in `scripts/build-appimage.sh` to prevent accidentally excluding npm package distribution directories.
- Wider distribution support: the release AppImage is now built on Ubuntu 22.04 by `.github/workflows/release.yml`, so it runs on Ubuntu 22.04 and 24.04, Linux Mint 21+, Debian 12+ and every newer distribution (1.3.0, built on Fedora 44, needed the very newest system libraries). The web player's GStreamer decoding uses a matching LGPL FFmpeg build on older bases.

## 1.3.0

### Languages and First-Start Setup
- Multilingual interface support: English, French, Japanese, Korean, Simplified Chinese, Brazilian Portuguese, Russian, Hindi, Spanish, German, and Arabic (with complete right-to-left layout). Configurable in Settings › Appearance › Language, with automatic system language detection.
- Streamlined setup wizard on first launch and following updates: easily configure preferred display language along with first, second, and third priority preferences for audio dubs and subtitles.
- Desktop notifications, release alerts, airing countdowns, and system tray menu automatically follow the selected interface language.

### Video Player & Playback Engine
- Embedded libmpv is now the primary player engine on Linux, rendered directly within the application window with custom controls. The web player remains available as a fallback (Settings › Playback › Player engine) and automatically activates if libmpv cannot be initialized.
- Automatic hardware video decoding with safe defaults and automated graphics self-tests.
- Anime4K real-time upscaling shader presets (Off, Mode A, B, C; Fast or High Quality).
- Configurable playback buffer and disk cache settings, aspect ratio modes (Fit, Crop, Fill), and timestamp clock displaying estimated completion time.
- Configurable intro and outro skip toggles with a 3-2-1 visual countdown (Enter to skip, Esc to cancel) and manual +85s skip option when segment metadata is unavailable.
- Hold Space for 2× playback speed, keyboard step adjustments (`[` / `]`), and an in-player shortcut cheat sheet.
- Subtitle rendering positioned above the bottom control bar, with automatic audio track matching for multi-language streams.

### Release Alerts & Airing Reminders
- Airing alerts monitor availability for newly aired episodes (checking sub and dub tracks separately every 15 minutes for up to 3 hours) and send desktop notifications when ready.
- Background release monitoring when the application is closed (via system startup option).
- Episode airing reminders with customizable countdown intervals (10, 30, or 60 minutes) per series.

### Library & Watchlist Management
- Comprehensive list statuses (Watching, Plan to watch, Completed, On hold, Dropped) with real-time counters and filter views. Synchronizes bidirectionally with AniList, MyAnimeList, and Comick, with local offline fallback.
- Poster context menu (Right-click or Shift+F10) for rapid status updates, details inspection, and sharing.
- Encrypted backup and restore for library collections and custom settings.
- Notification Centre with dedicated Airing and Media tabs and unread badge indicator.

### Schedule & Discovery
- Schedule timeline featuring a dynamic current time marker, episode countdown timers, Up Next showcase, and a month calendar on wide displays.
- Series watch order visualizer, "Because you watched..." recommendations, advanced Discover filters (genre inclusion/exclusion, score threshold, release year, season), and recent search history in Command Palette (<kbd>Ctrl</kbd> + <kbd>K</kbd>).
- Reorderable home screen sections (Settings › Appearance).

### Offline Media & Downloads
- Dedicated Downloads management screen, custom storage folder picker, disk capacity meter, language tagging, automated transfer resumption on launch, and status notifications.

### Modular Plugin System
- Per-plugin custom configuration panels, automated background health checks, and changelog visibility for plugin updates.
- Detailed, user-friendly diagnostic messages on stream playback issues, language badges across all provider listings, and draggable stream server prioritization.
- Built-in DNS-over-HTTPS fallback for enhanced privacy and network reliability, resilient connection timeouts, and automatic retry handling.

### Settings & User Interface
- Searchable settings with a two-pane layout on wide displays.
- Custom accent colors, contrast adjustment, interface scale slider, 12/24-hour clock formatting, and dynamic background art.
- Two-column detail page layout for resolutions above 1200px, refined episode cards, and intuitive empty states.
- Diagnostic error reporting with quick-copy error codes and system diagnostics export.
- Integrated update verification for AppImage packages.

## 1.2.0

### Languages & Audio Preferences
- Choose your subtitle and dub languages in order of preference (Settings › Sources). Automatically prioritizes providers in those languages.
- Server and stream selections are organized by language; the player indicates which language is active, defaults to your preferred subtitle track, and selects your preferred audio language for multi-audio streams.

### Local Media & Library Linking
- "Load your own episodes" on an anime's page links a folder or local files to that title. Linked episodes show "Local", play in the built-in player with resume, skip times, and AniList/MAL sync, and automatically detect companion subtitle files.
- Library › Local files recognizes release filenames, groups them into series, matches them to AniList metadata with posters, and links them in one click.

### Video Player
- Enhanced playback buffering: at higher playback speeds, video buffers smoothly during network stalls instead of frequent interruptions.
- Subtitle passthrough for mpv and VLC: external players now receive the active subtitles. mpv resumes from your current timestamp, with progress saved and synced back to your connected trackers.
- Desktop MPRIS media controls and hardware media key support.
- Compact mini-player mode.
- Dialogue boost audio processing for clearer speech.
- Subtitle drag-and-drop directly onto the player window.
- Secondary subtitle track support (displayed at the top of the video) and adjustable subtitle positioning.

### Trackers
- Comick integration as an additional tracker.

### Downloads & Offline Media
- Real-time download progress tracking and graceful background process management upon app exit.

### Interface & Customization
- Dynamic ambient glow from cover art.
- Quick hover peek previews for anime titles.
- Sticky action bar on anime detail pages.
- Native desktop window control styles.
- Pure OLED Black theme and system accent color matching.
- Schedule filtering: "Only my watchlist" toggle.
- Discover view: search history and "Surprise me" random title selector.
- Episode bulk actions: mark 1–N as watched.
- Library: dedicated Stats dashboard tab.
- Layout memory for episode and schedule views.

### System & Performance
- Optional system tray mode with background airing notifications when the main window is closed.
- Launch on desktop startup option.
- Offline mode: cached home, anime details, search results, and schedule display when network or AniList is unreachable.
- Hardware video decoding check in Settings › System.
- Plugin management: health check testing, update checking, and curated provider lists.

## 1.1.0

### Anilili is now Anix
- New name, window title, desktop entry and package names (`Anix_1.1.0_amd64.AppImage`,
  `Anix-1.1.0-1.x86_64.rpm`, `Anix_1.1.0_amd64.deb`). Links use `anix://`; `anilili://` links
  still open the app.
- Your data moves with it. The first time Anix starts it finds an Anilili install and renames
  its folders: `~/.local/share/anilili` → `~/.local/share/anix` (database, downloads,
  plugins, log), `~/.config/anilili` → `~/.config/anix` (settings), `~/.cache/anilili` →
  `~/.cache/anix`, and `~/.local/share/io.anilili.linux` → `~/.local/share/io.anix.app` (player
  preferences and site sessions). History, watchlist, playlists, downloads, settings,
  installed plugins and sign-ins carry over. Nothing that already exists under the new
  names is overwritten, what was done is written to the log, and the app starts even when
  something could not be moved. Close Anilili before the first start of Anix.
- Plugins written for Anilili run unchanged: the `$anilili` helpers are also available as
  `$anix`.

### Updates
- The update check now reads the latest version from the project website instead of GitHub,
  and the download button opens the website's download page.

### Plugins
- A plugin list can be hosted on Google Drive. Share links (`…/file/d/<id>/view`,
  `…/open?id=<id>`, `…/uc?id=<id>`) are accepted, and so is a web address that redirects to
  one; the shared file itself is downloaded.
- When Drive answers with a page instead of the file (sign-in, download quota or virus-scan
  notice) the app says "Google Drive did not return the file" with the reason, and the
  plugins already installed stay as they are.
- A list can name itself: `{ "name": "…", "plugins": [ … ] }` is accepted next to a bare array.
- Code that comes inline in a list is replaced whenever it changes, even when the plugin's
  version number stays the same.

### Themes
- A theme selector in Settings: Default dark, Light, Mocha, Hacker, Dracula, Tokyo Night,
  Manga, Comic, and OLED Black.

## 1.0.3

### Plugins
- Verification helper: when a provider requires human interaction or session verification, an in-app window allows completing the verification and maintaining the active session.
- Plugin settings: `{{field}}` placeholders from a plugin's `userConfig` are filled with
  the saved value or the default, and `$scannerUtils` is available, so more plugins
  load.
- Unreachable or invalid video endpoints are cleanly handled with specific error statuses.

### Player
- Direct MP4 streams now report their length and accept seeking through the stream proxy.

## 1.0.2

### Sources are plugins
- The app itself contains no video source. Online playback comes from optional JavaScript plugins that you add yourself,
  run in a sandboxed engine and installed from a link in **Settings → Plugins**, each with its own on/off switch.
- Added plugin lists are re-read at every launch and with **Refresh all**.
- With no plugin enabled the app still shows anime and episodes and says what is missing.

### Playback
- Streams and subtitles are fetched through a local proxy that adds required headers.
- Rebuilt player: loading and error states, fallback to the next stream, resume, working
  server, subtitle, audio and quality selection, subtitle delay, SRT and ASS subtitles.
- AppImage builds bundle the GStreamer media libraries they need.

### Library, accounts and notifications
- Watch history is kept per episode (existing history is migrated).
- AniList and MyAnimeList sign-in in an in-app window; finished episodes update the connected
  lists; list entries can be edited from the Library. Account tokens stay in the backend.
- A bell per anime sends a desktop notification when a new episode airs while the app runs.
- Downloads have a real queue, report why they failed and can be retried.

### Network and security
- DNS-over-HTTPS (Cloudflare, Google or AdGuard) for all backend requests.
- External players are limited to mpv and VLC and only receive http(s) URLs; the settings
  file is written atomically and readable by the owner only; a content security policy is set.

### Interface
- Repaired theme tokens, shared buttons, dialogs, tabs and switches, calmer typography,
  bundled fonts, keyboard focus and screen-reader labels.

### Removed
- The built-in providers, the legacy Python application and Discord presence.

## 1.0.1

- Initial Tauri release.
