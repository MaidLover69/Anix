use crate::clients::app_settings;
use crate::error::AppError;
use crate::models::{AiringEntry, CoverImage, Media, MediaTitle, RelationLink};
use reqwest::header::RETRY_AFTER;
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::time::Duration;

pub const ANILIST_GRAPHQL_URL: &str = "https://graphql.anilist.co";

const MEDIA_FRAGMENT: &str = r#"
id
idMal
title {
    romaji
    english
    native
    userPreferred
}
coverImage {
    large
    extraLarge
    color
}
bannerImage
description
format
season
seasonYear
episodes
duration
status
averageScore
meanScore
popularity
favourites
isAdult
genres
relations {
    edges {
        relationType
        node {
            id
            format
            relations {
                edges {
                    relationType
                    node {
                        id
                        format
                    }
                }
            }
        }
    }
}
"#;

const MEDIA_DETAILS_QUERY: &str = r#"
query ($id: Int) {
    Media(id: $id, type: ANIME) {
        id
        idMal
        title {
            romaji
            english
            native
            userPreferred
        }
        coverImage {
            large
            extraLarge
            color
        }
        bannerImage
        description
        format
        season
        seasonYear
        episodes
        duration
        status
        averageScore
        meanScore
        popularity
        favourites
        isAdult
        genres
        startDate { year month day }
        endDate { year month day }
        tags { name rank isMediaSpoiler }
        nextAiringEpisode {
            id
            airingAt
            timeUntilAiring
            episode
        }
        studios {
            edges {
                isMain
                node {
                    id
                    name
                }
            }
        }
        trailer {
            id
            site
            thumbnail
        }
        characters(sort: [ROLE, RELEVANCE], perPage: 18) {
            edges {
                role
                node {
                    id
                    name {
                        full
                        native
                    }
                    image {
                        large
                        medium
                    }
                }
                voiceActors(language: JAPANESE) {
                    id
                    name {
                        full
                        native
                    }
                    image {
                        large
                        medium
                    }
                    languageV2
                }
            }
        }
        relations {
            edges {
                relationType
                node {
                    id
                    idMal
                    title {
                        romaji
                        english
                        native
                        userPreferred
                    }
                    coverImage {
                        large
                        extraLarge
                        color
                    }
                    format
                    status
                    averageScore
                    seasonYear
                }
            }
        }
        recommendations(sort: [RATING_DESC], perPage: 15) {
            nodes {
                mediaRecommendation {
                    id
                    idMal
                    title {
                        romaji
                        english
                        native
                        userPreferred
                    }
                    coverImage {
                        large
                        extraLarge
                        color
                    }
                    format
                    status
                    averageScore
                    seasonYear
                    isAdult
                    relations {
                        edges {
                            relationType
                            node {
                                id
                                format
                            }
                        }
                    }
                }
            }
        }
    }
}
"#;

/// The facts about an anime that provider search results are matched against.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaHint {
    pub id_mal: Option<i64>,
    /// Romaji first, then English, then synonyms.
    pub titles: Vec<String>,
    pub english: Option<String>,
    pub year: Option<i32>,
    pub episodes: Option<i32>,
    pub format: Option<String>,
}

const MEDIA_HINT_QUERY: &str = r#"
query ($id: Int) {
    Media(id: $id, type: ANIME) {
        idMal
        title {
            romaji
            english
        }
        synonyms
        seasonYear
        startDate {
            year
        }
        episodes
        format
    }
}
"#;

pub fn parse_media_hint(media: &Value) -> MediaHint {
    let mut titles: Vec<String> = Vec::new();
    let mut push = |value: &Value| {
        if let Some(title) = value.as_str().map(str::trim).filter(|t| !t.is_empty()) {
            if !titles.iter().any(|t| t.eq_ignore_ascii_case(title)) {
                titles.push(title.to_string());
            }
        }
    };
    push(&media["title"]["romaji"]);
    push(&media["title"]["english"]);
    if let Some(synonyms) = media["synonyms"].as_array() {
        for synonym in synonyms.iter().take(6) {
            push(synonym);
        }
    }

    MediaHint {
        id_mal: media["idMal"].as_i64(),
        titles,
        english: media["title"]["english"]
            .as_str()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(String::from),
        year: media["seasonYear"]
            .as_i64()
            .or_else(|| media["startDate"]["year"].as_i64())
            .map(|y| y as i32),
        episodes: media["episodes"].as_i64().map(|e| e as i32),
        format: media["format"].as_str().map(String::from),
    }
}

