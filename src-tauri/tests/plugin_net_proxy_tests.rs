//! A proxy named in the environment must not make every extension fetch fail: the connection
//! goes to the proxy (here on loopback), the address rule still applies to the target.
//! Own test file: the proxy variables are read once per process.

mod plugin_support;

use anix_lib::plugins::net::{NetContext, WireRequest};
use anix_lib::web_session::SessionUse;
use plugin_support::{NoSession, Resp, Site};
use serde_json::json;

fn request(url: &str) -> WireRequest {
    serde_json::from_value(json!({ "url": url, "method": "GET" })).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn fetches_work_through_a_local_proxy_and_private_targets_stay_refused() {
    let proxy = Site::start(|_| Resp::text("via proxy")).await;
    // Set before any HTTP client exists in this process (the only test of this file).
    std::env::set_var("HTTP_PROXY", proxy.base());
    let net = NetContext::new("proxied", std::sync::Arc::new(NoSession), false);

    let answer = net.perform(request("http://example.test/a"), vec![], SessionUse::Create).await.unwrap();
    assert_eq!(answer.body, b"via proxy");
    assert_eq!(proxy.count("example.test"), 1);

    // The target itself is still checked.
    let refused = net.perform(request("http://127.0.0.1:9/x"), vec![], SessionUse::Create).await.unwrap_err();
    assert!(refused.contains("private network access denied"), "{}", refused);
}
