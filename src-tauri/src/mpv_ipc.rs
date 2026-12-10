//! Two-way link with an mpv started for one episode. mpv reports its position over its JSON
//! IPC socket; the position is saved through the same command the built-in player uses, so
//! history, the watched threshold and account sync behave the same, and the open Watch
//! screen is told through `EXTERNAL_PLAYER_EVENT`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

pub const EXTERNAL_PLAYER_EVENT: &str = "external-player-progress";

const SAVE_INTERVAL: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_RETRY: Duration = Duration::from_millis(150);

/// The episode an external player shows, with what a history row needs.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeTarget {
    pub anilist_id: i32,
    pub title: String,
    #[serde(default)]
    pub cover: Option<String>,
    pub episode_number: f64,
    #[serde(default)]
    pub episode_title: Option<String>,
    pub provider: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub anilist_id: i32,
    pub episode_number: f64,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub paused: bool,
    /// The episode was played to its end.
    pub ended: bool,
    /// False once mpv has exited.
    pub running: bool,
}

const SOCKET_PREFIX: &str = "anix-mpv-";

/// The folder for mpv's sockets: the user's runtime directory, or the temp directory without one.
pub fn socket_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute() && d.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// Where mpv's socket goes for one episode.
pub fn socket_path(nonce: u128) -> PathBuf {
    socket_dir().join(format!("{}{}.sock", SOCKET_PREFIX, nonce))
}

/// Removes the sockets an mpv left behind when Anix closed before it (a crash, a kill).
/// A socket that still answers belongs to a running mpv and stays, and so does any file of
/// another user (the temp-directory fallback is shared). Returns how many were removed.
pub fn remove_stale_sockets(dir: &Path) -> usize {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let uid = unsafe { libc::getuid() };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with(SOCKET_PREFIX) || !name.ends_with(".sock") {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if !meta.file_type().is_socket() || meta.uid() != uid {
            continue;
        }
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The commands sent once connected: one property observer per value the sync needs.
pub fn observe_commands() -> String {
    ["time-pos", "duration", "pause", "eof-reached"]
        .iter()
        .enumerate()
        .map(|(i, name)| format!("{{\"command\":[\"observe_property\",{},\"{}\"]}}\n", i + 1, name))
        .collect()
}

/// What mpv has reported so far.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MpvState {
    pub position: f64,
    pub duration: f64,
    pub paused: bool,
    pub ended: bool,
    /// Enough real playback for history (see [`MIN_PLAYED_S`]); before that nothing is saved,
    /// so opening an episode never replaces its saved position or lists it as watched.
    pub played: bool,
    last_position: Option<f64>,
    played_seconds: f64,
}

/// The rule of `src/hooks/watchProgress.ts` (`hasPlayedEnough`, `playedStep`), kept the same
/// for every player: a visit counts after 10 s or 2 % of real playback, whichever comes first,
/// and a forward step above 3 s between readings is a seek, not playback.
const MIN_PLAYED_S: f64 = 10.0;
const MIN_PLAYED_FRACTION: f64 = 0.02;
const MAX_PLAYED_STEP_S: f64 = 3.0;

/// What one IPC line changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    Position,
    Pause,
    Ended,
}

