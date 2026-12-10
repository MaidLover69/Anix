//! `anix --cli completions fish|bash|zsh`: shell completion scripts generated from one table, so a
//! command cannot be in the help and missing here (a test compares the table with the help).
//! Extension ids and titles are asked of `anix --cli` when the user presses Tab.

use super::args::Shell;

/// What an option takes after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Nothing,
    /// A free value (a number, a list).
    Value,
    ExtensionId,
    Player,
    Folder,
}

struct Flag {
    long: &'static str,
    short: Option<&'static str>,
    takes: Takes,
}

const fn flag(long: &'static str, short: Option<&'static str>, takes: Takes) -> Flag {
    Flag { long, short, takes }
}

struct Command {
    name: &'static str,
    aliases: &'static [&'static str],
    about: &'static str,
    flags: &'static [Flag],
    /// Words that may follow the command.
    subs: &'static [&'static str],
    /// The subcommands whose argument is an extension id.
    id_subs: &'static [&'static str],
    /// The words after the command are a title of the history.
    title: bool,
}

const WATCH_FLAGS: &[Flag] = &[
    flag("--dub", None, Takes::Nothing),
    flag("--player", None, Takes::Player),
    flag("--ext", None, Takes::ExtensionId),
    flag("--yes", Some("y"), Takes::Nothing),
    flag("--no", None, Takes::Nothing),
    flag("--no-fzf", None, Takes::Nothing),
];

const PLAY_FLAGS: &[Flag] = &[
    flag("--dub", None, Takes::Nothing),
    flag("--player", None, Takes::Player),
    flag("--ext", None, Takes::ExtensionId),
    flag("--yes", Some("y"), Takes::Nothing),
    flag("--no", None, Takes::Nothing),
    flag("--no-fzf", None, Takes::Nothing),
    flag("--episodes", Some("e"), Takes::Value),
    flag("--first", None, Takes::Nothing),
    flag("--id", None, Takes::Value),
];

const DOWNLOAD_FLAGS: &[Flag] = &[
    flag("--episodes", Some("e"), Takes::Value),
    flag("--dub", None, Takes::Nothing),
    flag("--ext", None, Takes::ExtensionId),
    flag("--first", None, Takes::Nothing),
    flag("--id", None, Takes::Value),
];

/// Every top-level command. `help.rs`-style single source: `top_commands()` of the help must all be here.
const COMMANDS: &[Command] = &[
    Command { name: "play", aliases: &[], about: "Play episodes of a title", flags: PLAY_FLAGS, subs: &[], id_subs: &[], title: true },
    Command { name: "continue", aliases: &[], about: "Continue the last title", flags: WATCH_FLAGS, subs: &[], id_subs: &[], title: false },
    Command { name: "history", aliases: &[], about: "What you watched lately", flags: &[flag("--limit", None, Takes::Value)], subs: &[], id_subs: &[], title: false },
    Command { name: "watching", aliases: &[], about: "Your Watching list", flags: &[], subs: &[], id_subs: &[], title: false },
    Command { name: "ne", aliases: &["new"], about: "New episodes of titles with the bell on", flags: WATCH_FLAGS, subs: &[], id_subs: &[], title: false },
    Command { name: "d", aliases: &["download"], about: "Download episodes", flags: DOWNLOAD_FLAGS, subs: &[], id_subs: &[], title: true },
    Command { name: "downloads", aliases: &[], about: "The download queue", flags: &[], subs: &["retry", "cancel"], id_subs: &[], title: false },
    Command {
        name: "mark",
        aliases: &[],
        about: "Mark episodes watched or unwatched",
        flags: &[flag("--episodes", Some("e"), Takes::Value), flag("--first", None, Takes::Nothing), flag("--id", None, Takes::Value)],
        subs: &["watched", "unwatched"],
        id_subs: &[],
        title: true,
    },
    Command {
        name: "ext",
        aliases: &[],
        about: "Manage extensions",
        flags: &[],
        subs: &["list", "on", "off", "refresh", "add", "remove", "test", "verify"],
        id_subs: &["on", "off", "test", "verify"],
        title: false,
    },
    Command { name: "schedule", aliases: &[], about: "What airs for your bells and Watching list", flags: &[flag("--today", None, Takes::Nothing), flag("--week", None, Takes::Nothing)], subs: &[], id_subs: &[], title: false },
    Command { name: "bell", aliases: &[], about: "Switch the bell of a title", flags: &[flag("--first", None, Takes::Nothing), flag("--id", None, Takes::Value)], subs: &["on", "off"], id_subs: &[], title: true },
    Command { name: "completions", aliases: &[], about: "Print a shell completion script", flags: &[], subs: &["fish", "bash", "zsh"], id_subs: &[], title: false },
    Command {
        name: "dev",
        aliases: &[],
        about: "Testing and debugging tools",
        flags: &[],
        subs: &["profile", "doctor", "paths", "log", "settings", "db", "selftest", "seed", "app", "bundle", "ext", "catalogue", "schedule", "notify-test"],
        id_subs: &[],
        title: false,
    },
];

