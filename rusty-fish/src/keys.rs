//! Credential store. The one place that differs per operating system, hence
//! encapsulated: Windows Credential Manager, macOS Keychain, Secret Service
//! on Linux.
//!
//! The model is Pacioli: no real key in plain text in a file or database of
//! the service, and the service sees it only at the moment of the call.
//!
//! Since 24 November 2026 there is one named exception to this, decided by
//! Nemesus ("Yes, way A", translated from German): a Linux server without a
//! desktop has no Secret Service (measured: "No default store has been set",
//! and no fish starts). There one can let the fish keep its secrets in files
//! in its own folder, readable only for its account, in plain text. That
//! never happens by itself, only on `rusty-fish key store file`, and only on
//! Unix; on Windows everything stays as it was.
//!
//! Named limits of the files:
//! - They are protected by the permissions of the files alone. Whoever is
//!   root on the server, whoever has a backup of the folder or the disk,
//!   reads them. Nothing is encrypted.
//! - A server that should restart without a person must be able to unlock
//!   its secrets itself; that would hold on any other way just the same.

use keyring::v1::{Entry, Error};
use rusty_fish_core::Secret;
use std::path::{Path, PathBuf};

const SERVICE: &str = "rusty-fish";

/// The folder inside the fish's folder in which the files lie. That it
/// exists is at the same time the mark that the files are in force: this way
/// it holds for the terminal and for the service alike, unlike an
/// environment variable, which can be missing in one of the two places.
/// Nemesus confirmed the name of the folder and that of the command
/// (`key store file`) on 24 November 2026 ("Yes, leave it like that",
/// translated from German).
#[cfg(any(unix, test))]
pub const FOLDER: &str = "secrets";

/// Where the secrets lie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// In the system's credential store.
    System,
    /// In files in this folder.
    #[cfg(unix)]
    Files(PathBuf),
}

/// Where the secrets of this fish lie.
pub fn place() -> Place {
    // If the fish's folder cannot be determined, there is no mark there
    // either.
    match crate::profiles::home(&|key| std::env::var(key).ok(), crate::profiles::this_os()) {
        Ok(home) => place_in(&home),
        Err(_) => Place::System,
    }
}

/// Like [`place`], for a given folder of the fish.
#[cfg(unix)]
pub fn place_in(home: &Path) -> Place {
    let dir = home.join(FOLDER);
    if dir.is_dir() { Place::Files(dir) } else { Place::System }
}

/// Outside Unix there is only the system's credential store, whatever lies
/// in the fish's folder.
#[cfg(not(unix))]
pub fn place_in(_home: &Path) -> Place {
    Place::System
}

/// The place of a secret in messages: "… stored in {}."
pub fn described(place: &Place) -> String {
    match place {
        Place::System => "this system's credential store".to_owned(),
        #[cfg(unix)]
        Place::Files(dir) => format!("a file in {}", dir.display()),
    }
}

/// From now on the secrets lie in files in the fish's folder. Returns the
/// folder. What lies in the system's credential store stays there and is no
/// longer seen.
#[cfg(unix)]
pub fn keep_in_files(home: &Path) -> Result<PathBuf, String> {
    files::open(&home.join(FOLDER))
}

#[cfg(not(unix))]
pub fn keep_in_files(_home: &Path) -> Result<PathBuf, String> {
    Err("secrets in files are for Linux servers; on this system they stay in the credential store"
        .to_owned())
}

/// From now on the secrets lie in the system's credential store again. As
/// long as a file is still there, nothing happens: a secret disappears only
/// with `key forget` or when logging out of Matrix, never in passing.
#[cfg(unix)]
pub fn keep_in_system(home: &Path) -> Result<(), String> {
    files::close(&home.join(FOLDER))
}

#[cfg(not(unix))]
pub fn keep_in_system(_home: &Path) -> Result<(), String> {
    Ok(())
}

pub fn store(provider: &str, secret: &str) -> Result<(), String> {
    match place() {
        Place::System => entry(provider)?
            .set_password(secret)
            .map_err(|e| format!("cannot store the key: {e}")),
        #[cfg(unix)]
        Place::Files(dir) => files::store(&dir, provider, secret),
    }
}