impl MpvState {
    pub fn apply(&mut self, line: &str) -> Change {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            return Change::None;
        };
        match value.get("event").and_then(|e| e.as_str()) {
            Some("property-change") => {}
            Some("end-file") => {
                if value.get("reason").and_then(|r| r.as_str()) == Some("eof") {
                    return self.mark_ended();
                }
                return Change::None;
            }
            _ => return Change::None,
        }
        let data = value.get("data");
        match value.get("name").and_then(|n| n.as_str()) {
            Some("time-pos") => {
                let Some(time) = data.and_then(|d| d.as_f64()).filter(|t| t.is_finite() && *t >= 0.0) else {
                    return Change::None;
                };
                self.position = time;
                if let Some(last) = self.last_position.replace(time) {
                    let step = time - last;
                    if !self.paused && step > 0.0 && step <= MAX_PLAYED_STEP_S {
                        self.played_seconds += step;
                    }
                }
                self.check_played();
                Change::Position
            }
            Some("duration") => {
                if let Some(d) = data.and_then(|d| d.as_f64()).filter(|d| d.is_finite() && *d > 0.0) {
                    self.duration = d;
                    self.check_played();
                }
                Change::None
            }
            Some("pause") => {
                let paused = data.and_then(|d| d.as_bool()).unwrap_or(false);
                if paused == self.paused {
                    return Change::None;
                }
                self.paused = paused;
                Change::Pause
            }
            Some("eof-reached") if data.and_then(|d| d.as_bool()) == Some(true) => self.mark_ended(),
            _ => Change::None,
        }
    }

    fn check_played(&mut self) {
        if self.duration > 0.0 && self.played_seconds >= MIN_PLAYED_S.min(self.duration * MIN_PLAYED_FRACTION) {
            self.played = true;
        }
    }

    fn mark_ended(&mut self) -> Change {
        if self.ended || !self.played || self.duration <= 0.0 {
            return Change::None;
        }
        // mpv's last position is a little before the end; that counts as finished. A stream
        // that broke off far from the end also ends the file, but is not finished.
        if self.position < self.duration - 5.0 {
            return Change::None;
        }
        self.position = self.duration;
        self.ended = true;
        Change::Ended
    }

    /// Position and duration in milliseconds, when there is something worth saving.
    pub fn saveable(&self) -> Option<(i64, i64)> {
        if !self.played || self.duration <= 0.0 {
            return None;
        }
        let position = self.position.clamp(0.0, self.duration);
        Some(((position * 1000.0).round() as i64, (self.duration * 1000.0).round() as i64))
    }
}

async fn connect(path: &Path, child: &mut tokio::process::Child) -> Option<UnixStream> {
    let deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        if let Ok(stream) = UnixStream::connect(path).await {
            return Some(stream);
        }
        if Instant::now() >= deadline || matches!(child.try_wait(), Ok(Some(_))) {
            return None;
        }
        tokio::time::sleep(CONNECT_RETRY).await;
    }
}

/// Where `follow` sends what mpv reports. The app saves through the same code as the player
/// and tells the open Watch screen; the CLI only saves.
pub trait ProgressSink: Send + Sync + 'static {
    fn save(&self, target: &EpisodeTarget, position_ms: i64, duration_ms: i64) -> impl std::future::Future<Output = ()> + Send;
    fn emit(&self, event: ProgressEvent);
}

/// The app's sink: saves, queues the tracker update and pushes it in the background, and emits
/// `EXTERNAL_PLAYER_EVENT`.
pub struct AppSink(pub AppHandle);

impl ProgressSink for AppSink {
    async fn save(&self, target: &EpisodeTarget, position_ms: i64, duration_ms: i64) {
        let t = target.clone();
        let result = crate::commands::library::update_watch_progress(
            self.0.clone(),
            self.0.state(),
            t.anilist_id,
            t.title,
            t.cover,
            t.episode_number,
            t.episode_title,
            t.provider,
            t.category,
            position_ms,
            duration_ms,
        )
        .await;
        if let Err(e) = result {
            tracing::warn!("Could not save the mpv position: {}", e);
        }
    }

    fn emit(&self, event: ProgressEvent) {
        let _ = self.0.emit(EXTERNAL_PLAYER_EVENT, event);
    }
}

/// The CLI's sink: saves to the database (tracker updates are only queued) and emits nothing.
pub struct HeadlessSink(std::sync::Arc<crate::state::AppState>);

impl HeadlessSink {
    pub fn new(state: std::sync::Arc<crate::state::AppState>) -> Self {
        Self(state)
    }
}

impl ProgressSink for HeadlessSink {
    async fn save(&self, target: &EpisodeTarget, position_ms: i64, duration_ms: i64) {
        if let Err(e) = crate::commands::library::save_progress(&self.0, target, position_ms, duration_ms).await {
            tracing::warn!("Could not save the mpv position: {}", e);
        }
    }

    fn emit(&self, _event: ProgressEvent) {}
}

struct SyncState<S: ProgressSink> {
    sink: S,
    target: EpisodeTarget,
    last_saved: Option<i64>,
}

impl<S: ProgressSink> SyncState<S> {
    async fn save(&mut self, state: &MpvState) {
        let Some((position_ms, duration_ms)) = state.saveable() else { return };
        if self.last_saved.is_some_and(|last| (last - position_ms).abs() < 1000) {
            return;
        }
        self.last_saved = Some(position_ms);
        self.sink.save(&self.target, position_ms, duration_ms).await;
    }

