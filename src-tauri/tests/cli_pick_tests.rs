//! The pickers of `anix --cli`: numbered prompts and the pure steps around fzf (what it is fed,
//! how its answer is read, when it is used). Real fzf is a manual check.

use anix_lib::cli::pick::{
    fzf_args, fzf_input, fzf_parse, parse_after, parse_choice, parse_yes_no, pick_numbered, use_fzf, After, Choice,
};
use std::io::Cursor;

fn items(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_typed_choice_is_a_number_quit_or_the_default() {
    assert_eq!(parse_choice("2", 3), Choice::Index(1));
    assert_eq!(parse_choice(" 3 \n", 3), Choice::Index(2));
    assert_eq!(parse_choice("", 3), Choice::Default);
    assert_eq!(parse_choice("q", 3), Choice::Quit);
    assert_eq!(parse_choice("Q", 3), Choice::Quit);
    for bad in ["0", "4", "-1", "two", "1 2"] {
        assert_eq!(parse_choice(bad, 3), Choice::Invalid, "{:?}", bad);
    }
}

#[test]
fn the_after_menu_reads_the_first_letter() {
    assert_eq!(parse_after("n"), After::Next);
    assert_eq!(parse_after(""), After::Next);
    assert_eq!(parse_after("Replay"), After::Replay);
    assert_eq!(parse_after("p"), After::Previous);
    assert_eq!(parse_after("e"), After::Episode);
    assert_eq!(parse_after("s"), After::SubDub);
    assert_eq!(parse_after("q"), After::Quit);
    assert_eq!(parse_after("x"), After::Invalid);
}

#[test]
fn a_numbered_prompt_asks_again_until_the_answer_fits() {
    let list = items(&["One", "Two", "Three"]);
    let mut out = Vec::new();
    let picked = pick_numbered(&mut Cursor::new("9\nnope\n2\n"), &mut out, "Which? ", &list, None);
    assert_eq!(picked, Some(1));
    let shown = String::from_utf8(out).unwrap();
    assert!(shown.contains("  1) One") && shown.contains("  3) Three"), "{}", shown);
    assert_eq!(shown.matches("Which? ").count(), 3, "asked once per line read");
}

#[test]
fn a_numbered_prompt_takes_the_default_on_an_empty_line_and_stops_on_q_or_end_of_input() {
    let list = items(&["One", "Two"]);
    assert_eq!(pick_numbered(&mut Cursor::new("\n"), &mut Vec::new(), "? ", &list, Some(1)), Some(1));
    assert_eq!(pick_numbered(&mut Cursor::new("q\n"), &mut Vec::new(), "? ", &list, Some(1)), None);
    assert_eq!(pick_numbered(&mut Cursor::new(""), &mut Vec::new(), "? ", &list, Some(1)), None);
    // No default: an empty line asks again instead of choosing.
    assert_eq!(pick_numbered(&mut Cursor::new("\n1\n"), &mut Vec::new(), "? ", &list, None), Some(0));
}

#[test]
fn fzf_is_fed_numbered_lines_with_control_characters_flattened() {
    let input = fzf_input(&items(&["Frieren", "Tab\there\nnewline"]));
    assert_eq!(input, "1\tFrieren\n2\tTab here newline\n");
}

#[test]
fn fzf_answers_become_zero_based_indexes() {
    assert_eq!(fzf_parse("2\tTwo\n", 3), vec![1]);
    assert_eq!(fzf_parse("1\tOne\n3\tThree\n", 3), vec![0, 2], "--multi prints one line per choice");
    assert!(fzf_parse("", 3).is_empty());
    assert!(fzf_parse("7\tToo far\nx\tNot a number\n", 3).is_empty());
}

#[test]
fn fzf_options_hide_the_number_column_and_start_on_the_default() {
    let args = fzf_args("Episode", Some(4), false);
    assert!(args.contains(&"--bind=start:pos(5)".to_string()));
    assert!(args.contains(&"--sync".to_string()), "the preselect needs --sync to be reliable");
    assert!(args.contains(&"--with-nth=2..".to_string()));
    assert!(args.iter().any(|a| a == "--prompt=Episode> "));
    assert!(!args.contains(&"--multi".to_string()));
    assert!(fzf_args("Pick", None, true).contains(&"--multi".to_string()));
    assert!(!fzf_args("Pick", None, true).iter().any(|a| a.starts_with("--bind")));
}

#[test]
fn fzf_is_used_only_when_installed_on_terminals_and_not_switched_off() {
    assert!(use_fzf(false, None, true, true));
    assert!(!use_fzf(true, None, true, true), "--no-fzf");
    for off in ["0", "false", "no", "off"] {
        assert!(!use_fzf(false, Some(off), true, true), "ANIX_CLI_FZF={}", off);
    }
    assert!(use_fzf(false, Some("1"), true, true));
    assert!(!use_fzf(false, None, false, true), "a pipe on either end");
    assert!(!use_fzf(false, None, true, false), "not installed");
}

#[test]
fn a_yes_no_answer_reads_every_language_and_defaults_to_yes() {
    let langs = anix_lib::i18n::LANGUAGES;
    for lang in langs {
        let yes = anix_lib::i18n::text(lang, "cli_answer_yes");
        let no = anix_lib::i18n::text(lang, "cli_answer_no");
        assert_eq!(parse_yes_no("", yes, no), Some(true), "{lang}: empty is yes");
        assert_eq!(parse_yes_no(" N \n", yes, no), Some(false), "{lang}: n");
        assert_eq!(parse_yes_no("yes", yes, no), Some(true), "{lang}: yes");
        assert_eq!(parse_yes_no("maybe", yes, no), None, "{lang}: unreadable");
    }
    let no_word = |lang: &str, word: &str| {
        parse_yes_no(word, anix_lib::i18n::text(lang, "cli_answer_yes"), anix_lib::i18n::text(lang, "cli_answer_no"))
    };
    for (lang, word) in [("fr", "non"), ("ja", "いいえ"), ("ko", "아니오"), ("zh", "否"), ("pt", "não"), ("ru", "нет"), ("hi", "नहीं"), ("es", "no"), ("de", "nein"), ("ar", "لا"), ("it", "no")] {
        assert_eq!(no_word(lang, word), Some(false), "{lang}: {word}");
    }
}
