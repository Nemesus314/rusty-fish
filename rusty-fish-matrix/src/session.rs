//! The fish's account at Matrix and its session.
//!
//! Matrix has no developer portal and no bot token. The fish logs in as an
//! ordinary account, with ID and password, and gets a session for it: a device
//! of its own in this account, with an access token. The password is used once
//! in the process and kept nowhere.
//!
//! Two things are kept, in two places:
//! - The access ([`Access`]): server, ID, device, access token and the
//!   password of the device store. It is a secret and belongs in the
//!   credential store of the system; the caller takes care of that.
//! - The device store: a folder with the device keys, without which the fish
//!   can read nothing in an encrypted room. It lies in the fish's own folder,
//!   locked with the password from the access.
//!
//! Named limits:
//! - There is no backup of the device keys, on purpose. If the device store is
//!   lost, one logs the fish in anew; it is then a new device and reads what
//!   is written from then on.
//! - The account itself cross-signs the fish's device: for a new account the
//!   fish creates the keys for that; for an account that already has them, it
//!   proves itself with the recovery key. Without either, some apps show a
//!   warning at its messages.
//! - Logging in works with a password only. A server that offers only the
//!   login through the browser is not served.

use matrix_sdk::authentication::matrix::MatrixSession;
use matrix_sdk::encryption::secret_storage::SecretStorageError;
use matrix_sdk::ruma::api::client::uiaa::{AuthData, Password, UserIdentifier};
use matrix_sdk::ruma::events::secret::request::SecretName;
use matrix_sdk::ruma::{OwnedUserId, UserId};
use matrix_sdk::store::RoomLoadSettings;
use matrix_sdk::{Client, SessionMeta, SessionTokens};
use matrix_sdk_crypto::types::{CrossSigningKey, DeviceKeys, SelfSigningPubkey};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What the fish's device is called in the account's list of devices.
const DEVICE_NAME: &str = "Rusty Fish";

/// The fish's access to its Matrix account: everything it takes to take up the
/// session again. A secret.
///
/// The field names are short because the credential store of Windows has
/// little room per entry.
#[derive(Clone, Serialize, Deserialize)]
pub struct Access {
    #[serde(rename = "h")]
    homeserver: String,
    #[serde(rename = "u")]
    user_id: OwnedUserId,
    #[serde(rename = "d")]
    device_id: String,
    #[serde(rename = "t")]
    access_token: String,
    /// The password the device store is locked with.
    #[serde(rename = "p")]
    passphrase: String,
}

/// Never shows what is secret.
impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access")
            .field("homeserver", &self.homeserver)
            .field("user_id", &self.user_id)
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

impl Access {
    /// Reads the access as it lies in the credential store.
    pub fn parse(secret: &str) -> Result<Access, String> {
        // The reason is not passed on: it could quote a piece of the secret.
        serde_json::from_str(secret.trim()).map_err(|_| {
            "the stored Matrix access cannot be read; log in to Matrix again".to_owned()
        })
    }