/// Options before any command.
const GLOBAL_FLAGS: &[Flag] = &[
    flag("--json", None, Takes::Nothing),
    flag("--verbose", Some("v"), Takes::Nothing),
    flag("--profile", None, Takes::Folder),
    flag("--version", Some("V"), Takes::Nothing),
    flag("--help", Some("h"), Takes::Nothing),
];

/// Every command word the scripts know, aliases included.
pub fn command_words() -> Vec<&'static str> {
    COMMANDS.iter().flat_map(|c| std::iter::once(c.name).chain(c.aliases.iter().copied())).collect()
}

/// The script for `shell`.
pub fn script(shell: Shell) -> String {
    match shell {
        Shell::Fish => fish(),
        Shell::Bash => bash(),
        Shell::Zsh => zsh(),
    }
}

fn join<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    words.into_iter().collect::<Vec<_>>().join(" ")
}

/// Single-quoted for a POSIX-like shell or fish: `'` becomes `'\''` (bash, zsh) — only used for
/// the fixed texts of the table, which have no quote.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn flag_words(flags: &[Flag]) -> String {
    flags.iter().flat_map(|f| [Some(f.long.to_string()), f.short.map(|s| format!("-{}", s))]).flatten().collect::<Vec<_>>().join(" ")
}

// ------------------------------------------------------------------------------------------------
// bash

fn bash() -> String {
    BASH.replace("@COMMANDS@", &join(command_words())).replace("@GLOBAL@", &flag_words(GLOBAL_FLAGS)).replace("@CASES@", &cases())
}

/// The `case` arms that set the per-command variables (the same in bash and zsh).
fn cases() -> String {
    let mut cases = String::new();
    for c in COMMANDS {
        let names = join(std::iter::once(c.name).chain(c.aliases.iter().copied())).replace(' ', "|");
        cases.push_str(&format!(
            "        {}) {}={} ; {}={} ; {}={} ; {}={} ;;\n",
            names,
            "flags",
            quoted(&flag_words(c.flags)),
            "subs",
            quoted(&join(c.subs.iter().copied())),
            "idsubs",
            quoted(&join(c.id_subs.iter().copied())),
            "titles",
            if c.title { 1 } else { 0 }
        ));
    }
    cases
}

