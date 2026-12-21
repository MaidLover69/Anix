//! The command line, parsed by hand (no argument-parser dependency). `--help` works on every
//! level; global flags (`--json`, `-v`, `--profile`) may stand anywhere.

use super::episodes::{self, Episodes};
use std::path::PathBuf;

const TOP: &str = "usage: anix --cli [--json] [-v] [--profile <dir>] [<command> | <title>] [args]
With no command Anix asks what to watch: search, pick a title, an episode and sub or dub.
commands:
  play <title> -e <list>   play episodes (anix --cli play --help)
  continue                 the last title you watched, where you left off
  ne                       new episodes of the titles you have the bell on (alias: new)
  d <title> -e <list>      download episodes (alias: download; anix --cli d --help)
  downloads [retry|cancel <n>]  the download queue
  mark <title> -e <list> <watched|unwatched>  change progress without playing
  history [--limit N]      what you watched lately
  watching                 your Watching list
  ext <subcommand>         list, switch, add, test and verify extensions (anix --cli ext --help)
  schedule [--today|--week]  what airs for your bells and Watching list
  bell <title> on|off      switch the bell of one title
  completions <shell>      print a completion script for fish, bash or zsh
  <title>                  search for <title> and pick from the results
  dev <tool>               testing and debugging tools (anix --cli dev --help)
options:
  --json          machine-readable output (not for the interactive menus)
  -v, --verbose   log to stderr
  --profile <dir> keep every folder inside <dir> (also ANIX_PROFILE)
  -V, --version   print the version
  -h, --help      help for any command
exit codes: 0 ok, 1 failed, 2 usage, 3 nothing found, 4 site needs Verify, 5 no extension enabled, 6 player not installed";

const WATCH_OPTIONS: &str = "  --dub             play the dubbed audio (default: subtitles)
  --player <p>      mpv, vlc or print (print shows the command instead of starting a player)
  --ext <id>        use only this extension
  --yes | --no      answer \"mark the episode watched?\" without asking
  --no-fzf          numbered menus even when fzf is installed (also ANIX_CLI_FZF=0)";

