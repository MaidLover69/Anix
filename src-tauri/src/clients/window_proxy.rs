//! A loopback proxy for the windows that show a site (web sessions and Verify). The webview
//! looks names up through the system resolver only, so on a network whose DNS or line blocks a
//! site its page never loads and there is nothing to verify. Through this proxy the windows use
//! the app's own lookups (`clients::http`) and a connection the network cuts before the site
//! answered is dialled again. Bytes pass through unread: TLS stays between webview and site.

use crate::clients::http::{note_unreachable_host, resolve_host};
use crate::clients::net_guard::{env_proxy_configured, is_private_address};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::OnceCell;
use tokio::time::{sleep, sleep_until, timeout, Instant};

const MAX_HEAD_BYTES: usize = 8 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(5);
const DIAL_TIMEOUT: Duration = Duration::from_secs(3);
/// A site that says nothing to the first bytes for this long is dialled again, and given this
/// much longer each time.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(4);
/// Pauses before dialling again. Some networks cut about every other connection to a site.
const REDIAL_PAUSES: [Duration; 6] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(600),
    Duration::from_millis(800),
];
/// Bytes kept for sending again; more than any TLS hello.
const MAX_REPLAY_BYTES: usize = 64 * 1024;

static PORT: OnceCell<Option<u16>> = OnceCell::const_new();

#[cfg(target_os = "linux")]
const DESKTOP_PROXY_TIMEOUT: Duration = Duration::from_secs(2);

/// Whether the desktop's settings send web pages through a proxy.
#[cfg(target_os = "linux")]
async fn desktop_proxy_configured() -> bool {
    use gtk::gio::prelude::ProxyResolverExt;
    // The lookup may read a proxy script; one that hangs still means there is a proxy.
    let asked = tokio::task::spawn_blocking(|| {
        gtk::gio::ProxyResolver::default().lookup("https://example.org/", gtk::gio::Cancellable::NONE)
    });
    match timeout(DESKTOP_PROXY_TIMEOUT, asked).await {
        Ok(Ok(Ok(found))) => found.iter().any(|proxy| proxy != "direct://"),
        Ok(_) => false,
        Err(_) => true,
    }
}

#[cfg(not(target_os = "linux"))]
async fn desktop_proxy_configured() -> bool {
    false
}

/// The proxy's port, starting it on first use. `None` when the user has a proxy of their own
/// (the webview follows that one) or no port could be opened; the windows then connect directly.
pub async fn port() -> Option<u16> {
    *PORT
        .get_or_init(|| async {
            if env_proxy_configured() || desktop_proxy_configured().await {
                return None;
            }
            match start(is_private_address).await {
                Ok(port) => Some(port),
                Err(e) => {
                    tracing::warn!("the proxy for site windows could not start: {}", e);
                    None
                }
            }
        })
        .await
}

/// Starts a proxy that refuses the addresses `refused` names.
pub async fn start(refused: fn(IpAddr) -> bool) -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    tauri::async_runtime::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((client, _)) => {
                    tauri::async_runtime::spawn(serve(client, refused));
                }
                // Out of file handles, for instance: wait instead of spinning.
                Err(_) => sleep(Duration::from_millis(200)).await,
            }
        }
    });
    Ok(port)
}

/// `host` and `port` of a `CONNECT host:port HTTP/1.1` request head.
pub fn connect_target(head: &str) -> Option<(String, u16)> {
    let target = head.lines().next()?.strip_prefix("CONNECT ")?.split(' ').next()?;
    let (host, port) = target.rsplit_once(':')?;
    let host = host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.');
    if host.is_empty() {
        return None;
    }
    Some((host.to_ascii_lowercase(), port.parse().ok()?))
}

/// The https form of the address in a plain `GET http://host/path HTTP/1.1` request head.
pub fn https_address(head: &str) -> Option<String> {
    let mut words = head.lines().next()?.split(' ');
    if !matches!(words.next()?, "GET" | "HEAD") {
        return None;
    }
    let address = url::Url::parse(words.next()?).ok().filter(|url| url.scheme() == "http" && url.port().is_none())?;
    Some(address.as_str().replacen("http://", "https://", 1))
}

async fn read_head(client: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MAX_HEAD_BYTES {
            return None;
        }
        // Byte by byte, so nothing after the head is taken from the tunnel.
        head.push(client.read_u8().await.ok()?);
    }
    String::from_utf8(head).ok()
}

