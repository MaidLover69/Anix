//! `dev app`: start the real app under WebKitWebDriver in a scratch profile and drive it over
//! the WebDriver HTTP protocol. Only the processes written to `<profile>/dev-app.json` are ever
//! signalled, and never by name.

use super::fail;
use super::seed::scratch_profile;
use crate::cli::args::{AppCmd, PlayerOp};
use crate::cli::out::{Out, EXIT_OK};
use base64::Engine as _;
use serde_json::{json, Value};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RECORD_FILE: &str = "dev-app.json";
const DRIVER_LOG: &str = "dev-app-driver.log";
const DRIVER_READY: Duration = Duration::from_secs(10);
const SESSION_START: Duration = Duration::from_secs(90);
const CALL_TIMEOUT: Duration = Duration::from_secs(130);
const STOP_GRACE: Duration = Duration::from_secs(5);
/// What `stop` lists when it descends from the recorded processes.
const LISTED: [&str; 3] = ["anix", "WebKitWebDriver", "mpv"];

/// What `start` leaves behind: the one record of what this profile's app run consists of.
#[derive(Debug, Clone, PartialEq)]
struct Record {
    driver_pid: Option<u32>,
    driver_start: Option<String>,
    app_pid: Option<u32>,
    app_start: Option<String>,
    binary: Option<PathBuf>,
    port: u16,
    session: String,
}

impl Record {
    fn read(dir: &Path) -> Result<Option<Record>, String> {
        let path = dir.join(RECORD_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {}", path.display(), e)),
        };
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))?;
        let pid = |name: &str| v[name].as_u64().and_then(|p| u32::try_from(p).ok()).filter(|p| (1..=i32::MAX as u32).contains(p));
        let text = |name: &str| v[name].as_str().map(str::to_string);
        Ok(Some(Record {
            driver_pid: pid("driver_pid"),
            driver_start: text("driver_start"),
            app_pid: pid("app_pid"),
            app_start: text("app_start"),
            binary: text("binary").map(PathBuf::from),
            port: v["port"].as_u64().unwrap_or(0) as u16,
            session: text("session").unwrap_or_default(),
        }))
    }

    fn write(&self, dir: &Path) -> Result<(), String> {
        let value = json!({
            "driver_pid": self.driver_pid, "driver_start": self.driver_start,
            "app_pid": self.app_pid, "app_start": self.app_start, "binary": self.binary,
            "port": self.port, "session": self.session,
        });
        std::fs::write(dir.join(RECORD_FILE), value.to_string()).map_err(|e| format!("{}: {}", RECORD_FILE, e))
    }

    /// The recorded processes that still run (a reused pid does not count).
    fn live(&self) -> Vec<u32> {
        [(self.app_pid, &self.app_start), (self.driver_pid, &self.driver_start)]
            .into_iter()
            .filter_map(|(pid, start)| pid.filter(|p| is_recorded_process(*p, start.as_deref())))
            .collect()
    }
}

/// The `/proc/<pid>/stat` fields after the command name: state first.
fn stat_fields(pid: u32) -> Option<Vec<String>> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    Some(stat[stat.rfind(')')? + 1..].split_whitespace().map(str::to_string).collect())
}

/// Start time in clock ticks since boot: tells a process from a later one with the same pid.
fn start_time(pid: u32) -> Option<String> {
    stat_fields(pid)?.get(19).cloned()
}

fn comm(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{}/comm", pid)).ok().map(|c| c.trim().to_string())
}

/// Running (not a zombie) and, when a start time was recorded, the same process.
fn is_same_process(pid: u32, recorded_start: Option<&str>) -> bool {
    let Some(fields) = stat_fields(pid) else { return false };
    fields.first().is_some_and(|state| state != "Z") && recorded_start.is_none_or(|start| fields.get(19).map(String::as_str) == Some(start))
}

/// The recorded process itself: a start time was recorded and still matches. A record without
/// one (hand-written, or from a failed start) never lets a pid be signalled.
fn is_recorded_process(pid: u32, recorded_start: Option<&str>) -> bool {
    recorded_start.is_some() && is_same_process(pid, recorded_start)
}

