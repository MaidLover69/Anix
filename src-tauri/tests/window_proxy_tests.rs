//! The loopback proxy of the site windows: tunnels, dials again when a connection is cut before
//! the site answered, and refuses private addresses.

use anix_lib::clients::net_guard::is_private_address;
use anix_lib::clients::window_proxy::{connect_target, dial_order, https_address, start};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A site that cuts its first `cuts` connections after the hello and then echoes.
async fn site(cuts: usize) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(AtomicUsize::new(0));
    let count = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let nth = count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut buffer = [0u8; 1024];
                while let Ok(n) = socket.read(&mut buffer).await {
                    if n == 0 || nth < cuts || socket.write_all(&buffer[..n]).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    (port, seen)
}

async fn through(proxy: u16, target: u16, hello: &[u8]) -> Vec<u8> {
    let mut client = TcpStream::connect(("127.0.0.1", proxy)).await.unwrap();
    client.write_all(format!("CONNECT 127.0.0.1:{target} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
    let mut established = [0u8; 39];
    client.read_exact(&mut established).await.unwrap();
    assert!(established.starts_with(b"HTTP/1.1 200"));
    client.write_all(hello).await.unwrap();
    let mut answer = vec![0u8; hello.len()];
    match client.read_exact(&mut answer).await {
        Ok(_) => answer,
        Err(_) => Vec::new(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_cut_before_the_answer_is_dialled_again_with_the_same_bytes() {
    let proxy = start(|_| false).await.unwrap();
    let (port, seen) = site(3).await;

    assert_eq!(through(proxy, port, b"hello").await, b"hello");
    assert_eq!(seen.load(Ordering::SeqCst), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_always_cuts_is_given_up_on() {
    let proxy = start(|_| false).await.unwrap();
    let (port, seen) = site(usize::MAX).await;

    assert!(through(proxy, port, b"hello").await.is_empty());
    assert_eq!(seen.load(Ordering::SeqCst), 7);
}

#[tokio::test(flavor = "multi_thread")]
async fn private_addresses_are_never_dialled() {
    let proxy = start(is_private_address).await.unwrap();
    let (port, seen) = site(0).await;

    assert!(through(proxy, port, b"hello").await.is_empty());
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[test]
fn only_connect_requests_name_a_target() {
    assert_eq!(connect_target("CONNECT Example.org:443 HTTP/1.1\r\n\r\n"), Some(("example.org".into(), 443)));
    assert_eq!(connect_target("CONNECT [2001:db8::1]:443 HTTP/1.1\r\n\r\n"), Some(("2001:db8::1".into(), 443)));
    assert_eq!(connect_target("GET http://example.org/ HTTP/1.1\r\n\r\n"), None);
    assert_eq!(connect_target("CONNECT :443 HTTP/1.1\r\n\r\n"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_ends_after_the_answer_is_not_repeated() {
    let proxy = start(|_| false).await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(AtomicUsize::new(0));
    let count = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            let mut buffer = [0u8; 16];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let _ = socket.write_all(&buffer[..read.min(2)]).await;
        }
    });

    assert!(through(proxy, port, b"hello").await.is_empty());
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[test]
fn every_attempt_tries_all_addresses_with_ipv4_first() {
    let [a, b, c] = ["2001:db8::1", "192.0.2.1", "192.0.2.2"].map(|ip| ip.parse::<std::net::IpAddr>().unwrap());

    assert_eq!(dial_order(vec![a, b, c], 0), [b, c, a]);
    assert_eq!(dial_order(vec![a, b, c], 1), [c, a, b]);
    assert!(dial_order(vec![], 3).is_empty());
}

#[test]
fn a_plain_page_is_sent_to_its_https_form() {
    assert_eq!(https_address("GET http://example.org/a?b=1 HTTP/1.1\r\n\r\n").as_deref(), Some("https://example.org/a?b=1"));
    assert_eq!(https_address("POST http://example.org/ HTTP/1.1\r\n\r\n"), None);
    assert_eq!(https_address("GET http://example.org:8080/ HTTP/1.1\r\n\r\n"), None);
    assert_eq!(https_address("GET /a HTTP/1.1\r\n\r\n"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_that_stays_silent_is_dialled_again() {
    let proxy = start(|_| false).await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _silent = listener.accept().await.unwrap();
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = [0u8; 16];
        let read = socket.read(&mut buffer).await.unwrap();
        socket.write_all(&buffer[..read]).await.unwrap();
    });

    assert_eq!(through(proxy, port, b"hello").await, b"hello");
}