/// (path, usage line, description) of every command level that has help.
const HELP: &[(&str, &str, &str)] = &[
    ("play", "usage: anix --cli play <title> -e <list> [--dub] [--player mpv|vlc|print] [--ext <id>] [--first] [--yes|--no] [--json]\n       anix --cli play --id <anilist id> -e <list> [...]", "\
Plays the episodes of one title, in order. <list> is 1, 1,2,3, 1-5, 1-3,7 or all.
  --id <n>          the AniList id instead of a title (a negative stand-in id works too)
  --first           take the first search result without asking
  --json            with --player print: the command as JSON"),
    ("continue", "usage: anix --cli continue [--dub] [--player mpv|vlc|print] [--ext <id>] [--yes|--no] [--json]", "Plays the last title you watched: where you left off, or its next episode."),
    ("ne", "usage: anix --cli ne [--dub] [--player mpv|vlc|print] [--ext <id>] [--yes|--no] [--json]\n       anix --cli new [...]", "\
Lists the new episodes of the titles you have the bell on: aired after the last one you watched, marked
\"source found\" when the release check confirmed a source, else \"aired\". Pick one or several (fzf
multi-select, or numbers like 1,3,5-7 and a = all); they play in order, lowest episode first per title.
  --json            list them without playing; exit 3 when there is nothing new"),
    ("d", "usage: anix --cli d <title> -e <list> [--dub] [--ext <id>] [--first] [--json]\n       anix --cli d --id <anilist id> -e <list> [...]", "\
Queues the episodes in Anix's Downloads (same folder, names and checks as the app) and downloads them
here, two at a time, one progress line each. Ctrl+C stops and leaves them in Anix › Downloads to retry.
  --id <n>          the AniList id instead of a title
  --first           take the first search result without asking
  --dub             the dubbed audio (default: subtitles)
  --ext <id>        use only this extension"),
    ("downloads", "usage: anix --cli downloads [--json]\n       anix --cli downloads retry <n>\n       anix --cli downloads cancel <n>", "\
Lists the download queue, numbered. retry <n> queues a failed one again and downloads it here; cancel <n>
removes a queued or failed one. A download another running Anix command owns is left alone."),
    ("mark", "usage: anix --cli mark <title> -e <list> watched|unwatched [--first] [--id <n>]", "\
Marks episodes watched or not watched without playing. Watching queues the list update for the app's
next start; no other episode's progress is lowered.
  --id <n>          the AniList id instead of a title
  --first           take the first search result without asking"),
    ("history", "usage: anix --cli history [--limit N] [--json]", "Lists what you watched lately, newest first (default 20)."),
    ("watching", "usage: anix --cli watching [--json]", "Lists the titles on your Watching list."),
    ("ext", "usage: anix --cli ext <list|on|off|refresh|add|remove|test|verify> [args] [--json]", "\
  list                     installed extensions and whether each is on
  on <id> | off <id>       switch one extension on or off
  refresh                  fetch every extension list again and install new versions
  add <link>               add an extension list by link (file:// only with ANIX_DEV_PLUGIN_REPOS=1)
  remove <link|id>         remove an extension list (an id removes the list that extension came from)
  test [<id>]              search through every enabled extension (or one): working, found nothing,
                           not responding, needs Verify or error; two at a time
  verify <id>              open Anix's \"Verify to continue\" window for that extension's site
The same checks and limits as Settings > Plugins. on, off, refresh, add and remove need Anix closed\n(use Settings > Plugins while it runs); list, test and verify work either way."),
    ("ext list", "usage: anix --cli ext list [--json]", "Lists installed extensions with their version, language and on/off state."),
    ("ext on", "usage: anix --cli ext on <id>", "Switches one extension on."),
    ("ext off", "usage: anix --cli ext off <id>", "Switches one extension off."),
    ("ext refresh", "usage: anix --cli ext refresh [--json]", "Fetches every extension list again and installs new versions."),
    ("ext add", "usage: anix --cli ext add <link> [--json]", "Adds an extension list by link, with the same checks as Settings > Plugins.\nA file:// link is accepted only with ANIX_DEV_PLUGIN_REPOS=1."),
    ("ext remove", "usage: anix --cli ext remove <link|id> [--json]", "Removes an extension list by its link, or the list an installed extension came from by its id."),
    ("ext test", "usage: anix --cli ext test [<id>] [--json]", "Runs the Settings > Plugins test search through every enabled extension, or one, two at a time.\nExit 0 when at least one works, 1 when none does, 2 for an unknown id, 5 when none is enabled."),
    ("ext verify", "usage: anix --cli ext verify <id>", "Asks Anix (started when it is not running) to open the \"Verify to continue\" window of the extension's site,\nthrough the link anix://verify/<id>. The check always happens in that window.\nThe command line cannot fetch from a verified site: play those titles in Anix."),
    ("schedule", "usage: anix --cli schedule [--today|--week] [--json]", "What airs for the titles you have the bell on for and your Watching list (default: the next 7 days).\nTimes marked \"estimated\" come from a catalogue that has no exact time."),
    ("bell", "usage: anix --cli bell <title> on|off [--first] [--json]\n       anix --cli bell --id <anilist id> on|off", "Switches the \"notify me\" bell of one title.\nA running Anix picks the change up at its next refresh (within 30 minutes).\n  --id <n>   the AniList id instead of a title\n  --first    take the first search result without asking"),
    ("completions", "usage: anix --cli completions <fish|bash|zsh>", "Prints a completion script: commands, options, extension ids and the titles in your history.\n  fish:  anix --cli completions fish > ~/.config/fish/completions/anix.fish\n  bash:  source <(anix --cli completions bash)\n  zsh:   anix --cli completions zsh > ~/.zfunc/_anix   (with ~/.zfunc in fpath)"),
    ("dev", "usage: anix --cli dev <profile|doctor|paths|log|settings|db|selftest|seed|app|bundle|ext|catalogue|schedule|notify-test> [args]", "\
  profile new|rm <dir>   make or delete a scratch profile
  doctor [--net]         versions, build kind, paths, tools, extensions, other anix processes
  paths                  data, config, cache, log and plugin folders
  log [-f] [--level L] [--lines N]
                         the log file
  settings               settings.json without logins
  db info|check|dump     read-only database inspection
  selftest [--net]       offline self-check in a fresh temporary profile
  seed <kind>            sample data in a scratch profile
  app start|go|eval|invoke|shot|stop   drive the real app in a scratch profile
  bundle <file>          redacted report for a bug report
  ext list|test|health|repo   exercise extensions (the plugin_run example, inside the app)
  catalogue search       which catalogue answers, timings, breaker state (--down simulates outages)
  schedule [--dry-run]   what the release checker would announce now, without notifying
  notify-test            one sample notification
  (play a title without a player: anix --cli play <title> -e 1 --player print)
These commands only read, or write inside a scratch profile. Output is English only."),
    ("dev profile", "usage: anix --cli dev profile <new|rm> <dir>", "  new <dir>   make <dir> a scratch profile (writes a .anix-scratch marker)\n  rm <dir>    delete <dir>; refused unless it carries the marker"),
    ("dev profile new", "usage: anix --cli dev profile new <dir>", "Makes <dir> and a .anix-scratch marker inside it."),
    ("dev profile rm", "usage: anix --cli dev profile rm <dir>", "Deletes <dir> only when it carries the .anix-scratch marker."),
    ("dev doctor", "usage: anix --cli dev doctor [--net] [--json]", "Prints versions, build kind, folders, tools and extensions. Never prints logins.\n  --net   also check that the catalogue sources answer"),
    ("dev paths", "usage: anix --cli dev paths [--json]", "Prints the data, config, cache, log and plugin folders."),
    ("dev log", "usage: anix --cli dev log [-f] [--level error|warn|info|debug|trace] [--lines N]", "Shows the last N lines (default 50) of the log file.\n  -f   keep following the file"),
    ("dev settings", "usage: anix --cli dev settings [--json]", "Prints settings.json with the account logins removed."),
    ("dev db", "usage: anix --cli dev db <info|check|dump> [args]", "  info                     path, size, tables and row counts\n  check                    integrity check\n  dump <table> [--limit N] rows as JSON (default 50)\nThe database is opened read-only."),
    ("dev db info", "usage: anix --cli dev db info [--json]", "Path, size, tables and row counts, read-only."),
    ("dev db check", "usage: anix --cli dev db check [--json]", "Runs SQLite's integrity check, read-only."),
    ("dev db dump", "usage: anix --cli dev db dump <table> [--limit N] [--json]", "Rows of one table as JSON, read-only (default limit 50)."),
    ("dev selftest", "usage: anix --cli dev selftest [--net] [--json]", "Offline checks in a fresh temporary profile: database (and an old-layout one), settings, stream proxy,\nextension runtime, saved catalogue answer, player command, libmpv, leftovers.\nOne line per check; exit 0 when all pass, else 1.\n  --net   also check that the catalogue sources answer"),
    ("dev seed", "usage: anix --cli dev seed <history|watchlist|notices|bookmarks|downloads|library|crash-1|crash-2|rollback|all>", "Writes sample data into the active scratch profile, through the app's own database code. Refused unless the\nprofile (--profile <dir>) carries the .anix-scratch marker. No network. Running it twice adds nothing.\n  crash-1 / crash-2   leave a session marker that makes the next start a safe-mode (or no-compositing) start\n  rollback            an update record and a fake backup, so Settings offers \"go back\""),
    ("dev app", "usage: anix --cli dev app <start|go|eval|invoke|shot|stop> [args]", "\
  start [--port 4455] [--web-player] [--build <binary>]   start WebKitWebDriver and Anix in the scratch profile
  go <route> [--wait S]    open a route (default wait 2 s)
  eval '<js>'              run JavaScript in the page; `return` a value to see it
  invoke <command> ['<json>']   call a Tauri command with the given arguments
  shot <file.png>          screenshot of the page only; the embedded mpv plane is not in it (use grim)
  stop                     stop the processes recorded in <profile>/dev-app.json, and only those
Needs --profile <scratch dir> and a display. One app per profile.\nIf calls fail with 'invalid session id' the app restarted itself (the player check went unanswered, or a\nsetting needs a restart): run `dev app stop`, then `dev app start`. --web-player avoids the player check."),
    ("dev app start", "usage: anix --cli dev app start [--port 4455] [--web-player] [--build <binary>]", "Starts /usr/bin/WebKitWebDriver (or the one on PATH) and Anix inside the scratch profile with\nTAURI_WEBVIEW_AUTOMATION=true and ANIX_DEV_PLUGIN_REPOS=1, and writes <profile>/dev-app.json.\nRefused while that file names a running process.\nWithout --build, $APPIMAGE (if set) or this program is started. --web-player skips the player check, which\nrestarts the app by itself when left unanswered (the session is then gone: stop and start again)."),
    ("dev app go", "usage: anix --cli dev app go <route> [--wait S]", "Opens an in-app route such as /settings, then waits S seconds (default 2)."),
    ("dev app eval", "usage: anix --cli dev app eval '<js>'", "Runs the script in the page and prints its result. Use `return` to give a value; `await` works."),
    ("dev app invoke", "usage: anix --cli dev app invoke <command> ['<json>']", "Calls a Tauri command through window.__TAURI_INTERNALS__.invoke and prints the answer (default arguments: {})."),
    ("dev app shot", "usage: anix --cli dev app shot <file.png>", "Saves a screenshot of the page. The embedded mpv plane is not part of it; use grim for that."),
    ("dev app player", "usage: anix --cli dev app player [state|play|pause|seek <seconds>]", "Reads or drives the playing episode on the web player and on embedded mpv alike (default: state).\nstate prints engine, time, duration, paused and the route; seek takes seconds from the start.\nPrints an error when no episode is playing.\nOn embedded mpv, play, pause and seek apply at once in the page, so the printed state is what was asked for until\nmpv reports back. seek is clamped to the duration; a time report already on its way from mpv can briefly show the previous position.\nroute is the tab's route; with the corner player it can differ from the episode playing."),
    ("dev app stop", "usage: anix --cli dev app stop", "Deletes the WebDriver session and stops only the processes in <profile>/dev-app.json.\nLists any other anix, WebKitWebDriver or mpv process that descends from them (never stops those)."),
    ("dev bundle", "usage: anix --cli dev bundle <file>", "Writes the doctor report, versions, folders and the last 500 log lines, redacted, as one gzip file of JSON\nfor a bug report. Refuses to overwrite a file. Look inside before sharing it."),
    ("dev ext", "usage: anix --cli dev ext <list|test|health|repo> [args]", "  list                      installed extensions\n  test <id|manifest> \"<title>\" <episode> [--dub] [--allow-local]\n                            the app's play path through one extension, streams verified (an installed id needs a scratch profile)\n  health [--jobs N]         the test search through every enabled extension (default 2 at once)\n  repo <link>               install a list into a scratch folder and print what it holds\nA file:// list needs ANIX_DEV_PLUGIN_REPOS=1. For the player command line see: anix --cli play ... --player print"),
    ("dev ext list", "usage: anix --cli dev ext list [--json]", "Installed extensions of the active profile: id, name, version, state."),
    ("dev ext test", "usage: anix --cli dev ext test <id|manifest.json> \"<title>\" <episode> [--dub] [--anilist <id>] [--year <n>] [--episodes <n>] [--alt <title>]... [--allow-local] [--json]", "Same as examples/plugin_run play. An id names an installed, enabled extension; a path names a manifest or payload file.\nPrints the sources as JSON; \"verified: ...\" on stderr means a stream answered.\n  --anilist <id>  AniList id put into media.id (default 0), for extensions that look titles up by id\n  --year <n>, --episodes <n>, --alt <title>  year, episode count and other known titles (--alt may repeat)\n  --allow-local   let a manifest's fetch reach localhost and private addresses (not for installed ids)"),
    ("dev ext run", "usage: anix --cli dev ext run <manifest.json|payload.js|payload.ts> <command> [args...] [options]", "The plugin_run example inside the app: raw plugin calls and the app's own path, printed as JSON.\ncommands: settings | search <title> | episodes <id> | server <episode json> [server] | list <title> | play <title> <episode> | repo <link>\noptions: --dub --year <n> --episodes <n> --anilist <id> --alt <title> --media <json> --payload <file> --timeout <s> --allow-local --quiet\nA manifest path needs no profile; the plugin's console goes to stderr."),
    ("dev ext health", "usage: anix --cli dev ext health [--jobs N] [--json]", "The test search, like Settings > Plugins > Test, through every enabled extension, N at once (default 2); one line each:\nworking, nothing, verify or error. Exit 0 when none failed, 1 when one did, 5 when none is enabled.\nFor a verified play use dev ext test. Needs a scratch profile (--profile <dir> made by dev profile new)."),
    ("dev ext repo", "usage: anix --cli dev ext repo <link>", "Installs an extension list into a scratch folder the way Settings does and prints what it holds.\nA file:// link needs ANIX_DEV_PLUGIN_REPOS=1."),
    ("dev catalogue", "usage: anix --cli dev catalogue search \"<query>\" [--source <name>] [--down <a,b>]", "  search   ask the catalogues in order; says which one answered, how long it took and which are paused"),
    ("dev catalogue search", "usage: anix --cli dev catalogue search \"<query>\" [--source anilist|mal|kitsu|shikimori|comick|jikan|imdb] [--down <a,b>] [--json]", "Searches like the app does. Reports the catalogue that answered, the time and each catalogue's breaker state.\n  --source <name>   ask only that catalogue (the others are treated as down)\n  --down <a,b>      treat these catalogues as down, for this command only (also in release builds)"),
    ("dev schedule", "usage: anix --cli dev schedule [--dry-run] [--json]", "What the release checker would announce now: notifications, silent records and source checks.\nAlways read-only: nothing is shown and nothing is marked notified, with or without --dry-run."),
    ("dev notify-test", "usage: anix --cli dev notify-test", "Shows one sample notification (the first bell's title, else a test line) and records nothing."),
];

const WATCH_WORDS: &[&str] = &["play", "continue", "history", "watching", "ne", "new", "d", "download", "downloads", "mark"];
/// The history list's length when `--limit` is not given.
const DEFAULT_HISTORY_LIMIT: usize = 20;
const LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];

#[derive(Debug, Clone, PartialEq)]
pub enum Db {
    Info,
    Check,
    Dump { table: String, limit: usize },
}

/// What `dev ext test` tells the extension about the title: media.id, year, episode count, other names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lookup {
    pub year: Option<i32>,
    pub episodes: Option<i32>,
    pub anilist: i64,
    pub alt: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dev {
    ProfileNew(PathBuf),
    ProfileRm(PathBuf),
    Doctor { net: bool },
    Paths,
    Log { follow: bool, level: Option<String>, lines: usize },
    Settings,
    Db(Db),
    Selftest { net: bool },
    Seed(SeedKind),
    App(AppCmd),
    Bundle(PathBuf),
    ExtList,
    ExtTest { target: String, title: String, episode: f64, dub: bool, allow_local: bool, lookup: Lookup },
    /// The words after `dev ext run`, as `plugin_run` takes them.
    ExtRun(Vec<String>),
    ExtHealth { jobs: usize },
    ExtRepo(String),
    CatalogueSearch { query: String, source: Option<crate::catalogue::Source>, down: Vec<crate::catalogue::Source> },
    Schedule { dry_run: bool },
    NotifyTest,
}

/// What `dev seed` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedKind {
    History,
    Watchlist,
    Notices,
    Bookmarks,
    Downloads,
    Library,
    Crash1,
    Crash2,
    Rollback,
    All,
}

/// `dev app <subcommand>`: drive the real app through WebKitWebDriver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppCmd {
    Start { port: u16, web_player: bool, build: Option<PathBuf> },
    Go { route: String, wait: u64 },
    Eval(String),
    Invoke { command: String, args: String },
    Shot(PathBuf),
    Player(PlayerOp),
    Stop,
}

/// What `dev app player` does to the playing episode, on either engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerOp {
    State,
    Play,
    Pause,
    /// To this many milliseconds from the start.
    Seek(u64),
}

const SEED_WORDS: &[(&str, SeedKind)] = &[
    ("history", SeedKind::History),
    ("watchlist", SeedKind::Watchlist),
    ("notices", SeedKind::Notices),
    ("bookmarks", SeedKind::Bookmarks),
    ("downloads", SeedKind::Downloads),
    ("library", SeedKind::Library),
    ("crash-1", SeedKind::Crash1),
    ("crash-2", SeedKind::Crash2),
    ("rollback", SeedKind::Rollback),
    ("all", SeedKind::All),
];

/// Which player starts the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerChoice {
    Mpv,
    Vlc,
    /// Print the command line instead of starting anything.
    Print,
}

/// What to answer "mark the episode watched?" with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    Ask,
    Yes,
    No,
}

/// The options every watching command shares.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WatchOpts {
    pub dub: bool,
    pub player: Option<PlayerChoice>,
    pub ext: Option<String>,
    pub first: bool,
    pub mark: Mark,
    pub no_fzf: bool,
}

/// What `play` is asked to find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Query(String),
    Id(i64),
}

