use crate::accounts;
use crate::catalogue::tags::AnimeTag;
use crate::catalogue::{SearchQuery, Served, Source};
use crate::db;
use crate::offline;
use crate::models::{Media, MediaListEntry, Viewer};
use crate::state::AppState;
use accounts::oauth::Service;
use accounts::session;
use accounts::sync::{self, SavedEntry};
use serde_json::json;
use tauri::{AppHandle, State};

/// Home screen data. `continue_watching` comes from the local database and is always present.
/// The lists come from the first catalogue that answers (AniList, else its fallbacks). When
/// none can be reached they come from the last saved copy (`stale` is then true and
/// `saved_at` says when it was saved) or are empty, and `error` says why; if there is nothing
/// to show at all, the command fails with that reason instead.
#[tauri::command]
pub async fn fetch_home_data(app: AppHandle, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let hide_adult = crate::clients::app_settings::current().hide_adult_content;
    let queries = ["TRENDING_DESC", "POPULARITY_DESC", "SCORE_DESC", "START_DATE_DESC"]
        .map(|sort| SearchQuery::list(sort, 30, hide_adult));
    let (trending, popular, top_rated, newest, history) = tokio::join!(
        state.catalogue.search(&queries[0]),
        state.catalogue.search(&queries[1]),
        state.catalogue.search(&queries[2]),
        state.catalogue.search(&queries[3]),
        db::get_continue_watching(&state.pool)
    );

    let history = history.unwrap_or_else(|e| {
        tracing::warn!("continue-watching list unavailable: {}", e);
        Default::default()
    });

    let mut error: Option<crate::error::AppError> = None;
    let mut notice: Option<&'static str> = None;
    let mut list_or_empty = |name: &str, result: Result<Served<Vec<Media>>, crate::error::AppError>| match result {
        Ok(served) => {
            notice = notice.or(served.notice());
            Some(served.value)
        }
        Err(e) => {
            tracing::warn!("The {} list failed: {}", name, e);
            error.get_or_insert(e);
            None
        }
    };
    let mut lists = [
        list_or_empty("trending", trending),
        list_or_empty("popular", popular),
        list_or_empty("top rated", top_rated),
        list_or_empty("newest", newest),
    ];
    const NAMES: [&str; 4] = ["trending", "popular", "top_rated", "newest"];
    let home_key = home_cache_key();

    let mut stale = false;
    let mut saved_at: Option<i64> = None;
    match &error {
        None => {
            let saved: serde_json::Map<String, serde_json::Value> = NAMES
                .iter()
                .zip(lists.iter())
                .map(|(name, list)| (name.to_string(), json!(list.as_deref().unwrap_or_default())))
                .collect();
            if let Err(e) = offline::store(&state.pool, offline::Kind::Home, &home_key, &saved.into()).await {
                tracing::warn!("Could not save the home lists for offline use: {}", e);
            }
            offline::mark_served(&app, notice);
        }
        Some(e) if offline::is_offline_error(e) => {
            let served_any = lists.iter().any(Option::is_some);
            if let Ok(Some((saved, at))) = offline::load(&state.pool, offline::Kind::Home, &home_key).await {
                for (name, list) in NAMES.iter().zip(lists.iter_mut()) {
                    if list.is_none() {
                        *list = serde_json::from_value::<Vec<Media>>(saved[*name].clone()).ok();
                    }
                }
                stale = true;
                saved_at = Some(at);
            }
            // A catalogue served the other lists, so the app is not offline.
            if served_any {
                offline::mark_served(&app, notice);
            } else {
                mark_offline_if_all_down(&app, e, saved_at);
            }
        }
        Some(_) => {}
    }

    let [trending, popular, top_rated, newest] = lists.map(Option::unwrap_or_default);
    let nothing_from_anilist =
        trending.is_empty() && popular.is_empty() && top_rated.is_empty() && newest.is_empty();
    let error = error.map(|e| e.to_string());
    if let Some(reason) = &error {
        if nothing_from_anilist && history.is_empty() {
            return Err(reason.clone());
        }
    }

    Ok(json!({
        "trending": trending,
        "popular": popular,
        "top_rated": top_rated,
        "newest": newest,
        "continue_watching": history,
        "error": error,
        "stale": stale,
        "saved_at": saved_at,
    }))
}

