//! Helpers shared by every streaming source: episode numbers, title matching and stream headers.
//! Nothing here touches the network.

use anix_lib::models::{AnimeQuery, Category};
use anix_lib::providers::common::{fmt_ep, json_id, json_number};
use anix_lib::providers::manager::{stream_header_map, ProviderManager, NO_PLUGIN_MESSAGE};
use anix_lib::providers::matching::{
    match_score, normalize_title, pick_best, title_similarity, Candidate, MIN_MATCH_SCORE,
};
use serde_json::json;

fn query(title: &str) -> AnimeQuery {
    AnimeQuery::new(1, Some(1), Some(title))
}

// ---------------------------------------------------------------- basics

#[test]
fn category_conversion() {
    assert_eq!(Category::from("sub"), Category::Sub);
    assert_eq!(Category::from("SUB"), Category::Sub);
    assert_eq!(Category::from("dub"), Category::Dub);
    assert_eq!(Category::from("DUB"), Category::Dub);
    assert_eq!(Category::from("unknown"), Category::Sub);
    assert_eq!(Category::Sub.as_str(), "sub");
    assert_eq!(Category::Dub.as_str(), "dub");
}

#[test]
fn episode_numbers_keep_their_fraction() {
    assert_eq!(fmt_ep(1.0), "1");
    assert_eq!(fmt_ep(12.0), "12");
    assert_eq!(fmt_ep(12.5), "12.5");
    assert_eq!(fmt_ep(1061.25), "1061.25");
    assert_eq!(fmt_ep(0.0), "0");
}

// ---------------------------------------------------------------- un-escaping and extraction

// ---------------------------------------------------------------- title matching

#[test]
fn titles_are_normalised_before_comparison() {
    assert_eq!(normalize_title("Shingeki no Kyojin 2nd Season"), "shingeki no kyojin season 2");
    assert_eq!(normalize_title("Shingeki no Kyojin: Season 2"), "shingeki no kyojin season 2");
    assert_eq!(normalize_title("Jujutsu Kaisen (TV)"), "jujutsu kaisen");
    assert_eq!(title_similarity("Jujutsu Kaisen (TV)", "jujutsu kaisen"), 1.0);
}

#[test]
fn sequels_and_movies_do_not_match_the_series() {
    assert!(title_similarity("One Piece", "One Piece Movie 01") < MIN_MATCH_SCORE);
    assert!(title_similarity("Shingeki no Kyojin Season 2", "Shingeki no Kyojin") < MIN_MATCH_SCORE);
    assert!(title_similarity("Jujutsu Kaisen", "Jujutsu Kaisen 2nd Season") < MIN_MATCH_SCORE);
    assert!(title_similarity("Mob Psycho 100", "Mob Psycho 100 II") < MIN_MATCH_SCORE);
    assert!(title_similarity("Naruto", "Boruto") < MIN_MATCH_SCORE);
}

#[test]
fn best_candidate_wins_over_first_candidate() {
    let q = query("Shingeki no Kyojin Season 2");
    let candidates = vec![
        Candidate::new("s1", vec!["Shingeki no Kyojin".to_string()]),
        Candidate::new("s2", vec!["Shingeki no Kyojin 2nd Season".to_string()]),
        Candidate::new("s3", vec!["Shingeki no Kyojin Season 3".to_string()]),
    ];
    assert_eq!(pick_best(&q, candidates), Some("s2"));

    let only_wrong = vec![Candidate::new("s1", vec!["Shingeki no Kyojin".to_string()])];
    assert_eq!(pick_best(&q, only_wrong), None, "a different season must not be accepted");
    assert_eq!(pick_best::<&str>(&q, Vec::new()), None);
}

#[test]
fn year_and_episode_count_break_ties_between_same_titles() {
    let mut q = query("Hunter x Hunter");
    q.year = Some(2011);
    q.episodes = Some(148);
    let titles = vec!["Hunter x Hunter".to_string()];
    assert!(match_score(&q, &titles, Some(1999), Some(62)) < MIN_MATCH_SCORE);
    assert!(match_score(&q, &titles, Some(2011), Some(148)) >= MIN_MATCH_SCORE);
    // Facts the site does not state are not held against the candidate.
    assert!(match_score(&q, &titles, None, None) >= MIN_MATCH_SCORE);

    let candidates = vec![
        Candidate { item: "1999", titles: titles.clone(), year: Some(1999), episodes: Some(62) },
        Candidate { item: "2011", titles: titles.clone(), year: Some(2011), episodes: Some(148) },
    ];
    assert_eq!(pick_best(&q, candidates), Some("2011"));
}

#[test]
fn alternative_titles_from_the_query_are_used() {
    let mut q = query("Sousou no Frieren");
    let titles = vec!["Frieren: Beyond Journey's End".to_string()];
    assert!(match_score(&q, &titles, None, None) < MIN_MATCH_SCORE);
    q.add_title("Frieren: Beyond Journey's End");
    assert_eq!(match_score(&q, &titles, None, None), 1.0);
}

// ---------------------------------------------------------------- stream headers

#[test]
fn custom_headers_never_duplicate_the_referer() {
    let mut stream = anix_lib::models::StreamItem::new(
        "https://cdn.example/x.m3u8".to_string(),
        "hls".to_string(),
        None,
        None,
        Some("https://site.example/".to_string()),
        true,
    );
    let mut custom = std::collections::HashMap::new();
    custom.insert("Referer".to_string(), "https://embed.example/v/1".to_string());
    custom.insert("X-Token".to_string(), "t".to_string());
    stream.headers = Some(custom);
    stream.origin = Some("https://explicit.example".to_string());

    let headers = stream_header_map(&stream);
    assert_eq!(headers.get_all("referer").iter().count(), 1);
    assert_eq!(headers.get("referer").unwrap(), "https://embed.example/v/1");
    assert_eq!(headers.get("origin").unwrap(), "https://explicit.example");
    assert_eq!(headers.get("x-token").unwrap(), "t");
}