/// What `downloads` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadsCmd {
    List,
    /// The 1-based number in the list.
    Retry(usize),
    Cancel(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watch {
    /// New episodes of the titles with the bell on.
    New { opts: WatchOpts },
    Download { target: Target, episodes: Episodes, opts: WatchOpts },
    Downloads(DownloadsCmd),
    MarkEpisodes { target: Target, episodes: Episodes, watched: bool, opts: WatchOpts },
    /// The menu: search (asking when no title was given), pick, play.
    Interactive { query: Option<String>, opts: WatchOpts },
    Play { target: Target, episodes: Option<Episodes>, opts: WatchOpts },
    Continue { opts: WatchOpts },
    History { limit: usize },
    Watching,
}

/// `ext <subcommand>`: manage the installed extensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ext {
    List,
    On(String),
    Off(String),
    Refresh,
    Add(String),
    Remove(String),
    Test(Option<String>),
    Verify(String),
}

/// How far ahead `schedule` looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Today,
    Week,
}

/// `bell <title> on|off`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bell {
    pub target: Target,
    pub on: bool,
    pub first: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Fish,
    Bash,
    Zsh,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Help text to print (exit 0).
    Help(String),
    Version,
    Dev(Dev),
    Watch(Watch),
    Ext(Ext),
    Schedule(Range),
    Bell(Bell),
    Completions(Shell),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub json: bool,
    pub verbose: bool,
    pub profile: Option<PathBuf>,
    pub command: Command,
}

