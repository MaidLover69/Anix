//! Which addresses content from extensions may reach: public internet hosts only.
//!
//! Extensions are code the user adds from a link. The URLs they hand the app (their own
//! `fetch`, the stream and subtitle links they return, the playlists behind those) must not
//! reach the user's machine or home network. Every such request goes through the clients here:
//! the URL's literal host is checked before sending, host names are resolved through
//! `PublicResolver`, which never hands out a private address (so the connection is made only
//! to an address that was checked, and DNS rebinding cannot swap it), and every redirect hop is
//! checked again.

use crate::clients::http::{base_builder, build_error, DohResolver};
use crate::error::AppError;
use once_cell::sync::OnceCell;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

/// Redirect hops a guarded client follows, as many as the shared clients.
const MAX_REDIRECTS: usize = 10;

/// True for an address that is not on the public internet: loopback, private, link-local
/// (including the cloud metadata address 169.254.169.254), unspecified, multicast, broadcast,
/// reserved, and IPv6 forms that carry such an IPv4 address (`::ffff:127.0.0.1`, NAT64).
///
/// 100.64.0.0/10 (carrier-grade NAT) is refused as well: no public site is served from it, and
/// VPNs such as Tailscale put the user's own devices there.
pub fn is_private_address(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            // 0.0.0.0/8 is "this network"; Linux connects 0.0.0.0 to the machine itself.
            a == 0
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || (a == 100 && (b & 0xc0) == 64)
                // 240.0.0.0/4 is reserved, and holds the broadcast address.
                || a >= 240
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_private_address(IpAddr::V4(v4));
            }
            let s = v6.segments();
            // NAT64 gateways connect to the IPv4 address in the last 32 bits.
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let v4 = Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
                return is_private_address(IpAddr::V4(v4));
            }
            // ::/96 holds ::, ::1 and the old IPv4-compatible form; nothing public lives there.
            s[..6] == [0; 6]
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // old site-local fec0::/10
        }
    }
}

/// True when the URL's host, as written, is the local machine or a private address. A host
/// name is resolved later, by `PublicResolver`.
pub fn private_target(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost")
        }
        Some(url::Host::Ipv4(ip)) => is_private_address(IpAddr::V4(ip)),
        Some(url::Host::Ipv6(ip)) => is_private_address(IpAddr::V6(ip)),
        None => true,
    }
}

/// Ok for an `http(s)` URL with a host that is not written as a private address. Checked before
/// every request a guarded client sends, since a connection to an IP literal never asks the
/// resolver.
pub fn check_public_url(url: &Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("only http and https URLs can be fetched, not {}:", url.scheme()));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("the URL has no host".to_string());
    }
    if private_target(url) {
        return Err(format!("private network access denied: {}", url.host_str().unwrap_or_default()));
    }
    Ok(())
}

/// `check_public_url`, and then the host name is resolved the way the site windows do (the app's
/// resolver through `window_proxy`, else the system's) and refused when any answer is private. For callers that hand a URL to something that
/// resolves it itself (the in-app browser); the answer may still change before it connects, so
/// this narrows DNS rebinding rather than closing it.
pub async fn check_resolved_public(url: &Url) -> Result<(), String> {
    check_public_url(url)?;
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return Ok(());
    };
    // A failed lookup is left to the connection that follows.
    let host = host.trim_matches(['[', ']']);
    let addrs: Vec<IpAddr> = if super::window_proxy::port().await.is_some() && host.parse::<IpAddr>().is_err() {
        super::http::resolve_host(host).await.unwrap_or_default()
    } else {
        tokio::net::lookup_host((host, port)).await.map(|found| found.map(|addr| addr.ip()).collect()).unwrap_or_default()
    };
    if addrs.into_iter().any(is_private_address) {
        return Err(format!("private network access denied: {} resolves to a private address", host));
    }
    Ok(())
}

/// Through a user proxy the proxy resolves the target's name, so `PublicResolver` never sees it:
/// the name is resolved here first and refused when any answer is private or the lookup fails
/// (unless `NO_PROXY` covers the host). Checked for every
/// target while a proxy is set (a host in `NO_PROXY` is then resolved twice, which is harmless).
/// The lookup is bounded like a redirect hop's (`HOP_LOOKUP_BUDGET`, fail closed) and a public
/// answer is remembered briefly, so the segments of one stream do not each wait for DNS. The proxy
/// resolves again later, so rebinding is narrowed, not closed.
pub async fn check_proxied_target(url: &Url) -> Result<(), String> {
    if !env_proxy_configured() {
        return Ok(());
    }
    check_target_resolved_with(url, HOP_LOOKUP_BUDGET, system_lookup(url)).await
}

