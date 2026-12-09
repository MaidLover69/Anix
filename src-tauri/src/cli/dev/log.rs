//! `dev log`: the log file, last lines, optionally following it.

use super::{fail, log_path};
use crate::cli::out::{Out, EXIT_OK};
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

const LEVELS: [&str; 5] = ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"];
const FOLLOW_POLL: Duration = Duration::from_millis(500);

/// Whether `line` is at `level` or more severe. Lines without a level (continuations) pass only
/// when no level is asked for.
pub fn passes(line: &str, level: Option<&str>) -> bool {
    let Some(level) = level else { return true };
    let wanted = LEVELS.iter().position(|l| l.eq_ignore_ascii_case(level)).unwrap_or(LEVELS.len());
    LEVELS
        .iter()
        .position(|l| line.contains(&format!(" {} ", l)))
        .is_some_and(|found| found <= wanted)
}

/// With `--json`: `{"lines": [...]}`, or with `-f` one JSON string per line.
pub async fn run(follow: bool, level: Option<&str>, lines: usize, out: Out) -> i32 {
    let Some(path) = log_path() else { return fail("the data folder is unknown") };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return fail(&format!("{}: {}", path.display(), e)),
    };
    let kept: Vec<&str> = text.lines().filter(|l| passes(l, level)).collect();
    let tail = &kept[kept.len().saturating_sub(lines)..];
    if out.json && !follow {
        out.emit(&serde_json::json!({ "lines": tail }));
    } else {
        tail.iter().for_each(|line| show(line, out));
    }
    if !follow {
        return EXIT_OK;
    }
    let mut position = text.len() as u64;
    loop {
        tokio::time::sleep(FOLLOW_POLL).await;
        let Ok(mut file) = std::fs::File::open(&path) else { continue };
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        // The log moved aside when it filled up: start again from the top.
        if size < position {
            position = 0;
        }
        if size == position || file.seek(SeekFrom::Start(position)).is_err() {
            continue;
        }
        let mut fresh = String::new();
        if file.read_to_string(&mut fresh).is_ok() {
            position = size;
            fresh.lines().filter(|l| passes(l, level)).for_each(|l| show(l, out));
        }
    }
}

fn show(line: &str, out: Out) {
    if out.json {
        println!("{}", serde_json::Value::from(line));
    } else {
        println!("{}", line);
    }
}