const BASH: &str = r#"# bash completion for `anix --cli`. Install: source <(anix --cli completions bash)
_anix_ids() { anix --cli ext list --json 2>/dev/null | sed -n 's/^ *"id": "\(.*\)",*$/\1/p'; }
_anix_titles() {
    anix --cli history --json 2>/dev/null | sed -n 's/^ *"title": "\(.*\)",*$/\1/p' \
        | sed -e 's/\\"/"/g' -e 's/\\\\/\\/g' | awk '!seen[$0]++'
}
# Adds the lines on stdin that start with the word being typed, quoted for the shell.
_anix_add() {
    local line
    while IFS= read -r line; do
        [[ $line == "$cur"* ]] && COMPREPLY+=("$(printf '%q' "$line")")
    done
}
_anix() {
    local cur="${COMP_WORDS[COMP_CWORD]}" prev="${COMP_WORDS[COMP_CWORD-1]}"
    local i word cmd="" sub="" skip=0 seen=0 flags="" subs="" idsubs="" titles=0
    COMPREPLY=()
    for ((i = 1; i < COMP_CWORD; i++)); do
        word="${COMP_WORDS[i]}"
        if ((skip)); then skip=0; continue; fi
        case "$word" in
            --cli) seen=1 ;;
            --profile) skip=1 ;;
            -*) ;;
            *) if [[ -z $cmd ]]; then cmd=$word; elif [[ -z $sub ]]; then sub=$word; fi ;;
        esac
    done
    if ((!seen)); then COMPREPLY=($(compgen -W '--cli' -- "$cur")); return; fi
    case "$prev" in
        --ext) _anix_add < <(_anix_ids); return ;;
        --player) COMPREPLY=($(compgen -W 'mpv vlc print' -- "$cur")); return ;;
        --profile) COMPREPLY=($(compgen -d -- "$cur")); return ;;
        -e|--episodes|--id|--limit) return ;;
    esac
    if [[ -z $cmd ]]; then
        COMPREPLY=($(compgen -W '@COMMANDS@ @GLOBAL@' -- "$cur"))
        return
    fi
    case "$cmd" in
@CASES@        *) return ;;
    esac
    if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "$flags" -- "$cur"))
    elif [[ -z $sub ]]; then
        COMPREPLY=($(compgen -W "$subs" -- "$cur"))
        if ((titles)); then _anix_add < <(_anix_titles); fi
    elif [[ " $idsubs " == *" $sub "* ]]; then
        _anix_add < <(_anix_ids)
    elif ((titles)); then
        _anix_add < <(_anix_titles)
    fi
}
complete -F _anix anix
"#;

// ------------------------------------------------------------------------------------------------
// zsh

fn zsh() -> String {
    ZSH.replace("@COMMANDS@", &join(command_words())).replace("@GLOBAL@", &flag_words(GLOBAL_FLAGS)).replace("@CASES@", &cases())
}

const ZSH: &str = r#"#compdef anix
# zsh completion for `anix --cli`. Install: anix --cli completions zsh > ~/.zfunc/_anix (with ~/.zfunc in fpath)
_anix_ids() { anix --cli ext list --json 2>/dev/null | sed -n 's/^ *"id": "\(.*\)",*$/\1/p'; }
_anix_titles() {
    anix --cli history --json 2>/dev/null | sed -n 's/^ *"title": "\(.*\)",*$/\1/p' \
        | sed -e 's/\\"/"/g' -e 's/\\\\/\\/g' | awk '!seen[$0]++'
}
_anix() {
    local cur=$words[CURRENT] prev=$words[CURRENT-1] cmd="" sub="" skip=0 seen=0 i word
    local flags="" subs="" idsubs="" titles=0
    local -a lines
    for ((i = 2; i < CURRENT; i++)); do
        word=$words[i]
        if ((skip)); then skip=0; continue; fi
        case $word in
            --cli) seen=1 ;;
            --profile) skip=1 ;;
            -*) ;;
            *) if [[ -z $cmd ]]; then cmd=$word; elif [[ -z $sub ]]; then sub=$word; fi ;;
        esac
    done
    if ((!seen)); then compadd -- --cli; return; fi
    case $prev in
        --ext) lines=("${(@f)$(_anix_ids)}"); compadd -- $lines; return ;;
        --player) compadd -- mpv vlc print; return ;;
        --profile) _files -/; return ;;
        -e|--episodes|--id|--limit) return ;;
    esac
    if [[ -z $cmd ]]; then
        compadd -- @COMMANDS@ @GLOBAL@
        return
    fi
    case $cmd in