pub async fn fetch_media_hint(client: &Client, id: i64) -> Result<MediaHint, AppError> {
    let body = json!({ "query": MEDIA_HINT_QUERY, "variables": { "id": id } });
    let data = post_graphql(client, &body, None).await?;
    let media = &data["Media"];
    if media.is_null() {
        return Err(AppError::Parse(format!("Anime with ID {} not found", id)));
    }
    Ok(parse_media_hint(media))
}

fn first_graphql_error(json: &Value) -> Option<(String, Option<u64>)> {
    let first = json.get("errors")?.as_array()?.first()?;
    let message = first.get("message").and_then(Value::as_str).unwrap_or("unknown error");
    Some((message.to_string(), first.get("status").and_then(Value::as_u64)))
}

/// Turns an AniList HTTP status and body into the `data` object or the error they describe:
/// 429 is a rate limit, 401 (or a GraphQL "Invalid token") an auth failure, 400/404/422 (as
/// the HTTP status or the GraphQL error's) a rejected request, any other failing status or a
/// GraphQL `errors` array without data a network error carrying AniList's message.
pub fn interpret_graphql_response(
    status: u16,
    retry_after_s: Option<u64>,
    body: &str,
) -> Result<Value, AppError> {
    if status == StatusCode::TOO_MANY_REQUESTS.as_u16() {
        return Err(AppError::RateLimited {
            retry_after_s: retry_after_s.unwrap_or(60),
        });
    }

    let json: Option<Value> = serde_json::from_str(body).ok();
    let graphql_error = json.as_ref().and_then(first_graphql_error);

    if let Some((message, error_status)) = &graphql_error {
        if *error_status == Some(429) {
            return Err(AppError::RateLimited {
                retry_after_s: retry_after_s.unwrap_or(60),
            });
        }
        if status == 401 || *error_status == Some(401) || message.eq_ignore_ascii_case("Invalid token") {
            return Err(AppError::AuthRequired);
        }
    } else if status == 401 {
        return Err(AppError::AuthRequired);
    }

    // A request AniList refuses (bad variables such as an id beyond 32 bits, or a record it
    // does not have) is not an outage: a `Parse` error, which neither pauses AniList nor counts
    // as offline. 403 ("API disabled"), 5xx and the rest still do.
    let ok_status = (200..300).contains(&status);
    let data = json.as_ref().and_then(|j| j.get("data")).filter(|d| d.is_object());
    let refused = if ok_status { graphql_error.as_ref().and_then(|(_, s)| *s) } else { Some(status as u64) };
    let said = graphql_error.as_ref().map(|(m, _)| format!(": {}", m)).unwrap_or_default();
    match refused {
        // A missing record is reported as HTTP 404 with a null field; let the caller see it.
        Some(404) if data.is_some() => return Ok(data.unwrap().clone()),
        Some(404) => return Err(AppError::Parse(format!("AniList: not found (HTTP 404){}", said))),
        Some(code @ (400 | 422)) if !ok_status || data.is_none() => {
            return Err(AppError::Parse(format!("AniList rejected the request (HTTP {}){}", code, said)));
        }
        _ => {}
    }

    if !(200..300).contains(&status) {
        return Err(match graphql_error {
            Some((message, _)) => AppError::Network(format!("AniList HTTP {}: {}", status, message)),
            None => AppError::Network(format!("AniList HTTP {}", status)),
        });
    }

    let json = json.ok_or_else(|| AppError::Parse("AniList sent invalid JSON".to_string()))?;
    match json.get("data") {
        Some(data) if data.is_object() => Ok(data.clone()),
        _ => Err(match graphql_error {
            Some((message, _)) => AppError::Network(format!("AniList error: {}", message)),
            None => AppError::Parse("AniList response has no data".to_string()),
        }),
    }
}

/// Posts a GraphQL request to AniList and returns its `data` object.
pub async fn post_graphql(client: &Client, body: &Value, token: Option<&str>) -> Result<Value, AppError> {
    post_graphql_to(client, ANILIST_GRAPHQL_URL, body, token).await
}

