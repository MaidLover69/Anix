//! A proxy named in the environment must not make every extension fetch fail: the connection
//! goes to the proxy (here on loopback), the address rule still applies to the target.
//! Own test file: the proxy variables are read once per process.

mod plugin_support;

use anix_lib::plugins::net::{NetContext, WireRequest};
use anix_lib::web_session::SessionUse;
use plugin_support::{NoSession, Resp, Site};
use serde_json::json;

/// Public addresses from the documentation ranges: reached only through the loopback proxy.
const PUBLIC: &str = "203.0.113.7";
const REDIRECTING: &str = "203.0.113.8";

fn request(url: &str) -> WireRequest {
    serde_json::from_value(json!({ "url": url, "method": "GET" })).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn fetches_work_through_a_local_proxy_and_private_targets_stay_refused() {
    let aliases = loopback_aliases();
    let hop = aliases.first().cloned();
    let proxy = Site::start(move |req| {
        if req.header("host").starts_with(REDIRECTING) {
            let to = format!("http://{}:9/x", hop.clone().unwrap_or_else(|| "127.0.0.1".into()));
            return Resp::status(302).with_header("Location", &to);
        }
        Resp::text("via proxy")
    })
    .await;
    // Set before any HTTP client exists in this process (the only test of this file).
    std::env::set_var("HTTP_PROXY", proxy.base());
    // A second name that bypasses the proxy and resolves to this machine.
    if let Some(name) = aliases.get(1) {
        std::env::set_var("NO_PROXY", name);
    }
    let net = NetContext::new("proxied", std::sync::Arc::new(NoSession), false);

    // A public address needs no lookup (documentation range: the proxy answers, nothing is dialled).
    let answer = net.perform(request(&format!("http://{PUBLIC}/a")), vec![], SessionUse::Create).await.unwrap();
    assert_eq!(answer.body, b"via proxy");
    assert_eq!(proxy.count(PUBLIC), 1);

    // A name the app cannot look up is refused rather than handed to the proxy, which would
    // resolve it itself, perhaps to a private address.
    let refused = net.perform(request("http://unresolvable.invalid/a"), vec![], SessionUse::Create).await.unwrap_err();
    assert!(refused.contains("could not check where unresolvable.invalid leads"), "{}", refused);
    assert_eq!(proxy.count("unresolvable.invalid"), 0, "the name was handed to the proxy");

    // The target itself is still checked.
    let refused = net.perform(request("http://127.0.0.1:9/x"), vec![], SessionUse::Create).await.unwrap_err();
    assert!(refused.contains("private network access denied"), "{}", refused);

    // The proxy would resolve a name itself: a name that points at this machine never reaches it.
    if let Some(name) = aliases.first() {
        let reason = net.perform(request(&format!("http://{name}:9/x")), vec![], SessionUse::Create).await.unwrap_err();
        assert!(reason.contains("private network access denied"), "{}: {}", name, reason);
        assert_eq!(proxy.count(name), 0, "the name was handed to the proxy");

        // The same on a redirect hop.
        let reason = net.perform(request(&format!("http://{REDIRECTING}/r")), vec![], SessionUse::Create).await.unwrap_err();
        assert!(reason.contains("private network access denied"), "redirect hop: {}", reason);
        assert_eq!(proxy.count(name), 0, "the redirect was followed to the proxy");
    }

    // Bypassing the proxy does not bypass the address rule: the resolver filter still applies.
    if let Some(name) = aliases.get(1) {
        let reason = net.perform(request(&format!("http://{name}:9/x")), vec![], SessionUse::Create).await.unwrap_err();
        assert!(reason.contains("private network access denied"), "{}: {}", name, reason);
        assert_eq!(proxy.count(name), 0);
    }
}

/// Names from `/etc/hosts` that point at loopback without looking like it (no dot, not
/// `localhost`), so the system resolver answers them.
fn loopback_aliases() -> Vec<String> {
    let hosts = std::fs::read_to_string("/etc/hosts").unwrap_or_default();
    hosts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('#').next()?.split_whitespace();
            let ip: std::net::IpAddr = fields.next()?.parse().ok()?;
            ip.is_loopback().then_some(())?;
            Some(fields.filter(|name| !name.contains('.') && *name != "localhost").map(String::from).collect::<Vec<_>>())
        })
        .flatten()
        .collect()
}