@CASES@        *) return ;;
    esac
    if [[ $cur == -* ]]; then
        compadd -- ${=flags}
        return
    fi
    if [[ -z $sub ]]; then
        [[ -n $subs ]] && compadd -- ${=subs}
        if ((titles)); then lines=("${(@f)$(_anix_titles)}"); compadd -- $lines; fi
    elif [[ " $idsubs " == *" $sub "* ]]; then
        lines=("${(@f)$(_anix_ids)}"); compadd -- $lines
    elif ((titles)); then
        lines=("${(@f)$(_anix_titles)}"); compadd -- $lines
    fi
}
compdef _anix anix
"#;

// ------------------------------------------------------------------------------------------------
// fish

fn fish() -> String {
    let mut s = String::from(FISH);
    for c in COMMANDS {
        for name in std::iter::once(c.name).chain(c.aliases.iter().copied()) {
            s.push_str(&format!("complete -c anix -n __anix_no_command -a {} -d {}\n", name, quoted(c.about)));
        }
        let names = join(std::iter::once(c.name).chain(c.aliases.iter().copied()));
        for f in c.flags {
            s.push_str(&fish_flag(&format!("__anix_in_command {}", names), f));
        }
        if !c.subs.is_empty() {
            s.push_str(&format!("complete -c anix -n '__anix_in_command {}; and __anix_no_sub' -a {}\n", names, quoted(&join(c.subs.iter().copied()))));
        }
        if !c.id_subs.is_empty() {
            s.push_str(&format!("complete -c anix -n '__anix_in_sub {} {}' -a '(__anix_ids)'\n", c.name, join(c.id_subs.iter().copied())));
        }
        if c.title {
            s.push_str(&format!("complete -c anix -n '__anix_in_command {}' -a '(__anix_titles)'\n", names));
        }
    }
    for f in GLOBAL_FLAGS {
        s.push_str(&fish_flag("__anix_cli", f));
    }
    s
}

fn fish_flag(condition: &str, f: &Flag) -> String {
    let long = f.long.trim_start_matches('-');
    let short = f.short.map(|s| format!(" -s {}", s)).unwrap_or_default();
    let value = match f.takes {
        Takes::Nothing => String::new(),
        Takes::Value => " -r".to_string(),
        Takes::ExtensionId => " -r -f -a '(__anix_ids)'".to_string(),
        Takes::Player => " -r -f -a 'mpv vlc print'".to_string(),
        Takes::Folder => " -r -a '(__fish_complete_directories)'".to_string(),
    };
    format!("complete -c anix -n {} -l {}{}{}\n", quoted(condition), long, short, value)
}

const FISH: &str = r#"# fish completion for `anix --cli`. Install: anix --cli completions fish > ~/.config/fish/completions/anix.fish
complete -c anix -f
complete -c anix -l cli -d 'Command line mode'
function __anix_ids
    anix --cli ext list --json 2>/dev/null | string match -rg '^\s*"id": "(.*)",?$'
end
function __anix_titles
    anix --cli history --json 2>/dev/null | string match -rg '^\s*"title": "(.*)",?$' \
        | string replace -a '\\"' '"' | string replace -a '\\\\' '\\' | sort -u
end
# The words after --cli that are not options (and not the value of --profile): command, subcommand.
function __anix_words
    set -l skip 0
    set -l seen 0
    for token in (commandline -opc)[2..-1]
        if test $skip = 1
            set skip 0
            continue
        end
        switch $token
            case --cli
                set seen 1
            case --profile
                set skip 1
            case '-*'
            case '*'
                echo $token
        end
    end
end
function __anix_cli
    contains -- --cli (commandline -opc)
end
function __anix_no_command
    __anix_cli; and test (count (__anix_words)) = 0
end
function __anix_in_command
    __anix_cli; or return 1
    set -l words (__anix_words)
    test (count $words) -ge 1; and contains -- $words[1] $argv
end
function __anix_no_sub
    test (count (__anix_words)) -le 1
end
function __anix_in_sub
    __anix_cli; or return 1
    set -l words (__anix_words)
    test (count $words) -ge 2; and test $words[1] = $argv[1]; and contains -- $words[2] $argv[2..-1]
end
"#;