/// A usage error: what is wrong, and the usage line of the command it concerns.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageError {
    pub message: String,
    pub usage: String,
}

fn usage_line(path: &str) -> String {
    HELP.iter().find(|(p, _, _)| *p == path).map(|(_, u, _)| u.to_string()).unwrap_or_else(|| TOP.lines().next().unwrap_or_default().to_string())
}

fn help_text(path: &str) -> String {
    match HELP.iter().find(|(p, _, _)| *p == path) {
        Some((_, usage, body)) if matches!(path, "play" | "continue" | "ne") => format!("{}\n{}\n{}", usage, body, WATCH_OPTIONS),
        Some((_, usage, body)) => format!("{}\n{}", usage, body),
        None => TOP.to_string(),
    }
}

fn err(path: &str, message: impl Into<String>) -> UsageError {
    UsageError { message: message.into(), usage: usage_line(path) }
}

/// The arguments of one command, after the global flags are taken out.
struct Rest {
    items: Vec<String>,
}

impl Rest {
    fn flag(&mut self, names: &[&str]) -> bool {
        let before = self.items.len();
        self.items.retain(|a| !names.contains(&a.as_str()));
        self.items.len() != before
    }

    fn value(&mut self, path: &str, name: &str) -> Result<Option<String>, UsageError> {
        let joined = format!("{}=", name);
        if let Some(index) = self.items.iter().position(|a| a.starts_with(&joined) && name.starts_with("--")) {
            return Ok(Some(self.items.remove(index)[joined.len()..].to_string()));
        }
        let Some(index) = self.items.iter().position(|a| a == name) else { return Ok(None) };
        if index + 1 >= self.items.len() {
            return Err(err(path, format!("{} needs a value", name)));
        }
        let value = self.items.remove(index + 1);
        self.items.remove(index);
        Ok(Some(value))
    }