/// Says "offline" only when no catalogue could be reached for this read. A failed read while
/// another catalogue still answers (AniList paused while MyAnimeList serves, or one title
/// nobody can look up) shows its error on its own page and leaves the "using MyAnimeList"
/// notice alone.
pub(crate) fn mark_offline_if_all_down(app: &AppHandle, error: &crate::error::AppError, saved_at: Option<i64>) {
    if crate::catalogue::is_all_down(error) {
        offline::mark_offline(app, saved_at);
    }
}

/// The home lists depend on the adult-content setting, so each setting has its own copy.
fn home_cache_key() -> String {
    if crate::clients::app_settings::current().hide_adult_content {
        "home".to_string()
    } else {
        "home+adult".to_string()
    }
}

/// Drops what the page sent for the list and range filters that is out of bounds, as the other
/// arguments of `search_anime` are.
pub fn clean_filters(mut q: SearchQuery) -> SearchQuery {
    const FORMATS: [&str; 7] = ["TV", "TV_SHORT", "MOVIE", "SPECIAL", "OVA", "ONA", "MUSIC"];
    let names = |list: Vec<String>| {
        let mut out: Vec<String> = Vec::new();
        for name in list.iter().map(|n| n.trim()).filter(|n| !n.is_empty() && n.chars().count() <= 60) {
            if out.len() < 20 && !out.iter().any(|known| known == name) {
                out.push(name.to_string());
            }
        }
        out
    };
    q.formats = names(q.formats);
    q.formats.retain(|f| FORMATS.contains(&f.as_str()));
    q.tags = names(q.tags);
    q.exclude_tags = names(q.exclude_tags);
    q.year_from = q.year_from.filter(|y| (1900..=3000).contains(y));
    q.year_to = q.year_to.filter(|y| (1900..=3000).contains(y));
    q.min_episodes = q.min_episodes.filter(|n| (1..=10_000).contains(n));
    q.max_episodes = q.max_episodes.filter(|n| (1..=10_000).contains(n));
    q.max_popularity = q.max_popularity.filter(|n| (1..=10_000_000).contains(n));
    q
}

/// A "did you mean" title for a search that found nothing.
#[tauri::command]
pub async fn suggest_title(state: State<'_, AppState>, query: String) -> Result<Option<String>, String> {
    let hide_adult = crate::clients::app_settings::current().hide_adult_content;
    Ok(state.catalogue.suggest_title(&query, hide_adult).await)
}

/// The tags Discover can filter by.
#[tauri::command]
pub async fn anime_tags(state: State<'_, AppState>) -> Result<Vec<AnimeTag>, String> {
    let hide_adult = crate::clients::app_settings::current().hide_adult_content;
    Ok(state.catalogue.anime_tags(hide_adult).await)
}