fn parent_of(pid: u32) -> Option<u32> {
    stat_fields(pid)?.get(1)?.parse().ok()
}

/// Every running process of `names` that descends from one of `roots`.
fn descendants(roots: &[u32]) -> Vec<(u32, String)> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut found = Vec::new();
    for pid in entries.filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok()) {
        let (mut at, mut hops) = (parent_of(pid), 0);
        while let Some(parent) = at.filter(|p| *p > 1 && hops < 32) {
            if roots.contains(&parent) {
                if let Some(name) = comm(pid).filter(|n| LISTED.contains(&n.as_str())) {
                    found.push((pid, name));
                }
                break;
            }
            at = parent_of(parent);
            hops += 1;
        }
    }
    found
}

/// Processes whose parent is `pid`.
fn children_of(pid: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|child| parent_of(*child) == Some(pid))
        .collect()
}

/// App instances of this profile that are not in the record, such as the one an app that
/// restarted itself leaves: running the recorded binary with `--profile` set to exactly `dir`.
fn restarted_apps(dir: &Path, binary: Option<&Path>) -> Vec<u32> {
    let Some(binary) = binary else { return Vec::new() };
    let exe = binary.canonicalize().unwrap_or_else(|_| binary.to_path_buf());
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    let me = std::process::id();
    entries
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid != me)
        .filter(|pid| {
            let args: Vec<String> = std::fs::read(format!("/proc/{}/cmdline", pid))
                .map(|raw| raw.split(|b| *b == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect())
                .unwrap_or_default();
            // A command-line or background run of the same binary is not the app's window.
            if args.iter().any(|a| a == "--cli" || a == "--background") {
                return false;
            }
            let runs_binary = std::fs::read_link(format!("/proc/{}/exe", pid)).is_ok_and(|e| e == exe)
                || args.first().is_some_and(|a| Path::new(a) == binary);
            let dir = dir.to_string_lossy();
            let names_profile = args.windows(2).any(|w| w[0] == "--profile" && w[1] == dir) || args.iter().any(|a| a.strip_prefix("--profile=") == Some(&*dir));
            runs_binary && names_profile
        })
        .collect()
}

fn find_driver() -> Result<PathBuf, String> {
    let fixed = PathBuf::from("/usr/bin/WebKitWebDriver");
    if fixed.is_file() {
        return Ok(fixed);
    }
    std::env::var_os("PATH")
        .and_then(|path| std::env::split_paths(&path).map(|d| d.join("WebKitWebDriver")).find(|p| p.is_file()))
        .ok_or_else(|| "WebKitWebDriver is not installed (looked in /usr/bin and on PATH)".to_string())
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder().no_proxy().timeout(timeout).build().map_err(|e| e.to_string())
}

/// One WebDriver call. The answer's `value`; a WebDriver error becomes the message.
async fn call(port: u16, method: reqwest::Method, path: &str, body: Option<Value>, timeout: Duration) -> Result<Value, String> {
    let mut request = client(timeout)?.request(method, format!("http://127.0.0.1:{}{}", port, path));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await.map_err(|e| format!("the WebDriver on port {} did not answer: {}", port, e.without_url()))?;
    let answer: Value = response.json().await.map_err(|e| format!("the WebDriver answered with something unreadable: {}", e.without_url()))?;
    let value = answer.get("value").cloned().unwrap_or(Value::Null);
    match value.get("error").and_then(Value::as_str) {
        Some(kind) => Err(format!("{}: {}", kind, value["message"].as_str().unwrap_or(""))),
        None => Ok(value),
    }
}

pub async fn run(command: AppCmd, out: Out) -> i32 {
    let dir = match scratch_profile() {
        Ok(dir) => dir,
        Err(e) => return fail(&e),
    };
    let result = match command {
        AppCmd::Start { port, web_player, build } => start(&dir, port, web_player, build).await,
        AppCmd::Stop => stop(&dir).await,
        other => drive(&dir, other).await.map_err(|e| {
            if e.contains("invalid session id") {
                format!("{} (the app probably restarted itself, e.g. the player check went unanswered or a setting needs a restart; run `dev app stop` then `dev app start`; --web-player avoids the player check)", e)
            } else {
                e
            }
        }),
    };
    match result {
        Ok(value) => {
            out.emit(&value);
            EXIT_OK
        }
        Err(e) => fail(&e),
    }
}