    fn number(&mut self, path: &str, name: &str, default: usize) -> Result<usize, UsageError> {
        match self.value(path, name)? {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| err(path, format!("{} needs a whole number, not '{}'", name, v))),
        }
    }

    /// The words left, joined, as one title; no option may remain. `None` when there are none.
    fn title(self, path: &str) -> Result<Option<String>, UsageError> {
        if let Some(opt) = self.items.iter().find(|a| a.starts_with('-') && a.len() > 1) {
            return Err(err(path, format!("unknown option {}", opt)));
        }
        let title = self.items.join(" ");
        Ok(Some(title.trim().to_string()).filter(|t| !t.is_empty()))
    }

    /// Everything left must be at most `max` positional words.
    fn at_most(self, path: &str, max: usize) -> Result<Vec<String>, UsageError> {
        if let Some(opt) = self.items.iter().find(|a| a.starts_with('-') && a.len() > 1) {
            return Err(err(path, format!("unknown option {}", opt)));
        }
        if self.items.len() > max {
            return Err(err(path, format!("expected at most {} argument(s), got {}", max, self.items.len())));
        }
        Ok(self.items)
    }

    /// Everything left must be exactly `count` positional words.
    fn positionals(self, path: &str, count: usize) -> Result<Vec<String>, UsageError> {
        if let Some(opt) = self.items.iter().find(|a| a.starts_with('-') && a.len() > 1) {
            return Err(err(path, format!("unknown option {}", opt)));
        }
        if self.items.len() != count {
            return Err(err(path, format!("expected {} argument(s), got {}", count, self.items.len())));
        }
        Ok(self.items)
    }
}

/// Seconds from the start, as milliseconds: finite, 0 or more, under 1e9.
fn parse_seek_seconds(path: &str, secs: &str) -> Result<u64, UsageError> {
    secs.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.0 && *n < 1e9)
        .map(|n| (n * 1000.0).round() as u64)
        .ok_or_else(|| err(path, format!("seek needs seconds from the start (0 or more), not '{}'", secs)))
}

/// Parses the arguments after `--cli`.
pub fn parse(args: &[String]) -> Result<Parsed, UsageError> {
    let (mut json, mut verbose, mut profile, mut help, mut version) = (false, false, None, false, false);
    let mut rest = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => json = true,
            "-v" | "--verbose" => verbose = true,
            "-h" | "--help" => help = true,
            "-V" | "--version" => version = true,
            "--profile" => match iter.next() {
                Some(dir) => profile = Some(PathBuf::from(dir)),
                None => return Err(err("", "--profile needs a folder")),
            },
            other => match other.strip_prefix("--profile=") {
                Some(dir) => profile = Some(PathBuf::from(dir)),
                None => rest.push(arg.clone()),
            },
        }
    }
    let command = if version && !help {
        Command::Version
    } else {
        command(rest, help)?
    };
    Ok(Parsed { json, verbose, profile, command })
}

fn command(rest: Vec<String>, help: bool) -> Result<Command, UsageError> {
    let Some(first) = rest.first().cloned() else {
        // Bare `--help` is the overview; bare `--cli` is the menu.
        return Ok(if help { Command::Help(help_text("")) } else { Command::Watch(Watch::Interactive { query: None, opts: WatchOpts::default() }) });
    };
    // `help` and `help <command>` are the same as `--help` and `<command> --help`.
    if first == "help" {
        return command(rest[1..].to_vec(), true);
    }
    if first == "dev" {
        return dev(rest[1..].to_vec(), help);
    }
    if let Some(parsed) = extras(&first, rest[1..].to_vec(), help) {
        return parsed;
    }
    if WATCH_WORDS.contains(&first.as_str()) {
        if help {
            let alias = match first.as_str() {
                "new" => "ne",
                "download" => "d",
                other => other,
            };
            return Ok(Command::Help(help_text(alias)));
        }
        return watch(&first, rest[1..].to_vec()).map(Command::Watch);
    }
    if help {
        return Ok(Command::Help(help_text("")));
    }
    watch("", rest).map(Command::Watch)
}

/// The options shared by the watching commands, taken out of `rest`.
fn watch_opts(rest: &mut Rest, path: &str) -> Result<WatchOpts, UsageError> {
    let player = match rest.value(path, "--player")?.as_deref() {
        None => None,
        Some("mpv") => Some(PlayerChoice::Mpv),
        Some("vlc") => Some(PlayerChoice::Vlc),
        Some("print") => Some(PlayerChoice::Print),
        Some(other) => return Err(err(path, format!("--player is mpv, vlc or print, not '{}'", other))),
    };
    let (yes, no) = (rest.flag(&["--yes", "-y"]), rest.flag(&["--no"]));
    if yes && no {
        return Err(err(path, "--yes and --no cannot be used together"));
    }
    Ok(WatchOpts {
        dub: rest.flag(&["--dub"]),
        player,
        ext: rest.value(path, "--ext")?,
        first: rest.flag(&["--first"]),
        mark: if yes { Mark::Yes } else if no { Mark::No } else { Mark::Ask },
        no_fzf: rest.flag(&["--no-fzf"]),
    })
}

