//! MyAnimeList token refresh: a login that changes while the refresh runs, and a settings
//! file that cannot be written.

mod account_support;

use account_support::{FakeServer, World};
use anix_lib::accounts::session;
use anix_lib::accounts::store::Profile;
use anix_lib::accounts::sync::is_refusal;
use anix_lib::db::current_unix_timestamp;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

fn profile(name: &str) -> Profile {
    Profile { id: 7, name: name.to_string(), avatar_url: None }
}

fn refreshed() -> String {
    json!({ "token_type": "Bearer", "expires_in": 2_678_400, "access_token": "access-a2", "refresh_token": "refresh-a2" }).to_string()
}

#[tokio::test]
async fn a_refresh_that_finishes_after_a_new_sign_in_does_not_replace_the_new_tokens() {
    // Arrange: account A's refresh is slow; the user signs in as B meanwhile.
    let server = FakeServer::start(|_| {
        std::thread::sleep(Duration::from_millis(500));
        (200, refreshed())
    });
    let world = World::new(&server.base).await;
    world.store.save_mal("access-a", "refresh-a", current_unix_timestamp() - 10, &profile("a")).unwrap();
    let ctx = world.ctx();
    // Act
    let (_, _) = tokio::join!(session::mal_token(&ctx, None), async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        world.store.save_mal("access-b", "refresh-b", current_unix_timestamp() + 3_000_000, &profile("b")).unwrap();
    });
    // Assert
    let stored = world.store.mal().expect("still signed in");
    assert_eq!(stored.access_token, "access-b");
    assert_eq!(stored.refresh_token, "refresh-b");
}

#[tokio::test]
async fn a_refresh_that_cannot_save_its_tokens_is_not_counted_as_a_refusal() {
    // Arrange: MAL answers, the settings folder cannot be written to.
    let server = FakeServer::start(|_| (200, refreshed()));
    let world = World::new(&server.base).await;
    world.store.save_mal("access-a", "refresh-a", current_unix_timestamp() - 10, &profile("a")).unwrap();
    let folder = world.store.path().parent().unwrap().to_path_buf();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Act
    let result = session::mal_token(&world.ctx(), None).await;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Assert: a disk problem passes by itself; a refusal would drop the queued progress.
    let error = result.expect_err("the tokens could not be saved");
    assert!(!is_refusal(&error), "{error:?}");
}

#[tokio::test]
async fn a_comick_refresh_that_cannot_save_its_tokens_is_not_counted_as_a_refusal() {
    // Arrange: Comick answers, the settings folder cannot be written to.
    let body = json!({ "access_token": "ck-new", "refresh_token": "ck-refresh-new", "expires_in": 3600, "token_type": "Bearer" }).to_string();
    let server = FakeServer::start(move |_| (200, body.clone()));
    let world = World::new(&server.base).await;
    let tokens = anix_lib::accounts::store::ComickTokenSet {
        access_token: "ck-access",
        refresh_token: Some("ck-refresh"),
        expires_at: 0,
        scope: None,
    };
    world.store.save_comick(&tokens, "uuid", "Reader", None).unwrap();
    let folder = world.store.path().parent().unwrap().to_path_buf();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Act
    let result = session::comick_token(&world.ctx(), None).await;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Assert
    let error = result.expect_err("the tokens could not be saved");
    assert!(!is_refusal(&error), "{error:?}");
}