async fn start(dir: &Path, port: u16, web_player: bool, build: Option<PathBuf>) -> Result<Value, String> {
    if let Some(record) = Record::read(dir)? {
        let live = record.live();
        if !live.is_empty() {
            return Err(format!("an app is already running in this profile (pids {:?}); run `dev app stop` first", live));
        }
        let _ = std::fs::remove_file(dir.join(RECORD_FILE));
    }
    let driver = find_driver()?;
    if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
        return Err(format!("something already answers on port {}; choose another with --port", port));
    }
    let binary = match build {
        Some(path) => std::path::absolute(path).map_err(|e| e.to_string())?,
        // An AppImage's own exe is a mount that vanishes when this command exits.
        None => match std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
            Some(appimage) => appimage,
            None => std::env::current_exe().map_err(|e| e.to_string())?,
        },
    };
    if !binary.is_file() {
        return Err(format!("{} is not a file", binary.display()));
    }
    let log = std::fs::File::create(dir.join(DRIVER_LOG)).map_err(|e| format!("{}: {}", DRIVER_LOG, e))?;
    let child = std::process::Command::new(&driver)
        .arg(format!("--port={}", port))
        .env("TAURI_WEBVIEW_AUTOMATION", "true")
        .env("ANIX_DEV_PLUGIN_REPOS", "1")
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .process_group(0)
        .spawn()
        .map_err(|e| format!("{}: {}", driver.display(), e))?;
    let driver_pid = child.id();
    let mut record = Record { driver_pid: Some(driver_pid), driver_start: start_time(driver_pid), app_pid: None, app_start: None, binary: Some(binary.clone()), port, session: String::new() };
    // Recorded before anything else can fail, so `stop` always finds what was started.
    record.write(dir)?;
    match open_session(dir, &binary, port, web_player, driver_pid).await {
        Ok((session, app)) => {
            record.session = session;
            record.app_pid = app;
            record.app_start = app.and_then(start_time);
            record.write(dir)?;
            Ok(json!({ "profile": dir, "port": port, "session": record.session, "driver_pid": driver_pid, "app_pid": app, "binary": binary }))
        }
        Err(e) => {
            let _ = stop(dir).await;
            Err(format!("{} (driver log: {})", e, dir.join(DRIVER_LOG).display()))
        }
    }
}