/// The system resolver's answer for `url`'s host, as a closure for `addresses_within`.
fn system_lookup(url: &Url) -> impl FnOnce() -> std::io::Result<Vec<SocketAddr>> + Send + 'static {
    use std::net::ToSocketAddrs;
    let name = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_string();
    let port = url.port_or_known_default().unwrap_or(0);
    move || (name.as_str(), port).to_socket_addrs().map(Iterator::collect)
}

/// How long a public answer for a host is trusted, and how many hosts are remembered.
const PUBLIC_ANSWER_TTL: Duration = Duration::from_secs(60);
const MAX_REMEMBERED_HOSTS: usize = 256;
static PUBLIC_ANSWERS: OnceCell<Mutex<HashMap<(String, u16), Instant>>> = OnceCell::new();

fn remembered_answers() -> std::sync::MutexGuard<'static, HashMap<(String, u16), Instant>> {
    PUBLIC_ANSWERS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn recently_public(key: &(String, u16)) -> bool {
    remembered_answers().get(key).is_some_and(|at| at.elapsed() < PUBLIC_ANSWER_TTL)
}

fn remember_public(key: (String, u16)) {
    let mut answers = remembered_answers();
    if answers.len() >= MAX_REMEMBERED_HOSTS {
        answers.retain(|_, at| at.elapsed() < PUBLIC_ANSWER_TTL);
        if answers.len() >= MAX_REMEMBERED_HOSTS {
            answers.clear();
        }
    }
    answers.insert(key, Instant::now());
}

/// Resolves `url`'s host with `lookup` (given up on after `budget`, which refuses the target) and
/// refuses it when any answer is private. For callers that send the request through the user's
/// proxy: a lookup that fails refuses it too (`judge_proxied_answer`). A public answer is
/// remembered for `PUBLIC_ANSWER_TTL`; a private or missing one never is.
pub async fn check_target_resolved_with(
    url: &Url,
    budget: Duration,
    lookup: impl FnOnce() -> std::io::Result<Vec<SocketAddr>> + Send + 'static,
) -> Result<(), String> {
    check_public_url(url)?;
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return Ok(());
    };
    let key = (host.to_ascii_lowercase(), port);
    if recently_public(&key) {
        return Ok(());
    }
    // The wait happens on the blocking pool, never on a runtime worker.
    let answer = tokio::task::spawn_blocking(move || addresses_within(budget, lookup))
        .await
        .map_err(|_| "the name lookup was interrupted".to_string())?
        .map_err(|reason| format!("could not check where {} leads: {}", host, reason))?;
    judge_proxied_answer(host, key, &answer)
}

/// Refuses `host` when any answer is private, and when there is no answer (the lookup failed)
/// unless `NO_PROXY` covers the host: the proxy would resolve the name itself, perhaps to a
/// private address, while a host in `NO_PROXY` is connected to directly through `PublicResolver`.
fn judge_proxied_answer(host: &str, key: (String, u16), answer: &[SocketAddr]) -> Result<(), String> {
    if answer.iter().any(|addr| is_private_address(addr.ip())) {
        return Err(format!("private network access denied: {} resolves to a private address", host));
    }
    if answer.is_empty() {
        let no_proxy = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")).unwrap_or_default();
        if no_proxy_covers(&no_proxy, host) {
            return Ok(());
        }
        return Err(format!("could not check where {} leads: the name lookup failed", host));
    }
    remember_public(key);
    Ok(())
}

/// True when a `NO_PROXY` list sends `host` (a name, not an IP literal) past the proxy, by the
/// rules reqwest uses: comma-separated names, each matching itself and its subdomains (a leading
/// dot changes nothing), and `*` matching every host.
pub fn no_proxy_covers(list: &str, host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    list.split(',').map(str::trim).filter(|entry| !entry.is_empty()).any(|entry| {
        let entry = entry.trim_start_matches('.').to_ascii_lowercase();
        entry == "*" || host == entry || host.ends_with(&format!(".{entry}"))
    })
}

