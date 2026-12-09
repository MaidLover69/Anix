//! A redirected master playlist is checked against the address it ended up at.

use anix_lib::models::StreamItem;
use anix_lib::providers::manager::verify_stream_segment;
use std::sync::Arc;
use tiny_http::{Header, Response, Server};

#[tokio::test]
#[ignore = "fixed in wave 3"]
async fn a_redirected_master_playlist_resolves_relative_variants_against_its_final_address() {
    // Arrange: /go/master.m3u8 redirects to /real/master.m3u8, whose variant "v/index.m3u8" is relative.
    let server = Arc::new(Server::http("127.0.0.1:0").unwrap());
    let port = server.server_addr().to_ip().unwrap().port();
    let worker = Arc::clone(&server);
    std::thread::spawn(move || {
        while let Ok(request) = worker.recv() {
            let response = match request.url() {
                "/go/master.m3u8" => Response::from_string("").with_status_code(302).with_header(Header::from_bytes("Location", "/real/master.m3u8").unwrap()),
                "/real/master.m3u8" => Response::from_string("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv/index.m3u8\n"),
                "/real/v/index.m3u8" => Response::from_string("#EXTM3U\n#EXTINF:4,\nseg0.ts\n#EXT-X-ENDLIST\n"),
                "/real/v/seg0.ts" => Response::from_string("bytes"),
                _ => Response::from_string("").with_status_code(404),
            };
            let _ = request.respond(response);
        }
    });
    let stream = StreamItem::new(format!("http://127.0.0.1:{port}/go/master.m3u8"), "hls".to_string(), Some("auto".to_string()), Some("sub".to_string()), None, true);
    // Act + Assert: the proxy rewrites against the final address, so the check must too.
    assert!(verify_stream_segment(&stream, true).await);
}