pub async fn post_graphql_to(
    client: &Client,
    url: &str,
    body: &Value,
    token: Option<&str>,
) -> Result<Value, AppError> {
    let mut request = client.post(url).json(body);
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {}", token));
    }
    let response = request.send().await?;
    let status = response.status().as_u16();
    let retry_after_s = response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    let text = response.text().await?;
    interpret_graphql_response(status, retry_after_s, &text)
}

/// The viewer's list entry for one anime.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ListEntryState {
    pub status: String,
    pub progress: i32,
}

/// What list sync needs to know about one anime; `entry` is only filled for a signed-in request.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaListContext {
    pub id_mal: Option<i32>,
    pub episodes: Option<i32>,
    /// AniList `MediaStatus`: FINISHED, RELEASING, NOT_YET_RELEASED, CANCELLED, HIATUS.
    pub media_status: Option<String>,
    pub entry: Option<ListEntryState>,
}

const MEDIA_LIST_CONTEXT_QUERY: &str = r#"
query ($id: Int) {
    Media(id: $id, type: ANIME) {
        idMal
        episodes
        status
        mediaListEntry {
            id
            status
            progress
        }
    }
}
"#;

pub fn parse_media_list_context(media: &Value) -> MediaListContext {
    let entry = &media["mediaListEntry"];
    MediaListContext {
        id_mal: media["idMal"].as_i64().map(|v| v as i32),
        episodes: media["episodes"].as_i64().map(|v| v as i32),
        media_status: media["status"].as_str().map(String::from),
        entry: entry["status"].as_str().map(|status| ListEntryState {
            status: status.to_string(),
            progress: entry["progress"].as_i64().unwrap_or(0) as i32,
        }),
    }
}

pub struct AniListClient {
    client: Client,
    url: String,
}

/// The rank AniList's `tag_in` asks of a tag by default.
const MIN_TAG_RANK: i64 = 18;