pub fn load(provider: &str) -> Result<Option<Secret>, String> {
    match place() {
        Place::System => match entry(provider)?.get_password() {
            Ok(value) => Ok(Some(Secret::new(value))),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("cannot read the key: {e}")),
        },
        #[cfg(unix)]
        Place::Files(dir) => files::load(&dir, provider),
    }
}

/// Returns `false` if there was nothing to delete.
pub fn forget(provider: &str) -> Result<bool, String> {
    match place() {
        Place::System => match entry(provider)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(Error::NoEntry) => Ok(false),
            Err(e) => Err(format!("cannot delete the key: {e}")),
        },
        #[cfg(unix)]
        Place::Files(dir) => files::forget(&dir, provider),
    }
}

fn entry(provider: &str) -> Result<Entry, String> {
    Entry::new(SERVICE, provider)
        .map_err(|e| format!("cannot open the credential store: {e}{}", way_out()))
}

/// What one can do when there is no credential store of the system. This is
/// how a Linux server without a desktop fails, and the message of the store
/// alone does not say how to go on.
fn way_out() -> &'static str {
    if cfg!(all(unix, not(target_os = "macos"))) {
        ". On a server without a desktop there is none; `rusty-fish key store file` keeps the \
         secrets in files instead"
    } else {
        ""
    }
}

/// The files: one per entry, named like the entry.
#[cfg(unix)]
mod files {
    use rusty_fish_core::Secret;
    use std::fs::{DirBuilder, OpenOptions, Permissions};
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    /// Only the fish's account may look into the folder.
    const FOLDER_MODE: u32 = 0o700;
    /// Only the fish's account may read and write the file.
    const FILE_MODE: u32 = 0o600;

    /// Creates the folder, for this account only. If it already exists, its
    /// permissions are set this way.
    pub fn open(dir: &Path) -> Result<PathBuf, String> {
        let cannot = |e: std::io::Error| format!("cannot create {}: {e}", dir.display());
        DirBuilder::new().recursive(true).mode(FOLDER_MODE).create(dir).map_err(cannot)?;
        std::fs::set_permissions(dir, Permissions::from_mode(FOLDER_MODE)).map_err(cannot)?;
        Ok(dir.to_path_buf())
    }

    /// Takes the folder away if no secret lies in it any more.
    pub fn close(dir: &Path) -> Result<(), String> {
        if !dir.is_dir() {
            return Ok(());
        }
        let cannot = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
        let mut left = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(cannot)? {
            let name = entry.map_err(cannot)?.file_name().to_string_lossy().into_owned();
            // A draft left behind is not a secret that anyone misses.
            if is_draft(&name) {
                let _ = std::fs::remove_file(dir.join(&name));
            } else {
                left.push(name);
            }
        }
        if !left.is_empty() {
            left.sort();
            return Err(format!(
                "there are still secrets in {}: {}. Remove each with `rusty-fish key forget`, \
                 and the Matrix account with `rusty-fish matrix logout`, first",
                dir.display(),
                left.join(", ")
            ));
        }
        std::fs::remove_dir(dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))
    }

    pub fn store(dir: &Path, entry: &str, secret: &str) -> Result<(), String> {
        let path = path(dir, entry)?;
        let draft = dir.join(format!(".{entry}.tmp"));
        let cannot = |e: std::io::Error| format!("cannot store the key in {}: {e}", path.display());
        // First next to it, then rename: nobody reads half a secret, and the
        // file is there for this account only from the first moment on.
        let _ = std::fs::remove_file(&draft);
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(&draft)
            .and_then(|mut file| {
                file.write_all(secret.as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| std::fs::rename(&draft, &path));
        if written.is_err() {
            let _ = std::fs::remove_file(&draft);
        }
        written.map_err(cannot)
    }

    pub fn load(dir: &Path, entry: &str) -> Result<Option<Secret>, String> {
        let path = path(dir, entry)?;
        let cannot = |e: std::io::Error| format!("cannot read the key from {}: {e}", path.display());
        let mode = match std::fs::metadata(&path) {
            Ok(found) => found.permissions().mode(),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(cannot(e)),
        };
        // As ssh does with its keys: a file that others can look into is not
        // used, and the message says what to do.
        if mode & 0o077 != 0 {
            return Err(format!(
                "{} can be read by other accounts of this system; run `chmod 600 {}` first",
                path.display(),
                path.display()
            ));
        }
        let text = std::fs::read_to_string(&path).map_err(cannot)?;
        // Whoever wrote the file by hand usually has a line break at the end;
        // that does not belong to the secret.
        let secret = text.trim_end_matches(['\r', '\n']);
        Ok((!secret.is_empty()).then(|| Secret::new(secret.to_owned())))
    }

    pub fn forget(dir: &Path, entry: &str) -> Result<bool, String> {
        let path = path(dir, entry)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("cannot delete {}: {e}", path.display())),
        }
    }

    /// The file of an entry. The names of the entries are fixed and are plain
    /// words; everything else is refused, so that a name never leads out of
    /// the folder.
    fn path(dir: &Path, entry: &str) -> Result<PathBuf, String> {
        let plain = !entry.is_empty()
            && entry.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !plain {
            return Err(format!("\"{entry}\" is not a name a secret can be kept under"));
        }
        Ok(dir.join(entry))
    }

    fn is_draft(name: &str) -> bool {
        name.starts_with('.') && name.ends_with(".tmp")
    }
}