    /// The access as one text for the credential store.
    pub fn to_secret(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The ID of the account, for instance `@fish:example.org`. Not a secret.
    pub fn user_id(&self) -> &UserId {
        &self.user_id
    }

    /// The address of the server. Not a secret.
    pub fn homeserver(&self) -> &str {
        &self.homeserver
    }

    fn session(&self) -> MatrixSession {
        MatrixSession {
            meta: SessionMeta {
                user_id: self.user_id.clone(),
                device_id: self.device_id.as_str().into(),
            },
            tokens: SessionTokens { access_token: self.access_token.clone(), refresh_token: None },
        }
    }
}

/// What a login yields: the access, and what there was to say along the way.
#[derive(Debug)]
pub struct LoggedIn {
    pub access: Access,
    /// Notes for the person, without a secret: for instance that the device
    /// could not be cross-signed.
    pub notes: Vec<String>,
}

/// Checks the ID of an account as a person types it.
pub fn user_id(typed: &str) -> Result<OwnedUserId, String> {
    UserId::parse(typed.trim()).map_err(|_| {
        format!("a Matrix user id looks like @name:server, got {:?}", typed.trim())
    })
}

/// Logs the fish in. It becomes a new device of the account; a device store
/// from an earlier login is emptied for that, because its keys belong to
/// another device.
///
/// Without `homeserver` the server is found from the ID, the way the apps for
/// people do it.
///
/// `recovery` is the recovery key of the account, if it has one. With it the
/// new device proves itself to be a device of this account. It is used once
/// and kept nowhere.
pub async fn login(
    store: &Path,
    user: &str,
    password: &str,
    homeserver: Option<&str>,
    recovery: Option<&str>,
) -> Result<LoggedIn, String> {
    let user = user_id(user)?;
    if password.is_empty() {
        return Err("nothing entered, nothing done".to_owned());
    }
    clear(store)?;
    create_private(store).map_err(|e| format!("cannot create {}: {e}", store.display()))?;
    let passphrase = passphrase()?;

    let builder = Client::builder().sqlite_store(store, Some(&passphrase));
    let builder = match homeserver.map(str::trim).filter(|h| !h.is_empty()) {
        Some(url) => builder.homeserver_url(url),
        None => builder.server_name(user.server_name()),
    };
    let client = builder
        .build()
        .await
        .map_err(|e| format!("cannot reach the Matrix server of {user}: {e}"))?;

    let offered = client
        .matrix_auth()
        .get_login_types()
        .await
        .map_err(|e| format!("cannot ask the Matrix server how to log in: {e}"))?;
    let with_password = offered.flows.iter().any(|flow| flow.login_type() == "m.login.password");
    if !with_password {
        return Err(format!(
            "the Matrix server {} offers no login with a password, and this fish knows no other",
            client.homeserver()
        ));
    }

    client
        .matrix_auth()
        .login_username(user.as_str(), password)
        .initial_device_display_name(DEVICE_NAME)
        .send()
        .await
        .map_err(|e| format!("the Matrix login failed: {e}"))?;
    let session = client
        .matrix_auth()
        .session()
        .ok_or_else(|| "the Matrix login gave no session".to_owned())?;

    // Cross-sign the device while the password is there. Without that, some
    // apps show a warning at every message of the fish. If it fails, the fish
    // runs all the same.
    let mut notes = Vec::new();
    if let Err(why) = cross_sign(&client, &session.meta.user_id, password).await {
        notes.push(format!(
            "the device could not be cross-signed ({why}); the fish works all the same, some \
             apps show a warning at its messages"
        ));
    }

    // If the account already has its keys, for instance because a person has
    // logged in with another app, only the recovery key can prove the new
    // device. If it fails, the fish runs all the same.
    if let Some(key) = recovery.map(str::trim).filter(|key| !key.is_empty()) {
        match prove(&client, &session.meta.user_id, key).await {
            Ok(()) => notes.push(
                "the account's recovery key has signed this device; apps show the fish as a \
                 verified device of its account"
                    .to_owned(),
            ),
            Err(why) => notes.push(format!(
                "the recovery key did not verify the device ({why}); the fish works all the \
                 same, some apps show a warning at its messages"
            )),
        }
    }

    let access = Access {
        homeserver: client.homeserver().to_string(),
        user_id: session.meta.user_id,
        device_id: session.meta.device_id.to_string(),
        access_token: session.tokens.access_token,
        passphrase,
    };
    Ok(LoggedIn { access, notes })
}

/// Creates, for a new account, the keys with which it cross-signs its own
/// devices. If the account already has them, nothing happens.
async fn cross_sign(client: &Client, user: &UserId, password: &str) -> Result<(), String> {
    let encryption = client.encryption();
    let first = match encryption.bootstrap_cross_signing_if_needed(None).await {
        Ok(()) => return Ok(()),
        Err(first) => first,
    };
    // The server wants to see the password once more, for exactly this step.
    let Some(asked) = first.as_uiaa_response() else { return Err(first.to_string()) };
    let mut auth = Password::new(UserIdentifier::from(user.to_owned()), password.to_owned());
    auth.session = asked.session.clone();
    encryption
        .bootstrap_cross_signing_if_needed(Some(AuthData::Password(auth)))
        .await
        .map_err(|e| e.to_string())
}

/// Proves the device with the recovery key of the account: fetches with it the
/// keys with which the account cross-signs its devices, and signs this device.
///
/// Only these keys. The backup of the room keys, which the same recovery key
/// would open, stays untouched: the fish takes no part in it.
///
/// As of 23 November 2026: run once against a real account at matrix.org
/// (Nemesus); the server has shown the device as cross-signed since.
async fn prove(client: &Client, user: &UserId, key: &str) -> Result<(), String> {
    let encryption = client.encryption();
    let secrets =
        encryption.secret_storage().open_secret_store(key).await.map_err(|e| match e {
            SecretStorageError::MissingKeyInfo { .. } => {
                "this account has no recovery set up; set it up in a Matrix app first".to_owned()
            }
            SecretStorageError::SecretStorageKey(_) => {
                "the recovery key does not fit this account".to_owned()
            }
            other => other.to_string(),
        })?;

    let mut held = Vec::new();
    for name in [
        SecretName::CrossSigningMasterKey,
        SecretName::CrossSigningSelfSigningKey,
        SecretName::CrossSigningUserSigningKey,
    ] {
        let secret = secrets
            .get_secret(name)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("the recovery of this account holds no signing keys")?;
        held.push(secret);
    }
    // An error here must show nothing of what is in the bundle.
    let bundle = serde_json::from_value(serde_json::json!({
        "cross_signing": {
            "master_key": held[0],
            "self_signing_key": held[1],
            "user_signing_key": held[2],
        },
        "backup": null,
    }))
    .map_err(|_| "the signing keys from the recovery cannot be read".to_owned())?;
    encryption.import_secrets_bundle(&bundle).await.map_err(|e| e.to_string())?;

    // Fetch the fish's own device from the server, sign it, and look whether
    // the server shows it as cross-signed afterwards.
    encryption.request_user_identity(user).await.map_err(|e| e.to_string())?;
    let own = encryption
        .get_own_device()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("the server does not show the fish's own device yet")?;
    own.verify().await.map_err(|e| e.to_string())?;
    encryption.request_user_identity(user).await.map_err(|e| e.to_string())?;
    let own = encryption
        .get_own_device()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("the server does not show the fish's own device")?;
    if own.is_cross_signed_by_owner() {
        Ok(())
    } else {
        Err("the device was signed, but the server does not show it as verified".to_owned())
    }
}

/// Takes up the session again: opens the device store and sets the access.
/// Does not talk to the server yet.
pub async fn connect(access: &Access, store: &Path) -> Result<Client, String> {
    // Otherwise the library creates the folder, with the usual permissions.
    // Measured on 25 November 2026: a fish that started on this machine
    // without an earlier login got it with 0755 under Linux. In the ordinary
    // course the login creates it beforehand; here once more, so that it does
    // not depend on that.
    create_private(store).map_err(|e| format!("cannot create {}: {e}", store.display()))?;
    let client = Client::builder()
        .homeserver_url(&access.homeserver)
        .sqlite_store(store, Some(&access.passphrase))
        .build()
        .await
        .map_err(|e| {
            format!(
                "cannot open the fish's Matrix device store in {} ({e}); log in to Matrix again",
                store.display()
            )
        })?;
    client
        .matrix_auth()
        .restore_session(access.session(), RoomLoadSettings::default())
        .await
        .map_err(|e| format!("cannot take up the Matrix session again ({e}); log in to Matrix again"))?;
    Ok(client)
}

/// The session without the device store: enough to tell the server something,
/// too little to read in an encrypted room.
async fn without_store(access: &Access) -> Result<Client, String> {
    let client = Client::builder()
        .homeserver_url(&access.homeserver)
        .build()
        .await
        .map_err(|e| format!("cannot reach the Matrix server: {e}"))?;
    client
        .matrix_auth()
        .restore_session(access.session(), RoomLoadSettings::default())
        .await
        .map_err(|e| format!("cannot take up the Matrix session again: {e}"))?;
    Ok(client)
}

/// Logs the fish out: the session ends at the server, and the device store is
/// emptied. If it does not reach the server, the store is emptied all the
/// same; what comes back then is the reason, as a note.
pub async fn logout(access: &Access, store: &Path) -> Result<Option<String>, String> {
    // The access is enough for the server. The device store is not opened for
    // this: the library would keep its files open as long as this program
    // runs, and Windows deletes no open file. Measured on 22 November 2026 in
    // the first real run: logging out failed on exactly that.
    let told = match without_store(access).await {
        Ok(client) => client.matrix_auth().logout().await.err().map(|e| e.to_string()),
        Err(why) => Some(why),
    };
    clear(store)?;
    Ok(told.map(|why| {
        format!(
            "the Matrix server was not told ({why}); remove the device \"{DEVICE_NAME}\" in the \
             account's own settings"
        )
    }))
}

/// What the server shows about the fish's device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Device {
    /// The account has cross-signed this device, and the signature is right.
    Verified,
    /// The server shows the device without a valid signature of the account.
    Unverified,
    /// The server no longer accepts the stored access.
    Refused,
    /// It could not be settled; the reason, without a secret.
    Unknown(String),
}

