//! The fish's session against a simulated Matrix server: no network, no
//! account.

use matrix_sdk::ruma::CanonicalJsonValue;
use matrix_sdk::test_utils::mocks::MatrixMockServer;
use matrix_sdk_crypto::vodozemac::{Curve25519PublicKey, Curve25519SecretKey, Ed25519SecretKey};
use rusty_fish_matrix::session::{Access, Device, connect, device, login, logout};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, ResponseTemplate};
use std::path::{Path, PathBuf};

/// A folder of its own per test, empty.
fn folder(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("rusty-fish-matrix-session-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("store")).unwrap();
    dir
}

/// The files the Matrix library created in the store.
fn kept(store: &Path) -> Vec<String> {
    std::fs::read_dir(store)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("matrix-sdk-"))
        .collect()
}

/// From the first real run on 22 November 2026: the server no longer accepted
/// the fish's access. Logging out failed because the program itself opened its
/// store in order to log out and then could not delete it under Windows. The
/// access stayed stored, the window went on showing "logged in" and offered no
/// new login.
#[tokio::test(flavor = "multi_thread")]
async fn a_fish_the_server_has_thrown_out_can_still_log_out() {
    let server = MatrixMockServer::new().await;
    let dir = folder("thrown-out");
    let store = dir.join("store");
    let secret = serde_json::json!({
        "h": server.uri(), "u": "@fish:localhost", "d": "DEVICEID", "t": "1234",
        "p": "not-a-real-passphrase",
    });
    let access = Access::parse(&secret.to_string()).unwrap();

    // A store as after an earlier run. Created in a thread of its own with a
    // runtime of its own: once that has ended, this test itself holds none of
    // the files open any more.
    {
        let (access, store) = (access.clone(), store.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async { connect(&access, &store).await.map(|_| ()) })
        })
        .join()
        .unwrap()
        .unwrap();
    }
    assert!(!kept(&store).is_empty(), "the store holds the device");

    // The server no longer knows the access.
    server.mock_logout().error_unknown_token(false).mount().await;

    let told = logout(&access, &store).await.expect("logging out works all the same");
    assert!(told.is_some(), "it says that the server was not told");
    assert!(kept(&store).is_empty(), "the store is empty: {:?}", kept(&store));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An account that has no recovery set up: the fish logs in all the same and
/// says why its device stays unverified. The way in which the key really
/// proves the device needs a real account and is not simulated here.
#[tokio::test(flavor = "multi_thread")]
async fn a_recovery_key_for_an_account_without_recovery_does_not_stop_the_login() {
    let server = MatrixMockServer::new().await;
    let dir = folder("no-recovery");
    let store = dir.join("store");

    server.mock_versions().ok().mount().await;
    Mock::given(method("GET"))
        .and(path("/_matrix/client/v3/login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "flows": [{ "type": "m.login.password" }],
        })))
        .mount(server.server())
        .await;
    server.mock_login().ok().mount().await;
    server.mock_upload_keys().ok().mount().await;
    server.mock_query_keys().ok().mount().await;
    server.mock_upload_cross_signing_keys().ok().mount().await;
    server.mock_upload_cross_signing_signatures().ok().mount().await;
    Mock::given(method("GET"))
        .and(path_regex("/account_data/m.secret_storage.default_key$"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "errcode": "M_NOT_FOUND", "error": "Account data not found",
        })))
        .mount(server.server())
        .await;

    let uri = server.uri();
    let logged_in = login(&store, "@fish:localhost", "not-a-real-password", Some(&uri), Some("not a key"))
        .await
        .expect("the login itself works");
    let notes = logged_in.notes.join(" | ");
    assert!(notes.contains("this account has no recovery set up"), "got {notes}");
    assert!(notes.contains("the fish works all the same"), "got {notes}");
    assert!(!notes.contains("not a key"), "a note never repeats what was typed");
    assert!(!kept(&store).is_empty(), "the device has its store");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The access of a fish at this server. Not a real one.
fn access_at(uri: &str) -> Access {
    let secret = json!({
        "h": uri, "u": "@fish:localhost", "d": "DEVICEID", "t": "not-a-real-token",
        "p": "not-a-real-passphrase",
    });
    Access::parse(&secret.to_string()).unwrap()
}

/// The fish's device as a server shows it: with freshly rolled keys, and
/// signed with `signer`, if there is one.
fn shown_device(signer: Option<&Ed25519SecretKey>) -> Value {
    let own = Ed25519SecretKey::new();
    let curve = Curve25519PublicKey::from(&Curve25519SecretKey::new());
    let mut shown = json!({
        "user_id": "@fish:localhost",
        "device_id": "DEVICEID",
        "algorithms": ["m.olm.v1.curve25519-aes-sha2", "m.megolm.v1.aes-sha2"],
        "keys": {
            "curve25519:DEVICEID": curve.to_base64(),
            "ed25519:DEVICEID": own.public_key().to_base64(),
        },
    });
    // Every device signs itself; that alone does not prove it.
    let canonical = CanonicalJsonValue::try_from(shown.clone()).unwrap().to_string();
    let mut signatures = serde_json::Map::new();
    signatures.insert(
        "ed25519:DEVICEID".to_owned(),
        own.sign(canonical.as_bytes()).to_base64().into(),
    );
    if let Some(signer) = signer {
        signatures.insert(
            format!("ed25519:{}", signer.public_key().to_base64()),
            signer.sign(canonical.as_bytes()).to_base64().into(),
        );
    }
    shown["signatures"] = json!({ "@fish:localhost": signatures });
    shown
}

