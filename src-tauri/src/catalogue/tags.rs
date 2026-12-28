//! AniList's tag list for Discover's theme filters, kept for a week.

use super::{simulated_down, timed, Catalogue, Source};
use crate::db::current_unix_timestamp;
use crate::offline::{self, Kind};
use serde::Serialize;
use serde_json::Value;

const FRESH_S: i64 = 7 * 24 * 3600;
const KEY: &str = "all";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AnimeTag {
    pub name: String,
    pub category: String,
}

/// Well-known themes, for when AniList's list was never read.
const BUILT_IN: [(&str, &str); 31] = [
    ("Anti-Hero", "Cast-Main Cast"),
    ("Female Protagonist", "Cast-Main Cast"),
    ("Male Protagonist", "Cast-Main Cast"),
    ("Demons", "Cast-Traits"),
    ("Detective", "Cast-Traits"),
    ("Gods", "Cast-Traits"),
    ("Idol", "Cast-Traits"),
    ("Tsundere", "Cast-Traits"),
    ("Vampire", "Cast-Traits"),
    ("Villainess", "Cast-Traits"),
    ("School", "Setting-Scene"),
    ("Historical", "Setting-Time"),
    ("Post-Apocalyptic", "Setting-Universe"),
    ("Space", "Setting-Universe"),
    ("Martial Arts", "Theme-Action"),
    ("Swordplay", "Theme-Action"),
    ("Coming of Age", "Theme-Drama"),
    ("Revenge", "Theme-Drama"),
    ("Isekai", "Theme-Fantasy"),
    ("Magic", "Theme-Fantasy"),
    ("Reincarnation", "Theme-Other"),
    ("Super Power", "Theme-Fantasy"),
    ("Video Games", "Theme-Game"),
    ("Military", "Theme-Other-Organisations"),
    ("Found Family", "Theme-Other"),
    ("Survival", "Theme-Other"),
    ("Love Triangle", "Theme-Romance"),
    ("Cyberpunk", "Theme-Sci-Fi"),
    ("Time Manipulation", "Theme-Sci-Fi"),
    ("Cute Girls Doing Cute Things", "Theme-Slice of Life"),
    ("Iyashikei", "Theme-Slice of Life"),
];

/// AniList's list, without adult tags when `hide_adult`. Themes AniList calls spoilers (Time
/// Manipulation, Reincarnation) stay: the list names no title, so choosing one gives nothing away.
fn parse(list: &Value, hide_adult: bool) -> Vec<AnimeTag> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|t| !(hide_adult && t["isAdult"] == true))
        .filter_map(|t| {
            Some(AnimeTag { name: t["name"].as_str()?.to_string(), category: t["category"].as_str()?.to_string() })
        })
        .collect()
}

impl Catalogue {
    /// The saved list while it is fresh, else AniList's, else the saved one however old, else the
    /// built-in one.
    pub async fn anime_tags(&self, hide_adult: bool) -> Vec<AnimeTag> {
        let saved = match &self.pool {
            Some(pool) => offline::load(pool, Kind::Tags, KEY).await.ok().flatten(),
            None => None,
        };
        if let Some((list, at)) = &saved {
            if current_unix_timestamp() - at < FRESH_S {
                return parse(list, hide_adult);
            }
        }
        let source = Source::AniList;
        if !(self.breaker.is_open(source.label()) || simulated_down(source) || self.down.contains(&source)) {
            match timed(source, self.timeout, self.anilist.tags()).await {
                Ok(list) => {
                    if let Some(pool) = &self.pool {
                        if let Err(e) = offline::store(pool, Kind::Tags, KEY, &list).await {
                            tracing::warn!("Could not save the tag list: {}", e);
                        }
                    }
                    return parse(&list, hide_adult);
                }
                Err(e) => tracing::info!("No tag list from AniList: {}", e),
            }
        }
        match saved {
            Some((list, _)) => parse(&list, hide_adult),
            None => BUILT_IN.iter().map(|(n, c)| AnimeTag { name: n.to_string(), category: c.to_string() }).collect(),
        }
    }
}