/// Longest a redirect hop waits for the name lookup that checks it, and how many such lookups
/// may be waiting at once. The policy callback runs on a runtime worker, so a lookup that never
/// answers must not hold it for long; the hop is refused instead.
const HOP_LOOKUP_BUDGET: Duration = Duration::from_secs(2);
const MAX_HOP_LOOKUPS: usize = 8;
/// Lookups running now, and the signal a finished one gives to a caller waiting for a slot.
static HOP_LOOKUPS: (Mutex<usize>, std::sync::Condvar) = (Mutex::new(0), std::sync::Condvar::new());

/// Takes one of the `MAX_HOP_LOOKUPS` slots, waiting until `deadline` for one to free up.
fn take_lookup_slot(deadline: Instant) -> bool {
    let (count, freed) = &HOP_LOOKUPS;
    let mut running = count.lock().unwrap_or_else(|e| e.into_inner());
    while *running >= MAX_HOP_LOOKUPS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        running = freed.wait_timeout(running, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    *running += 1;
    true
}

fn give_back_lookup_slot() {
    let (count, freed) = &HOP_LOOKUPS;
    let mut running = count.lock().unwrap_or_else(|e| e.into_inner());
    *running = running.saturating_sub(1);
    freed.notify_one();
}

/// Runs `lookup` on a thread of its own and waits at most `budget` for it, including the wait for
/// one of the `MAX_HOP_LOOKUPS` slots (a burst of ordinary lookups queues; only hung ones fill the
/// slots for long). A lookup that fails gives no addresses (callers decide what that means); one
/// that does not answer in time, or gets no slot in time, is an error.
pub fn addresses_within(
    budget: Duration,
    lookup: impl FnOnce() -> std::io::Result<Vec<SocketAddr>> + Send + 'static,
) -> Result<Vec<SocketAddr>, String> {
    let deadline = Instant::now() + budget;
    if !take_lookup_slot(deadline) {
        return Err("too many name lookups are waiting, the system is busy".to_string());
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().spawn(move || {
        let answer = lookup();
        give_back_lookup_slot();
        let _ = sender.send(answer);
    });
    if started.is_err() {
        give_back_lookup_slot();
        return Err("the name lookup could not be started".to_string());
    }
    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(answer) => Ok(answer.unwrap_or_default()),
        Err(_) => Err("the name lookup did not answer in time".to_string()),
    }
}

/// `check_proxied_target` for a redirect hop, whose policy callback is not async. The lookup
/// runs on a thread of its own and is given up on after `HOP_LOOKUP_BUDGET` (the hop is then
/// refused); only while a proxy is set.
fn check_proxied_hop(url: &Url) -> Result<(), String> {
    if !env_proxy_configured() {
        return Ok(());
    }
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return Ok(());
    };
    let key = (host.to_ascii_lowercase(), port);
    if recently_public(&key) {
        return Ok(());
    }
    let addrs = addresses_within(HOP_LOOKUP_BUDGET, system_lookup(url))
        .map_err(|reason| format!("could not check where {} leads: {}", host, reason))?;
    judge_proxied_answer(host, key, &addrs)
}

/// The app's resolver (DoH settings and all) with every private address taken out of the
/// answer. A name with only private addresses fails before any connection is opened.
#[derive(Debug, Default, Clone, Copy)]
pub struct PublicResolver;

/// Host names of the proxies the user set in the environment (`HTTP_PROXY`, `HTTPS_PROXY`,
/// `ALL_PROXY`, either case), lowercased. reqwest resolves a proxy's name through the client's
/// resolver, so a local proxy such as `http://localhost:7890` must be let through; the names
/// come from the user's own environment, never from an extension.
pub fn proxy_hosts<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    values
        .into_iter()
        .filter_map(|value| {
            let value = value.trim();
            // `clash:7890` parses as a scheme with no host, so a value without one gets `http://`.
            let url = Url::parse(value)
                .ok()
                .filter(|url| url.host().is_some())
                .or_else(|| Url::parse(&format!("http://{value}")).ok())?;
            match url.host()? {
                url::Host::Domain(name) => Some(name.trim_end_matches('.').to_ascii_lowercase()),
                _ => None,
            }
        })
        .collect()
}

fn env_proxy_hosts() -> &'static [String] {
    static HOSTS: OnceCell<Vec<String>> = OnceCell::new();
    HOSTS.get_or_init(|| {
        let values: Vec<String> = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"]
            .iter()
            .filter_map(|key| std::env::var(key).ok())
            .collect();
        proxy_hosts(values.iter().map(String::as_str))
    })
}

