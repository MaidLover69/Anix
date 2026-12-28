//! "Did you mean": AniList finds nothing for a misspelled title, but Kitsu and MyAnimeList search
//! loosely, so their answers are checked for a title close to what was typed.

use super::model::SearchQuery;
use super::{kitsu, mal, simulated_down, timed, Catalogue, Found, Source};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(4);

impl Catalogue {
    /// A title close to `query`, or `None`. One request to each source at most; a failure here
    /// does not pause the catalogue for the searches that matter.
    pub async fn suggest_title(&self, query: &str, hide_adult: bool) -> Option<String> {
        let query = query.trim();
        if !(4..=100).contains(&query.chars().count()) {
            return None;
        }
        let q = SearchQuery { query: Some(query.to_string()), page: 1, per_page: 5, hide_adult, ..Default::default() };
        for source in [Source::Kitsu, Source::Mal] {
            if self.breaker.is_open(source.label()) || simulated_down(source) || self.down.contains(&source) {
                continue;
            }
            self.pacer.wait(source.label(), source.gap()).await;
            let found: Result<Vec<Found>, _> = timed(source, self.timeout.min(TIMEOUT), async {
                match source {
                    Source::Mal => mal::search(&self.client, &self.urls.mal, crate::commands::mal::MAL_CLIENT_ID, &q).await,
                    _ => kitsu::search(&self.client, &self.urls.kitsu, &q).await,
                }
            })
            .await;
            let Ok(found) = found else { continue };
            let titles: Vec<String> = found
                .into_iter()
                .filter(|f| q.keeps(&f.media))
                .flat_map(|f| {
                    let title = f.media.title;
                    [title.english, title.romaji].into_iter().flatten().chain(f.synonyms)
                })
                .collect();
            if let Some(title) = correction(query, &titles) {
                return Some(title);
            }
        }
        None
    }
}

/// Lower-case letters and digits, single spaces.
fn normalize(text: &str) -> Vec<char> {
    let words: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect();
    words.join(" ").chars().collect()
}

/// Edits (insert, delete, replace, swap of neighbours) from `a` to `b`. Bigram similarity, used
/// for file names, scores a swapped pair of letters in a short title too low for this.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    rows[0] = (0..=b.len()).collect();
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let replace = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = replace.min(rows[i - 1][j] + 1).min(rows[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

/// The title (or the part before its colon) closest to `query`, if it is close enough to be what
/// was meant: one typo in five letters, and not simply what was typed.
pub fn correction(query: &str, titles: &[String]) -> Option<String> {
    let typed = normalize(query);
    if typed.len() < 4 {
        return None;
    }
    let allowed = (typed.len() / 5).max(1);
    titles
        .iter()
        .flat_map(|t| [t.as_str(), t.split(':').next().unwrap_or(t).trim()])
        .map(|t| (distance(&typed, &normalize(t)), t))
        .filter(|(d, _)| (1..=allowed).contains(d))
        .min_by_key(|(d, _)| *d)
        .map(|(_, t)| t.to_string())
}