    fn emit(&self, state: &MpvState, running: bool) {
        self.sink.emit(ProgressEvent {
            anilist_id: self.target.anilist_id,
            episode_number: self.target.episode_number,
            position_ms: (state.position * 1000.0).round() as i64,
            duration_ms: (state.duration * 1000.0).round() as i64,
            paused: state.paused,
            ended: state.ended,
            running,
        });
    }
}

/// Follows mpv until it exits, saving its position, then removes the socket.
pub async fn follow<S: ProgressSink>(sink: S, mut child: tokio::process::Child, socket: PathBuf, target: EpisodeTarget) {
    let mut sync = SyncState { sink, target, last_saved: None };
    let mut state = MpvState::default();

    if let Some(stream) = connect(&socket, &mut child).await {
        let (reader, mut writer) = stream.into_split();
        if writer.write_all(observe_commands().as_bytes()).await.is_ok() {
            let mut lines = BufReader::new(reader).lines();
            let mut last_save = Instant::now();
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tokio::select! {
                    line = lines.next_line() => {
                        let Ok(Some(line)) = line else { break };
                        match state.apply(&line) {
                            Change::Pause => {
                                if state.paused {
                                    sync.save(&state).await;
                                    last_save = Instant::now();
                                }
                                sync.emit(&state, true);
                            }
                            Change::Ended => {
                                sync.save(&state).await;
                                last_save = Instant::now();
                                sync.emit(&state, true);
                            }
                            Change::Position | Change::None => {}
                        }
                    }
                    _ = tick.tick() => {
                        if !state.paused && last_save.elapsed() >= SAVE_INTERVAL {
                            sync.save(&state).await;
                            sync.emit(&state, true);
                            last_save = Instant::now();
                        }
                    }
                }
            }
        }
    } else {
        tracing::warn!("mpv did not open its IPC socket; its position is not synced");
    }

    let _ = child.wait().await;
    sync.save(&state).await;
    sync.emit(&state, false);
    let _ = std::fs::remove_file(&socket);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(name: &str, data: &str) -> String {
        format!("{{\"event\":\"property-change\",\"id\":1,\"name\":\"{}\",\"data\":{}}}", name, data)
    }

    /// Plays from `from` to `to` seconds, reporting the time every half second like mpv does.
    fn play(s: &mut MpvState, from: f64, to: f64) {
        let mut t = from;
        while t <= to {
            s.apply(&prop("time-pos", &t.to_string()));
            t += 0.5;
        }
    }

    #[test]
    fn nothing_is_saveable_before_ten_seconds_of_playback() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "1420.5"));
        s.apply(&prop("pause", "false"));
        play(&mut s, 300.0, 301.0);
        assert_eq!(s.saveable(), None, "a second of playback is a visit, not watching");
        play(&mut s, 301.5, 309.5);
        assert_eq!(s.saveable(), None);
        play(&mut s, 310.0, 310.0);
        assert_eq!(s.saveable(), Some((310_000, 1_420_500)));
    }

    #[test]
    fn seeks_do_not_count_as_playback() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "1400"));
        for t in [100.0, 200.0, 300.0, 400.0, 500.0] {
            s.apply(&prop("time-pos", &t.to_string()));
        }
        assert!(!s.played);
    }

    #[test]
    fn a_short_clip_counts_after_two_percent() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "100"));
        play(&mut s, 0.0, 1.5);
        assert!(!s.played);
        play(&mut s, 2.0, 2.0);
        assert!(s.played);
    }

    #[test]
    fn seeking_while_paused_is_not_playback() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "100"));
        assert_eq!(s.apply(&prop("pause", "true")), Change::Pause);
        s.apply(&prop("time-pos", "10"));
        s.apply(&prop("time-pos", "50"));
        assert!(!s.played);
        assert_eq!(s.apply(&prop("pause", "true")), Change::None);
    }

    #[test]
    fn null_and_unrelated_lines_are_ignored() {
        let mut s = MpvState::default();
        assert_eq!(s.apply(&prop("time-pos", "null")), Change::None);
        assert_eq!(s.apply("{\"request_id\":0,\"error\":\"success\"}"), Change::None);
        assert_eq!(s.apply("not json"), Change::None);
        assert_eq!(s.position, 0.0);
    }

    #[test]
    fn the_end_of_the_file_counts_as_finished() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "1400"));
        play(&mut s, 1385.0, 1398.0);
        s.apply(&prop("time-pos", "1398.4"));
        assert_eq!(s.apply("{\"event\":\"end-file\",\"reason\":\"eof\"}"), Change::Ended);
        assert_eq!(s.saveable(), Some((1_400_000, 1_400_000)));
        assert_eq!(s.apply(&prop("eof-reached", "true")), Change::None);
    }

    #[test]
    fn quitting_mid_episode_is_not_the_end() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "1400"));
        play(&mut s, 180.0, 200.0);
        assert_eq!(s.apply("{\"event\":\"end-file\",\"reason\":\"quit\"}"), Change::None);
        assert_eq!(s.saveable(), Some((200_000, 1_400_000)));
    }

    #[test]
    fn a_stream_that_breaks_off_is_not_finished() {
        let mut s = MpvState::default();
        s.apply(&prop("duration", "1400"));
        play(&mut s, 180.0, 200.0);
        assert_eq!(s.apply("{\"event\":\"end-file\",\"reason\":\"eof\"}"), Change::None);
        assert_eq!(s.saveable(), Some((200_000, 1_400_000)));
    }

    /// Runs a real mpv (`cargo test --offline mpv_ipc -- --ignored`).
    #[tokio::test]
    #[ignore]
    async fn follows_a_real_mpv() {
        let socket = socket_path(std::process::id() as u128);
        let mut child = tokio::process::Command::new("mpv")
            .args(["--no-config", "--vo=null", "--ao=null", "--start=2"])
            .arg(format!("--input-ipc-server={}", socket.display()))
            .arg("av://lavfi:testsrc=duration=12:rate=10")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("mpv is installed");
        let stream = connect(&socket, &mut child).await.expect("mpv opened its socket");
        let (reader, mut writer) = stream.into_split();
        writer.write_all(observe_commands().as_bytes()).await.unwrap();
        let mut lines = BufReader::new(reader).lines();
        let mut state = MpvState::default();
        let mut first = None;
        let mut changes = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            let change = state.apply(&line);
            if change == Change::Position && first.is_none() {
                first = Some(state.position);
            }
            if change != Change::None && change != Change::Position {
                changes.push(change);
            }
        }
        let _ = child.wait().await;
        let _ = std::fs::remove_file(&socket);
        assert!(first.unwrap() >= 1.9, "started at {:?}", first);
        assert_eq!(changes, vec![Change::Ended]);
        let (position, duration) = state.saveable().unwrap();
        assert_eq!(position, duration);
        assert!(state.ended && duration > 11_000);
    }

    #[test]
    fn observers_cover_the_synced_properties() {
        let commands = observe_commands();
        assert_eq!(commands.lines().count(), 4);
        for line in commands.lines() {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            assert_eq!(value["command"][0], "observe_property");
        }
        assert!(commands.contains("\"time-pos\"") && commands.contains("\"eof-reached\""));
    }

    #[test]
    fn removes_only_sockets_nobody_listens_on() {
        let dir = std::env::temp_dir().join(format!("anix-sock-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let live_path = dir.join("anix-mpv-1.sock");
        let stale_path = dir.join("anix-mpv-2.sock");
        let other_path = dir.join("other-2.sock");
        let plain_path = dir.join("anix-mpv-3.sock");
        let _ = std::fs::remove_file(&live_path);
        let _ = std::fs::remove_file(&stale_path);
        let _ = std::fs::remove_file(&other_path);
        let live = std::os::unix::net::UnixListener::bind(&live_path).unwrap();
        drop(std::os::unix::net::UnixListener::bind(&stale_path).unwrap());
        drop(std::os::unix::net::UnixListener::bind(&other_path).unwrap());
        std::fs::write(&plain_path, b"not a socket").unwrap();

        assert_eq!(remove_stale_sockets(&dir), 1);
        assert!(live_path.exists(), "a socket mpv still listens on stays");
        assert!(!stale_path.exists(), "a dead socket is removed");
        assert!(other_path.exists() && plain_path.exists(), "other files are left alone");
        assert_eq!(remove_stale_sockets(&dir.join("missing")), 0);

        drop(live);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn socket_lives_in_a_runtime_or_temp_directory() {
        let path = socket_path(42);
        assert!(path.is_absolute());
        assert_eq!(path.file_name().unwrap(), "anix-mpv-42.sock");
    }
}
