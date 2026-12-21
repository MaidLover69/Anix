//! A search finishing late must not replace the series match the user confirmed meanwhile.

use anix_lib::db;
use anix_lib::local_library::{self, CandidateTitle, MatchCandidate, MatchStatus, SeriesMatch};

fn candidate(id: i32, name: &str) -> MatchCandidate {
    MatchCandidate {
        id,
        title: CandidateTitle { romaji: Some(name.to_string()), ..Default::default() },
        ..Default::default()
    }
}

#[tokio::test]
async fn a_late_search_result_does_not_replace_a_confirmed_match() {
    // Arrange: the user confirms series "k" while a batch search for it is still running.
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::confirm_match(&pool, "k", candidate(2, "Chosen")).await.unwrap();
    let late = SeriesMatch {
        key: "k".to_string(),
        status: MatchStatus::Auto,
        media: Some(candidate(1, "Guess")),
        candidates: vec![candidate(1, "Guess")],
        updated_at: 5,
    };
    // Act: the batch stores its result.
    let kept = local_library::save_found_match(&pool, &late, false).await.unwrap();
    // Assert: the match handed back to the screen is the confirmed one, not the guess.
    assert_eq!(kept.status, MatchStatus::Confirmed);
    assert_eq!(kept.media.map(|m| m.id), Some(2));
    let stored = local_library::load_matches(&pool, &["k".to_string()]).await.unwrap().remove("k").unwrap();
    assert_eq!(stored.status, MatchStatus::Confirmed);
    assert_eq!(stored.media.map(|m| m.id), Some(2));
}

#[tokio::test]
async fn a_found_match_still_replaces_an_automatic_one() {
    let pool = db::init_db_in_memory().await.unwrap();
    let first = SeriesMatch { key: "k".into(), status: MatchStatus::Auto, media: Some(candidate(1, "A")), candidates: vec![], updated_at: 1 };
    let second = SeriesMatch { media: Some(candidate(3, "B")), updated_at: 2, ..first.clone() };
    local_library::save_found_match(&pool, &first, false).await.unwrap();
    let saved = local_library::save_found_match(&pool, &second, false).await.unwrap();
    assert_eq!(saved.media.map(|m| m.id), Some(3));
    let stored = local_library::load_matches(&pool, &["k".to_string()]).await.unwrap().remove("k").unwrap();
    assert_eq!(stored.media.map(|m| m.id), Some(3));
}

#[tokio::test]
async fn a_forced_search_keeps_a_confirmed_match_but_refreshes_its_candidates() {
    // Arrange: a confirmed series, then "search again" finds other candidates.
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::confirm_match(&pool, "k", candidate(2, "Chosen")).await.unwrap();
    let fresh = SeriesMatch {
        key: "k".to_string(),
        status: MatchStatus::Auto,
        media: Some(candidate(1, "Guess")),
        candidates: vec![candidate(1, "Guess"), candidate(7, "Other")],
        updated_at: 9,
    };
    // Act
    let kept = local_library::save_found_match(&pool, &fresh, true).await.unwrap();
    // Assert: status and media unchanged, candidates new, in the result and in the store.
    let stored = local_library::load_matches(&pool, &["k".to_string()]).await.unwrap().remove("k").unwrap();
    for m in [kept, stored] {
        assert_eq!(m.status, MatchStatus::Confirmed);
        assert_eq!(m.media.map(|c| c.id), Some(2));
        assert_eq!(m.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1, 7]);
    }
}

#[tokio::test]
async fn a_found_auto_guess_never_overwrites_a_confirmed_row_and_confirm_keeps_candidates() {
    // Arrange: confirmed first, then an Auto guess is stored (the slow search finishing late).
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::confirm_match(&pool, "k", candidate(2, "Chosen")).await.unwrap();
    let guess = SeriesMatch { key: "k".into(), status: MatchStatus::Auto, media: Some(candidate(1, "Guess")), candidates: vec![candidate(1, "Guess")], updated_at: 99 };
    // Act
    let out = local_library::save_found_match(&pool, &guess, false).await.unwrap();
    // Assert: the row is still the user's, and what is returned is what is stored.
    let stored = local_library::load_matches(&pool, &["k".to_string()]).await.unwrap().remove("k").unwrap();
    assert_eq!((out.status, out.media.map(|c| c.id)), (MatchStatus::Confirmed, Some(2)));
    assert_eq!((stored.status, stored.media.map(|c| c.id)), (MatchStatus::Confirmed, Some(2)));
    assert_eq!(stored.updated_at, out.updated_at);
    // Confirming another candidate keeps the cached list and puts the choice first when missing.
    local_library::save_found_match(&pool, &SeriesMatch { status: MatchStatus::Auto, ..guess.clone() }, true).await.unwrap();
    let again = local_library::confirm_match(&pool, "k", candidate(5, "New")).await.unwrap();
    assert_eq!(again.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![5, 1]);
    let same = local_library::confirm_match(&pool, "k", candidate(1, "Guess")).await.unwrap();
    assert_eq!(same.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![5, 1]);
}
