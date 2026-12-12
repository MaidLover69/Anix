//! What the CLI prints, and the stable exit codes (documented, never renumbered).

use serde_json::Value;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_NOT_FOUND: i32 = 3;
pub const EXIT_NEEDS_VERIFY: i32 = 4;
pub const EXIT_NO_EXTENSION: i32 = 5;
pub const EXIT_NO_PLAYER: i32 = 6;

/// Prints results as text or, with `--json`, as pretty JSON.
#[derive(Debug, Clone, Copy)]
pub struct Out {
    pub json: bool,
}

impl Out {
    pub fn emit(&self, value: &Value) {
        if self.json {
            println!("{}", serde_json::to_string_pretty(value).unwrap_or_default());
        } else {
            print!("{}", render_text(value));
        }
    }
}

/// Text from outside (extension names, site errors, titles) made safe to print: control
/// characters, including ESC, DEL and the C1 range, become U+FFFD so no terminal sequence gets through.
pub fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '\u{FFFD}' } else { c }).collect()
}

/// `i18n::fill` with every value cleaned.
pub fn fill(lang: &str, key: &str, values: &[(&str, &str)]) -> String {
    let cleaned: Vec<(&str, String)> = values.iter().map(|(k, v)| (*k, clean(v))).collect();
    let refs: Vec<(&str, &str)> = cleaned.iter().map(|(k, v)| (*k, v.as_str())).collect();
    crate::i18n::fill(lang, key, &refs)
}

/// A failure line on stderr.
pub fn error(message: &str) {
    eprintln!("anix: {}", clean(message));
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Null => "-".to_string(),
        Value::String(s) => clean(s),
        other => other.to_string(),
    }
}

/// `key: value` lines, nested objects indented, arrays of scalars joined with commas.
pub fn render_text(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value, 0);
    out
}

fn write_value(out: &mut String, value: &Value, depth: usize) {
    let pad = "  ".repeat(depth);
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                match inner {
                    Value::Object(m) if !m.is_empty() => {
                        out.push_str(&format!("{}{}:\n", pad, key));
                        write_value(out, inner, depth + 1);
                    }
                    Value::Array(a) if a.iter().any(|v| v.is_object() || v.is_array()) => {
                        out.push_str(&format!("{}{}:\n", pad, key));
                        write_value(out, inner, depth + 1);
                    }
                    Value::Array(a) => {
                        let items: Vec<String> = a.iter().map(scalar).collect();
                        out.push_str(&format!("{}{}: {}\n", pad, key, if items.is_empty() { "-".into() } else { items.join(", ") }));
                    }
                    Value::Object(_) => out.push_str(&format!("{}{}: -\n", pad, key)),
                    other => out.push_str(&format!("{}{}: {}\n", pad, key, scalar(other))),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                if item.is_object() {
                    let mut inner = String::new();
                    write_value(&mut inner, item, depth + 1);
                    let mut lines = inner.lines();
                    if let Some(first) = lines.next() {
                        out.push_str(&format!("{}- {}\n", pad, first.trim_start()));
                    }
                    for line in lines {
                        out.push_str(&format!("{}\n", line));
                    }
                } else {
                    out.push_str(&format!("{}- {}\n", pad, scalar(item)));
                }
            }
        }
        other => out.push_str(&format!("{}{}\n", pad, scalar(other))),
    }
}