/// The tag filters on a node that carries `tags { name rank }`: every wanted tag, no unwanted one.
fn tags_fit(node: &Value, q: &crate::catalogue::model::SearchQuery) -> bool {
    let has = |wanted: &String| {
        node["tags"].as_array().into_iter().flatten().any(|t| {
            t["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(wanted))
                && t["rank"].as_i64().unwrap_or(0) >= MIN_TAG_RANK
        })
    };
    q.tags.iter().all(has) && !q.exclude_tags.iter().any(has)
}

/// Whether a title (romaji, English, native) or a synonym of an AniList media node contains the
/// text, ignoring case.
fn title_has(node: &Value, text: &str) -> bool {
    let text = text.to_lowercase();
    let names = ["romaji", "english", "native"].iter().filter_map(|k| node["title"][*k].as_str());
    let synonyms = node["synonyms"].as_array().into_iter().flatten().filter_map(Value::as_str);
    names.chain(synonyms).any(|name| name.to_lowercase().contains(&text))
}

impl AniListClient {
    pub fn new(client: Client) -> Self {
        Self::with_base_url(client, ANILIST_GRAPHQL_URL)
    }

    /// A client for another GraphQL endpoint (tests point it at a local server).
    pub fn with_base_url(client: Client, url: &str) -> Self {
        Self {
            client,
            url: url.to_string(),
        }
    }

    async fn graphql(&self, body: &Value, token: Option<&str>) -> Result<Value, AppError> {
        post_graphql_to(&self.client, &self.url, body, token).await
    }

    /// MAL id, episode count and airing status of one anime, plus the viewer's list entry when
    /// `access_token` is given. `None` when AniList has no such anime.
    pub async fn list_context(
        &self,
        access_token: Option<&str>,
        media_id: i32,
    ) -> Result<Option<MediaListContext>, AppError> {
        let body = json!({ "query": MEDIA_LIST_CONTEXT_QUERY, "variables": { "id": media_id } });
        let data = self.graphql(&body, access_token).await?;
        let media = &data["Media"];
        if media.is_null() {
            return Ok(None);
        }
        Ok(Some(parse_media_list_context(media)))
    }

    /// A studio's titles in one request; the other filters are applied here with `keeps`
    /// (`Studio.media` has no filters of its own). An unknown studio is an empty list.
    async fn search_studio(&self, studio: &str, q: &crate::catalogue::model::SearchQuery) -> Result<Vec<Media>, AppError> {
                let gql_query = format!(
            r#"
            query ($studio: String, $page: Int, $perPage: Int, $sort: [MediaSort]) {{
                Studio(search: $studio) {{
                    media(page: $page, perPage: $perPage, sort: $sort) {{
                        nodes {{
                            {}
                            synonyms
                            tags {{ name rank }}
                        }}
                    }}
                }}
            }}
            "#,
            MEDIA_FRAGMENT
        );
        let body = json!({
            "query": gql_query,
            "variables": { "studio": studio, "page": q.page.max(1), "perPage": q.per_page.clamp(1, 50), "sort": [q.sort()] }
        });
        let data = self.graphql(&body, None).await?;
        let nodes = data["Studio"]["media"]["nodes"].as_array().cloned().unwrap_or_default();
        Ok(nodes
            .iter()
            .filter(|n| q.text().is_none_or(|t| title_has(n, t)) && tags_fit(n, q))
            .filter_map(|n| parse_media_json(n).ok())
            .filter(|m| q.keeps(m))
            .collect())
    }

    pub async fn search(&self, q: &crate::catalogue::model::SearchQuery) -> Result<Vec<Media>, AppError> {
        if let Some(studio) = q.studio() {
            return self.search_studio(studio, q).await;
        }
        let gql_query = format!(
            r#"
            query ($page: Int, $perPage: Int, $search: String, $genre_in: [String], $genre_not_in: [String], $format: MediaFormat, $status: MediaStatus, $sort: [MediaSort], $isAdult: Boolean, $averageScore_greater: Int, $seasonYear: Int, $season: MediaSeason, $format_in: [MediaFormat], $tag_in: [String], $tag_not_in: [String], $startDate_greater: FuzzyDateInt, $startDate_lesser: FuzzyDateInt, $episodes_greater: Int, $episodes_lesser: Int, $popularity_lesser: Int) {{
                Page(page: $page, perPage: $perPage) {{
                    media(search: $search, genre_in: $genre_in, genre_not_in: $genre_not_in, format: $format, status: $status, sort: $sort, type: ANIME, isAdult: $isAdult, averageScore_greater: $averageScore_greater, seasonYear: $seasonYear, season: $season, format_in: $format_in, tag_in: $tag_in, tag_not_in: $tag_not_in, startDate_greater: $startDate_greater, startDate_lesser: $startDate_lesser, episodes_greater: $episodes_greater, episodes_lesser: $episodes_lesser, popularity_lesser: $popularity_lesser) {{
                        {}
                    }}
                }}
            }}
            "#,
            MEDIA_FRAGMENT
        );

        let mut variables = serde_json::Map::new();
        variables.insert("page".to_string(), json!(q.page));
        variables.insert("perPage".to_string(), json!(q.per_page));

        if let Some(text) = q.text() {
            variables.insert("search".to_string(), json!(text));
        }
        if !q.genres.is_empty() {
            variables.insert("genre_in".to_string(), json!(q.genres));
        }
        if !q.exclude_genres.is_empty() {
            variables.insert("genre_not_in".to_string(), json!(q.exclude_genres));
        }
        if let Some(f) = q.format.as_deref().filter(|f| !f.trim().is_empty()) {
            variables.insert("format".to_string(), json!(f));
        }
        if let Some(s) = q.status.as_deref().filter(|s| !s.trim().is_empty()) {
            variables.insert("status".to_string(), json!(s));
        }
        // AniList's filter is "greater than", so one less keeps the minimum itself.
        if let Some(min) = q.min_score {
            variables.insert("averageScore_greater".to_string(), json!(min - 1));
        }
        if let Some(year) = q.year {
            variables.insert("seasonYear".to_string(), json!(year));
        }
        if let Some(season) = q.season.as_deref() {
            variables.insert("season".to_string(), json!(season));
        }
        for (name, list) in [("format_in", &q.formats), ("tag_in", &q.tags), ("tag_not_in", &q.exclude_tags)] {
            if !list.is_empty() {
                variables.insert(name.to_string(), json!(list));
            }
        }
        // All of AniList's bounds are exclusive; a date is YYYYMMDD with zeros for unknown parts.
        for (name, value) in [
            ("startDate_greater", q.year_from.map(|y| y * 10_000 - 1)),
            ("startDate_lesser", q.year_to.map(|y| (y + 1) * 10_000)),
            ("episodes_greater", q.min_episodes.map(|n| n - 1)),
            ("episodes_lesser", q.max_episodes.map(|n| n + 1)),
            ("popularity_lesser", q.max_popularity.map(|n| n + 1)),
        ] {
            if let Some(value) = value {
                variables.insert(name.to_string(), json!(value));
            }
        }
        variables.insert("sort".to_string(), json!([q.sort()]));
        if q.hide_adult {
            variables.insert("isAdult".to_string(), json!(false));
        }

        let body = json!({
            "query": gql_query,
            "variables": variables
        });

        let data = self.graphql(&body, None).await?;
        let media_arr = data["Page"]["media"]
            .as_array()
            .ok_or_else(|| AppError::Parse("Invalid search media array response".to_string()))?;

        let mut list = Vec::new();
        for item in media_arr {
            if let Ok(media) = parse_media_json(item) {
                list.push(media);
            }
        }
        Ok(list)
    }

    /// Every tag AniList knows, as it sends them (`name category isAdult isGeneralSpoiler`).
    pub async fn tags(&self) -> Result<Value, AppError> {
        let body = json!({ "query": "query { MediaTagCollection { name category isAdult isGeneralSpoiler } }" });
        let mut data = self.graphql(&body, None).await?;
        match data["MediaTagCollection"].take() {
            list @ Value::Array(_) => Ok(list),
            _ => Err(AppError::Parse("Invalid tag list response".to_string())),
        }
    }

    pub async fn fetch_details(&self, id: i64) -> Result<serde_json::Value, AppError> {
        let body = json!({
            "query": MEDIA_DETAILS_QUERY,
            "variables": {
                "id": id
            }
        });

        let data = self.graphql(&body, None).await?;
        let media_obj = &data["Media"];
        if media_obj.is_null() {
            return Err(AppError::Parse(format!("Anime with ID {} not found", id)));
        }
        Ok(media_obj.clone())
    }

    pub async fn get_viewer(&self, access_token: &str) -> Result<crate::models::Viewer, AppError> {
        let query = r#"
            query {
                Viewer {
                    id
                    name
                    avatar {
                        large
                    }
                    statistics {
                        anime {
                            count
                            episodesWatched
                            minutesWatched
                            meanScore
                        }
                    }
                }
            }
        "#;

        let body = json!({ "query": query });
        let data = self.graphql(&body, Some(access_token)).await?;
        let viewer_val = &data["Viewer"];
        if viewer_val.is_null() {
            return Err(AppError::Parse("Viewer query returned null".to_string()));
        }

        let id = viewer_val["id"].as_i64().unwrap_or(0) as i32;
        let name = viewer_val["name"].as_str().unwrap_or("").to_string();
        let avatar_url = viewer_val["avatar"]["large"].as_str().map(String::from);
        let anime_stats = &viewer_val["statistics"]["anime"];
        let anime_count = anime_stats["count"].as_i64().unwrap_or(0) as i32;
        let episodes_watched = anime_stats["episodesWatched"].as_i64().unwrap_or(0) as i32;
        let minutes_watched = anime_stats["minutesWatched"].as_i64().unwrap_or(0);
        let mean_score = anime_stats["meanScore"].as_f64().unwrap_or(0.0);

        Ok(crate::models::Viewer {
            id,
            name,
            avatar_url,
            anime_count,
            episodes_watched,
            minutes_watched,
            mean_score,
        })
    }

    pub async fn get_user_library(
        &self,
        access_token: &str,
        user_id: i32,
        status_filter: Option<String>,
    ) -> Result<Vec<crate::models::MediaListEntry>, AppError> {
        let query = r#"
            query ($userId: Int, $status: MediaListStatus) {
                MediaListCollection(userId: $userId, type: ANIME, status: $status) {
                    lists {
                        name
                        status
                        entries {
                            id
                            mediaId
                            status
                            progress
                            score(format: POINT_10_DECIMAL)
                            media {
                                id
                                title {
                                    userPreferred
                                    english
                                    romaji
                                }
                                coverImage {
                                    large
                                    extraLarge
                                }
                                format
                                episodes
                                averageScore
                            }
                        }
                    }
                }
            }
        "#;

        let mut variables = serde_json::Map::new();
        variables.insert("userId".to_string(), json!(user_id));
        if let Some(ref s) = status_filter {
            if !s.trim().is_empty() {
                variables.insert("status".to_string(), json!(s));
            }
        }

        let body = json!({
            "query": query,
            "variables": variables
        });

        let data = self.graphql(&body, Some(access_token)).await?;
        let lists = data["MediaListCollection"]["lists"]
            .as_array()
            .cloned()
            .unwrap_or_default();

        let mut result = Vec::new();
        // An entry that is also on a custom list is returned once per list.
        let mut seen = std::collections::HashSet::new();
        for list in lists {
            if let Some(entries) = list["entries"].as_array() {
                for item in entries {
                    let entry_id = item["id"].as_i64().unwrap_or(0) as i32;
                    if !seen.insert(entry_id) {
                        continue;
                    }
                    let media_id = item["mediaId"].as_i64().unwrap_or(0) as i32;
                    let progress = item["progress"].as_i64().unwrap_or(0) as i32;
                    let score = item["score"].as_f64().unwrap_or(0.0);
                    let status_str = item["status"].as_str().map(String::from);

                    let media_val = &item["media"];
                    let title = media_val["title"]["userPreferred"]
                        .as_str()
                        .or_else(|| media_val["title"]["english"].as_str())
                        .or_else(|| media_val["title"]["romaji"].as_str())
                        .map(String::from);
                    let cover = media_val["coverImage"]["extraLarge"]
                        .as_str()
                        .or_else(|| media_val["coverImage"]["large"].as_str())
                        .map(String::from);
                    let format_str = media_val["format"].as_str().map(String::from);
                    let total_episodes = media_val["episodes"].as_i64().map(|v| v as i32);
                    let average_score = media_val["averageScore"].as_i64().map(|v| v as i32);

                    result.push(crate::models::MediaListEntry {
                        id: if media_id > 0 { media_id } else { entry_id },
                        progress,
                        score,
                        status: status_str,
                        title,
                        cover,
                        format_str,
                        total_episodes,
                        average_score,
                    });
                }
            }
        }

        Ok(result)
    }

    pub async fn save_list_entry(
        &self,
        access_token: &str,
        media_id: i32,
        status: Option<String>,
        progress: Option<i32>,
        score: Option<f64>,
    ) -> Result<crate::models::MediaListEntry, AppError> {
        let mutation = r#"
            mutation ($mediaId: Int, $status: MediaListStatus, $progress: Int, $scoreRaw: Int) {
                SaveMediaListEntry(mediaId: $mediaId, status: $status, progress: $progress, scoreRaw: $scoreRaw) {
                    id
                    mediaId
                    status
                    progress
                    score(format: POINT_10_DECIMAL)
                }
            }
        "#;

        let mut variables = serde_json::Map::new();
        variables.insert("mediaId".to_string(), json!(media_id));
        if let Some(ref s) = status {
            variables.insert("status".to_string(), json!(s));
        }
        if let Some(p) = progress {
            variables.insert("progress".to_string(), json!(p));
        }
        if let Some(sc) = score {
            // 0-10 here; `scoreRaw` is 0-100 whatever score format the account uses.
            variables.insert("scoreRaw".to_string(), json!((sc * 10.0).round() as i64));
        }

        let body = json!({
            "query": mutation,
            "variables": variables
        });

        let data = self.graphql(&body, Some(access_token)).await?;
        let entry_val = &data["SaveMediaListEntry"];
        if entry_val.is_null() {
            return Err(AppError::Parse("SaveMediaListEntry returned null".to_string()));
        }

        let id = entry_val["mediaId"].as_i64().unwrap_or(media_id as i64) as i32;
        let res_progress = entry_val["progress"].as_i64().unwrap_or(0) as i32;
        let res_score = entry_val["score"].as_f64().unwrap_or(0.0);
        let res_status = entry_val["status"].as_str().map(String::from);

        Ok(crate::models::MediaListEntry {
            id,
            progress: res_progress,
            score: res_score,
            status: res_status,
            title: None,
            cover: None,
            format_str: None,
            total_episodes: None,
            average_score: None,
        })
    }

    pub async fn fetch_airing_schedule(&self, from_ts: i64, to_ts: i64) -> Result<Vec<AiringEntry>, AppError> {
        Ok(self.fetch_airing_schedule_within(from_ts, to_ts, Duration::MAX).await?.0)
    }

    /// Like [`Self::fetch_airing_schedule`], but stops reading pages once `budget` is used up.
    /// The flag is true when pages were left unread, so the entries are not the whole window.
    pub async fn fetch_airing_schedule_within(
        &self,
        from_ts: i64,
        to_ts: i64,
        budget: Duration,
    ) -> Result<(Vec<AiringEntry>, bool), AppError> {
        /// 50 airings a page; a week is a few hundred.
        const MAX_SCHEDULE_PAGES: i32 = 20;
        const AIRING_SCHEDULE_QUERY: &str = r#"
        query ($from: Int, $to: Int, $page: Int) {
            Page(page: $page, perPage: 50) {
                pageInfo {
                    hasNextPage
                }
                airingSchedules(airingAt_greater: $from, airingAt_lesser: $to, sort: TIME) {
                    id
                    airingAt
                    episode
                    media {
                        id
                        title {
                            english
                            userPreferred
                            romaji
                        }
                        coverImage {
                            extraLarge
                            large
                        }
                        bannerImage
                        format
                        duration
                        averageScore
                        isAdult
                    }
                }
            }
        }
        "#;

        let hide_adult = app_settings::current().hide_adult_content;
        let mut all_entries = Vec::new();
        let mut page = 1;
        let started = std::time::Instant::now();

        loop {
            let remaining = budget.saturating_sub(started.elapsed());
            if page > 1 && remaining.is_zero() {
                return Ok((all_entries, true));
            }
            let body = json!({
                "query": AIRING_SCHEDULE_QUERY,
                "variables": {
                    "from": from_ts,
                    "to": to_ts,
                    "page": page,
                }
            });

            let data = match tokio::time::timeout(remaining, self.graphql(&body, None)).await {
                Ok(data) => data?,
                Err(_) if page > 1 => return Ok((all_entries, true)),
                Err(_) => return Err(AppError::Network("AniList timed out".to_string())),
            };
            let page_data = &data["Page"];
            let schedules = page_data["airingSchedules"]
                .as_array()
                .ok_or_else(|| AppError::Parse("Failed to parse airingSchedules".to_string()))?;

            for s in schedules {
                let id = s["id"].as_i64().unwrap_or(0);
                let airing_at = s["airingAt"].as_i64().unwrap_or(0);
                let episode = s["episode"].as_i64().unwrap_or(0) as i32;

                let media = &s["media"];
                if hide_adult && media["isAdult"].as_bool().unwrap_or(false) {
                    continue;
                }
                let media_id = media["id"].as_i64().unwrap_or(0);

                let title_val = &media["title"];
                let media_title = title_val["english"]
                    .as_str()
                    .or_else(|| title_val["userPreferred"].as_str())
                    .or_else(|| title_val["romaji"].as_str())
                    .unwrap_or("Untitled")
                    .to_string();

                let cover_val = &media["coverImage"];
                let cover_image = cover_val["extraLarge"]
                    .as_str()
                    .or_else(|| cover_val["large"].as_str())
                    .map(String::from);

                let banner_image = media["bannerImage"].as_str().map(String::from);
                let format = media["format"].as_str().map(String::from);
                let duration = media["duration"].as_i64().map(|v| v as i32);
                let average_score = media["averageScore"].as_i64().map(|v| v as i32);

                all_entries.push(AiringEntry {
                    id,
                    airing_at,
                    episode,
                    media_id,
                    media_title,
                    cover_image,
                    banner_image,
                    format,
                    duration,
                    average_score,
                });
            }

            let has_next_page = page_data["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false);
            if !has_next_page {
                break;
            }
            if page >= MAX_SCHEDULE_PAGES {
                // More pages exist: the week is cut off, so it must not be cached as complete.
                return Ok((all_entries, true));
            }
            page += 1;
        }

        Ok((all_entries, false))
    }
}

/// The ids and formats a list result links to, for telling series apart.
/// Relation types that keep a title in the same series (matches `SERIES_RELATIONS` in src/lib/series.ts).
const SERIES_RELATIONS: [&str; 8] = ["PREQUEL", "SEQUEL", "SIDE_STORY", "PARENT", "ALTERNATIVE", "SUMMARY", "COMPILATION", "CONTAINS"];
const PRINT_FORMATS: [&str; 3] = ["MANGA", "NOVEL", "ONE_SHOT"];

fn relation_link(edge: &Value) -> Option<RelationLink> {
    Some(RelationLink {
        relation_type: edge["relationType"].as_str().map(String::from),
        id: i32::try_from(edge["node"]["id"].as_i64()?).ok()?,
        format: edge["node"]["format"].as_str().map(String::from),
    })
}

fn is_series_link(link: &RelationLink) -> bool {
    SERIES_RELATIONS.contains(&link.relation_type.as_deref().unwrap_or(""))
        && !PRINT_FORMATS.contains(&link.format.as_deref().unwrap_or(""))
}

/// The ids and formats a list result links to, plus the series links of its series links (one more
/// step, so a film that links only to the season before it still joins the whole series).
fn parse_relation_links(relations: &Value) -> Vec<RelationLink> {
    let mut links = Vec::new();
    for edge in relations["edges"].as_array().into_iter().flatten() {
        let Some(link) = relation_link(edge) else { continue };
        if is_series_link(&link) {
            let next = edge["node"]["relations"]["edges"].as_array().into_iter().flatten();
            links.extend(next.filter_map(relation_link).filter(|l| is_series_link(l) && l.id != link.id));
        }
        links.push(link);
    }
    links
}

pub fn parse_media_json(val: &serde_json::Value) -> Result<Media, AppError> {
    let id = val["id"]
        .as_i64()
        .ok_or_else(|| AppError::Parse("Missing media id".to_string()))? as i32;

    let id_mal = val["idMal"].as_i64().map(|v| v as i32);

    let title_val = &val["title"];
    let title = MediaTitle {
        romaji: title_val["romaji"].as_str().map(String::from),
        english: title_val["english"].as_str().map(String::from),
        native: title_val["native"].as_str().map(String::from),
        user_preferred: title_val["userPreferred"].as_str().map(String::from),
    };

    let cover_val = &val["coverImage"];
    let cover_image = CoverImage {
        large: cover_val["large"].as_str().map(String::from),
        extra_large: cover_val["extraLarge"].as_str().map(String::from),
        color: cover_val["color"].as_str().map(String::from),
    };

    let banner_image = val["bannerImage"].as_str().map(String::from);
    let description = val["description"].as_str().map(String::from);
    let format = val["format"].as_str().map(String::from);
    let season = val["season"].as_str().map(String::from);
    let season_year = val["seasonYear"].as_i64().map(|v| v as i32);
    let episodes = val["episodes"].as_i64().map(|v| v as i32);
    let duration = val["duration"].as_i64().map(|v| v as i32);
    let status = val["status"].as_str().map(String::from);
    let average_score = val["averageScore"].as_i64().map(|v| v as i32);
    let mean_score = val["meanScore"].as_i64().map(|v| v as i32);
    let popularity = val["popularity"].as_i64().map(|v| v as i32);
    let favourites = val["favourites"].as_i64().map(|v| v as i32);
    let is_adult = val["isAdult"].as_bool().unwrap_or(false);

    let genres = val["genres"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let next_airing_episode = if !val["nextAiringEpisode"].is_null() {
        let na = &val["nextAiringEpisode"];
        Some(crate::models::NextAiringEpisode {
            id: na["id"].as_i64().unwrap_or(0) as i32,
            airing_at: na["airingAt"].as_i64().unwrap_or(0),
            time_until_airing: na["timeUntilAiring"].as_i64().unwrap_or(0),
            episode: na["episode"].as_i64().unwrap_or(0) as i32,
        })
    } else {
        None
    };

    Ok(Media {
        id,
        id_mal,
        imdb_id: None,
        title,
        cover_image,
        banner_image,
        description,
        // AniList knows neither MAL's nor IMDb's synopsis or score; those stay unset here.
        synopsis_mal: None,
        synopsis_imdb: None,
        format,
        season,
        season_year,
        episodes,
        duration,
        status,
        average_score,
        score_mal: None,
        rating_imdb: None,
        mean_score,
        popularity,
        favourites,
        is_adult,
        genres,
        next_airing_episode,
        trailer: None,
        characters: Vec::new(),
        relations: parse_relation_links(&val["relations"]),
    })
}
