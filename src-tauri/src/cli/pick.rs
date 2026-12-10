//! Choosing from a list: numbered prompts, or fzf when it is installed and both ends are
//! terminals. The parsing and building steps are pure functions so they can be tested.

use std::io::{BufRead, Write};

/// What a line typed at a numbered prompt means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The item at this zero-based index.
    Index(usize),
    /// An empty line: take the default.
    Default,
    Quit,
    Invalid,
}

/// Reads `line` as a 1-based number out of `count` items, `q` to quit, empty for the default.
pub fn parse_choice(line: &str, count: usize) -> Choice {
    let line = line.trim();
    if line.is_empty() {
        return Choice::Default;
    }
    if line.eq_ignore_ascii_case("q") {
        return Choice::Quit;
    }
    match line.parse::<usize>() {
        Ok(n) if (1..=count).contains(&n) => Choice::Index(n - 1),
        _ => Choice::Invalid,
    }
}

/// What a line typed after an episode ends means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Next,
    Replay,
    Previous,
    Episode,
    SubDub,
    Quit,
    Invalid,
}

/// `[n]ext [r]eplay [p]revious [e]pisode [s]ub/dub [q]uit`: the first letter decides; empty is next.
pub fn parse_after(line: &str) -> After {
    match line.trim().to_ascii_lowercase().chars().next() {
        None | Some('n') => After::Next,
        Some('r') => After::Replay,
        Some('p') => After::Previous,
        Some('e') => After::Episode,
        Some('s') | Some('d') => After::SubDub,
        Some('q') => After::Quit,
        Some(_) => After::Invalid,
    }
}

/// How a line answers a yes/no question: empty is yes; `None` when it is neither word list's
/// (each list is comma separated, compared in lower case).
pub fn parse_yes_no(line: &str, yes_words: &str, no_words: &str) -> Option<bool> {
    let answer = line.trim().to_lowercase();
    let listed = |words: &str| words.split(',').any(|w| w == answer);
    match answer.as_str() {
        "" => Some(true),
        _ if listed(no_words) => Some(false),
        _ if listed(yes_words) => Some(true),
        _ => None,
    }
}

/// Whether to use fzf: installed, both ends terminals, and not switched off by `--no-fzf` or
/// `ANIX_CLI_FZF=0`.
pub fn use_fzf(no_fzf_flag: bool, env_value: Option<&str>, both_terminals: bool, installed: bool) -> bool {
    let env_off = env_value.is_some_and(|v| matches!(v.trim(), "0" | "false" | "no" | "off"));
    !no_fzf_flag && !env_off && both_terminals && installed
}

fn one_line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// The lines fzf is fed: the 1-based number, a tab, then the text (control characters flattened,
/// so an item can never become two lines or two columns).
pub fn fzf_input(items: &[String]) -> String {
    items.iter().enumerate().map(|(i, item)| format!("{}\t{}\n", i + 1, one_line(item))).collect()
}

/// fzf's options: hide the number column, search the text, and start on `start` (zero-based).
pub fn fzf_args(prompt: &str, start: Option<usize>, multi: bool) -> Vec<String> {
    let mut args = vec![
        format!("--prompt={}> ", one_line(prompt)),
        "--delimiter=\t".to_string(),
        "--with-nth=2..".to_string(),
        "--height=40%".to_string(),
        "--reverse".to_string(),
        // Without --sync the preselect below can fire before the list has loaded.
        "--sync".to_string(),
    ];
    if multi {
        args.push("--multi".to_string());
    }
    if let Some(start) = start {
        args.push(format!("--bind=start:pos({})", start + 1));
    }
    args
}

/// The zero-based indexes fzf printed (one chosen line each), ignoring anything out of range.
pub fn fzf_parse(output: &str, count: usize) -> Vec<usize> {
    output
        .lines()
        .filter_map(|line| line.split('\t').next()?.trim().parse::<usize>().ok())
        .filter(|n| (1..=count).contains(n))
        .map(|n| n - 1)
        .collect()
}

/// A numbered prompt: prints `items` (1-based), asks until the answer is usable. `None` when the
/// user quits or the input ends. `default` is the index an empty line takes.
pub fn pick_numbered(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    prompt: &str,
    items: &[String],
    default: Option<usize>,
) -> Option<usize> {
    for (i, item) in items.iter().enumerate() {
        let _ = writeln!(out, "{:>3}) {}", i + 1, one_line(item));
    }
    loop {
        let _ = write!(out, "{}", prompt);
        let _ = out.flush();
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        match parse_choice(&line, items.len()) {
            Choice::Index(i) => return Some(i),
            Choice::Default => match default {
                Some(d) => return Some(d),
                None => continue,
            },
            Choice::Quit => return None,
            Choice::Invalid => continue,
        }
    }
}

/// Starts fzf through the app's sanitized command (an AppImage's own library paths must not
/// reach it) and returns the chosen indexes. `Ok(None)` when fzf could not run or failed (exit 2 is an
/// fzf too old for an option), so the
/// caller falls back to the numbered prompt; `Ok(Some(empty))` when the user cancelled.
pub fn run_fzf(prompt: &str, items: &[String], start: Option<usize>, multi: bool) -> Option<Vec<usize>> {
    use std::process::Stdio;
    let mut child = crate::commands::player::sanitized_command("fzf")
        .args(fzf_args(prompt, start, multi))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let feed = fzf_input(items);
    if let Some(mut stdin) = child.stdin.take() {
        // fzf may exit before it has read everything; a broken pipe then is not an error.
        let _ = stdin.write_all(feed.as_bytes());
    }
    let output = child.wait_with_output().ok()?;
    match output.status.code() {
        Some(0) => Some(fzf_parse(&String::from_utf8_lossy(&output.stdout), items.len())),
        Some(1) | Some(130) => Some(Vec::new()),
        _ => None,
    }
}

/// `fzf` is on `PATH`.
pub fn fzf_installed() -> bool {
    crate::cli::watch::find_in_path("fzf", std::env::var_os("PATH").as_deref()).is_some()
}
