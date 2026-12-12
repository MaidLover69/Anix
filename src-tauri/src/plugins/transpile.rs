//! TypeScript payloads are turned into JavaScript before they are run, as Seanime does.

use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{TransformOptions, Transformer};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAX_REPORTED_ERRORS: usize = 3;

fn summarize<T: std::fmt::Display>(stage: &str, problems: impl Iterator<Item = T>) -> String {
    let lines: Vec<String> = problems
        .take(MAX_REPORTED_ERRORS)
        .map(|problem| problem.to_string())
        .collect();
    format!("TypeScript {} failed: {}", stage, lines.join("; "))
}

/// First argument of the helper process that does the conversion (see `typescript_to_javascript`).
pub const CHILD_ARG: &str = "--anix-transpile-child";
/// Longest the helper may take, and most JavaScript it may hand back.
const CHILD_TIME_LIMIT: Duration = Duration::from_secs(30);
const MAX_OUTPUT_BYTES: u64 = 16 * 1024 * 1024;

/// Strips the types from a TypeScript payload and rewrites the constructs that have no
/// JavaScript form (enums, namespaces, parameter properties). The payload is treated as a
/// script, so a top-level `class Provider` stays a global declaration.
///
/// The parser recurses once per nesting level and a stack overflow aborts the whole process, which
/// no depth heuristic can rule out. So the conversion runs in a helper process (this program,
/// started with `CHILD_ARG`): whatever the payload does to it, only the helper dies and the
/// extension gets an error.
pub fn typescript_to_javascript(source: &str) -> Result<String, String> {
    if let Some(reason) = too_deep(source) {
        return Err(format!("TypeScript parsing failed: {}", reason));
    }
    let failed = |why: &str| format!("TypeScript conversion {}", why);
    let mut child = Command::new(helper_exe()?)
        .arg(CHILD_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(&format!("could not start: {}", e)))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        return Err(failed("could not start"));
    };
    let payload = source.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&payload);
    });
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.take(MAX_OUTPUT_BYTES + 1).read_to_end(&mut out);
        out
    });
    let err_reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stderr.take(4096).read_to_end(&mut out);
        out
    });
    let deadline = Instant::now() + CHILD_TIME_LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let _ = writer.join();
    let out = reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    let reason = String::from_utf8_lossy(&err).trim().to_string();
    match status {
        None => Err(failed("took too long")),
        // The helper fails to write once the reader stops, so this comes before its exit code.
        Some(_) if out.len() as u64 > MAX_OUTPUT_BYTES => Err(failed("produced too much JavaScript")),
        Some(status) if status.success() => String::from_utf8(out).map_err(|_| failed("failed unexpectedly")),
        Some(status) if status.code() == Some(1) && !reason.is_empty() => Err(reason),
        Some(_) => Err(failed("failed unexpectedly")),
    }
}

static THIS_PROGRAM_ANSWERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says that this program answers `CHILD_ARG` (its `main` checks it first), whatever its file is
/// called. `main` calls this at start.
pub fn this_program_answers() {
    THIS_PROGRAM_ANSWERS.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// This program (when `main` said it answers `CHILD_ARG`, or is named `anix` or `plugin_run`); a test binary
/// (cargo puts it a few folders below the target's `debug`) uses the built `anix` found above it.
pub fn helper_exe() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("TypeScript conversion could not start: {}", e))?;
    let name = if cfg!(windows) { "anix.exe" } else { "anix" };
    if THIS_PROGRAM_ANSWERS.load(std::sync::atomic::Ordering::SeqCst) || exe.file_name().is_some_and(|file| file == name || file == "plugin_run") {
        return Ok(exe);
    }
    exe.parent()
        .into_iter()
        .flat_map(Path::ancestors)
        .take(5)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| "TypeScript conversion could not start: the anix program is not built".to_string())
}

/// The helper process: the payload on stdin, the JavaScript on stdout. Exit 1 with the reason on
/// stderr for a payload that does not convert. Called first thing in `main`.
pub fn run_child() -> i32 {
    let mut source = String::new();
    if std::io::stdin().read_to_string(&mut source).is_err() {
        eprintln!("TypeScript conversion could not read the payload");
        return 1;
    }
    // A stack of its own, far larger than the main thread's; only the pages a payload really
    // needs are touched.
    let result = std::thread::Builder::new()
        .name("anix-transpile".to_string())
        .stack_size(TRANSPILE_STACK_BYTES)
        .spawn(move || transpile(&source))
        .map_err(|e| format!("TypeScript conversion could not start: {}", e))
        .and_then(|handle| handle.join().unwrap_or_else(|_| Err("TypeScript conversion failed unexpectedly".to_string())));
    match result {
        Ok(js) => match std::io::stdout().write_all(js.as_bytes()).and_then(|()| std::io::stdout().flush()) {
            Ok(()) => 0,
            Err(_) => 1,
        },
        Err(reason) => {
            eprintln!("{}", reason);
            1
        }
    }
}

/// Stack for the helper's transpiler thread.
const TRANSPILE_STACK_BYTES: usize = 256 * 1024 * 1024;
/// Deepest bracket nesting accepted; real extensions stay far below it.
const MAX_NESTING: usize = 400;
/// Longest run of prefix operators or chained binary operators accepted (`!!!!x`, `1+1+1+…`).
const MAX_OPERATOR_RUN: usize = 4000;

/// Cheap lexical check, run before parsing: bracket depth and operator chains deeper than any
/// real extension. Brackets inside strings and comments count too, which only makes it stricter.
fn too_deep(source: &str) -> Option<&'static str> {
    let (mut depth, mut run) = (0usize, 0usize);
    for byte in source.bytes() {
        match byte {
            b'(' | b'[' | b'{' => {
                depth += 1;
                run = 0;
                if depth > MAX_NESTING {
                    return Some("the code is nested too deeply");
                }
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                run = 0;
            }
            // Statement and expression boundaries end a chain.
            b';' | b',' | b'\n' => run = 0,
            b'!' | b'~' | b'+' | b'-' | b'*' | b'/' | b'%' | b'|' | b'&' | b'^' | b'<' | b'>' | b'=' | b'?' | b':' => {
                run += 1;
                if run > MAX_OPERATOR_RUN {
                    return Some("an expression has too many chained operators");
                }
            }
            _ => {}
        }
    }
    None
}

fn transpile(source: &str) -> Result<String, String> {
    let allocator = Allocator::default();
    let source_type = SourceType::ts().with_script(true);

    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(summarize("parsing", parsed.diagnostics.iter()));
    }
    let mut program = parsed.program;

    let semantic = SemanticBuilder::new()
        .with_excess_capacity(2.0)
        .with_enum_eval(true)
        .build(&program);
    let scoping = semantic.semantic.into_scoping();

    let options = TransformOptions::default();
    let transformed = Transformer::new(&allocator, Path::new("plugin.ts"), &options)
        .build_with_scoping(scoping, &mut program);
    if !transformed.diagnostics.is_empty() {
        return Err(summarize("conversion", transformed.diagnostics.iter()));
    }

    Ok(Codegen::new().build(&program).code)
}