async fn serve(mut client: TcpStream, refused: fn(IpAddr) -> bool) {
    let Ok(Some(head)) = timeout(HEAD_TIMEOUT, read_head(&mut client)).await else {
        return;
    };
    // Sites are https only, so only tunnels are offered; a plain page is sent on to its https form.
    let Some((host, port)) = connect_target(&head) else {
        let answer = match https_address(&head) {
            Some(address) => format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: {address}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            None => "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
        };
        let _ = client.write_all(answer.as_bytes()).await;
        return;
    };
    if client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_err() {
        return;
    }
    tunnel(client, &host, port, refused).await;
}

/// The order one attempt tries the addresses in: IPv4 first, and each attempt starts one further.
pub fn dial_order(mut addrs: Vec<IpAddr>, attempt: usize) -> Vec<IpAddr> {
    addrs.sort_by_key(IpAddr::is_ipv6);
    let first = attempt % addrs.len().max(1);
    addrs.rotate_left(first);
    addrs
}

async fn dial(host: &str, port: u16, attempt: usize, refused: fn(IpAddr) -> bool) -> Option<TcpStream> {
    let addrs: Vec<_> = match host.parse() {
        Ok(ip) => vec![ip],
        Err(_) => resolve_host(host).await.ok()?,
    };
    let addrs = addrs.into_iter().filter(|ip| !refused(*ip)).collect();
    let addrs: Vec<_> = dial_order(addrs, attempt).into_iter().map(|ip| SocketAddr::new(ip, port)).collect();
    timeout(DIAL_TIMEOUT, TcpStream::connect(addrs.as_slice())).await.ok()?.ok()
}

enum Opening {
    /// The site answered, or too much was sent to repeat it; the tunnel can be handed over.
    Answered,
    /// The connection ended before the site sent anything.
    Cut,
    ClientGone,
}

/// Passes the client's first bytes on until the site answers, keeping them for another try.
async fn open(client: &mut TcpStream, upstream: &mut TcpStream, sent: &mut Vec<u8>, patience: Duration) -> Opening {
    if upstream.write_all(sent).await.is_err() {
        return Opening::Cut;
    }
    let (mut from_client, mut from_site) = (vec![0u8; 16 * 1024], vec![0u8; 16 * 1024]);
    let mut answer_by = Instant::now() + patience;
    loop {
        tokio::select! {
            _ = sleep_until(answer_by), if !sent.is_empty() => return Opening::Cut,
            read = client.read(&mut from_client) => match read {
                Ok(n) if n > 0 => {
                    sent.extend_from_slice(&from_client[..n]);
                    if upstream.write_all(&from_client[..n]).await.is_err() {
                        return Opening::Cut;
                    }
                    if sent.len() > MAX_REPLAY_BYTES {
                        return Opening::Answered;
                    }
                    answer_by = Instant::now() + patience;
                }
                _ => return Opening::ClientGone,
            },
            read = upstream.read(&mut from_site) => match read {
                Ok(n) if n > 0 => {
                    return match client.write_all(&from_site[..n]).await {
                        Ok(()) => Opening::Answered,
                        Err(_) => Opening::ClientGone,
                    };
                }
                _ => return Opening::Cut,
            },
        }
    }
}

async fn tunnel(mut client: TcpStream, host: &str, port: u16, refused: fn(IpAddr) -> bool) {
    let mut sent = Vec::new();
    let mut pauses = REDIAL_PAUSES.iter();
    let mut attempt = 0;
    loop {
        if let Some(mut upstream) = dial(host, port, attempt, refused).await {
            match open(&mut client, &mut upstream, &mut sent, ANSWER_TIMEOUT * (attempt as u32 + 1)).await {
                Opening::Answered => {
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                    return;
                }
                Opening::ClientGone => return,
                // An unused connection the site let go of.
                Opening::Cut if sent.is_empty() => return,
                Opening::Cut => {}
            }
        }
        let Some(pause) = pauses.next() else {
            return;
        };
        // In Automatic DNS mode this moves the name to DNS over HTTPS for the next try.
        note_unreachable_host(host, "cut before an answer");
        sleep(*pause).await;
        attempt += 1;
    }
}
