<div align="center">

<img src="public/logo.png" alt="Anix logo" width="120" />

# Anix

### An anime catalogue, tracker, and local library player for Linux

[![Platform](https://img.shields.io/badge/Platform-Linux%20(AppImage%20%7C%20RPM%20%7C%20DEB%20%7C%20Flatpak)-E95420?logo=linux&logoColor=white)](https://anix-linux.vercel.app)
[![Version](https://img.shields.io/badge/Version-1.5.2-blue.svg)](CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

<p align="center">
  <b>Anix</b> is a native Linux desktop application for cataloguing and tracking anime. Browse the AniList catalogue, keep your AniList, MyAnimeList, and Comick watchlists in sync, follow weekly airing schedules with desktop notifications, and organize and play your local anime media library using the built-in player or MPV / VLC. Zero telemetry.
</p>

**Website:** <https://anix-linux.vercel.app> • **GitHub:** <https://github.com/MaidLover69/Anix> • **Codeberg:** <https://codeberg.org/MaidLover69/Anix>

</div>

---

## Contents

- [Screenshots](#screenshots)
- [Features](#features)
- [Installation](#installation)
- [Plugins](#plugins)
- [Command Line](#command-line)
- [Keyboard Shortcuts](#keyboard-shortcuts)
- [Built With](#built-with)
- [License](#license)

---

## Screenshots

| Home | Anime page |
| :---: | :---: |
| ![Home](screenshots/home.png) | ![Anime page](screenshots/detail.png) |
| **Player** | **Corner player** |
| ![Player](screenshots/player.png) | ![Corner player](screenshots/corner-player.png) |
| **Discover** | **Schedule** |
| ![Discover](screenshots/discover.png) | ![Schedule](screenshots/schedule.png) |
| **Library** | **Settings** |
| ![Library](screenshots/library.png) | ![Settings](screenshots/settings.png) |

---

## Features

### Catalogue & Discovery
- **AniList Catalogue**: Comprehensive home, discover, and search views with detailed metadata, episode lists, character information, and recommendations.
- **Theme Songs & Metadata**: Opening and ending theme listings and episode markers.
- **Search & Filters**: Title suggestions while you type, help with typos, and filters for genres, themes, formats, years, episode count, score and studio, with genres and themes to include or leave out.
- **Seasons**: Browse what came out in any past season and year from the Schedule.
- **Quick Peek**: Instant hover previews for anime titles across catalogue grids.
- **New Episodes Row**: With episode bells on, Home shows the followed shows that have episodes you have not watched yet.
- **Surprise Me**: One-click random title discovery.
- **Collections**: Save a Discover search (genres, studio, season and more) as a smart collection, or a whole franchise in watch order. Collections show a collage of their covers.

### Tracker & Progress Sync
- **AniList, MyAnimeList & Comick**: Seamless tracker authentication. Finished episodes update your watch progress automatically, and watchlist status is synchronized bidirectionally.
- **Watch History & Resume**: Local per-episode watch history with timestamp resume and progress indicators.
- **Stats Dashboard**: Library view with detailed anime watching statistics.
- **Yearly Recap**: Your year in anime from 20 December to 15 January, in a friendly and a mean version, to keep or save as a picture.

### Local Media Library & Linking
- **Local Episode Linking**: "Load your own episodes" on any anime's page to link local media folders or video files directly to that title.
- **Smart Folder Scanner**: Automatically scans local media directories (e.g. `~/Videos/Anime`), recognizes release filenames, maps series titles and episode numbers, fetches AniList posters, and tracks progress.
- **Companion Subtitles**: Automatically detects and loads adjacent subtitle files for local episodes.
- **Downloads**: Episodes download in several parts at once, resume after a restart, and a failed download tries another stream by itself. Files are sorted into a folder per title and per episode, with your preferred subtitle languages next to them. Download ahead can fetch the next episodes while Anix is open, and downloads wait while an episode you are streaming is still loading.
- **Playlists & Queues**: Create custom playlists, continuous playback, and export `.m3u` playlists for external players.

### Video Player & Audio Controls
- **Integrated Player**: Hardware-accelerated video playback with subtitle customisation (ASS, SRT and WebVTT; for plain subtitles any system font, size, text and background colour; timing delay and line-by-line sync for all), subtitle files from your computer, and a preference for switchable or burnt-in subtitles with Japanese audio.
- **Speed & Resolution**: Speed steps from 0.5× to 3×, a custom speed up to 4×, and a default speed for every episode. Pick the streaming and download resolution (Auto, 1080p, 720p, 480p or 360p).
- **Track Menus**: Audio and subtitle menus list your preferred languages first, with full language names (Japanese, English) instead of codes. A stream with one quality shows its resolution.
- **Server List**: Servers are grouped by burned-in subtitles and switchable subtitles, and "Try all servers again" asks every server once more.
- **Secondary Subtitles**: Display two subtitle tracks simultaneously (e.g. learning languages) with secondary subtitles positioned at the top of the screen.
- **Subtitle Drag & Drop**: Drop subtitle files directly onto the player window.
- **AniSkip**: Automatic or one-click skip for opening and ending sequences.
- **Episode Flow**: An up-next card with a countdown, a Still watching? check, a sleep timer, skip settings per part (intro, ending, recap), loops, bookmarks, and the audio track, subtitle track, subtitle delay and speed remembered per show.
- **Corner Player**: Leave the player while an episode plays and it keeps playing in a small box in a corner of the window, in both players. Drag it to another corner, or use its buttons to pause, move it, go back to the full player or close it. Turn it off in Settings › Playback.
- **Seek-Bar Previews**: Local files show a picture of the moment under the pointer on the seek bar (needs ffmpeg).
- **Picture & Sound Tools**: Sound modes (Normal, Dialogue, Night), volume up to 130 %, audio delay, zoom and picture adjustments, frame step, screenshots, stats for nerds, and chapters of local files (Night sound, audio delay, gamma, deband and chapters need the embedded mpv player).
- **Dialogue Boost**: Intelligent audio speech enhancement for clearer dialogue.
- **External Player Support (mpv & VLC)**: 1-click external player launch with active subtitle passthrough and bidirectional progress synchronization for mpv.
- **Mini-Player**: Compact floating player mode for multitasking.
- **Watch Together (beta)**: Watch an episode in step with up to 8 people on the same Wi-Fi or LAN. The host controls playback, guests join with a short code, and nothing goes over the internet. This feature is still untested on two real devices, because the developer does not have a second one. Please try it and share your feedback in an issue on [GitHub](https://github.com/MaidLover69/Anix/issues) or [Codeberg](https://codeberg.org/MaidLover69/Anix/issues).

### Desktop Integration & System
- **MPRIS Media Controls**: Full desktop media keys and lockscreen playback control integration.
- **System Tray**: Optional background tray icon with airing notifications when the main window is closed.
- **Hardware Acceleration Check**: In-app diagnostic tool to verify system GPU video decoding.
- **Offline Mode**: Automatic local caching for home, searches, and anime details when internet or AniList is unreachable.
- **Airing Alerts**: Weekly broadcast schedule calendar with countdown timers and desktop notifications.

### Interface & Performance
- **Built for Linux**: Lightweight native desktop client powered by Tauri v2 and Rust. Low memory footprint and snappy performance.
- **Customizable Themes**: Dark, Light, Mocha, Hacker, Dracula, Tokyo Night, Manga, Comic, and pure OLED Black themes with system accent color matching and dynamic cover art ambient glow.
- **Meme mode**: Low, Medium or High in Settings › Appearance; High dresses every screen in anime meme images and lines while the plain words stay.
- **Tabs & History**: Light tabs in the title bar (<kbd>Ctrl</kbd> + <kbd>T</kbd>, <kbd>Ctrl</kbd> + <kbd>W</kbd>, <kbd>Ctrl</kbd> + <kbd>1</kbd>–<kbd>9</kbd>, middle-click a link), each with its own back and forward. Optionally reopen your last session on start (Settings › System).
- **Keyboard-Driven**: Quick search with <kbd>Ctrl</kbd> + <kbd>K</kbd>, comprehensive in-player hotkeys, and every key changeable in Settings › Shortcuts.
- **UI Zoom**: 80 % to 150 % with <kbd>Ctrl</kbd> + <kbd>=</kbd> / <kbd>Ctrl</kbd> + <kbd>-</kbd> / <kbd>Ctrl</kbd> + <kbd>0</kbd> or in Settings › Appearance.
- **Undo**: Removing a title from your list or a download can be undone from the toast.
- **Privacy First**: No analytics or telemetry.

### Languages
- **Your language**: The interface is available in English, French, Japanese, Korean, Simplified Chinese, Brazilian Portuguese, Russian, Hindi, Spanish, German, Italian and Arabic (right to left). Pick it on first start or in Settings › Appearance › Language; "Use system language" is the default.
- **Viewing languages**: Choose a first, second and third language for subtitles and for dubs; sources in those languages are tried in that order.
- **About the translations**: Translations were made by AI, not by human translators. Corrections are welcome.

---

## Plugins

Anix includes no video of its own. It plays your own local files. Online playback works only through optional plugins that you choose and add yourself from a link. Only use sources you are allowed to watch.

- **Sandboxed**: Plugins run in an isolated QuickJS JavaScript engine without access to your files or other programs.
- **Your choice**: Add a plugin from a link in **Settings › Plugins**, then switch it on or off, test it or configure it, one by one.
- **Language order**: Set the priority for subtitle and dub languages in Settings › Sources.

---

## Command Line

`anix --cli` plays from a terminal, without a window, also while Anix is open. It uses the same plugins, language order, watch history and downloads as the app. With the AppImage, run it as `./Anix_1.5.2_amd64.AppImage --cli …` or link it once into your `PATH` (`ln -s "$PWD/Anix_1.5.2_amd64.AppImage" ~/.local/bin/anix`). In the Flatpak (`flatpak run io.anix.app --cli …`) it prints the player command instead of starting the player.

```bash
anix --cli                          # search, pick a title, an episode and sub or dub
anix --cli play "frieren" -e 1-3    # play episodes 1 to 3 in mpv (--player vlc for VLC)
anix --cli continue                 # the last title you watched, where you left off
anix --cli ne                       # new episodes of the titles you have the bell on
anix --cli d "frieren" -e all --dub # download every episode, dubbed
anix --cli schedule --today         # what airs today for your bells and Watching list
anix --cli completions fish > ~/.config/fish/completions/anix.fish
```

![anix --cli in a terminal](screenshots/cli.png)

Also: `history`, `watching`, `downloads`, `mark`, `bell` and `ext` (manage plugins: list, switch on or off, add, test and verify). `--help` works on every command, and `--json` prints machine-readable output. Pickers use [fzf](https://github.com/junegunn/fzf) when it is installed. Progress is saved as you watch in mpv; with VLC, Anix asks at the end whether to mark the episode watched. List updates for your trackers are sent the next time Anix starts.

| Exit code | Meaning |
| :---: | :--- |
| 0 | OK |
| 1 | Failed |
| 2 | Wrong usage |
| 3 | Nothing found |
| 4 | The source needs a check in Anix (Verify) |
| 5 | No plugin enabled |
| 6 | Player not installed |

`anix --cli dev …` holds testing and debugging tools for contributors (scratch profiles, a self-test, a redacted bug-report bundle); see [CONTRIBUTING.md](CONTRIBUTING.md).

---

## Installation

Packages for Linux are available from the project website: <https://anix-linux.vercel.app/download>, [Codeberg Releases](https://codeberg.org/MaidLover69/Anix/releases), and [GitHub Releases](https://github.com/MaidLover69/Anix/releases).

- **Direct Cloud Downloads:**
  - **[Google Drive Folder](https://drive.google.com/drive/folders/1U6_kpB45iJxYZrEwfbt4n66TnssdH5-W?usp=sharing)** — Contains all Anix 1.5 packages (AppImage, DEB, RPM, Flatpak) and plugin files.
  - **[MEGA Alternative Folder](https://mega.nz/folder/7ExSlB6R#qA3pX6jIo6TIZXkXdvtnVg)** — Alternative mirror containing all Anix application packages.
- **Releases:** Download AppImage (Classic & Modern), DEB, RPM, or Flatpak from [Codeberg Releases](https://codeberg.org/MaidLover69/Anix/releases) or [GitHub Releases](https://github.com/MaidLover69/Anix/releases).
- **Arch User Repository (AUR):** Available via `anix-bin`.

### AppImage (Universal, any distribution)

Anix provides two official AppImage variants:
- **Classic (`Anix_1.5.2_amd64.AppImage`)**: Built on Ubuntu 22.04 LTS (glibc 2.35+). Works across almost every Linux distribution including Ubuntu 22.04+, Debian 12+, Linux Mint 21+, Fedora 36+, openSUSE Leap 15.6+, Arch Linux, and CachyOS.
- **Modern (`Anix_1.5.2_amd64-modern.AppImage`)**: Built on Ubuntu 24.04 LTS (glibc 2.39+) with newer WebKitGTK and runtime libraries for bleeding-edge systems.

The built-in updater automatically detects system compatibility and selects or upgrades to the appropriate AppImage variant.

```bash
chmod +x Anix_1.5.2_amd64.AppImage
./Anix_1.5.2_amd64.AppImage
```

**FUSE 2:** AppImages need FUSE 2 to start. Fedora usually has it; on other distributions install it once if the AppImage does not open:

| Distribution | Command |
|---|---|
| Arch, CachyOS, Manjaro, EndeavourOS | `sudo pacman -S fuse2` |
| Ubuntu 24.04 and newer, Linux Mint 22 | `sudo apt install libfuse2t64` |
| Ubuntu 22.04, Debian 12 | `sudo apt install libfuse2` |
| openSUSE | `sudo zypper install libfuse2` |
| Fedora (only if missing) | `sudo dnf install fuse-libs` |

Without FUSE, start it with `./Anix_1.5.2_amd64.AppImage --appimage-extract-and-run`.

**Missing thumbnails:** from 1.3.0 on, the AppImage fixes this itself (it sets `G_TLS_GNUTLS_PRIORITY=NORMAL` when your system has no GnuTLS crypto policy), so no command is needed any more. A value you set yourself is kept. Only 1.2.0 still needs the old workaround: `G_TLS_GNUTLS_PRIORITY=NORMAL ./Anix_1.2.0_amd64.AppImage`.

*(Wayland note: the EGL display error some Wayland desktops showed is fixed from 1.3.1 on, because the AppImage now uses the system's Wayland libraries. For 1.3.0 and older, launch with `LD_PRELOAD=/usr/lib64/libwayland-client.so ./Anix_1.3.0_amd64.AppImage`; on Debian and Ubuntu the file is `/usr/lib/x86_64-linux-gnu/libwayland-client.so.0`.)*

### Troubleshooting the video player

From 1.3.0 on, videos play in an embedded mpv player by default (Settings › Playback › Player engine). The AppImage carries its own mpv; from 1.4.2 on, the DEB and RPM use the system's mpv library (libmpv) when it is installed and the web player otherwise.

- **The window is blank or the video does not show after switching to embedded mpv:** wait 15 seconds. Anix asks whether the player shows correctly and, without an answer, goes back to the web player and restarts by itself. The 15 seconds only count while the Anix window is in front and focused, and a notice in the notification centre says when this happened.
- **Start once with the web player, whatever the setting says:** run `./Anix_1.5.2_amd64.AppImage --web-player`, or set `ANIX_PLAYER_ENGINE=web` (for example `ANIX_PLAYER_ENGINE=web ./Anix_1.5.2_amd64.AppImage`). Then pick the engine you want in Settings › Playback.
- **Anix crashed and now starts in safe mode:** after two starts in a row that did not end cleanly, Anix starts with the web player and WebKit's DMA-BUF renderer off; after three or more it also turns compositing off. One clean exit ends safe mode. A value you set yourself in `WEBKIT_DISABLE_DMABUF_RENDERER` or `WEBKIT_DISABLE_COMPOSITING_MODE` is never changed.
- **NVIDIA:** the two-step safe mode (since 1.4.3) has not been tested on NVIDIA hardware yet. With NVIDIA's own driver the DMA-BUF renderer is usually off already, so only the second safe-mode step (compositing off) changes something there. If Anix keeps crashing on an NVIDIA machine, please open an issue and say which driver you use.
- **Black picture with sound:** set Settings › Playback › Hardware decoding to *Always copy-back* (or *Off*). *Automatic* already uses copy-back unless a hidden self-test passed on your machine; Settings › System › Hardware video decoding shows its result.

---

## Where Anix Stores Data

| Item | Location |
| :--- | :--- |
| Database, watch history, plugins, log, downloads (by default) | `~/.local/share/anix/` |
| Settings (and account logins, readable only by you) | `~/.config/anix/settings.json` |
| Image cache, seek-bar previews | `~/.cache/anix/` |

---

## Keyboard Shortcuts

During playback:

| Key | Action |
| :--- | :--- |
| <kbd>Space</kbd> / <kbd>K</kbd> | Play / Pause |
| Hold <kbd>Space</kbd> | Play at 2× while held |
| <kbd>[</kbd> / <kbd>]</kbd> | Speed down / up by 0.25× (0.25× to 3×) |
| <kbd>F</kbd> | Toggle fullscreen |
| <kbd>M</kbd> | Toggle mute |
| <kbd>→</kbd> / <kbd>←</kbd> | Seek 5 seconds (<kbd>Shift</kbd>: 30s) |
| <kbd>L</kbd> / <kbd>J</kbd> | Seek 10 seconds |
| <kbd>↑</kbd> / <kbd>↓</kbd> | Volume up / down (5 %), up to 130 % |
| <kbd>Shift</kbd> + <kbd>N</kbd> / <kbd>P</kbd> | Next / Previous episode |
| <kbd>0</kbd> to <kbd>9</kbd> | Jump to 0 % to 90 % of the episode |
| <kbd>Home</kbd> / <kbd>End</kbd> | Jump to the start / the end |
| <kbd>Backspace</kbd> | Back to normal speed |
| <kbd>C</kbd> | Subtitles on / off |
| <kbd>Z</kbd> / <kbd>Shift</kbd> + <kbd>Z</kbd> | Subtitles 0.1 s earlier / later |
| <kbd>Shift</kbd> + <kbd>F</kbd> / <kbd>Shift</kbd> + <kbd>G</kbd> | Subtitles smaller / bigger |
| <kbd>R</kbd> / <kbd>T</kbd> | Subtitles up / down |
| <kbd>A</kbd> | A-B loop: set the start, set the end, clear |
| <kbd>.</kbd> / <kbd>,</kbd> | Next / previous frame while paused (the web player steps 1/24 s) |
| <kbd>;</kbd> / <kbd>'</kbd> | Previous / next subtitle line |
| <kbd>Y</kbd> / <kbd>Shift</kbd> + <kbd>Y</kbd> | Subtitles: this line / the next line starts now |
| <kbd>B</kbd> | Add a bookmark at this time |
| <kbd>I</kbd> | Mini-player |
| <kbd>Shift</kbd> + <kbd>S</kbd> | Screenshot into Pictures/Anix (embedded player: with subtitles; web player: without) |
| <kbd>Shift</kbd> + <kbd>I</kbd> | Stats for nerds on / off |
| <kbd>S</kbd> | Skip the intro, ending or recap (when no skip times are known: near the start of an episode, jump ahead by the show's jump length, 85 s by default, 60–120 s in the player settings) |
| <kbd>Enter</kbd> / <kbd>Esc</kbd> | Skip now / cancel while the skip countdown runs; on the up-next card, play the next episode now / stop the countdown (or hide the card) |
| <kbd>Esc</kbd> | Cancel the skip countdown, close a panel, leave fullscreen, then go to the anime's page |

Anywhere in the app: <kbd>Ctrl</kbd> + <kbd>K</kbd> opens search, <kbd>?</kbd> shows keyboard shortcuts, <kbd>Alt</kbd> + <kbd>←</kbd> / <kbd>→</kbd> go back / forward, <kbd>Ctrl</kbd> + <kbd>T</kbd> / <kbd>Ctrl</kbd> + <kbd>W</kbd> open / close a tab, <kbd>Ctrl</kbd> + <kbd>Tab</kbd> and <kbd>Ctrl</kbd> + <kbd>1</kbd>–<kbd>9</kbd> switch tabs, and <kbd>Ctrl</kbd> + <kbd>=</kbd> / <kbd>-</kbd> / <kbd>0</kbd> zoom. Most keys can be changed in Settings › Shortcuts; the tables show the defaults.

Mouse on the picture: double-click toggles fullscreen, the wheel changes the volume (2 % per step), the back / forward
buttons go to the previous / next episode, and a right-click opens a small menu (play or pause, fullscreen, subtitles,
loop episode, A-B loop, bookmark, copy the time, screenshot, stats for nerds, player settings). Click the time at the right end of the seek bar to switch between the total
length and the time left.

---

## Built With

- **Frontend**: React 18, TypeScript, Tailwind CSS, Vite, TanStack Query, Zustand, Lucide.
- **Backend**: Rust, Tauri v2, Tokio, WebKitGTK, QuickJS sandbox.

---

## Contributing

Bug reports, translation fixes and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Report security problems privately as described in [SECURITY.md](SECURITY.md).

---

## License

Distributed under the **MIT License**. See [LICENSE](LICENSE) for details.

The MIT License does not cover the meme images in `assets/memes.zip` (Meme mode › High). They belong to their rights holders; see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
