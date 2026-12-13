//! `dev ext test` forwards the title lookup (AniList id, year, episode count, other names) and
//! `dev ext run` is the `plugin_run` runner inside the app.

use anix_lib::cli::args::{parse, Command, Dev, Lookup};
use std::process::Command as Process;

fn dev(args: &[&str]) -> Dev {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    match parse(&owned).unwrap_or_else(|e| panic!("{:?} should parse: {}", args, e.message)).command {
        Command::Dev(dev) => dev,
        other => panic!("{:?} parsed to {:?}", args, other),
    }
}

fn refused(args: &[&str]) {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    assert!(parse(&owned).is_err(), "{:?} should be a usage error", args);
}

#[test]
fn dev_ext_test_takes_the_anilist_id_year_episode_count_and_other_titles() {
    let parsed = dev(&["dev", "ext", "test", "sample-ext", "Frieren", "2", "--anilist", "154587", "--year", "2023", "--episodes", "28", "--alt", "Frieren: Beyond Journey's End", "--alt", "Sousou no Frieren"]);
    let lookup = Lookup { year: Some(2023), episodes: Some(28), anilist: 154587, alt: vec!["Frieren: Beyond Journey's End".into(), "Sousou no Frieren".into()] };
    assert_eq!(parsed, Dev::ExtTest { target: "sample-ext".into(), title: "Frieren".into(), episode: 2.0, dub: false, allow_local: false, lookup });
    refused(&["dev", "ext", "test", "x", "T", "1", "--anilist", "abc"]);
    refused(&["dev", "ext", "test", "x", "T", "1", "--year"]);
}

#[test]
fn dev_ext_run_keeps_the_plugin_runner_words_and_refuses_too_few() {
    let parsed = dev(&["dev", "ext", "run", "m.json", "search", "Frieren", "--anilist", "154587", "--quiet"]);
    assert_eq!(parsed, Dev::ExtRun(["m.json", "search", "Frieren", "--anilist", "154587", "--quiet"].map(String::from).to_vec()));
    assert!(matches!(dev(&["dev", "ext", "run", "m.json", "repo", "https://example.org/index.json"]), Dev::ExtRun(_)));
    refused(&["dev", "ext", "run"]);
    refused(&["dev", "ext", "run", "m.json"]);
}

#[test]
fn dev_ext_run_puts_the_anilist_id_into_media_id_without_creating_profile_folders() {
    let dir = std::env::temp_dir().join(format!("anix-w8-extrun-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let payload = dir.join("echo.js");
    std::fs::write(
        &payload,
        "class Provider {\n  getSettings() { return { episodeServers: ['main'], supportsDub: false }; }\n  async search(opts) { return [{ id: 'media-' + opts.media.id + '-' + opts.media.startDate.year, title: opts.media.englishTitle, url: '', subOrDub: 'sub' }]; }\n  async findEpisodes(id) { return []; }\n  async findEpisodeServer(e, s) { return {}; }\n}\n",
    )
    .unwrap();
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let out = Process::new(env!("CARGO_BIN_EXE_anix"))
        .args(["--cli", "dev", "ext", "run", payload.to_str().unwrap(), "search", "Frieren", "--anilist", "154587", "--year", "2023", "--alt", "Sousou no Frieren", "--quiet"])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("anix runs");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{} {}", stdout, String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("media-154587-2023"), "the id and year reached the extension: {}", stdout);
    assert!(stdout.contains("Sousou no Frieren"), "the other title reached the extension: {}", stdout);
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0, "no data, config or cache folder was created");
    std::fs::remove_dir_all(&dir).unwrap();
}