/// `play`, `continue`, `history`, `watching`, or (`path` empty) a title to search for.
fn watch(path: &str, items: Vec<String>) -> Result<Watch, UsageError> {
    let mut rest = Rest { items };
    match path {
        "history" => {
            let limit = rest.number(path, "--limit", DEFAULT_HISTORY_LIMIT)?;
            rest.positionals(path, 0)?;
            Ok(Watch::History { limit })
        }
        "watching" => {
            rest.positionals(path, 0)?;
            Ok(Watch::Watching)
        }
        "ne" | "new" => {
            let opts = watch_opts(&mut rest, "ne")?;
            rest.positionals("ne", 0)?;
            Ok(Watch::New { opts })
        }
        "d" | "download" => {
            let opts = watch_opts(&mut rest, "d")?;
            let (target, episodes, _) = title_and_episodes(&mut rest, "d", false)?;
            Ok(Watch::Download { target, episodes, opts })
        }
        "downloads" => downloads_command(rest),
        "mark" => {
            let opts = watch_opts(&mut rest, path)?;
            let (target, episodes, watched) = title_and_episodes(&mut rest, path, true)?;
            Ok(Watch::MarkEpisodes { target, episodes, watched, opts })
        }
        "continue" => {
            let opts = watch_opts(&mut rest, path)?;
            rest.positionals(path, 0)?;
            Ok(Watch::Continue { opts })
        }
        "play" => {
            let opts = watch_opts(&mut rest, path)?;
            let id = match rest.value(path, "--id")? {
                None => None,
                Some(v) => Some(v.parse::<i64>().map_err(|_| err(path, format!("--id needs a whole number, not '{}'", v)))?),
            };
            let episodes = match rest.value(path, "-e")?.or(rest.value(path, "--episodes")?) {
                None => None,
                Some(spec) => Some(episodes::parse(&spec).map_err(|m| err(path, m))?),
            };
            let target = match (id, rest.title(path)?) {
                (Some(_), Some(_)) => return Err(err(path, "give a title or --id, not both")),
                (Some(id), None) => Target::Id(id),
                (None, Some(title)) => Target::Query(title),
                (None, None) => return Err(err(path, "a title or --id is needed")),
            };
            Ok(Watch::Play { target, episodes, opts })
        }
        _ => {
            let opts = watch_opts(&mut rest, "")?;
            let query = rest.title("")?;
            Ok(Watch::Interactive { query, opts })
        }
    }
}

/// `-e <list>` (required) and a title or `--id`, for the commands that need both. With `state`
/// the last word must be `watched` or `unwatched`; the bool says which.
fn title_and_episodes(rest: &mut Rest, path: &str, state: bool) -> Result<(Target, Episodes, bool), UsageError> {
    let id = match rest.value(path, "--id")? {
        None => None,
        Some(v) => Some(v.parse::<i64>().map_err(|_| err(path, format!("--id needs a whole number, not '{}'", v)))?),
    };
    let episodes = match rest.value(path, "-e")?.or(rest.value(path, "--episodes")?) {
        None => return Err(err(path, "an episode list is needed: -e <list>")),
        Some(spec) => episodes::parse(&spec).map_err(|m| err(path, m))?,
    };
    let mut watched = false;
    if state {
        match rest.items.last().map(String::as_str) {
            Some("watched") => watched = true,
            Some("unwatched") => {}
            _ => return Err(err(path, "end with watched or unwatched")),
        }
        rest.items.pop();
    }
    let words = Rest { items: std::mem::take(&mut rest.items) };
    let target = match (id, words.title(path)?) {
        (Some(_), Some(_)) => return Err(err(path, "give a title or --id, not both")),
        (Some(id), None) => Target::Id(id),
        (None, Some(title)) => Target::Query(title),
        (None, None) => return Err(err(path, "a title or --id is needed")),
    };
    Ok((target, episodes, watched))
}

/// `downloads`, `downloads retry <n>`, `downloads cancel <n>`.
fn downloads_command(rest: Rest) -> Result<Watch, UsageError> {
    const PATH: &str = "downloads";
    let words = rest.at_most(PATH, 2)?;
    let number = |word: &String| -> Result<usize, UsageError> {
        word.parse::<usize>().ok().filter(|n| *n >= 1).ok_or_else(|| err(PATH, format!("'{}' is not a download number", word)))
    };
    match words.as_slice() {
        [] => Ok(Watch::Downloads(DownloadsCmd::List)),
        [action, n] if action == "retry" => Ok(Watch::Downloads(DownloadsCmd::Retry(number(n)?))),
        [action, n] if action == "cancel" => Ok(Watch::Downloads(DownloadsCmd::Cancel(number(n)?))),
        _ => Err(err(PATH, "use retry <n> or cancel <n>")),
    }
}

