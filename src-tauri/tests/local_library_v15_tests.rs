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
        assert_eq!(m.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![2, 1, 7]);
    }
}

async fn exec(pool: &sqlx::SqlitePool, sql: &str) {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_string())).execute(pool).await.unwrap();
}

fn auto_guess() -> SeriesMatch {
    SeriesMatch { key: "k".into(), status: MatchStatus::Auto, media: Some(candidate(1, "Guess")), candidates: vec![candidate(1, "Guess")], updated_at: 99 }
}

#[tokio::test]
async fn a_confirmation_landing_during_the_save_is_not_overwritten() {
    // Arrange: an auto row exists; a trigger confirms media 42 right before the save's write.
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::save_found_match(&pool, &auto_guess(), false).await.unwrap();
    exec(
        &pool,
        "CREATE TRIGGER confirm_meanwhile BEFORE INSERT ON local_library_matches WHEN NEW.status='auto' BEGIN \
         UPDATE local_library_matches SET status='confirmed', anilist_id=42, media_json='{\"id\":42}' \
         WHERE series_key=NEW.series_key; END",
    )
    .await;
    // Act
    local_library::save_found_match(&pool, &auto_guess(), false).await.unwrap();
    // Assert: the row stays the user's.
    let row: (String, i64) = sqlx::query_as("SELECT status, anilist_id FROM local_library_matches WHERE series_key='k'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row, ("confirmed".to_string(), 42));
}

#[tokio::test]
async fn a_found_auto_guess_never_overwrites_a_confirmed_row() {
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::confirm_match(&pool, "k", candidate(2, "Chosen")).await.unwrap();
    let out = local_library::save_found_match(&pool, &auto_guess(), false).await.unwrap();
    let stored = local_library::load_matches(&pool, &["k".to_string()]).await.unwrap().remove("k").unwrap();
    assert_eq!((out.status, out.media.map(|c| c.id)), (MatchStatus::Confirmed, Some(2)));
    assert_eq!((stored.status, stored.media.map(|c| c.id)), (MatchStatus::Confirmed, Some(2)));
}

#[tokio::test]
async fn confirm_keeps_the_cache_and_puts_the_choice_first() {
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::save_found_match(&pool, &auto_guess(), false).await.unwrap();
    let again = local_library::confirm_match(&pool, "k", candidate(5, "New")).await.unwrap();
    assert_eq!(again.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![5, 1]);
    let same = local_library::confirm_match(&pool, "k", candidate(1, "Guess")).await.unwrap();
    assert_eq!(same.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![5, 1]);
}

#[tokio::test]
async fn confirm_into_an_empty_or_damaged_list_still_works() {
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::save_found_match(&pool, &SeriesMatch { candidates: vec![], ..auto_guess() }, false).await.unwrap();
    let empty = local_library::confirm_match(&pool, "k", candidate(5, "New")).await.unwrap();
    assert_eq!(empty.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![5]);
    sqlx::query("UPDATE local_library_matches SET candidates_json = 'not json'").execute(&pool).await.unwrap();
    let damaged = local_library::confirm_match(&pool, "k", candidate(6, "Six")).await.unwrap();
    assert_eq!(damaged.status, MatchStatus::Confirmed);
    assert_eq!(damaged.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![6]);
}

#[tokio::test]
async fn a_refresh_landing_during_confirm_survives() {
    // Arrange: a fresh candidate list is stored right before confirm's write (a trigger does it).
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::save_found_match(&pool, &auto_guess(), false).await.unwrap();
    let fresh = serde_json::to_string(&vec![candidate(77, "Fresh")]).unwrap();
    exec(
        &pool,
        &format!(
            "CREATE TRIGGER refresh_meanwhile BEFORE INSERT ON local_library_matches WHEN NEW.status='confirmed' BEGIN \
             UPDATE local_library_matches SET candidates_json='{}' WHERE series_key=NEW.series_key; END",
            fresh.replace('\'', "''")
        ),
    )
    .await;
    // Act
    let out = local_library::confirm_match(&pool, "k", candidate(5, "New")).await.unwrap();
    // Assert: the fresh list survived, with the choice put first.
    assert_eq!(out.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![5, 77]);
}
