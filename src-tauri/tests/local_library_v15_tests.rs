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
async fn guards_against_the_read_then_write_save_a_confirmation_in_between_is_kept() {
    // Guards against a return of the read-then-write save (it ends 'auto' here).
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
    assert_eq!(stored.updated_at, out.updated_at, "what is returned is what is stored");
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
async fn guards_against_the_read_then_write_confirm_a_refresh_in_between_survives() {
    // Guards against a return of the read-then-write confirm (it writes its stale list back).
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

#[tokio::test]
async fn confirm_replaces_a_stored_list_that_is_not_a_list_of_candidates() {
    for bad in ["{\"a\":1}", "5", "\"text\"", "[\"abc\"]", "[1, null]"] {
        let pool = db::init_db_in_memory().await.unwrap();
        local_library::save_found_match(&pool, &auto_guess(), false).await.unwrap();
        sqlx::query("UPDATE local_library_matches SET candidates_json = ?1").bind(bad).execute(&pool).await.unwrap();
        let out = local_library::confirm_match(&pool, "k", candidate(6, "Six")).await.unwrap();
        assert_eq!(out.status, MatchStatus::Confirmed, "{bad}");
        assert_eq!(out.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![6], "{bad}");
        let (valid, first): (bool, i64) =
            sqlx::query_as("SELECT json_valid(candidates_json), json_extract(candidates_json, '$[0].id') FROM local_library_matches")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(valid && first == 6, "{bad}");
    }
}

fn refreshed(candidates: Vec<MatchCandidate>) -> SeriesMatch {
    SeriesMatch { candidates, ..auto_guess() }
}

#[tokio::test]
async fn a_forced_refresh_that_already_holds_the_pick_does_not_duplicate_it() {
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::confirm_match(&pool, "k", candidate(2, "Chosen")).await.unwrap();
    let out = local_library::save_found_match(&pool, &refreshed(vec![candidate(7, "A"), candidate(2, "Chosen"), candidate(1, "B")]), true)
        .await
        .unwrap();
    assert_eq!(out.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![7, 2, 1]);
}

#[tokio::test]
async fn a_forced_refresh_with_no_results_leaves_just_the_pick() {
    let pool = db::init_db_in_memory().await.unwrap();
    local_library::confirm_match(&pool, "k", candidate(2, "Chosen")).await.unwrap();
    let out = local_library::save_found_match(&pool, &refreshed(vec![]), true).await.unwrap();
    assert_eq!(out.candidates.iter().map(|c| c.id).collect::<Vec<_>>(), vec![2]);
}