/// True when the user's environment names a proxy. Then the connection goes to the proxy, which
/// resolves the target itself, so the peer address says nothing about the target.
pub fn env_proxy_configured() -> bool {
    ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"]
        .iter()
        .any(|key| std::env::var(key).is_ok_and(|value| !value.trim().is_empty()))
}

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        let is_proxy = env_proxy_hosts().contains(&host.trim_end_matches('.').to_ascii_lowercase());
        let lookup = DohResolver.resolve(name);
        Box::pin(async move {
            if is_proxy {
                // The user's own proxy: may well be on this machine or the LAN.
                return lookup.await;
            }
            let public: Vec<SocketAddr> = lookup.await?.filter(|addr| !is_private_address(addr.ip())).collect();
            if public.is_empty() {
                return Err(format!("private network access denied: {} resolves to a private address", host).into());
            }
            let addrs: Addrs = Box::new(public.into_iter());
            Ok(addrs)
        })
    }
}

/// Follows a redirect only to an `http(s)` URL whose host is not a private address; a host name
/// there is checked by `PublicResolver` when the hop connects.
fn public_redirects() -> Policy {
    redirects_checked_by(check_public_url)
}

fn redirects_checked_by(check: fn(&Url) -> Result<(), String>) -> Policy {
    Policy::custom(move |attempt| {
        if attempt.previous().len() > MAX_REDIRECTS {
            return attempt.error("too many redirects");
        }
        match check(attempt.url()).and_then(|()| check_proxied_hop(attempt.url())) {
            Ok(()) => attempt.follow(),
            Err(reason) => attempt.error(reason),
        }
    })
}

fn public_builder() -> ClientBuilder {
    base_builder().dns_resolver(Arc::new(PublicResolver))
}

static PUBLIC_CLIENT: OnceCell<Client> = OnceCell::new();
static PUBLIC_DOWNLOAD_CLIENT: OnceCell<Client> = OnceCell::new();
static PUBLIC_NO_REDIRECT_CLIENT: OnceCell<Client> = OnceCell::new();

/// `http_client` that reaches public hosts only. Callers still check the first URL with
/// `check_public_url`.
pub fn public_http_client() -> Result<Client, AppError> {
    PUBLIC_CLIENT
        .get_or_try_init(|| {
            public_builder()
                .timeout(Duration::from_secs(30))
                .redirect(public_redirects())
                .build()
                .map_err(build_error)
        })
        .cloned()
}

/// Some networks drop a connection's first bytes without a word. Given up on early, there is
/// time for another try within an extension's request limit; long enough for a second nameserver.
const PLUGIN_CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
static PLUGIN_CLIENTS: OnceCell<[Client; 2]> = OnceCell::new();

/// The client for an extension's own requests, which are tried again when a connection is dropped.
pub fn plugin_client(follow_redirects: bool) -> Result<Client, AppError> {
    let build = |redirects: Policy| {
        public_builder()
            .connect_timeout(PLUGIN_CONNECT_TIMEOUT)
            .timeout(Duration::from_secs(30))
            .redirect(redirects)
            .build()
            .map_err(build_error)
    };
    PLUGIN_CLIENTS
        .get_or_try_init(|| Ok([build(Policy::none())?, build(public_redirects())?]))
        .map(|clients| clients[usize::from(follow_redirects)].clone())
}

/// `try_download_client` that reaches public hosts only.
pub fn public_download_client() -> Result<Client, AppError> {
    PUBLIC_DOWNLOAD_CLIENT
        .get_or_try_init(|| {
            public_builder()
                .read_timeout(Duration::from_secs(30))
                .redirect(public_redirects())
                .build()
                .map_err(build_error)
        })
        .cloned()
}

/// `public_download_client` whose redirect hops are checked by `check`, for a caller that adds a
/// test allowance to `check_public_url`. Not cached: the caller keeps the client.
pub fn guarded_download_client(check: fn(&Url) -> Result<(), String>) -> Result<Client, AppError> {
    public_builder()
        .read_timeout(Duration::from_secs(30))
        .redirect(redirects_checked_by(check))
        .build()
        .map_err(build_error)
}

/// `no_redirect_client` that reaches public hosts only. Callers that follow redirects by hand
/// check each hop with `check_public_url`.
pub fn public_no_redirect_client() -> Result<Client, AppError> {
    PUBLIC_NO_REDIRECT_CLIENT
        .get_or_try_init(|| {
            public_builder()
                .timeout(Duration::from_secs(30))
                .redirect(Policy::none())
                .build()
                .map_err(build_error)
        })
        .cloned()
}
