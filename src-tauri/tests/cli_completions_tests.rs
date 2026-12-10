//! `anix --cli completions`: every command of the help is in all three scripts, the scripts are
//! valid for their shell, and nothing in them can be broken by a quote in a title.

use anix_lib::cli::args::{top_commands, Shell};
use anix_lib::cli::completions::{command_words, script};
use std::io::Write;
use std::process::{Command, Stdio};

const SHELLS: [(Shell, &str); 3] = [(Shell::Fish, "fish"), (Shell::Bash, "bash"), (Shell::Zsh, "zsh")];

#[test]
fn every_top_level_command_of_the_help_is_in_all_three_scripts() {
    let commands = top_commands();
    assert!(commands.len() >= 8, "the help lists its commands: {:?}", commands);
    for (shell, name) in SHELLS {
        let text = script(shell);
        for command in &commands {
            assert!(command_words().contains(&command.as_str()), "{} is missing from the completion table", command);
            assert!(text.contains(command.as_str()), "{} is missing from the {} script", command, name);
        }
    }
}

#[test]
fn the_other_workers_commands_and_their_aliases_are_known() {
    let words = command_words();
    for word in ["ne", "new", "d", "download", "downloads", "mark", "ext", "schedule", "bell", "completions", "dev"] {
        assert!(words.contains(&word), "{}", word);
    }
}

#[test]
fn the_scripts_offer_the_options_extension_ids_and_history_titles() {
    for (shell, name) in SHELLS {
        let text = script(shell);
        for needle in ["--dub", "--player", "--ext", "--first", "--today", "--week", "--json", "mpv vlc print", "ext list --json", "history --json"] {
            // fish writes an option as `-l dub`, the others as `--dub`.
            let wanted = if needle.starts_with("--") && matches!(shell, Shell::Fish) { format!("-l {}", &needle[2..]) } else { needle.to_string() };
            assert!(text.contains(&wanted), "{} lacks {}", name, needle);
        }
        assert!(text.contains("watched") && text.contains("unwatched") && text.contains("retry") && text.contains("cancel"), "{}", name);
    }
}

fn syntax_check(program: &str, flag: &str, text: &str) {
    let Ok(mut child) = Command::new(program).arg(flag).arg("/dev/stdin").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()
    else {
        return; // the shell is not installed here
    };
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{} -n: {}", program, String::from_utf8_lossy(&out.stderr));
}

#[test]
fn the_scripts_are_valid_for_their_shells() {
    syntax_check("bash", "-n", &script(Shell::Bash));
    syntax_check("zsh", "-n", &script(Shell::Zsh));
    syntax_check("fish", "--no-execute", &script(Shell::Fish));
}

#[test]
fn bash_completes_a_title_with_spaces_and_quotes_as_one_safely_quoted_word() {
    // Arrange: a fake `anix` that answers like `anix --cli history --json` for a title with a space,
    // a double quote and an apostrophe.
    let dir = std::env::temp_dir().join(format!("anix-completions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("anix");
    std::fs::write(
        &fake,
        "#!/bin/sh\ncat <<'EOF'\n[\n  {\n    \"title\": \"Frieren: \\\"Beyond\\\" Journey's End\",\n    \"episode\": 1\n  }\n]\nEOF\n",
    )
    .unwrap();
    std::process::Command::new("chmod").arg("+x").arg(&fake).status().unwrap();
    let driver = format!(
        "{}\nCOMP_WORDS=(anix --cli play Fri)\nCOMP_CWORD=3\n_anix\nprintf '%s\\n' \"${{COMPREPLY[@]}}\"\n",
        script(Shell::Bash)
    );
    // Act
    let Ok(out) = Command::new("bash").arg("-c").arg(&driver).env("PATH", format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default())).output() else {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    let _ = std::fs::remove_dir_all(&dir);
    // Assert: the candidate is the whole title, escaped so the shell reads it back as one word.
    let reply = String::from_utf8_lossy(&out.stdout).to_string();
    let line = reply.lines().find(|l| l.contains("Frieren")).unwrap_or_else(|| panic!("no candidate: {:?} {}", reply, String::from_utf8_lossy(&out.stderr)));
    let read_back = Command::new("bash").arg("-c").arg(format!("printf '%s' {}", line)).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&read_back.stdout), "Frieren: \"Beyond\" Journey's End");
}
