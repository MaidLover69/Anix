//! `dev catalogue search`: one search through the app's catalogue chain, reporting which source
//! answered, how long it took and each source's breaker state. English output only.

use crate::catalogue::model::SearchQuery;
use crate::catalogue::{Catalogue, Source};
use crate::cli::out::{self, Out, EXIT_FAILED, EXIT_OK};
use serde_json::{json, Map, Value};
use std::time::Instant;

/// The sources to treat as down: those named, plus every other one when only `only` is asked.
pub fn down_list(only: Option<Source>, down: &[Source]) -> Vec<Source> {
    match only {
        Some(only) => Source::ALL.into_iter().filter(|s| *s != only).collect(),
        None => down.to_vec(),
    }
}

fn breaker_states(catalogue: &Catalogue) -> Value {
    let states: Map<String, Value> = Source::ALL
        .into_iter()
        .map(|s| (s.label().to_string(), json!(if catalogue.breaker().is_open(s.label()) { "paused" } else { "ready" })))
        .collect();
    Value::Object(states)
}

/// Runs the search and returns the report and whether a catalogue answered.
pub async fn search(catalogue: &Catalogue, text: &str) -> (Value, bool) {
    let query = SearchQuery { query: Some(text.to_string()), page: 1, per_page: 10, hide_adult: false, ..Default::default() };
    let started = Instant::now();
    let result = catalogue.search(&query).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let order: Vec<&str> = catalogue.order().into_iter().map(Source::label).collect();
    match result {
        Ok(served) => {
            let titles: Vec<String> = served.value.iter().filter_map(|m| m.title.english.clone().or_else(|| m.title.romaji.clone())).collect();
            let report = json!({
                "query": text,
                "answered_by": served.source.label(),
                "fallback": served.fallback,
                "results": served.value.len(),
                "titles": titles,
                "elapsed_ms": elapsed_ms,
                "order": order,
                "breaker": breaker_states(catalogue),
            });
            (report, true)
        }
        Err(e) => {
            let report = json!({
                "query": text,
                "error": e.to_string(),
                "elapsed_ms": elapsed_ms,
                "order": order,
                "breaker": breaker_states(catalogue),
            });
            (report, false)
        }
    }
}

pub async fn run(text: &str, only: Option<Source>, down: &[Source], out: Out) -> i32 {
    let client = match crate::clients::http::http_client() {
        Ok(client) => client,
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    // No database: the id-mapping cache stays unused, so this command writes nothing.
    let catalogue = Catalogue::new(client, None).with_down(down_list(only, down));
    let (report, answered) = search(&catalogue, text).await;
    out.emit(&report);
    if answered { EXIT_OK } else { EXIT_FAILED }
}
