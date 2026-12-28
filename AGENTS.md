# AGENTS.md

Guide for coding agents and contributors working on **Anix**. Read it before you change code.
If this file and the code disagree, the code wins. Fix this file in the same change.

## What Anix is

Anix is a Linux desktop app for anime. It has:

- a catalogue (search, discover, details)
- a tracker (watch history, watchlist, AniList/MyAnimeList/Comick sync)
- an airing schedule with release notifications and reminders
- a local library (scanned files matched to titles)
- downloads
- a player (embedded libmpv, or a web player), which can keep playing in a corner while you browse
- a command line, `anix --cli` (watch, download and manage from a terminal; `dev` testing tools)

Streaming sources are not built in. They come from **extensions**: JavaScript files the user adds
from extension repositories (see [Extensions](#extensions)). The extensions live in a separate
repository (`../plugins`, which has its own `AGENTS.md`).

- Version 1.5.2, identifier `io.anix.app`, licence MIT.
- Public site: https://anix-linux.vercel.app (download page, extension list, `version.json` for update checks).
- The app was first called **Anilili**. Old names still work and must keep working: `ANILILI_*`
  env vars, the `$anilili` plugin global, `anilili://` links, and old data folders (migrated by
  `src-tauri/src/migration.rs`).

## Architecture

```
React/TS UI (src/)  ──invoke()──▶  Tauri 2 commands (src-tauri/src/commands/)
     ▲  events (kebab-case)              │
     └───────────────────────────────────┤
                                         ▼
   catalogue/ (AniList first, then fallbacks)  providers/ + plugins/ (QuickJS extensions)
   accounts/ (OAuth, sync)   db.rs (SQLite)    stream_proxy.rs (loopback media proxy)
   downloads/   local_library.rs   embedded_mpv/ (libmpv, loaded at run time)
```

- **Frontend:** React 18, react-router 7, @tanstack/react-query 5, zustand 5, Tailwind 3, Vite 6, hls.js.
- **Backend:** Rust 2021 with Tauri 2, tokio, reqwest, sqlx (SQLite, WAL), rquickjs, oxc (TS → JS), tiny_http, zbus (MPRIS).
- **IPC:** the UI calls `#[tauri::command]`s through one hook per area in `src/hooks/useX.ts`, wrapped in react-query.
- **Network:** all HTTP goes through the shared clients in `src-tauri/src/clients/http.rs`, where DNS-over-HTTPS applies.
- **Window:** 1280×780 by default, minimum 960×600, with no system decorations (the app draws its own title bar).
- **CSP** (`tauri.conf.json`): `script-src 'self'`. `connect-src` is limited to `'self'`, `ipc:` and `http://127.0.0.1:*` (the stream proxy). `media-src` also allows `https:` and `blob:`. `frame-src` is only `https://www.youtube-nocookie.com`. Do not loosen it.

## Repo map

| Path | What |
|---|---|
| `src/main.tsx`, `App.tsx`, `router.tsx` | Entry (imports `theme/bootstrap.ts` first), app shell keyed on locale, routes + deep links + global hotkeys |
| `src/screens/` | Home, Discover, Detail, Watch, Library, Schedule, Downloads, Notifications, Settings |
| `src/components/` | Shared UI: `ui/`, `player/`, `library/`, `discover/`, `downloads/`, `schedule/`, `settings/`, `setup/` (first-run dialog), `TabStrip.tsx` (tabs in the title bar), `VerifyLinkDialog.tsx` (confirm for `anix://verify/<id>`) |
| `src/components/player/PlayerHost.tsx`, `CornerFrame.tsx` | The playback session in the app shell (outlives the Watch screen) and the corner player's frame (see UI › Corner player) |
| `src/hooks/` | One `useX.ts` per backend area (`invoke` + react-query) |
| `src/stores/` | zustand stores (`playerStore.ts`, `uiStore.ts`, `tabsStore.ts`) |
| `src/lib/` | Pure helpers (`errorCodes.ts`, `languages.ts`, `streamProxy.ts`, `version.ts`, …); also `tabs.ts`, `session.ts`, `startRoute.ts` (tabs, last session), `shortcuts.ts` / `shortcutsFull.ts` (key registry), `zoom.ts` / `zoomApply.ts` (UI zoom), `tvMode.ts` / `tvNavigation.ts` / `tvKeys.ts` (TV mode: its zoom, arrow-key focus movement, which keys a field or slider keeps), `removalQueue.ts` (Undo toast), `playerDock.ts` / `corner.ts` (where the player is, corner geometry), `seekThumbs.ts` / `thumbPoll.ts` (seek-bar previews), `mpvResume.ts`, `finale.ts`, `downloadAhead.ts`, `myList.ts`, `discoverView.ts`, `seasons.ts` |
| `src/theme/` | `themes.ts`, `themes.css`, `accent.ts`, `bootstrap.ts`, `global.css` |
| `src/i18n/` | `core.ts` (pure rules), `index.ts` (`t`, `tn`, React side), `locales/*.json` |
| `src/types/` | Shared TS types (`AppSettings` in `index.ts`) |
| `src-tauri/src/lib.rs` | Module list, logging, Tauri builder, `generate_handler!` |
| `src-tauri/src/cli/` | `anix --cli`, dispatched by `main.rs` before Tauri starts (no window): `args.rs` (hand-written parser and help), `out.rs` (text/JSON, exit codes), `pick.rs` (numbered or fzf pickers), `session.rs` / `watch.rs` / `episodes.rs` (the watch flow), `new_episodes.rs`, `download.rs`, `mark.rs`, `ext.rs`, `schedule.rs`, `bell.rs`, `completions.rs`; `dev/` holds the testing tools (see [Testing and debugging](#testing-and-debugging-with-anix---cli-dev)) |
| `src-tauri/src/headless.rs`, `profile.rs` | The app's state without a window (for `--background` and `--cli`); `--profile <dir>` / `ANIX_PROFILE` |
| `src-tauri/src/system/memory.rs` | Hands freed heap pages back to the system (`malloc_trim`) once plugin calls have been quiet for 6 s (`plugins::engine::since_last_activity`; playback traffic does not count); glibc keeps each plugin thread's freed pages otherwise |
| `src-tauri/src/system/webview_privacy.rs`, `system/second_launch.rs` | Camera and microphone refused in every webview; whether another Anix owns the single-instance name on the session bus (works in a Flatpak) |
| `src-tauri/src/commands/` | Tauri commands, one file per area |
| `src-tauri/src/catalogue/` | Multi-source catalogue, fallbacks, circuit breaker, id mapping, schedule |
| `src-tauri/src/plugins/` | Extension runtime: `registry.rs`, `engine.rs`, `net.rs`, `prelude.js`, `provider.rs`, `health.rs` |
| `src-tauri/src/providers/` | `AnimeProvider` trait, racing/budgets/stream checks, title matching, sub/dub languages |
| `src-tauri/src/embedded_mpv/` | libmpv player (`ffi` dlopen, GTK GL layer, `policy`, `selftest`, `inspect`: the fixed stats and chapter list the page may read) |
| `src-tauri/src/stream_proxy.rs` | Loopback media proxy |
| `src-tauri/src/thumbnails.rs` | Seek-bar sprite sheets for local files (ffmpeg, cache `thumbs/` 300 MB); `seek_thumbnails` returns them as data URLs because the CSP `img-src` allows no loopback |
| `src-tauri/src/party/` | LAN watch party: `lan.rs` (LAN interfaces only, mDNS `_anix-party._tcp`, port 47830), `secure.rs` (SPAKE2 join code, ChaCha20-Poly1305 frames), `protocol.rs` (strict messages, no URLs or paths), `session.rs` (host/guest, join lock, rate limits), `sync.rs` (clock offset). UI: `src/hooks/useWatchParty.ts` (the player's half), `src/hooks/usePartyFollow.ts` (follows the host from any screen), `src/lib/watchParty.ts`, `src/components/party/` |
| `src-tauri/src/web_session.rs` | In-app webview sessions for the user's site verification |
| `src-tauri/src/screenshots.rs` | Player screenshots into Pictures/Anix: the backend picks the folder and a sanitised name, never overwrites. Also the recap picture, saved where the user says |
| `src/screens/Recap.tsx`, `src/lib/recap.ts` | Yearly recap (`/recap`, from 20 December to 15 January): the numbers, cards and picture stay; `src/components/recap/` holds this year's idea (two pills and their lines) and is replaced next year |
| `src-tauri/src/commands/fonts.rs` | System font families (fontconfig) for the subtitle font choice |
| `src-tauri/src/bookmarks.rs` | Bookmarks inside an episode (table `episode_bookmarks`, validated add/list/delete; commands in `commands/bookmarks.rs`) |
| `src-tauri/src/db.rs` | Schema and migrations; app and config folders |
| `src-tauri/src/error.rs` | `AppError` and stable error codes (mirrored in `src/lib/errorCodes.ts`) |
| `src-tauri/src/i18n.rs` | Backend-shown text (notifications, tray, reminders, file pickers, play-failure headline, fatal dialogs) |
| `src-tauri/tests/` | Integration tests, `*_support/` helpers, `fixtures/` |
| `src-tauri/examples/plugin_run.rs` | CLI to run one extension in the real runtime; a thin wrapper over `cli/dev/plugin_run.rs`, shared with `anix --cli dev ext` |
| `src-tauri/resources/` | Anime4K shaders, hardware-decoding self-test clip |
| `scripts/` | `build-appimage.sh`, `build-libmpv-lgpl.sh`, `i18n-check.mjs`, `i18n-test.mjs`, `player-test.mjs` (embedded mpv stand-in and the player's pure rules in `src/lib/`: up next, skip modes, sleep timer, A-B loop, subtitle style and lines, show choices (audio, subtitle, delay and speed per show, kept in the player store), …), `history-test.mjs` (when a visit counts as watch history; which episodes a bulk download queues), `routes-test.mjs` (accepted anime ids, deep links and episode numbers; anime-page scores; the Meme mode level of older settings and the High line catalogue), `home-test.mjs` (Home rows and smart-collection rules), `removal-queue-test.mjs` (removals that wait for an Undo toast: `src/lib/removalQueue.ts`, `src/hooks/useRemovalUndo.ts`), `corner-test.mjs` (corner player geometry), `mpv-resume-test.mjs` (where the next stream starts after a failed one), `nav-test.mjs` (shortcut registry, back / forward history, zoom steps), `tabs-test.mjs` (tab model and tab keys), `my-list-test.mjs` (Library › My List), `recap-test.mjs` (the yearly recap: numbers, its weeks and year, which line a number gets), `seasons-test.mjs` (Schedule › Seasons), `sidebar-test.mjs` (the remembered sidebar), `download-groups-test.mjs` (saved downloads by series), `download-ahead-test.mjs` (which episodes to fetch ahead or delete, and when), `session-test.mjs` ("On start, open: Last session"), `zoom-test.mjs` (zoom limits by window width, TV mode's zoom, arrow-key focus choice and key rules, seek-preview polling) and `memes-unpack-test.mjs`, all run by `i18n:test` (the player's docking rules and seek-preview tiles are in `player-test.mjs`); `memes-unpack.mjs` (meme pack, run by `dev`/`build`) |
| `THIRD-PARTY-NOTICES.md` | Bundled components and licences |
| `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `.github/ISSUE_TEMPLATE/`, `.github/pull_request_template.md` | Contributor docs and forms. Keep them in step with the rules here |
| `docs/` | Gitignored and out of date (describes an older stack). Do not trust or copy it. |

## Setup, run, build, test

The checkout path may contain spaces. Quote it in every command.

Requirements: Node ≥ 22.6 (the i18n scripts use `--experimental-strip-types`), a current stable
Rust toolchain, and the Tauri 2 Linux system libraries (WebKitGTK 4.1, GTK 3). Optional:
system `libmpv.so.2` for the embedded player in debug builds, and `ffmpeg` for downloads and seek-bar previews.

| Purpose | Command (from the repo root) |
|---|---|
| Install | `npm ci` |
| Run the app (dev, hot reload) | `npx --no-install tauri dev` (starts Vite on port 1420) |
| Frontend only | `npm run dev` |
| Type-check | `npx --no-install tsc --noEmit -p tsconfig.json` |
| Frontend build | `npm run build` (unpacks the meme pack, then `tsc && vite build`) |
| Debug build with the UI embedded | `npx --no-install tauri build --debug --no-bundle` → `src-tauri/target/debug/anix` |
| Rust check | `cd src-tauri && cargo check --offline` |
| Rust tests | `cd src-tauri && cargo test --offline` (one file: `--test <name>_tests`) |
| Live catalogue test (network) | `cd src-tauri && cargo test --test catalogue_tests -- --ignored --nocapture` |
| i18n checks | `npm run i18n:check` (keys, plurals, placeholders, raw UI text) |
| i18n / version tests | `npm run i18n:test` |

Notes:

- `npm run dev`/`build` first unpack `assets/memes.zip` (checked against `assets/memes.zip.sha256`) into the gitignored `public/memes/` (`scripts/memes-unpack.mjs`, tested by `scripts/memes-unpack-test.mjs`). The images are for Meme mode › High and the recap's red pill, and are not under the MIT licence (`THIRD-PARTY-NOTICES.md`). To change the pack, rebuild the zip deterministically (`LC_ALL=C` sorted names, every mtime 2026-11-01 00:00 with `TZ=UTC` for both `touch` and `zip`, `zip -X -9 -D`) and update the hash; every image must be shown somewhere (`scripts/routes-test.mjs` checks it).
- `plugin_host_reader_tests` reads `../plugins/src/<id>/provider.js`. It needs the extensions repo cloned next to this one, in a folder named exactly `plugins` (`git clone <extensions-repo-url> plugins`).
- `cargo build` / `cargo test` replace `target/debug/anix` with a dev-mode binary that loads `http://localhost:1420`. If you need the binary with the UI embedded, rebuild it with `tauri build --debug --no-bundle` just before you use it.
- Only one instance runs at a time (single-instance plugin). A second launch hands its arguments to the running window. Stop only the processes you started. Never kill every `anix` process.
- Debug-only switches: `ANIX_CATALOGUE_DOWN=anilist,myanimelist,…` simulates catalogue outages, and `ANIX_TEST_NOTIFICATION=1` shows a sample notification.
- Start-up work that can wait does wait: the installed plugins are started and their lists refreshed 8 s after launch (`plugins::LOAD_DELAY`, `load_after`), not during the first seconds; a lookup that comes sooner starts what it needs, and the delayed load then only reads the status of those plugins (one runtime per plugin). An idle plugin runs a QuickJS garbage collection once its calls are done (`plugins/engine.rs`).
- `ANIX_PLAYER_ENGINE=web` or `--web-player` forces the web player. `--background` runs the release checks with no window. `--tv` turns TV mode on for that start (`embedded_mpv_status.tv_mode`).
- Crash handling: `running.marker` in the data folder counts starts in a row that did not exit cleanly (`system/session_marker.rs`). One shows a notice; two start **safe mode** (`system/safe_mode.rs`, decided in `main` before WebKit starts): web player, WebKit's DMA-BUF renderer off (`WEBKIT_DISABLE_DMABUF_RENDERER=1`, with hwaccel's mark `ANIX_DMABUF_SET_BY_APP`); three or more also `WEBKIT_DISABLE_COMPOSITING_MODE=1` (mark `ANIX_SAFE_MODE_SET`; the page then drops `document.startViewTransition`, which WebKitGTK aborts on without compositing). A user's own value of either variable is never changed; a normal start removes only what safe mode set. No extension-list refresh at start, no reopened screen. One clean exit ends it. To try it, write `1 1` into a scratch profile's `running.marker`; `1 2` tries the third step.
- Updates: after an in-app update the old AppImage stays as `<name>.bak` and `update-rollback.json` records both versions, so Settings › System can go back (`clients/update.rs`: `rollback_available`, `roll_back`). `version.json` may list `"bad_versions"`; a listed running version gets a notice at start.
- The deep links are `anix://anime/<id>` (negative ids allowed), parsed by `parseDeepLink`, and `anix://verify/<extension id>` (`[A-Za-z0-9_-]{1,64}`), parsed by `parseVerifyLink`, both in `src/lib/routes.ts`; `anilili://` works for both. A verify link never starts anything by itself: link → `prepare_extension_verification` (checks the id, returns the name, starts nothing) → a confirm dialog (`VerifyLinkDialog`) → the user's Open click → `open_extension_verification` (`commands/plugins.rs`), which may search with `SessionUse::Create` and opens the site's check window. Only an installed, switched-on extension is accepted; one check per extension at a time; refusals are `Verify link: <word>` messages (codes `VERIFY-*`, translated as `errors.VERIFY-*`). `anix --cli ext verify <id>` sends this link; `ext on|off|add|remove|refresh` refuse while Anix runs (it would overwrite them).
  An AppImage registers the `anix://`/`anilili://` handler itself on start (`system/url_handler.rs`: one hidden `.desktop` file in `$XDG_DATA_HOME/applications`, rewritten only when the AppImage it names is gone). Tests pass a temp data folder and never run `xdg-mime`.
- `anix --cli ext|schedule|bell|completions` (`src-tauri/src/cli/{ext,schedule,bell,completions}.rs`): `ext` goes through `PluginRegistry` like Settings › Plugins (same checks; a `file://` list only with `ANIX_DEV_PLUGIN_REPOS=1`) and does not open the database; `completions` scripts are generated from one table in `cli/completions.rs`, and a test checks that every command of the `--cli` help is in all three.

## Release build (overview)

1. `scripts/build-libmpv-lgpl.sh` builds an LGPL-only libmpv with pinned FFmpeg, mpv, libplacebo and libass. Run it once, or again after a version bump.
   Env: `ANIX_LIBMPV_DIR` (default `~/.cache/anix-build/libmpv`, no spaces) and `JOBS` (default `nproc`).
2. `scripts/build-appimage.sh` builds the AppImage. It copies the project to a folder without spaces, bundles the 64-bit GStreamer plugins and the LGPL libmpv, checks licences, and writes the result to `../release/`. It needs `rsync`, `python3` and `file`.

   | Env var | Meaning |
   |---|---|
   | `ANIX_SITE_URL` | Site used for update checks and the extension list. Baked in at compile time. Default: the public site. |
   | `ANIX_BUILD_DIR` | Build copy location (default `~/.cache/anix-build`, no spaces) |
   | `ANIX_LIBMPV_DIR` | Where step 1 put libmpv |
   | `ANIX_COMICK_CLIENT_ID` | Optional, compile time. Without it, the build has no Comick sign-in. Export it in your own shell. Never commit it. |

3. `scripts/build-packages.sh` builds the DEB and RPM, which use the system's WebKitGTK and GStreamer, carry no libmpv (it is only recommended: `recommends` in `tauri.conf.json`, `optdepends` in the AUR file). They start with embedded mpv when the system's libmpv loads and with the web player otherwise (`default_engine` in `src-tauri/src/embedded_mpv/mod.rs`; the Flatpak always starts with the web player). They are built with `--no-default-features --features rustls` (Cargo features in `src-tauri/Cargo.toml`), so HTTPS needs no system OpenSSL; every other build uses the default `native-tls`. It takes the same `ANIX_SITE_URL`, `ANIX_BUILD_DIR` and `ANIX_COMICK_CLIENT_ID`. It runs the same home-folder check as the AppImage script and needs `rsync`, `dpkg-deb`, `rpm2cpio` and `cpio`. `packaging/aur/` holds the `anix-bin` PKGBUILD, which repackages the release DEB. At each release, set `pkgver`, then run `updpkgsums` and `makepkg --printsrcinfo > .SRCINFO`. All builds use the same data folders, so switching between them moves nothing.

- Use the script for AppImages. A plain `tauri build` AppImage misses the bundled LGPL libmpv and may pick the wrong GStreamer plugins.
- Release AppImages are built by `.github/workflows/release.yml` in an Ubuntu 22.04 container: an AppImage only runs on systems whose glibc is at least as new as the build system's, and this base (glibc 2.35) covers Ubuntu 22.04, Mint 21, Debian 12 and everything newer. The workflow fails if the result needs a newer glibc. It runs when the version or the build scripts change, keeps the file as a 30-day artifact, and on a pushed `v*` tag also publishes it as a GitHub release with that version's CHANGELOG section as notes; a tag with a dash (`v1.4.2-rc1`) publishes a pre-release for testing instead, with the notes of the version before the dash. The website copy (Drive, MEGA) is still uploaded by the owner. A local build on a new distribution only runs on systems as new as that one. The Comick client id comes from the repository secret `ANIX_COMICK_CLIENT_ID`. The same workflow builds the DEB and RPM on Ubuntu 22.04, installs the DEB there and the RPM on Fedora to prove their dependencies resolve, and attaches both to the release.
- The script stops if the home path or user name appears anywhere in the package. Do not weaken that check. Only CI sets `ANIX_CHECK_USER=''`, because its account name (`root`) appears in unrelated binaries; the home path is still checked there.
- RPM and DEB builds bundle no libmpv; they default to embedded mpv when the system's libmpv loads, else to the web player. They may use the system's libmpv under its own licence (see Hard rules).

## Hard rules

Read [CONSTRAINTS.md](CONSTRAINTS.md) before you write code. It holds the quality floor and the measured numbers that must not get worse. Never weaken it to make a change pass.

### Security and privacy
- **No secrets or personal data** in code, tests, fixtures, logs or docs. That means no tokens, passwords, client secrets, emails, user names or home paths. The OAuth client ids already in `commands/auth.rs` / `commands/mal.rs` are public PKCE ids. Do not copy them anywhere else. Build-time ids come from env vars.
- Account tokens live in `settings.json` (mode 0600). `get_settings` / `save_settings` (`commands/settings.rs`) call `redact_secrets` / `keep_stored_account_keys` in `accounts/store.rs`, so tokens are redacted on read and the stored ones are kept on save. Keep both paths intact when you add a secret key.
- Diagnostics reports (`diagnostics.rs`) must stay free of private data.
- **Never write code that bypasses anti-bot checks.** No captcha solving, no solver services, no faked browser fingerprints, no hidden challenge execution. When a site shows a check, the request falls back to the in-app browser session. If that fails, the user passes the check themselves in a real webview through the **Verify** flow (`web_session.rs`, `plugins/net.rs`).

### Stream proxy (`stream_proxy.rs`)
- Binds `127.0.0.1` on a random port. Every path starts with a 128-bit random token, and a wrong token gets 403. It is never an open proxy.
- Only `GET`/`HEAD`/`OPTIONS`. Remote targets must be absolute `http(s)` URLs with a host, on a public address (`clients/net_guard.rs`, see Extensions › Network). Tests with loopback upstreams use `start_allowing_private_upstream()`.
- Local files are served **only** by a registered 32-hex key (`local_media::playable_path`), never by path.
- Seek-bar thumbnails are not served by the proxy: they reach the page as `data:` URLs from `seek_thumbnails`, which accepts only this proxy's own `local/<key>` URLs with a registered key.
- The embedded player loads only stream-proxy URLs. Keep these limits when you add endpoints, and add a test in `stream_proxy_tests.rs`.

### Embedded mpv and licensing
- libmpv is loaded at run time with `dlopen` (`embedded_mpv/ffi.rs`). It stays dynamically linked and replaceable.
- Ship **only LGPL builds** of libmpv and FFmpeg. Never add `--enable-gpl`, `--enable-nonfree` or mpv `-Dgpl=true`, and never bundle a distro's GPL mpv. Release builds refuse a GPL/nonfree libavcodec only in the libmpv bundled with the AppImage (`license_refusal`); a system package may use the user's own libmpv whatever its licence (owner decision, Anix stays MIT).
- The page controls playback only through the fixed `Action` enum, never with raw mpv commands. Any start-up failure falls back to the web player.
- When you change a bundled component version, update `THIRD-PARTY-NOTICES.md` in the same change.

### Catalogue and ids
- **AniList ids are the internal key** for titles everywhere (DB, routes, deep links, extensions).
- When AniList is unreachable, the catalogue falls back in this order: MyAnimeList → Kitsu → Shikimori → Comick → Jikan, then IMDb suggestions for search. Each source gets 7 s, and `breaker.rs` skips failing sources. If none answers, the app uses the saved answers in `src-tauri/src/offline.rs`.
- A title with no known AniList id gets a **negative stand-in id**: `-(site × 100_000_000 + native id)`, with 1 = MAL, 2 = Kitsu, 3 = IMDb (`catalogue/ids.rs`). Use `synthetic_id` / `decode`. Never invent another scheme, and never assume an id is positive.

### Database
- **Migrations only add.** Add tables, columns and indexes (`CREATE … IF NOT EXISTS`, `ALTER TABLE … ADD COLUMN`). Never drop or rename user data. All migrations run in one transaction in `db::run_migrations`. When a layout must change, copy the rows into the new layout and keep anything you cannot understand under another name (see `migrate_watch_history`).
- Settings files are written atomically (tmp + rename). A file that cannot be read is moved aside as `*.corrupt`, never overwritten.
- **A failure never deletes saved data.** A timeout, a 5xx, a 403 such as "API disabled", or a failed download never deletes, uninstalls or lowers stored state (progress, list status, installed extensions, finished files). Mark it stale and retry later.
- **Streaming comes before downloading** (`downloads/auto.rs`, `src/hooks/useDownloadAhead.ts`). While an online episode is not entirely loaded, every download of the app waits and keeps its partial files. The page reports only changes, so a page load clears the hold. The user's own "Hold queue" wins, and `anix --cli` is not affected.
- **Download ahead** rows are marked by their id (`auto-` prefix), not by a column. One is removed quietly only when the plugins answered that they lack the episode; one that failed is queued again the next time its episode is due. A row whose file is gone is removed only when its folder is known to be there.

### UI: themes, motion, access, layout
- **All 9 themes** must look right: `dark`, `oled`, `light`, `mocha`, `hacker`, `dracula`, `tokyo-night`, `manga`, `comic`. Use the colour tokens (Tailwind `bg-*`, `border-*`, `accent-*` → CSS variables in `themes.css`). Never hard-code colours. Check contrast in `light` and `manga` as well as the dark themes.
- **Reduced motion:** `global.css` turns animation off under `prefers-reduced-motion: reduce`. JS-driven motion (`scrollTo({behavior})`, timers, carousels) must check the media query itself.
- **Shortcuts:** every key is an action in the registry, `src/lib/shortcuts.ts` (the app's own keys; loaded at start) and `src/lib/shortcutsFull.ts` (the player's keys, validation, conflicts; loaded with the player, Settings and the cheat sheet). Handlers (`hooks/useGlobalShortcuts.ts`, `hooks/usePlayerShortcuts.ts`) look keys up there, so a new key is a new registry entry with its label key, never a literal `e.key` check. The user's changes are `settings.shortcuts`.
- **Tabs:** `src/lib/tabs.ts` (pure model: one back / forward stack per tab, max 10; also the router glue and the link-click rule) and `src/stores/tabsStore.ts` (zustand; `getSnapshot`, `restore`, `subscribe`) sit behind the one router; only the active tab is mounted. Back, forward, tab switches and Esc-in-player go through the store (`goBack`, `goForward`), never `navigate(-1)`, so they stay in the tab; a tab switch replace-navigates with the entry id in `state`, so the scroll comes back even on the same page. Ctrl+click / middle-click on an in-app link opens a background tab (`useGlobalShortcuts.ts`). Ctrl+1–9 is the one fixed registry row `tabs.jump`; its handler is resolved by `resolveGlobalKey` in `shortcuts.ts` (the typed digit, numpad, or the digit key's position when nothing is bound to what it types, so AZERTY works and Ctrl+- stays zoom), and `conflictsFor` / `workingOverrides` keep Ctrl+1…9 from being rebound. Mouse back / forward are the app's everywhere except inside `[data-player-root]` (the video and the player's side panels), where they never leave the page.
- **Start page:** Settings › System › "On start, open" (`start_page`: `home` default, or `last_session`). `last_session` saves `tabsStore.getSnapshot()` to localStorage `anix.session.v1` (debounced, flushed on pagehide; inside the `--profile` folder) and `useSessionRestore` restores it once, never in safe mode (`embedded_mpv_status.safe_mode`), after an engine-restart route (`lib/startRoute.ts`) or with a deep link.
- **Corner player:** one persistent player node. `PlayerHost` (rendered in `router.tsx` after `.ui-app`, as its sibling) owns the playback session and moves that one element between the Watch screen's box (`dockPlayer`) and `CornerFrame`, so the same `<video>`/hls.js or embedded-mpv stand-in keeps playing; never re-render the player into another node. Where it is (docked, corner, gone) is decided by `lib/playerDock.ts`; the geometry is `lib/corner.ts` (logical corners, so RTL mirrors). Settings › Playback `corner_player` (default on). For embedded mpv the frame sets `html.mpv-corner` and `--corner-x/-y/-w/-h`, and `global.css` masks `.ui-app` with a hole over the box (which is why the frame must sit outside `.ui-app`). While a dialog is open the frame is hidden (`visibility`) and sets `html[data-corner-covered]`, which closes the hole so the opaque page hides the mpv picture. In the corner the player's keys are not mounted (`PlayerKeys`), so the page being browsed keeps its keys.
- **Keyboard and screen readers:** every control must be reachable and usable with the keyboard and show a visible focus ring (`:focus-visible` styles exist). Use real `<button>`s and links, `aria-label` on icon-only buttons, and dialog/listbox/menu roles with focus handling like `components/ui/Modal.tsx`.
- **TV mode** (Settings › Appearance `tv_mode`, or `--tv`): the UI zoom turned up as far as a 960 × 580 layout allows (`lib/tvMode.ts`; the zoom keys stand down meanwhile), `html[data-tv]` rules in `global.css` (thick focus ring, bigger player targets, `.tv-reveal` for hover-only buttons), and `lib/tvNavigation.ts`, loaded only then: arrows move the focus to the nearest control, Esc / Back goes back, Enter on the video shows the controls (keys in `TV_ACTIONS`, `lib/shortcuts.ts`). It acts only on keys nobody else took, so a new control that uses arrows keeps them by calling `preventDefault()`; a row of choices that cycles on Up / Down too is listed in `ROW_CONTROLS`. Nothing may change while it is off.
- **Layouts:** the UI must work at the 960 px minimum window width and at wide sizes (content is capped at `max-w-[1600px]` in `router.tsx`). The UI must also work in RTL (`ar`).

### i18n
- **Every user-visible string goes through `t('key', vars)`** (or `tn` for text that has elements inside) from `src/i18n`. That includes `aria-label`, `title` and `placeholder`. Add the key to `locales/en.json`, which is the source and fallback. Other catalogs may lag behind.
- Plurals are objects keyed by `Intl` plural category. Use `{name}` placeholders. Never build sentences out of pieces.
- Never call `t()` at module load. Changing the language re-mounts the app. A corner player survives it: `PlayerHost` keeps its session and the player reloads at its saved place.
- Backend-shown text (notifications, tray, reminders, file-picker titles, the play-failure headline, native dialogs) goes in `src-tauri/src/i18n.rs` for all 12 languages. Log lines stay in English, and so do strings other code matches on.
- Backend error messages are translated in the UI by their error code: `errorKeys` in `src/lib/errorCodes.ts` tries `errors.<code>`, then the HTTP class (`errors.CAT-4xx`), then the area (`errors.CAT-ERR`). Every code needs a text through that chain (checked by `i18n:test`).
- Run `npm run i18n:check` and `npm run i18n:test` before you finish.

## Extensions

- Format: the `onlinestream-provider` extension format (`type: "onlinestream-provider"`). The flow is `search` → `findEpisodes` → `findEpisodeServer`, plus `getSettings()`.
- Manifest fields: `id` (`[A-Za-z0-9_-]`, ≤ 64), `name`, `version`, `author`, `description`, `type`, `language` (`javascript` or `typescript`, transpiled with oxc), `lang`, optional `languages {sub?, dub?}` (ISO 639-1), `icon` (`https://` or `data:image/`), `payload` or `payloadURI`, `userConfig`, `changelog`. Optional `regions` (`{only: […]}` or `{except: […]}`, ISO 3166-1 alpha-2, ≤ 250 codes) says where it works; unknown codes are dropped and both keys, an empty list or a wrong type mean not known, never an install error. Optional `testedIn` (ISO codes, cleaned like `regions`) lists the countries where playback was really checked. Settings › Plugins compares both with "Your country" (kept in localStorage only, never sent). Optional `subtitles` (`hard` = burned into the video, `soft` or `both`; anything else is not known) is shown as a badge in Settings › Plugins and › Sources; for a community reference (`manifestURI`) these fields come from the index entry.
- Repositories: an https JSON list of manifests, `{name, plugins}`, or one manifest. Limits: 2 MB each for index, manifest and payload, and at most 200 plugins. `file://` repos are allowed only with `ANIX_DEV_PLUGIN_REPOS=1`.
- **Sandbox** (`plugins/engine.rs`): one QuickJS runtime per plugin on its own thread, with memory/stack limits and an interrupt. No module loader, file system or process access. Load ≤ 10 s, timers ≤ 60 s, `$sleep` ≤ 2 s.
- **Network** (`plugins/net.rs`): through the shared clients (DoH). Timeout 15 s by default, 30 s max. Responses ≤ 16 MB, requests ≤ 4 MB. **Private and loopback targets are denied** (`clients/net_guard.rs`): by the URL's host, by a resolver that drops private DNS answers before connecting, and on every redirect hop. The same guard covers the stream and subtitle links extensions return (stream checks in `providers/manager.rs`, the stream proxy's upstream, subtitles fetched for external players, and everything the downloader fetches itself in `downloads/mod.rs`: playlists, segments, keys, init files, direct files and subtitles, on every redirect hop; download tests allow their loopback servers with `allow_private_origin_for_tests`). `plugins/provider.rs` also drops stream and subtitle links whose host is written as a private address or `localhost`, so they never reach downloads or external players. Do not add a way around that, except `plugin_run --allow-local` and the test allowances (`allow_private_network`, `AnimeProvider::allows_private_network`).
  - Known limits: requests made through the in-app browser session (`self.session.fetch` in `net.rs`) are checked by the URL's host and by a lookup just before the session is used (windows never open on private hosts). The site windows go through a loopback `CONNECT` proxy (`clients/window_proxy.rs`) that uses the app's resolver, refuses private addresses and dials again when the network cuts a connection before the site answered. With a proxy of the user's own (environment or desktop settings) that one is used instead: WebKit then resolves names again itself, so DNS rebinding is narrowed, not closed. ffmpeg, mpv and VLC resolve stream host names themselves, so a host name that resolves to a private address is not caught for downloads and external players. The proxy the user set in `HTTP(S)_PROXY`/`ALL_PROXY` may be local (`net_guard::proxy_hosts`), but an extension's own request through it (`plugins/net.rs`) is resolved by the app first and refused when the name points at a private address or the lookup fails (fail closed; a host in `NO_PROXY` is connected to directly through the resolver filter, so its failed lookup is left to that connection; a literal public IP needs no lookup), and so is every redirect hop of every guarded client (each of these lookups runs on a thread of its own, is given up on after 2 s and then refuses the request; at most 8 wait at once; a public answer is remembered for 60 s per host) and the first request of the stream checks (and each hop they follow by hand), the stream proxy's upstream, subtitle fetches for external players, the downloader (playlists, subtitles, files, and each host the segments name) and the image cache. The proxy resolves the name again later, so rebinding is narrowed, not closed. TypeScript payloads are converted in a helper process (`plugins/transpile.rs`, started by `main.rs` before anything else), so a payload that overflows the parser's stack kills only the helper and the extension gets an error. Documents from `LoadDoc` are charged an estimate of their memory (35 times the HTML, at least 4 KB each) against about 384 MB per call, shared by calls in flight.
- Globals live in `plugins/prelude.js` (`fetch`, `LoadDoc`, `CryptoJS`, `$store`, `$anix`, …). A new global needs a test in `plugin_engine_tests.rs`.
- Try an extension in the real runtime:
  ```sh
  cd src-tauri && cargo build --offline --example plugin_run
  target/debug/examples/plugin_run ../../plugins/src/<id>/manifest.json play "<title>" 1 [--dub]
  ```
  Commands: `settings`, `search`, `episodes`, `server`, `list`, `play`, `repo <link>`. JSON goes to stdout and plugin logs to stderr. Exit code 1 means the call failed; 2 means a usage error.

## Testing and debugging with `anix --cli dev`

`anix --cli dev …` (`src-tauri/src/cli/dev/`) sets up, drives, inspects and cleans up the app from the command
line, in release builds too. Every `dev` command only reads, or writes inside a scratch profile. Output is English
only; add `--json` for machine-readable output. `anix --cli dev <command> --help` shows each command's options.

- **Profiles first.** `--profile <dir>` (or `ANIX_PROFILE`) puts the data, config and cache folders inside `<dir>`
  (`src-tauri/src/profile.rs`). With a profile the app skips the single-instance hand-off and refuses the
  release-check timer, autostart and the URL handler, which would reach the real login session. Never run the app
  binary in a test without one: opening the database runs migrations. `dev profile new <dir>` makes a folder with
  the `.anix-scratch` marker; `dev profile rm <dir>` deletes only marked folders. Commands that write (`seed`,
  `app`) refuse a profile without the marker.
- **Check:** `dev selftest [--net]` runs offline checks in its own temporary profile (database and an old layout,
  settings and redaction, stream proxy, extension runtime with a built-in fixture, saved catalogue answer, player
  command, libmpv, leftovers) and removes it; exit 0 when all pass.
- **Inspect:** `dev doctor [--net]`, `dev paths`, `dev log [-f]`, `dev settings` (logins removed),
  `dev db info|check|dump` (read-only), `dev bundle <file>` (gzip JSON for a bug report, redacted; look inside before
  sharing it).
- **Exercise one area:** `dev ext list|test|run|health|repo` (`test` takes `--anilist`, `--year`, `--episodes`, `--alt`; `run <manifest> <command> …` is the `plugin_run` example's code, which stays a thin
  wrapper), `dev catalogue search "<q>" [--source s] [--down a,b]` (outage simulation for that command only),
  `dev schedule` (what the release checker would announce; writes nothing), `dev notify-test`. The exact player
  command line: `anix --cli play <title> -e 1 --player print`.
- **Sample data:** `dev seed history|watchlist|notices|bookmarks|downloads|library|crash-1|crash-2|rollback|all`
  writes through the app's own code; no network. `crash-1`/`crash-2` set up a safe-mode start.
- **Drive the real app:** `dev app start [--web-player] [--build <binary>]` starts WebKitWebDriver and Anix in the
  scratch profile (needs a display) and records the processes in `<profile>/dev-app.json`; then `dev app go <route>`,
  `eval '<js>'`, `invoke <command> '<json>'`, `shot <file.png>` (the page only: the embedded mpv picture is not in
  it), `player [state|play|pause|seek <s>]` (time, duration, paused and engine on the web player and on embedded
  mpv alike), and `dev app stop`, which stops only the recorded processes. One app per profile.
- Exit codes of `--cli`: 0 ok, 1 failed, 2 usage, 3 not found, 4 needs Verify, 5 no extension, 6 no player.
- A `dev` command must never write outside a scratch profile, print a login, start network traffic in `selftest`
  without `--net`, or stop a process it did not start.

## Coding conventions

- **Comments:** Rust files open with a `//!` module doc in plain English saying what the module does and why. UI paths are written like "Settings › System". Public items get `///` docs, and TS files a `/** */` header. Comment the *why*. Put units in constant names (`_S`, `_BYTES`) or use `Duration`. Do not leave `TODO`/`FIXME` comments.
- **Errors:** core code uses `AppError` (thiserror). Tauri commands return `Result<T, String>` with a user-facing sentence. Stable error codes come from `error.rs::code_for_message`, mirrored in `src/lib/errorCodes.ts`, so change both together. Non-fatal problems go to `tracing::warn!`.
- **Naming:** Rust snake_case / PascalCase; commands are snake_case. React components are PascalCase `.tsx`, hooks `useX.ts`, events kebab-case (`plugins-changed`).
- **Frontend data:** use the area's hook in `src/hooks/` (react-query) for backend data, zustand only for UI/player state, and pure helpers in `src/lib/`. Settings defaults are in `useSettings.ts` `DEFAULT_SETTINGS`, and the type is `AppSettings`.
- Keep changes small and in the existing structure. Do not add a dependency for a few lines.

## Tests

New logic needs a test in the same change.

- **Rust:** integration tests in `src-tauri/tests/<area>_tests.rs` against `anix_lib`'s public API. Shared helpers go in `*_support/mod.rs`, recorded data in `fixtures/`. Use `#[tokio::test]` for async code.
  - No live network. Use loopback servers on `127.0.0.1` and in-process fakes. A test that needs the network must be `#[ignore]`.
  - Name tests as sentences describing the behaviour (`loads_only_from_the_stream_proxy`).
  - Cover the refusal paths for anything at a trust boundary (proxy, plugin network, file paths, deep links, external players).
  - A test that checks backend text in English calls `english_ui()` (`tests/english_ui/mod.rs`) first. Otherwise the text follows the machine's locale and settings, and the test reads the real `~/.config/anix`.
- **TypeScript:** no test framework is installed. Keep logic in pure functions in `src/lib/` or `src/i18n/core.ts`, and add `node:assert/strict` cases to `scripts/i18n-test.mjs` (or a similar node script). New test files can use Node's built-in `node:test` (`node --test`).
- **DB:** schema changes need a case in `db_tests.rs` that opens an older layout and checks that no rows are lost.

## Commits

Conventional Commits, lowercase type, imperative mood, for example:

```
feat(player): remember subtitle delay per title
fix(ci): install the WebKitGTK headers
docs: explain the stand-in id scheme
```

One logical change per commit. Never commit secrets, build output (`dist/`, `target/`, `release/`) or personal paths.

## Before you finish

- [ ] `npx --no-install tsc --noEmit -p tsconfig.json` passes
- [ ] `cd src-tauri && cargo test --offline` passes (or the touched `--test` files, plus `cargo check`)
- [ ] `npm run i18n:check` and `npm run i18n:test` pass; no raw user-visible strings
- [ ] `npm run floor` is clean (no new suppressions, stubs, skipped tests, lost assertions or loosened numbers)
- [ ] UI changes checked in all 9 themes, with reduced motion, with the keyboard, at 960 px and wide
- [ ] New logic has tests, including refusal paths at trust boundaries
- [ ] No GPL/nonfree options; `THIRD-PARTY-NOTICES.md` matches bundled versions
- [ ] Migrations only add; old names (`anilili`) still work
- [ ] No secrets, tokens, personal data or machine paths in the diff
- [ ] This file still matches the code
