//! A plain fetch must not use up the places for sites the in-app browser keeps: a site is made
//! only for a request the site refused.

mod plugin_support;

use anix_lib::plugins::net::{NetContext, WireRequest};
use anix_lib::web_session::{known_site_for_origin, SessionUse};
use plugin_support::{NoSession, Resp, Site};
use serde_json::json;
use std::sync::Arc;

fn request(url: &str) -> WireRequest {
    serde_json::from_value(json!({ "url": url, "method": "GET" })).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fetch_that_is_answered_does_not_make_a_site() {
    let site = Site::start(|_| Resp::text("fine")).await;
    let net = NetContext::new("plain", Arc::new(NoSession), true);
    let answer = net.perform(request(&site.url("/a")), vec![], SessionUse::Create).await.unwrap();
    assert_eq!(answer.body, b"fine");
    assert!(known_site_for_origin(&site.base()).is_none(), "an answered fetch made a site");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fetch_the_site_refuses_still_makes_one() {
    let site = Site::start(|_| Resp::new(403, "text/html", "<html></html>").with_header("cf-mitigated", "challenge")).await;
    let net = NetContext::new("refused", Arc::new(NoSession), true);
    let _ = net.perform(request(&site.url("/a")), vec![], SessionUse::Create).await;
    assert!(known_site_for_origin(&site.base()).is_some(), "a refused fetch must be listed for Verify");
}