/// The key with which an account signs its devices, as a server names it.
fn signing_key(key: &Ed25519SecretKey) -> Value {
    let public = key.public_key().to_base64();
    let id = format!("ed25519:{public}");
    json!({ "user_id": "@fish:localhost", "usage": ["self_signing"], "keys": { id: public } })
}

/// The server answers the question about the devices with `body`.
async fn answers(server: &MatrixMockServer, status: u16, body: Value) {
    Mock::given(method("POST"))
        .and(path("/_matrix/client/v3/keys/query"))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(server.server())
        .await;
}

/// Nemesus on 23 November 2026, after the login with the recovery key: a tick
/// as a lasting display that the fish has proved itself. For that the program
/// asks the server.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_the_account_has_signed_counts_as_verified() {
    let server = MatrixMockServer::new().await;
    let account = Ed25519SecretKey::new();
    answers(
        &server,
        200,
        json!({
            "device_keys": { "@fish:localhost": { "DEVICEID": shown_device(Some(&account)) } },
            "self_signing_keys": { "@fish:localhost": signing_key(&account) },
        }),
    )
    .await;
    assert_eq!(device(&access_at(&server.uri())).await, Device::Verified);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_nobody_has_signed_counts_as_unverified() {
    let server = MatrixMockServer::new().await;
    let account = Ed25519SecretKey::new();
    answers(
        &server,
        200,
        json!({
            "device_keys": { "@fish:localhost": { "DEVICEID": shown_device(None) } },
            "self_signing_keys": { "@fish:localhost": signing_key(&account) },
        }),
    )
    .await;
    assert_eq!(device(&access_at(&server.uri())).await, Device::Unverified);
}

/// A signature that does not come from the account's key does not count: the
/// tick depends on the checked signature, not on one being there.
#[tokio::test(flavor = "multi_thread")]
async fn a_signature_from_another_key_does_not_count() {
    let server = MatrixMockServer::new().await;
    let account = Ed25519SecretKey::new();
    let stranger = Ed25519SecretKey::new();
    // Signed by the stranger, but under the name of the account key.
    let mut shown = shown_device(Some(&stranger));
    let theirs = format!("ed25519:{}", stranger.public_key().to_base64());
    let forged = shown["signatures"]["@fish:localhost"]
        .as_object_mut()
        .unwrap()
        .remove(&theirs)
        .unwrap();
    let id = format!("ed25519:{}", account.public_key().to_base64());
    shown["signatures"]["@fish:localhost"][id] = forged;
    answers(
        &server,
        200,
        json!({
            "device_keys": { "@fish:localhost": { "DEVICEID": shown } },
            "self_signing_keys": { "@fish:localhost": signing_key(&account) },
        }),
    )
    .await;
    assert_eq!(device(&access_at(&server.uri())).await, Device::Unverified);
}

/// From the first real run on 22 November 2026: the server no longer accepted
/// the access, and the window went on showing "logged in". The question to the
/// server says so now.
#[tokio::test(flavor = "multi_thread")]
async fn an_access_the_server_refuses_is_told_apart() {
    let server = MatrixMockServer::new().await;
    answers(
        &server,
        401,
        json!({ "errcode": "M_UNKNOWN_TOKEN", "error": "Invalid access token passed." }),
    )
    .await;
    assert_eq!(device(&access_at(&server.uri())).await, Device::Refused);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_does_not_answer_leaves_the_question_open() {
    // An address where nobody listens: occupied for a moment to know it, and
    // released again.
    //
    // Until 24 November 2026 the address of a simulated server that had
    // already been released stood here. Those come from a pool: a neighbouring
    // test got the same server and answered for it. Measured under Linux, the
    // test failed because of that in two of two runs.
    let uri = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    match device(&access_at(&uri)).await {
        Device::Unknown(why) => {
            assert!(!why.contains("not-a-real-token"), "the reason never shows the access: {why}")
        }
        other => panic!("expected an open question, got {other:?}"),
    }
}

/// Under Unix the device keys lie in a folder that only the fish's account can
/// see into, even when a fish starts without anyone ever having logged in on
/// this machine. Measured on 25 November 2026: until then the library created
/// the folder in that case, with 0755.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_device_store_is_for_this_account_only_even_without_a_login_here() {
    use std::os::unix::fs::PermissionsExt;
    let server = MatrixMockServer::new().await;
    let dir = folder("private-store");
    // This folder does not exist yet.
    let store = dir.join("never-logged-in");
    let secret = serde_json::json!({
        "h": server.uri(), "u": "@fish:localhost", "d": "DEVICEID", "t": "1234",
        "p": "not-a-real-passphrase",
    });
    let access = Access::parse(&secret.to_string()).unwrap();
    {
        let (access, store) = (access.clone(), store.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async { connect(&access, &store).await.map(|_| ()) })
        })
        .join()
        .unwrap()
        .unwrap();
    }
    let mode = std::fs::metadata(&store).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "the folder of the device keys");
    let _ = std::fs::remove_dir_all(&dir);
}