#[test]
fn an_empty_origin_header_sends_a_referer_without_an_origin() {
    let mut stream = anix_lib::models::StreamItem::new(
        "https://cdn.example/x.m3u8".to_string(),
        "hls".to_string(),
        None,
        None,
        Some("https://site.example/".to_string()),
        true,
    );
    stream.headers = Some([("Origin".to_string(), String::new())].into());

    let headers = stream_header_map(&stream);
    assert_eq!(headers.get("referer").unwrap(), "https://site.example/");
    assert!(headers.get("origin").is_none());
}

// ---------------------------------------------------------------- reading site data

#[test]
fn ids_and_numbers_are_read_whether_sent_as_text_or_as_numbers() {
    assert_eq!(json_id(&json!(36396)).as_deref(), Some("36396"));
    assert_eq!(json_id(&json!(" abc ")).as_deref(), Some("abc"));
    assert_eq!(json_id(&json!("")), None);
    assert_eq!(json_id(&json!(null)), None);
    assert_eq!(json_number(&json!("12.5")), Some(12.5));
    assert_eq!(json_number(&json!(3)), Some(3.0));
    assert_eq!(json_number(&json!("three")), None);
}

// ---------------------------------------------------------------- without plugins

#[tokio::test]
async fn a_manager_without_plugins_has_nothing_to_offer_and_says_so() {
    let manager = ProviderManager::new();
    assert!(manager.provider_names().is_empty());
    assert!(manager.get_all_episodes(21, None, Some("One Piece".to_string())).await.unwrap().is_empty());
    let error = manager
        .get_sources_for_episode(21, None, 1.0, "sub", Some("One Piece".to_string()), None)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), NO_PLUGIN_MESSAGE);
}

// ------------------------------------------------ continuous season numbering

#[test]
fn continuous_numbering_is_found_by_shape() {
    use anix_lib::providers::matching::continuous_offset;
    let list: Vec<f64> = (49..=60).map(f64::from).collect();
    assert_eq!(continuous_offset(&list, Some(12)), Some(48.0));
    // Normal list: starts at 1.
    let normal: Vec<f64> = (1..=12).map(f64::from).collect();
    assert_eq!(continuous_offset(&normal, Some(12)), None);
    // Unknown episode count: never shifted.
    assert_eq!(continuous_offset(&list, None), None);
    // Starting at 2 is an ordinary list; a list one longer than the season is left alone too.
    for (a, b, n) in [(2, 12, 12), (2, 25, 25), (1, 12, 12), (48, 60, 12)] {
        let l: Vec<f64> = (a..=b).map(f64::from).collect();
        assert_eq!(continuous_offset(&l, Some(n)), None);
    }
    let split: Vec<f64> = (13..=25).map(f64::from).collect();
    assert_eq!(continuous_offset(&split, Some(13)), Some(12.0));
    // A recent-episodes window of a long show does not span the season's count.
    let window: Vec<f64> = (1100..=1110).map(f64::from).collect();
    assert_eq!(continuous_offset(&window, Some(24)), None);
}

#[test]
fn saved_numbers_find_their_season_episode() {
    use anix_lib::models::EpisodeItem;
    use anix_lib::providers::matching::season_number_for;
    let list: Vec<EpisodeItem> = (1..=12)
        .map(|n| {
            let mut ep = EpisodeItem::new(format!("e{n}"), f64::from(n), None, None, false);
            ep.raw_number = Some(f64::from(n + 48));
            ep
        })
        .collect();
    assert_eq!(season_number_for(50.0, &list, Some(12)), 2.0, "a saved site number maps to its season episode");
    assert_eq!(season_number_for(5.0, &list, Some(12)), 5.0, "a season number stays");
    assert_eq!(season_number_for(99.0, &list, Some(12)), 99.0, "unknown numbers stay");
    // Overlap: site numbers 3..14. Season numbers win, so a saved 5 is season 5.
    let overlap: Vec<EpisodeItem> = (1..=12)
        .map(|n| {
            let mut ep = EpisodeItem::new(format!("e{n}"), f64::from(n), None, None, false);
            ep.raw_number = Some(f64::from(n + 2));
            ep
        })
        .collect();
    assert_eq!(season_number_for(5.0, &overlap, Some(12)), 5.0);
    assert_eq!(season_number_for(14.0, &overlap, Some(12)), 12.0);
}

#[test]
fn a_number_inside_the_season_is_never_a_site_number() {
    use anix_lib::models::EpisodeItem;
    use anix_lib::providers::matching::season_number_for;
    // A partial dub list 13..20 of a 24-episode season, offset 12: dub 13 is season 13.
    let dub: Vec<EpisodeItem> = (1..=8)
        .map(|n| {
            let mut ep = EpisodeItem::new(format!("d{n}"), f64::from(n), None, None, false);
            ep.raw_number = Some(f64::from(n + 12));
            ep
        })
        .collect();
    assert_eq!(season_number_for(13.0, &dub, Some(24)), 13.0);
    assert_eq!(season_number_for(13.0, &dub, None), 1.0, "without a total the site number is all there is");
}