fn dev(rest: Vec<String>, help: bool) -> Result<Command, UsageError> {
    let mut words: Vec<&str> = Vec::new();
    for word in rest.iter().map(String::as_str) {
        if word.starts_with('-') {
            break;
        }
        words.push(word);
    }
    // The longest prefix of words that names a command level.
    let path = ["dev db dump", "dev db info", "dev db check", "dev profile new", "dev profile rm", "dev ext list", "dev ext test", "dev ext run", "dev ext health", "dev ext repo", "dev catalogue search"]
        .iter()
        .chain(["dev profile", "dev db", "dev doctor", "dev paths", "dev log", "dev settings", "dev selftest"].iter())
        .chain(["dev app start", "dev app go", "dev app eval", "dev app invoke", "dev app shot", "dev app player", "dev app stop"].iter())
        .chain(["dev app", "dev seed", "dev bundle"].iter())
        .chain(["dev ext", "dev catalogue", "dev schedule", "dev notify-test"].iter())
        .find(|p| {
            let all: Vec<&str> = p.split(' ').collect();
            let parts = &all[1..]; // split always yields at least one piece
            words.len() >= parts.len() && words[..parts.len()] == *parts
        })
        .copied();
    let Some(path) = path else {
        return match words.first() {
            None if help => Ok(Command::Help(help_text("dev"))),
            None => Err(err("dev", "a dev command is needed")),
            Some(_) if help => Ok(Command::Help(help_text("dev"))),
            Some(w) => Err(err("dev", format!("unknown dev command '{}'", w))),
        };
    };
    if help {
        return Ok(Command::Help(help_text(path)));
    }
    let depth = path.split(' ').count() - 1;
    let mut rest = Rest { items: rest[depth..].to_vec() };
    let dev = match path {
        "dev profile" => return Err(err(path, "new or rm is needed")),
        "dev db" => return Err(err(path, "info, check or dump is needed")),
        "dev ext" => return Err(err(path, "list, test, run, health or repo is needed")),
        "dev catalogue" => return Err(err(path, "search is needed")),
        "dev ext list" | "dev notify-test" => {
            rest.positionals(path, 0)?;
            if path == "dev ext list" { Dev::ExtList } else { Dev::NotifyTest }
        }
        "dev ext test" => dev_ext_test(rest, path)?,
        "dev ext run" => {
            // The words are plugin_run's own; its parser says what is wrong with them.
            crate::cli::dev::plugin_run::parse(&rest.items).map_err(|stop| match stop {
                crate::cli::dev::plugin_run::Stop::Usage(Some(reason)) | crate::cli::dev::plugin_run::Stop::Fail(reason) => err(path, reason),
                crate::cli::dev::plugin_run::Stop::Usage(None) => err(path, "a manifest or payload file and a command are needed"),
            })?;
            Dev::ExtRun(rest.items)
        }
        "dev ext health" => {
            let jobs = rest.number(path, "--jobs", 2)?;
            if jobs == 0 {
                return Err(err(path, "--jobs needs a number of at least 1"));
            }
            rest.positionals(path, 0)?;
            Dev::ExtHealth { jobs }
        }
        "dev ext repo" => Dev::ExtRepo(rest.positionals(path, 1)?.remove(0)),
        "dev catalogue search" => dev_catalogue_search(rest, path)?,
        "dev schedule" => {
            let dry_run = rest.flag(&["--dry-run"]);
            rest.positionals(path, 0)?;
            Dev::Schedule { dry_run }
        }
        "dev profile new" => Dev::ProfileNew(PathBuf::from(rest.positionals(path, 1)?.remove(0))),
        "dev profile rm" => Dev::ProfileRm(PathBuf::from(rest.positionals(path, 1)?.remove(0))),
        "dev doctor" => {
            let net = rest.flag(&["--net"]);
            rest.positionals(path, 0)?;
            Dev::Doctor { net }
        }
        "dev paths" => {
            rest.positionals(path, 0)?;
            Dev::Paths
        }
        "dev settings" => {
            rest.positionals(path, 0)?;
            Dev::Settings
        }
        "dev selftest" => {
            let net = rest.flag(&["--net"]);
            rest.positionals(path, 0)?;
            Dev::Selftest { net }
        }
        "dev seed" => {
            let word = rest.positionals(path, 1)?.remove(0);
            match SEED_WORDS.iter().find(|(name, _)| *name == word) {
                Some((_, kind)) => Dev::Seed(*kind),
                None => return Err(err(path, format!("unknown kind '{}'", word))),
            }
        }
        "dev bundle" => Dev::Bundle(PathBuf::from(rest.positionals(path, 1)?.remove(0))),
        "dev app" => return Err(err(path, "start, go, eval, invoke, shot, player or stop is needed")),
        "dev app start" => {
            let web_player = rest.flag(&["--web-player"]);
            let build = rest.value(path, "--build")?.map(PathBuf::from);
            let port = match rest.value(path, "--port")? {
                None => 4455,
                Some(v) => v.parse::<u16>().ok().filter(|p| *p >= 1024).ok_or_else(|| err(path, format!("--port needs a port from 1024 to 65535, not '{}'", v)))?,
            };
            rest.positionals(path, 0)?;
            Dev::App(AppCmd::Start { port, web_player, build })
        }
        "dev app go" => {
            let wait = rest.number(path, "--wait", 2)? as u64;
            Dev::App(AppCmd::Go { route: rest.positionals(path, 1)?.remove(0), wait })
        }
        "dev app eval" => Dev::App(AppCmd::Eval(rest.positionals(path, 1)?.remove(0))),
        "dev app invoke" => {
            let mut words = rest.at_most(path, 2)?;
            if words.is_empty() {
                return Err(err(path, "a command name is needed"));
            }
            let command = words.remove(0);
            Dev::App(AppCmd::Invoke { command, args: words.pop().unwrap_or_else(|| "{}".to_string()) })
        }
        "dev app shot" => Dev::App(AppCmd::Shot(PathBuf::from(rest.positionals(path, 1)?.remove(0)))),
        "dev app player" => {
            let mut words = rest.at_most(path, 2)?.into_iter();
            let op = match (words.next().as_deref(), words.next()) {
                (None | Some("state"), None) => PlayerOp::State,
                (Some("play"), None) => PlayerOp::Play,
                (Some("pause"), None) => PlayerOp::Pause,
                (Some("seek"), Some(secs)) => PlayerOp::Seek(parse_seek_seconds(path, &secs)?),
                _ => return Err(err(path, "state, play, pause or seek <seconds> is needed")),
            };
            Dev::App(AppCmd::Player(op))
        }
        "dev app stop" => {
            rest.positionals(path, 0)?;
            Dev::App(AppCmd::Stop)
        }
        "dev log" => {
            let follow = rest.flag(&["-f", "--follow"]);
            let level = rest.value(path, "--level")?;
            if let Some(level) = level.as_deref().filter(|l| !LEVELS.contains(l)) {
                return Err(err(path, format!("--level is one of {}, not '{}'", LEVELS.join(", "), level)));
            }
            let lines = rest.number(path, "--lines", 50)?;
            rest.positionals(path, 0)?;
            Dev::Log { follow, level, lines }
        }
        "dev db info" => {
            rest.positionals(path, 0)?;
            Dev::Db(Db::Info)
        }
        "dev db check" => {
            rest.positionals(path, 0)?;
            Dev::Db(Db::Check)
        }
        _ => {
            let limit = rest.number(path, "--limit", 50)?;
            Dev::Db(Db::Dump { table: rest.positionals(path, 1)?.remove(0), limit })
        }
    };
    Ok(Command::Dev(dev))
}