async fn open_session(dir: &Path, binary: &Path, port: u16, web_player: bool, driver_pid: u32) -> Result<(String, Option<u32>), String> {
    let began = Instant::now();
    while call(port, reqwest::Method::GET, "/status", None, Duration::from_secs(2)).await.is_err() {
        if began.elapsed() > DRIVER_READY || !is_same_process(driver_pid, None) {
            return Err("WebKitWebDriver did not start answering".to_string());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let mut args = vec!["--profile".to_string(), dir.to_string_lossy().into_owned()];
    if web_player {
        args.push("--web-player".to_string());
    }
    let capabilities = json!({ "capabilities": { "alwaysMatch": { "webkitgtk:browserOptions": { "binary": binary, "args": args } } } });
    let value = call(port, reqwest::Method::POST, "/session", Some(capabilities), SESSION_START).await?;
    let session = value["sessionId"].as_str().ok_or("the WebDriver gave no session id")?.to_string();
    // Scripts that wait for the app (invoke) may take a while.
    let _ = call(port, reqwest::Method::POST, &format!("/session/{}/timeouts", session), Some(json!({ "script": 120_000 })), Duration::from_secs(5)).await;
    let app = children_of(driver_pid).into_iter().next();
    Ok((session, app))
}

fn running(dir: &Path) -> Result<Record, String> {
    let hint = "no app is running in this profile; start one with `anix --cli --profile <dir> dev app start`";
    let record = Record::read(dir)?.ok_or(hint)?;
    if record.session.is_empty() || record.live().is_empty() {
        return Err(hint.to_string());
    }
    Ok(record)
}

/// WebKit reports parse errors as "Unexpected keyword 'return'", without the word SyntaxError.
fn is_parse_error(message: &str) -> bool {
    message.contains("SyntaxError") || message.contains("Unexpected")
}

/// The script's answer: `source` is tried as an expression first (`1+1`, `document.title`), then
/// as a function body. Promises are awaited; a thrown error comes back as the message.
async fn run_script(record: &Record, source: &str, args: &[Value]) -> Result<Value, String> {
    const WRAP: &str = "var a = Array.prototype.slice.call(arguments); var done = a.pop(); \
        Promise.resolve().then(function () { return (async function () { BODY }).apply(null, a); }) \
        .then(function (v) { done({ ok: v === undefined ? null : v }); }, function (e) { done({ err: String(e) }); });";
    let attempt = |body: String| async move {
        let script = WRAP.replace("BODY", &body);
        let path = format!("/session/{}/execute/async", record.session);
        call(record.port, reqwest::Method::POST, &path, Some(json!({ "script": script, "args": args })), CALL_TIMEOUT).await
    };
    // Only a script the page could not parse is run again as a body; a runtime error of a
    // script that did run (JSON.parse's SyntaxError, say) never runs it twice.
    let answer = match attempt(format!("return ({});", source)).await {
        Err(e) if is_parse_error(&e) => attempt(source.to_string()).await?,
        other => other?,
    };
    match answer.get("err").and_then(Value::as_str) {
        Some(message) => Err(message.to_string()),
        None => Ok(answer["ok"].clone()),
    }
}

async fn drive(dir: &Path, command: AppCmd) -> Result<Value, String> {
    let record = running(dir)?;
    match command {
        AppCmd::Go { route, wait } => {
            let hash = if route.starts_with('#') { route } else { format!("#/{}", route.trim_start_matches('/')) };
            let body = json!({ "script": "window.location.hash = arguments[0]; return window.location.hash;", "args": [hash] });
            let at = call(record.port, reqwest::Method::POST, &format!("/session/{}/execute/sync", record.session), Some(body), CALL_TIMEOUT).await?;
            tokio::time::sleep(Duration::from_secs(wait)).await;
            Ok(json!({ "route": at }))
        }
        AppCmd::Eval(source) => Ok(json!({ "result": run_script(&record, &source, &[]).await? })),
        AppCmd::Invoke { command, args } => {
            let parsed: Value = serde_json::from_str(&args).map_err(|e| format!("the arguments are not JSON: {}", e))?;
            let source = "window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])";
            Ok(json!({ "result": run_script(&record, source, &[json!(command), parsed]).await? }))
        }
        AppCmd::Shot(file) => {
            let value = call(record.port, reqwest::Method::GET, &format!("/session/{}/screenshot", record.session), None, CALL_TIMEOUT).await?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(value.as_str().ok_or("the WebDriver gave no image")?)
                .map_err(|e| format!("the screenshot is not valid base64: {}", e))?;
            let mut target = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => format!("{} already exists; choose another file (nothing was overwritten)", file.display()),
                _ => format!("{}: {}", file.display(), e),
            })?;
            std::io::Write::write_all(&mut target, &bytes).map_err(|e| format!("{}: {}", file.display(), e))?;
            Ok(json!({ "screenshot": file, "bytes": bytes.len(), "note": "the page only; the embedded mpv plane is not in it" }))
        }
        AppCmd::Player(op) => {
            let source = player_script(op);
            let state = run_script(&record, &source, &[]).await?;
            if state.is_null() {
                return Err("no episode is playing (open one with `dev app go /watch/<id>/<n>` and wait for it to start)".to_string());
            }
            Ok(state)
        }
        AppCmd::Start { .. } | AppCmd::Stop => unreachable!("handled by run"),
    }
}