/// Anime search, from the first catalogue that answers. Results are saved for offline use;
/// when no catalogue can be reached, the saved results of the same search are returned.
#[tauri::command]
pub async fn search_anime(
    app: AppHandle,
    state: State<'_, AppState>,
    query: Option<String>,
    genres: Option<Vec<String>>,
    format: Option<String>,
    status: Option<String>,
    sort: Option<String>,
    page: Option<i32>,
    per_page: Option<i32>,
    exclude_genres: Option<Vec<String>>,
    min_score: Option<i32>,
    year: Option<i32>,
    season: Option<String>,
    studio: Option<String>,
    collection_id: Option<String>,
    hide_adult: Option<bool>,
    formats: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    exclude_tags: Option<Vec<String>>,
    year_from: Option<i32>,
    year_to: Option<i32>,
    min_episodes: Option<i32>,
    max_episodes: Option<i32>,
    max_popularity: Option<i32>,
) -> Result<Vec<Media>, String> {
    const SEASONS: [&str; 4] = ["WINTER", "SPRING", "SUMMER", "FALL"];
    let request = SearchQuery {
        query,
        genres: genres.unwrap_or_default(),
        format: format.filter(|f| !f.trim().is_empty()),
        status: status.filter(|s| !s.trim().is_empty()),
        sort,
        page: page.unwrap_or(1),
        per_page: per_page.unwrap_or(20),
        // "Surprise me" has its own 18+ switch, which starts at the setting.
        hide_adult: hide_adult.unwrap_or_else(|| crate::clients::app_settings::current().hide_adult_content),
        exclude_genres: exclude_genres.unwrap_or_default(),
        min_score: min_score.filter(|s| (1..=100).contains(s)),
        year: year.filter(|y| (1900..=3000).contains(y)),
        season: season.filter(|s| SEASONS.contains(&s.as_str())),
        studio: studio.map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s.chars().count() <= 80),
        formats: formats.unwrap_or_default(),
        tags: tags.unwrap_or_default(),
        exclude_tags: exclude_tags.unwrap_or_default(),
        year_from,
        year_to,
        min_episodes,
        max_episodes,
        max_popularity,
    };
    let request = clean_filters(request);
    let key = offline::query_key(&request);
    let collection = collection_id.filter(|id| !id.trim().is_empty() && id.len() <= 100);
    match state.catalogue.search(&request).await {
        Ok(served) => {
            let value = json!(served.value);
            let source = Some(served.source.label());
            if let Err(e) = offline::store_from(&state.pool, offline::Kind::Search, &key, &value, source).await {
                tracing::warn!("Could not save search results for offline use: {}", e);
            }
            // A smart collection also keeps its own copy, which the search cache's limit cannot evict.
            if let Some(id) = &collection {
                if let Err(e) = offline::store_from(&state.pool, offline::Kind::Collection, id, &value, source).await {
                    tracing::warn!("Could not save the collection's result: {}", e);
                }
            }
            offline::mark_served(&app, served.notice());
            Ok(served.value)
        }
        Err(e) if offline::is_offline_error(&e) => {
            let mut saved = None;
            if let Some(id) = &collection {
                saved = offline::load(&state.pool, offline::Kind::Collection, id).await.ok().flatten();
            }
            if saved.is_none() {
                saved = offline::load(&state.pool, offline::Kind::Search, &key).await.ok().flatten();
            }
            let parsed = saved.and_then(|(value, at)| {
                serde_json::from_value::<Vec<Media>>(value).ok().map(|list| (list, at))
            });
            match parsed {
                Some((list, at)) => {
                    mark_offline_if_all_down(&app, &e, Some(at));
                    Ok(list)
                }
                None => {
                    mark_offline_if_all_down(&app, &e, None);
                    Err(e.to_string())
                }
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Where a saved copy came from and how old it is, for the "saved page" note. `kind` is
/// `details` (key: the anime id), `search` or `collection`.
#[derive(serde::Serialize)]
pub struct SavedNote {
    pub source: Option<String>,
    pub age_s: i64,
}

#[tauri::command]
pub async fn saved_page_note(state: State<'_, AppState>, kind: String, key: String) -> Result<Option<SavedNote>, String> {
    let kind = match kind.as_str() {
        "details" => offline::Kind::Details,
        "search" => offline::Kind::Search,
        "collection" => offline::Kind::Collection,
        _ => return Ok(None),
    };
    let page = offline::load_saved(&state.pool, kind, &key, crate::db::current_unix_timestamp())
        .await
        .map_err(|e| e.to_string())?;
    Ok(page.map(|p| SavedNote { source: p.source, age_s: p.age_s }))
}

/// How many anime have list changes that wait to be sent to the connected services.
#[tauri::command]
pub async fn waiting_list_changes(state: State<'_, AppState>) -> Result<usize, String> {
    // Nothing waits to be sent when no tracker account is connected.
    let store = accounts::store::AccountStore::open_default()?;
    let connected = [accounts::oauth::Service::AniList, accounts::oauth::Service::Mal, accounts::oauth::Service::Comick]
        .into_iter()
        .any(|service| store.is_connected(service));
    if !connected {
        return Ok(0);
    }
    accounts::sync::waiting_changes(&state.pool).await.map_err(|e| e.to_string())
}

/// The saved copy of one anime's details, without asking any catalogue.
#[tauri::command]
pub async fn saved_anime_details(state: State<'_, AppState>, id: i64) -> Result<Option<serde_json::Value>, String> {
    let saved = offline::load(&state.pool, offline::Kind::Details, &id.to_string()).await;
    Ok(saved.map_err(|e| e.to_string())?.map(|(value, _)| value))
}

/// One anime's details (`id` is an AniList id or a synthetic one, see `catalogue::ids`), in
/// AniList's shape whichever catalogue answered. Saved for offline use; a fallback
/// catalogue's copy does not replace a saved AniList copy, which has more in it.
#[tauri::command]
pub async fn fetch_anime_details(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<serde_json::Value, String> {
    let key = id.to_string();
    match state.catalogue.details(id).await {
        Ok(served) => {
            let keep = served.source == Source::AniList
                || matches!(offline::load(&state.pool, offline::Kind::Details, &key).await, Ok(None));
            if keep {
                if let Err(e) = offline::store_from(&state.pool, offline::Kind::Details, &key, &served.value, Some(served.source.label())).await {
                    tracing::warn!("Could not save anime {} for offline use: {}", id, e);
                }
            }
            // The library keeps the episode count for entries whose details have aged out.
            if let (Ok(id32), Some(n)) = (i32::try_from(id), served.value["episodes"].as_i64().and_then(|n| i32::try_from(n).ok())) {
                if let Err(e) = crate::db::set_watchlist_episodes(&state.pool, id32, Some(n)).await {
                    tracing::warn!("Could not save the episode count of anime {}: {}", id, e);
                }
            }
            offline::mark_served(&app, served.notice());
            Ok(served.value)
        }
        Err(e) => match offline::saved_details(&state.pool, id, &e).await {
            Some((details, at)) => {
                mark_offline_if_all_down(&app, &e, Some(at));
                Ok(details)
            }
            None => {
                mark_offline_if_all_down(&app, &e, None);
                Err(e.to_string())
            }
        },
    }
}

/// Whether AniList data is currently served from the saved copy.
#[tauri::command]
pub async fn get_offline_status() -> Result<offline::OfflineStatus, String> {
    Ok(offline::status())
}

/// The connected AniList account. Fails with a sentence for the user when no account is
/// connected or AniList no longer accepts the saved login.
#[tauri::command]
pub async fn get_anilist_viewer(app: AppHandle, state: State<'_, AppState>) -> Result<Viewer, String> {
    let (store, notifier) = accounts::parts(&app)?;
    let ctx = accounts::context(&state, &store, &notifier);
    let connected = store.is_connected(Service::AniList);
    session::refresh_anilist_profile(&ctx)
        .await
        .map_err(|e| session::error_message(Service::AniList, connected, &e))
}

/// The connected account's anime list, optionally one status only.
#[tauri::command]
pub async fn fetch_anilist_library(
    app: AppHandle,
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<Vec<MediaListEntry>, String> {
    let (store, notifier) = accounts::parts(&app)?;
    let ctx = accounts::context(&state, &store, &notifier);
    let connected = store.is_connected(Service::AniList);
    let entries = async {
        let user_id = session::anilist_viewer_id(&ctx).await?;
        session::with_anilist(&ctx, |token| async move {
            ctx.anilist.get_user_library(&token, user_id, status).await
        })
        .await
    }
    .await;
    entries.map_err(|e| session::error_message(Service::AniList, connected, &e))
}

/// Saves the status, progress and score (0-10) chosen in the library's list editor to AniList
/// and, when connected and they know the anime, to MyAnimeList and Comick (no score there).
#[tauri::command]
pub async fn save_anilist_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: i32,
    status: Option<String>,
    progress: Option<i32>,
    score: Option<f64>,
) -> Result<SavedEntry, String> {
    let (store, notifier) = accounts::parts(&app)?;
    let ctx = accounts::context(&state, &store, &notifier);
    let connected = store.is_connected(Service::AniList);
    sync::save_entry(&ctx, media_id, status, progress, score)
        .await
        .map_err(|e| session::error_message(Service::AniList, connected, &e))
}