fn dev_ext_test(mut rest: Rest, path: &str) -> Result<Dev, UsageError> {
    let (dub, allow_local) = (rest.flag(&["--dub"]), rest.flag(&["--allow-local"]));
    let whole = |value: Option<String>, name: &str| -> Result<Option<i32>, UsageError> {
        value.map(|v| v.parse::<i32>().map_err(|_| err(path, format!("{} needs a whole number, not '{}'", name, v)))).transpose()
    };
    let year = whole(rest.value(path, "--year")?, "--year")?;
    let episodes = whole(rest.value(path, "--episodes")?, "--episodes")?;
    let anilist = match rest.value(path, "--anilist")? {
        None => 0,
        Some(v) => v.parse::<i64>().map_err(|_| err(path, format!("--anilist needs a whole number, not '{}'", v)))?,
    };
    let mut alt = Vec::new();
    while let Some(name) = rest.value(path, "--alt")? {
        alt.push(name);
    }
    let mut words = rest.positionals(path, 3)?.into_iter();
    let (target, title, number) = (words.next().unwrap_or_default(), words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let episode = number.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).ok_or_else(|| err(path, format!("'{}' is not an episode number", number)))?;
    Ok(Dev::ExtTest { target, title, episode, dub, allow_local, lookup: Lookup { year, episodes, anilist, alt } })
}

fn dev_catalogue_search(mut rest: Rest, path: &str) -> Result<Dev, UsageError> {
    use crate::catalogue::Source;
    let name = |word: &str, option: &str| Source::parse(word).ok_or_else(|| err(path, format!("{} does not know '{}'", option, word)));
    let source = rest.value(path, "--source")?.map(|w| name(&w, "--source")).transpose()?;
    let down = match rest.value(path, "--down")? {
        Some(list) => list.split(',').map(|w| name(w, "--down")).collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    if source.is_some() && !down.is_empty() {
        return Err(err(path, "--source and --down cannot be used together"));
    }
    let query = rest.title(path)?.ok_or_else(|| err(path, "a search text is needed"))?;
    Ok(Dev::CatalogueSearch { query, source, down })
}

const EXT_WORDS: &[&str] = &["list", "on", "off", "refresh", "add", "remove", "test", "verify"];

/// `ext`, `schedule`, `bell` and `completions`; `None` for any other first word.
fn extras(first: &str, rest: Vec<String>, help: bool) -> Option<Result<Command, UsageError>> {
    let parsed = match first {
        "ext" => ext(rest, help),
        "schedule" | "bell" | "completions" if help => Ok(Command::Help(help_text(first))),
        "schedule" => schedule(rest),
        "bell" => bell(rest),
        "completions" => completions(rest),
        _ => return None,
    };
    Some(parsed)
}

fn ext(rest: Vec<String>, help: bool) -> Result<Command, UsageError> {
    let Some(sub) = rest.first().map(String::as_str).filter(|w| !w.starts_with('-')) else {
        return if help { Ok(Command::Help(help_text("ext"))) } else { Err(err("ext", "an ext command is needed")) };
    };
    if !EXT_WORDS.contains(&sub) {
        return if help { Ok(Command::Help(help_text("ext"))) } else { Err(err("ext", format!("unknown ext command '{}'", sub))) };
    }
    let path = format!("ext {}", sub);
    if help {
        return Ok(Command::Help(help_text(&path)));
    }
    let rest = Rest { items: rest[1..].to_vec() };
    let one = |rest: Rest| rest.positionals(&path, 1).map(|mut words| words.remove(0));
    let ext = match sub {
        "list" => {
            rest.positionals(&path, 0)?;
            Ext::List
        }
        "refresh" => {
            rest.positionals(&path, 0)?;
            Ext::Refresh
        }
        "on" => Ext::On(one(rest)?),
        "off" => Ext::Off(one(rest)?),
        "add" => Ext::Add(one(rest)?),
        "remove" => Ext::Remove(one(rest)?),
        "verify" => Ext::Verify(one(rest)?),
        _ => Ext::Test(rest.at_most(&path, 1)?.pop()),
    };
    Ok(Command::Ext(ext))
}

fn schedule(items: Vec<String>) -> Result<Command, UsageError> {
    let mut rest = Rest { items };
    let (today, week) = (rest.flag(&["--today"]), rest.flag(&["--week"]));
    if today && week {
        return Err(err("schedule", "--today and --week cannot be used together"));
    }
    rest.positionals("schedule", 0)?;
    Ok(Command::Schedule(if today { Range::Today } else { Range::Week }))
}

fn bell(items: Vec<String>) -> Result<Command, UsageError> {
    let mut rest = Rest { items };
    let first = rest.flag(&["--first"]);
    let id = match rest.value("bell", "--id")? {
        None => None,
        Some(v) => Some(v.parse::<i64>().map_err(|_| err("bell", format!("--id needs a whole number, not '{}'", v)))?),
    };
    let on = match rest.items.pop().as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => return Err(err("bell", "the last word must be on or off")),
    };
    let target = match (id, rest.title("bell")?) {
        (Some(_), Some(_)) => return Err(err("bell", "give a title or --id, not both")),
        (Some(id), None) => Target::Id(id),
        (None, Some(title)) => Target::Query(title),
        (None, None) => return Err(err("bell", "a title or --id is needed")),
    };
    Ok(Command::Bell(Bell { target, on, first }))
}

fn completions(items: Vec<String>) -> Result<Command, UsageError> {
    let word = Rest { items }.positionals("completions", 1)?.remove(0);
    let shell = match word.as_str() {
        "fish" => Shell::Fish,
        "bash" => Shell::Bash,
        "zsh" => Shell::Zsh,
        other => return Err(err("completions", format!("the shell is fish, bash or zsh, not '{}'", other))),
    };
    Ok(Command::Completions(shell))
}

/// The top-level command words listed in `TOP` (what `completions` must all know).
pub fn top_commands() -> Vec<String> {
    TOP.lines()
        .skip_while(|l| *l != "commands:")
        .take_while(|l| *l == "commands:" || l.starts_with("  "))
        .filter(|l| *l != "commands:")
        .filter_map(|l| l.split_whitespace().next())
        .filter(|w| !w.starts_with('<'))
        .map(String::from)
        .collect()
}