/// The page script for `dev app player`. The player publishes `window.__anixMedia` (engine plus an
/// element-like handle: the `<video>` or the embedded mpv stand-in) only when the app was launched
/// with TAURI_WEBVIEW_AUTOMATION=true and a WebDriver session is live (`navigator.webdriver`), so one
/// path serves both engines. `null` when no player is mounted.
fn player_script(op: PlayerOp) -> String {
    let act = match op {
        PlayerOp::State => String::new(),
        PlayerOp::Play => "await m.play();".to_string(),
        PlayerOp::Pause => "m.pause();".to_string(),
        PlayerOp::Seek(ms) => format!("m.currentTime = {};", ms as f64 / 1000.0),
    };
    // A short pause, then the handle's state as the page holds it: embedded mpv applies play, pause and seek
    // optimistically, so this is the requested state until mpv's own report lands.
    format!(
        "var h = window.__anixMedia; if (!h) return null; var m = h.media; {act} \
         await new Promise(function (r) {{ setTimeout(r, 400); }}); \
         return {{ engine: h.engine, time: m.currentTime, duration: Number.isFinite(m.duration) ? m.duration : null, \
         paused: m.paused, route: window.location.hash }};"
    )
}

/// SIGTERM, a short wait, then SIGKILL, for one recorded process. True when it was running.
async fn terminate(pid: u32, start: Option<&str>) -> bool {
    if !is_recorded_process(pid, start) {
        return false;
    }
    let signal = |sig: i32| unsafe { libc::kill(pid as i32, sig) };
    signal(libc::SIGTERM);
    let began = Instant::now();
    while is_same_process(pid, start) && began.elapsed() < STOP_GRACE {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if is_same_process(pid, start) {
        signal(libc::SIGKILL);
    }
    true
}

async fn stop(dir: &Path) -> Result<Value, String> {
    let Some(record) = Record::read(dir)? else {
        return Ok(json!({ "stopped": [], "note": "no dev-app.json: nothing was started here" }));
    };
    let roots: Vec<u32> = [record.app_pid, record.driver_pid].into_iter().flatten().collect();
    let family = descendants(&roots);
    let mut stopped = Vec::new();
    // The app first, with SIGTERM: it quits like Quit does and removes its session marker. Ending
    // the WebDriver session first would have the driver kill the app, which counts as a crash
    // (two in a row start the next run in safe mode). SIGKILL only after the grace time.
    if let Some(pid) = record.app_pid {
        if terminate(pid, record.app_start.as_deref()).await {
            stopped.push(pid);
        }
    }
    if !record.session.is_empty() {
        let _ = call(record.port, reqwest::Method::DELETE, &format!("/session/{}", record.session), None, Duration::from_secs(3)).await;
    }
    if let Some(pid) = record.driver_pid {
        if terminate(pid, record.driver_start.as_deref()).await {
            stopped.push(pid);
        }
    }
    // One app per scratch profile: another instance of the recorded binary on this profile is
    // this profile's app after it restarted itself.
    let mut restarted = Vec::new();
    for pid in restarted_apps(dir, record.binary.as_deref()) {
        if let Some(start) = start_time(pid) {
            if terminate(pid, Some(&start)).await {
                restarted.push(pid);
            }
        }
    }
    std::fs::remove_file(dir.join(RECORD_FILE)).map_err(|e| format!("{}: {}", RECORD_FILE, e))?;
    // Listed, never stopped: they are not in the record.
    let leftovers: Vec<Value> = family
        .into_iter()
        .filter(|(pid, _)| is_same_process(*pid, None))
        .map(|(pid, name)| json!({ "pid": pid, "name": name }))
        .collect();
    Ok(json!({ "stopped": stopped, "restarted_app": restarted, "leftovers": leftovers }))
}

#[cfg(test)]
mod tests {
    use super::{is_parse_error, player_script};
    use crate::cli::args::PlayerOp;

    #[test]
    fn player_script_acts_then_reads_the_same_handle() {
        assert!(player_script(PlayerOp::Pause).contains("m.pause();"));
        assert!(player_script(PlayerOp::Play).contains("await m.play();"));
        assert!(player_script(PlayerOp::Seek(12_500)).contains("m.currentTime = 12.5;"));
        assert!(!player_script(PlayerOp::State).contains("m.pause();") && player_script(PlayerOp::State).contains("window.__anixMedia"));
    }

    #[test]
    fn webkit_parse_errors_count_as_parse_errors() {
        assert!(is_parse_error("javascript error: Unexpected keyword 'return'"));
        assert!(is_parse_error("SyntaxError: Unexpected token ';'"));
        assert!(!is_parse_error("TypeError: undefined is not an object"));
    }
}