/// These two tests touch the real credential store of the system and run
/// only on request, one after the other in two separate processes. Only this
/// way does it show that the entry survives the process and did not just lie
/// in memory.
///
/// cargo test -p rusty-fish -- --ignored selftest_1
/// cargo test -p rusty-fish -- --ignored selftest_2
#[cfg(test)]
mod tests {
    use super::*;

    const PROBE: &str = "selftest";

    #[test]
    #[ignore = "touches the real credential store"]
    fn selftest_1_store() {
        store(PROBE, "not-a-real-key").unwrap();
        assert!(load(PROBE).unwrap().is_some());
    }

    #[test]
    #[ignore = "touches the real credential store"]
    fn selftest_2_find_and_forget() {
        assert!(load(PROBE).unwrap().is_some(), "the entry did not survive the process");
        assert!(forget(PROBE).unwrap());
        assert!(load(PROBE).unwrap().is_none());
        assert!(!forget(PROBE).unwrap());
    }

    #[test]
    fn a_folder_that_was_never_asked_for_keeps_the_secrets_in_the_system() {
        let home = std::env::temp_dir().join(format!("rusty-fish-keys-{}-none", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(place_in(&home), Place::System);
        assert_eq!(described(&Place::System), "this system's credential store");
        let _ = std::fs::remove_dir_all(home);
    }

    /// On Windows everything stays as it was: the files do not exist there,
    /// even if someone has copied the folder over from a server.
    #[test]
    #[cfg(not(unix))]
    fn outside_unix_there_are_no_secrets_in_files() {
        let home = std::env::temp_dir().join(format!("rusty-fish-keys-{}-copied", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(FOLDER)).unwrap();
        assert_eq!(place_in(&home), Place::System);
        assert!(keep_in_files(&home).is_err());
        let _ = std::fs::remove_dir_all(home);
    }
}

/// The files, in empty throwaway folders. Only on Unix: that is where they
/// exist.
#[cfg(all(test, unix))]
mod file_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("rusty-fish-keys-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn files_are_used_only_after_they_were_asked_for() {
        let home = temp("asked");
        assert_eq!(place_in(&home), Place::System);
        let dir = keep_in_files(&home).unwrap();
        assert_eq!(dir, home.join(FOLDER));
        assert_eq!(place_in(&home), Place::Files(dir.clone()));
        // A second time does no harm.
        assert_eq!(keep_in_files(&home).unwrap(), dir);
        keep_in_system(&home).unwrap();
        assert_eq!(place_in(&home), Place::System);
        assert!(!dir.exists());
        // Going back also works when nothing was ever there.
        keep_in_system(&home).unwrap();
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_secret_kept_in_a_file_is_found_again_and_can_be_forgotten() {
        let home = temp("round");
        let dir = keep_in_files(&home).unwrap();
        assert!(files::load(&dir, "custom").unwrap().is_none());
        files::store(&dir, "custom", "not-a-real-key").unwrap();
        assert_eq!(files::load(&dir, "custom").unwrap().unwrap().expose(), "not-a-real-key");
        // A new one replaces the old one, and no draft is left behind.
        files::store(&dir, "custom", "another-word").unwrap();
        assert_eq!(files::load(&dir, "custom").unwrap().unwrap().expose(), "another-word");
        let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(kept, ["custom"]);
        assert!(files::forget(&dir, "custom").unwrap());
        assert!(files::load(&dir, "custom").unwrap().is_none());
        assert!(!files::forget(&dir, "custom").unwrap());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn only_this_account_can_read_the_folder_and_the_files() {
        let home = temp("modes");
        let dir = keep_in_files(&home).unwrap();
        files::store(&dir, "discord", "not-a-real-token").unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("discord")), 0o600);
        // Also a folder that already existed and that others could look into.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        keep_in_files(&home).unwrap();
        assert_eq!(mode(&dir), 0o700);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_file_others_can_read_is_refused_and_the_message_says_what_to_do() {
        let home = temp("open");
        let dir = keep_in_files(&home).unwrap();
        files::store(&dir, "openai", "not-a-real-key").unwrap();
        let file = dir.join("openai");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let why = files::load(&dir, "openai").unwrap_err();
        assert!(why.contains("can be read by other accounts"), "got {why}");
        assert!(why.contains("chmod 600"), "got {why}");
        assert!(!why.contains("not-a-real-key"), "the reason never shows the secret: {why}");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(files::load(&dir, "openai").unwrap().is_some());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_file_written_by_hand_may_end_with_a_line_break() {
        let home = temp("hand");
        let dir = keep_in_files(&home).unwrap();
        let file = dir.join("xai");
        std::fs::write(&file, "not-a-real-key\r\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(files::load(&dir, "xai").unwrap().unwrap().expose(), "not-a-real-key");
        // An empty file is not a secret.
        std::fs::write(&file, "\n").unwrap();
        assert!(files::load(&dir, "xai").unwrap().is_none());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn no_name_leads_out_of_the_folder() {
        let home = temp("names");
        let dir = keep_in_files(&home).unwrap();
        for name in ["", "..", "../outside", "a/b", ".hidden", "with space"] {
            assert!(files::store(&dir, name, "x").is_err(), "{name:?} was accepted");
            assert!(files::load(&dir, name).is_err(), "{name:?} was accepted");
            assert!(files::forget(&dir, name).is_err(), "{name:?} was accepted");
        }
        assert!(!home.join("outside").exists());
        // Every entry the fish knows is such a name.
        for entry in crate::secrets::entries().into_iter().chain([crate::secrets::MATRIX]) {
            files::store(&dir, entry, "x").unwrap();
        }
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_way_back_never_takes_a_secret_along() {
        let home = temp("back");
        let dir = keep_in_files(&home).unwrap();
        files::store(&dir, "discord", "not-a-real-token").unwrap();
        files::store(&dir, "matrix", "not-a-real-access").unwrap();
        let why = keep_in_system(&home).unwrap_err();
        assert!(why.contains("discord, matrix"), "got {why}");
        assert!(why.contains("rusty-fish key forget"), "got {why}");
        assert_eq!(place_in(&home), Place::Files(dir.clone()));
        assert!(files::load(&dir, "discord").unwrap().is_some());
        files::forget(&dir, "discord").unwrap();
        files::forget(&dir, "matrix").unwrap();
        // A draft left behind does not hold up the way back.
        std::fs::write(dir.join(".discord.tmp"), "x").unwrap();
        keep_in_system(&home).unwrap();
        assert_eq!(place_in(&home), Place::System);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_place_is_named_in_messages() {
        let said = described(&Place::Files(PathBuf::from("/srv/fish/secrets")));
        assert_eq!(said, "a file in /srv/fish/secrets");
    }
}