/// How long to wait for the server's answer. The window asks when it opens; it
/// should not hang on that.
const ASK_FOR: std::time::Duration = std::time::Duration::from_secs(10);

/// Asks the server whether the fish's device is cross-signed by the account.
///
/// Asked for by Nemesus on 23 November 2026, after the login with the recovery
/// key had run at the real account: a tick as a lasting display, not only the
/// one sentence after logging in.
///
/// It asks with a single request, without the device store and without the
/// library's session. That way it also works while the fish is running, and
/// nothing is changed at the server in the process.
///
/// What is checked is the signature of the device, with the key with which the
/// account signs its devices, as the server names it. That this key itself is
/// the right one, nobody checks here; that is done by a person who confirms
/// the account in their own app.
pub async fn device(access: &Access) -> Device {
    let unknown = |why: String| Device::Unknown(why);
    let http = match matrix_sdk::reqwest::Client::builder().timeout(ASK_FOR).build() {
        Ok(http) => http,
        Err(e) => return unknown(format!("cannot ask the Matrix server: {e}")),
    };
    let user = access.user_id.as_str();
    let device = access.device_id.as_str();
    let asked = serde_json::json!({ "device_keys": { user: [device] } });
    let url = format!("{}/_matrix/client/v3/keys/query", access.homeserver.trim_end_matches('/'));
    // The reason of an error names the address, never the access token: that
    // is in a header, not in the address.
    let response = match http
        .post(url)
        .bearer_auth(&access.access_token)
        .header("content-type", "application/json")
        .body(asked.to_string())
        .send()
        .await
    {
        Ok(response) => response,
        Err(e) => return unknown(format!("cannot reach the Matrix server: {e}")),
    };
    let status = response.status();
    if status.as_u16() == 401 {
        return Device::Refused;
    }
    if !status.is_success() {
        return unknown(format!("the Matrix server answered {status}"));
    }
    let body: serde_json::Value = match response.bytes().await {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(body) => body,
            Err(_) => return unknown("the answer of the Matrix server cannot be read".to_owned()),
        },
        Err(e) => return unknown(format!("the answer of the Matrix server broke off: {e}")),
    };

    let shown = &body["device_keys"][user][device];
    if shown.is_null() {
        return unknown("the Matrix server does not show the fish's device".to_owned());
    }
    let Ok(keys) = serde_json::from_value::<DeviceKeys>(shown.clone()) else {
        return unknown("the fish's device, as the Matrix server shows it, cannot be read".to_owned());
    };
    // A server that shows another device than the one asked for proves
    // nothing.
    if keys.user_id != access.user_id || keys.device_id.as_str() != device {
        return Device::Unverified;
    }
    let signing = serde_json::from_value::<CrossSigningKey>(body["self_signing_keys"][user].clone())
        .ok()
        .and_then(|key| SelfSigningPubkey::try_from(key).ok());
    match signing {
        Some(signing) if signing.verify_device_keys(&keys).is_ok() => Device::Verified,
        _ => Device::Unverified,
    }
}

/// Empties the device store: the files the Matrix library created there, and
/// nothing else. The folder itself stays.
pub fn clear(store: &Path) -> Result<(), String> {
    let entries = match std::fs::read_dir(store) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("cannot read {}: {e}", store.display())),
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("matrix-sdk-") && entry.path().is_file() {
            std::fs::remove_file(entry.path()).map_err(|e| {
                format!(
                    "cannot remove {} ({e}); if the fish is running, switch it off first",
                    entry.path().display()
                )
            })?;
        }
    }
    Ok(())
}

/// Creates the device store. Under Unix for the fish's account only (0700),
/// the way the program creates its other folders; a folder that already exists
/// stays as it is.
fn create_private(store: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(store)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(store)
    }
}

/// A random password for the device store.
fn passphrase() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("this system gave no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
