//! The envelope: all profiles together with bot token and AI keys in one
//! file, sealed with a password. For moving to another computer and as a
//! backup, never for handing on to others.
//!
//! Nemesus on 25 November 2026 (translated from German), after "Share rooms"
//! had brought only half a profile from the PC to Linux Mint: "The import /
//! export function seems essential to me. We should tackle that right away."
//! The export without secrets (`profile export`) he had dismissed for himself
//! on 24 November 2026 (translated): "Entering some rubbish all over again."
//!
//! Decided by him on 25 November 2026:
//! - One file, no clipboard.
//! - The method: Argon2id and XChaCha20-Poly1305 ("yes" to the third of three
//!   measured). The probe for it is kept outside this repository, with all
//!   the numbers in its findings: two new crates (`argon2`, `blake2`) instead
//!   of 47 with the open format age; writing or opening about 0.15 s on the
//!   PC and about 0.3 s in Linux Mint with one processor; there and back
//!   between Windows and Mint the same byte for byte.
//! - The names: the command `envelope` with `write` and `read`, the extension
//!   `.rustyfish`, in the window "Export…" and "Import…". The window suggests
//!   the extension, with the date of the day; this program takes any name.
//! - Nothing about the contents is written on the envelope. His thought: the
//!   person names the file themselves, the suggestion carries the date;
//!   whoever exports or imports knows what they are doing.
//!
//! The rules come from Pacioli's export, as Neo wrote them down on
//! 24 November 2026 (in a note written for the fish and kept outside this
//! repository):
//! - The derivation is written in the head and is read when opening, not
//!   assumed. If it is missing, nothing is guessed.
//! - Twelve characters, enforced, no rule about the composition; counted in
//!   characters, not in bytes.
//! - No fallback to something weaker, and the numbers in the head have a
//!   lower bound.
//! - The first line has to match exactly.
//! - A wrong password means: nothing was changed.
//! - No silent replacing: neither an existing file nor a profile nor a secret
//!   that already lies at the destination.
//!
//! Named limits:
//! - The access to the Matrix account never travels along. It is a device
//!   with keys of its own, and the same device must not run in two places.
//!   At the new place one logs the fish in anew.
//! - Only this program opens the file. In return its form is described
//!   completely in the guide.
//! - A forgotten password is final.
//! - On a Linux server the secrets lie in plain text in files again after
//!   reading (`key store file`): the envelope on its way is then better
//!   protected than the destination.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use rusty_fish_house::clock::utc_date;
use serde_json::{Value, json};
use zeroize::Zeroize;

/// The first line of the file. Another form is not read: it would have to be
/// guessed.
const FIRST_LINE: &str = "RUSTY-FISH-ENVELOPE 1";

/// By what the fish recognises the contents of an envelope, and their form.
const BODY_FORMAT: &str = "rusty-fish-envelope";
const BODY_VERSION: u64 = 1;

/// From this length on a password counts, counted in characters.
pub const MIN_PASSWORD_CHARS: usize = 12;

/// The derivation used for writing: the numbers that libsodium calls
/// "interactive" and that Pacioli uses. Two passes, 64 MiB, one lane.
const PASSES: u32 = 2;
const MEMORY_KIB: u32 = 64 * 1024;
const LANES: u32 = 1;

/// What is still accepted when opening. Not below: a changed file should not
/// be able to set the effort to almost nothing. Not above either: otherwise
/// a file could make the computer fetch any amount of memory.
const MAX_PASSES: u32 = 10;
const MAX_MEMORY_KIB: u32 = 1024 * 1024;

/// An envelope does not get bigger than this; anything above is not read
/// into memory in the first place. The same limit as for `profile export`,
/// raised by a third because the body is written as Base64.
pub const LIMIT: u64 = 24 * 1024 * 1024;

const SALT: usize = 16;
const NONCE: usize = 24;
const TAG: usize = 16;

/// Checks a password before anything is written.
pub fn check_password(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(format!(
            "the password needs at least {MIN_PASSWORD_CHARS} characters; nothing was written"
        ));
    }
    Ok(())
}

/// What goes into an envelope: the document of `profile export`, if there
/// are profiles, and the secrets that are stored.
pub fn body(profiles: Option<&str>, secrets: &[(String, String)]) -> String {
    let secrets: serde_json::Map<String, Value> =
        secrets.iter().map(|(entry, secret)| (entry.clone(), json!(secret))).collect();
    json!({
        "format": BODY_FORMAT,
        "version": BODY_VERSION,
        // As text, character for character as `profile export` writes it:
        // this way reading takes the same path as there.
        "profiles": profiles,
        "secrets": secrets,
    })
    .to_string()
}

/// What lay in an opened envelope.
pub struct Contents {
    /// The document of `profile export`; missing if there were no profiles.
    pub profiles: Option<String>,
    /// The secrets, each under the name of its entry.
    pub secrets: Vec<(String, String)>,
}

/// Reads the contents of an opened envelope.
pub fn contents(body: &[u8]) -> Result<Contents, String> {
    let not_one = "the envelope opened, but what it holds is not what this program wrote";
    let body: Value = serde_json::from_slice(body).map_err(|_| not_one.to_owned())?;
    if body["format"] != BODY_FORMAT {
        return Err(not_one.to_owned());
    }
    if body["version"] != BODY_VERSION {
        return Err(format!(
            "the envelope holds form {} of its contents; this program reads form {BODY_VERSION} \
             only. Nothing was changed",
            body["version"]
        ));
    }
    let profiles = match &body["profiles"] {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        _ => return Err(not_one.to_owned()),
    };
    let mut secrets = Vec::new();
    for (entry, secret) in body["secrets"].as_object().ok_or_else(|| not_one.to_owned())? {
        let secret = secret.as_str().ok_or_else(|| not_one.to_owned())?;
        secrets.push((entry.clone(), secret.to_owned()));
    }
    Ok(Contents { profiles, secrets })
}

/// Seals contents with a password. Returns the text of the file.
pub fn seal(body: &[u8], password: &str, now: u64) -> Result<String, String> {
    let mut salt = [0u8; SALT];
    let mut nonce = [0u8; NONCE];
    // Salt and nonce are new for each envelope and come from the system.
    getrandom::fill(&mut salt).map_err(|e| format!("this system gives no random numbers: {e}"))?;
    getrandom::fill(&mut nonce).map_err(|e| format!("this system gives no random numbers: {e}"))?;
    seal_with(body, password, now, &salt, &nonce)
}

/// Like [`seal`], with a given salt and a given nonce: this way the tests can
/// expect a file character for character.
fn seal_with(
    body: &[u8],
    password: &str,
    now: u64,
    salt: &[u8; SALT],
    nonce: &[u8; NONCE],
) -> Result<String, String> {
    check_password(password)?;
    let of_day = now % 86_400;
    // The head holds only what is needed for opening, and when and with what
    // it was written: nothing about the contents.
    let head = format!(
        "{FIRST_LINE}\nwritten: {}T{:02}:{:02}:{:02}Z\nprogram: {}\nkdf: argon2id13 {PASSES} \
         {MEMORY_KIB} {LANES}\ncipher: xchacha20poly1305\n",
        utc_date(now),
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60,
        env!("CARGO_PKG_VERSION"),
    );
    let mut key = derive(password, salt, PASSES, MEMORY_KIB)?;
    // The head is sealed along with it: whoever changes it no longer gets the
    // file open. Measured in the probe: without this a changed number in the
    // head went unnoticed.
    let sealed = XChaCha20Poly1305::new(&key.into())
        .encrypt(&(*nonce).into(), Payload { msg: body, aad: head.as_bytes() });
    key.zeroize();
    let sealed = sealed.map_err(|_| "cannot seal the envelope".to_owned())?;
    let mut raw = Vec::with_capacity(SALT + NONCE + sealed.len());
    raw.extend_from_slice(salt);
    raw.extend_from_slice(nonce);
    raw.extend_from_slice(&sealed);
    let encoded = STANDARD.encode(raw);
    let mut text = head;
    text.push_str("--\n");
    // Lines of 76 characters, like Pacioli: this way the text passes through
    // any program that can handle text.
    for line in encoded.as_bytes().chunks(76) {
        text.push_str(std::str::from_utf8(line).expect("base64 is ASCII"));
        text.push('\n');
    }
    Ok(text)
}

/// Opens the text of a file with the password. Returns the contents.
pub fn open(text: &str, password: &str) -> Result<Vec<u8>, String> {
    let not_one = "this is not an envelope written by `rusty-fish envelope write`";
    // A program on the way may change the line endings and put a BOM in front;
    // measured in the probe with the line endings of Windows.
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (head, encoded) = text.split_once("--\n").ok_or_else(|| not_one.to_owned())?;
    let mut lines = head.lines();
    match lines.next() {
        Some(FIRST_LINE) => {}
        Some(line) if line.starts_with("RUSTY-FISH-ENVELOPE ") => {
            return Err(format!(
                "this envelope is written in another form (\"{line}\"); this program reads \
                 \"{FIRST_LINE}\" only. Nothing was changed"
            ));
        }
        _ => return Err(not_one.to_owned()),
    }
    let mut kdf = None;
    let mut cipher = None;
    for line in lines {
        match line.split_once(": ") {
            Some(("kdf", value)) => kdf = Some(value),
            Some(("cipher", value)) => cipher = Some(value),
            _ => {}
        }
    }
    // A guessed derivation would end in "wrong password", a message about the
    // person for a fault of the file.
    let kdf = kdf
        .ok_or("the envelope does not say how its key is derived; not opened, nothing was changed")?;
    let unknown = "the envelope names a way to derive its key that this program does not know; not \
                   opened, nothing was changed";
    let (passes, memory_kib) = match kdf.split(' ').collect::<Vec<_>>()[..] {
        ["argon2id13", passes, memory, "1"] => (
            passes.parse::<u32>().map_err(|_| unknown.to_owned())?,
            memory.parse::<u32>().map_err(|_| unknown.to_owned())?,
        ),
        _ => return Err(unknown.to_owned()),
    };
    if !(PASSES..=MAX_PASSES).contains(&passes) || !(MEMORY_KIB..=MAX_MEMORY_KIB).contains(&memory_kib) {
        return Err(format!(
            "the envelope asks for a derivation outside what this program accepts ({passes} passes, \
             {memory_kib} KiB); not opened, nothing was changed"
        ));
    }
    if cipher != Some("xchacha20poly1305") {
        return Err("the envelope names a cipher this program does not know; not opened, nothing \
                    was changed"
            .to_owned());
    }
    let damaged = "the envelope is damaged; not opened, nothing was changed";
    let encoded: String = encoded.lines().map(str::trim).collect();
    let raw = STANDARD.decode(encoded).map_err(|_| damaged.to_owned())?;
    if raw.len() < SALT + NONCE + TAG {
        return Err(damaged.to_owned());
    }
    let (salt, rest) = raw.split_at(SALT);
    let (nonce, sealed) = rest.split_at(NONCE);
    let nonce: [u8; NONCE] = nonce.try_into().expect("split at the length of a nonce");
    let mut key = derive(password, salt, passes, memory_kib)?;
    let opened = XChaCha20Poly1305::new(&key.into())
        .decrypt(&nonce.into(), Payload { msg: sealed, aad: head.as_bytes() });
    key.zeroize();
    // Whether the password is wrong or the file was changed cannot be told
    // apart; the message says both and that nothing happened.
    opened.map_err(|_| "wrong password, or the envelope was changed; nothing was changed".to_owned())
}

fn derive(password: &str, salt: &[u8], passes: u32, memory_kib: u32) -> Result<[u8; 32], String> {
    // No fallback to something weaker: if the derivation does not work, there
    // is no envelope, and the message says why.
    let cannot = |e: argon2::Error| format!("cannot derive the key from the password: {e}");
    let params = Params::new(memory_kib, passes, LANES, Some(32)).map_err(cannot)?;
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(cannot)?;
    Ok(key)
}

/// What happened to the secrets of an envelope when it was read.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SecretsTaken {
    /// Stored: nothing lay under this entry at the destination.
    pub stored: Vec<String>,
    /// Nothing to do: the same already lies at the destination.
    pub same: Vec<String>,
    /// Refused, each with its reason.
    pub refused: Vec<(String, String)>,
}

/// Stores the secrets of an envelope. `known` are the entries this program
/// knows; `load` and `store` are the credential store, as parameters, so the
/// tests do not touch it.
///
/// A secret that already lies at the destination and is a different one is
/// not replaced: whoever wants to replace it deletes it themselves first
/// (`key forget`).
pub fn take_secrets(
    secrets: &[(String, String)],
    known: &[&str],
    load: &dyn Fn(&str) -> Result<Option<String>, String>,
    store: &dyn Fn(&str, &str) -> Result<(), String>,
) -> Result<SecretsTaken, String> {
    let mut taken = SecretsTaken::default();
    for (entry, secret) in secrets {
        if !known.contains(&entry.as_str()) {
            taken.refused.push((entry.clone(), "this program has no such entry".to_owned()));
        } else if secret.trim().is_empty() {
            taken.refused.push((entry.clone(), "the envelope holds nothing under it".to_owned()));
        } else {
            match load(entry)? {
                Some(here) if here == *secret => taken.same.push(entry.clone()),
                Some(_) => taken.refused.push((
                    entry.clone(),
                    "another one is stored here already; remove it first to replace it".to_owned(),
                )),
                None => {
                    store(entry, secret)?;
                    taken.stored.push(entry.clone());
                }
            }
        }
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    const PASSWORD: &str = "a made-up password";
    /// 25 November 2026, 20:38:51 UTC.
    const NOW: u64 = 1_795_639_131;

    fn sealed() -> String {
        seal_with(b"what travels", PASSWORD, NOW, &[7; SALT], &[9; NONCE]).unwrap()
    }

    #[test]
    fn what_goes_in_comes_out_the_same() {
        let text = seal(b"what travels", PASSWORD, NOW).unwrap();
        assert_eq!(open(&text, PASSWORD).unwrap(), b"what travels");
    }

    #[test]
    fn the_head_says_how_to_open_it_and_nothing_about_what_is_inside() {
        let text = sealed();
        let (head, body) = text.split_once("--\n").unwrap();
        assert_eq!(
            head,
            format!(
                "RUSTY-FISH-ENVELOPE 1\nwritten: 2026-11-25T20:38:51Z\nprogram: {}\nkdf: argon2id13 \
                 2 65536 1\ncipher: xchacha20poly1305\n",
                env!("CARGO_PKG_VERSION")
            )
        );
        // The body in lines of at most 76 characters.
        assert!(body.lines().all(|line| !line.is_empty() && line.len() <= 76), "got {body}");
        assert!(!text.contains("what travels"));
        assert!(!text.contains(PASSWORD));
    }

    #[test]
    fn two_envelopes_of_the_same_contents_differ() {
        // Salt and nonce are new for each envelope.
        let one = seal(b"what travels", PASSWORD, NOW).unwrap();
        let two = seal(b"what travels", PASSWORD, NOW).unwrap();
        assert_ne!(one, two);
    }

    #[test]
    fn a_wrong_password_opens_nothing_and_says_that_nothing_changed() {
        let why = open(&sealed(), "another password!").unwrap_err();
        assert_eq!(why, "wrong password, or the envelope was changed; nothing was changed");
    }

    #[test]
    fn twelve_characters_are_counted_as_characters() {
        // Eleven characters are not enough.
        assert!(seal(b"x", "elf-zeichen", NOW).unwrap_err().contains("at least 12 characters"));
        // Six umlauts are twelve bytes and yet only six characters; Pacioli
        // counts bytes and would let them through (Neo's note of
        // 24 November 2026).
        assert_eq!("äöüäöü".len(), 12);
        assert!(seal(b"x", "äöüäöü", NOW).is_err());
        let text = seal(b"x", "äöüäöüäöüäöü", NOW).unwrap();
        assert_eq!(open(&text, "äöüäöüäöüäöü").unwrap(), b"x");
    }

    #[test]
    fn a_changed_head_or_body_does_not_open() {
        let text = sealed();
        let changed = "wrong password, or the envelope was changed; nothing was changed";
        // The head is sealed along with it.
        let later = text.replace("2026-11-25T20:38:51Z", "2027-01-01T00:00:00Z");
        assert_eq!(open(&later, PASSWORD).unwrap_err(), changed);
        let other = text.replace("program: ", "program: 9");
        assert_eq!(open(&other, PASSWORD).unwrap_err(), changed);
        // One character in the body.
        let (head, body) = text.split_once("--\n").unwrap();
        let flipped = if body.starts_with('A') { 'B' } else { 'A' };
        let body = format!("{flipped}{}", &body[1..]);
        assert_eq!(open(&format!("{head}--\n{body}"), PASSWORD).unwrap_err(), changed);
    }

    #[test]
    fn the_derivation_is_read_from_the_head_and_never_guessed() {
        let text = sealed();
        let none = text.replace("kdf: argon2id13 2 65536 1\n", "");
        assert!(open(&none, PASSWORD).unwrap_err().contains("does not say how its key is derived"));
        // Lowered: not opened, and without computing first.
        let weak = text.replace("kdf: argon2id13 2 65536 1", "kdf: argon2id13 1 8 1");
        assert!(open(&weak, PASSWORD).unwrap_err().contains("outside what this program accepts"));
        // Excessive: a file does not make the computer fetch any amount of memory.
        let huge = text.replace("kdf: argon2id13 2 65536 1", "kdf: argon2id13 2 4000000000 1");
        assert!(open(&huge, PASSWORD).unwrap_err().contains("outside what this program accepts"));
        let other = text.replace("kdf: argon2id13", "kdf: scrypt");
        assert!(open(&other, PASSWORD).unwrap_err().contains("does not know"));
        let cipher = text.replace("cipher: xchacha20poly1305", "cipher: rot13");
        assert!(open(&cipher, PASSWORD).unwrap_err().contains("a cipher this program does not know"));
    }

    #[test]
    fn the_first_line_has_to_match_exactly() {
        let text = sealed();
        let next = text.replace("RUSTY-FISH-ENVELOPE 1", "RUSTY-FISH-ENVELOPE 2");
        let why = open(&next, PASSWORD).unwrap_err();
        assert!(why.contains("another form (\"RUSTY-FISH-ENVELOPE 2\")"), "got {why}");
        assert!(open("hello there", PASSWORD).unwrap_err().contains("this is not an envelope"));
        assert!(open("", PASSWORD).unwrap_err().contains("this is not an envelope"));
        // A document of `profile export` is not an envelope.
        let export = "{\n  \"format\": \"rusty-fish-profiles\"\n}\n";
        assert!(open(export, PASSWORD).unwrap_err().contains("this is not an envelope"));
    }

    #[test]
    fn line_endings_of_windows_and_a_bom_do_not_matter() {
        let text = sealed();
        let windows = format!("\u{feff}{}", text.replace('\n', "\r\n"));
        assert_eq!(open(&windows, PASSWORD).unwrap(), b"what travels");
    }

    #[test]
    fn a_cut_off_envelope_is_damaged_not_a_wrong_password() {
        let text = sealed();
        let (head, _) = text.split_once("--\n").unwrap();
        let why = open(&format!("{head}--\nAAAA\n"), PASSWORD).unwrap_err();
        assert!(why.contains("damaged"), "got {why}");
        let why = open(&format!("{head}--\n!!!\n"), PASSWORD).unwrap_err();
        assert!(why.contains("damaged"), "got {why}");
    }

    #[test]
    fn the_contents_come_back_as_they_went_in() {
        let secrets = vec![
            ("discord".to_owned(), "made-up token".to_owned()),
            ("openai".to_owned(), "made-up key".to_owned()),
        ];
        let text = body(Some("{ \"format\": \"rusty-fish-profiles\" }\n"), &secrets);
        let back = contents(text.as_bytes()).unwrap();
        assert_eq!(back.profiles.as_deref(), Some("{ \"format\": \"rusty-fish-profiles\" }\n"));
        assert_eq!(back.secrets, secrets);

        // Without profiles, with secrets only, it is an envelope too.
        let back = contents(body(None, &secrets).as_bytes()).unwrap();
        assert_eq!(back.profiles, None);
        assert_eq!(back.secrets.len(), 2);
    }

    #[test]
    fn contents_of_another_form_are_not_read() {
        assert!(contents(b"hello").is_err());
        assert!(contents(b"{\"format\": \"something else\"}").is_err());
        let next = json!({ "format": BODY_FORMAT, "version": 2, "profiles": null, "secrets": {} });
        // The contents deliberately have no output for debugging: there are
        // secrets in them.
        let why = contents(next.to_string().as_bytes()).err().unwrap();
        assert!(why.contains("form 2"), "got {why}");
        assert!(why.contains("Nothing was changed"), "got {why}");
    }

    /// A store for the tests: what already lies at the destination, and what is
    /// added.
    fn take(here: &[(&str, &str)], secrets: &[(&str, &str)]) -> (SecretsTaken, BTreeMap<String, String>) {
        let store: RefCell<BTreeMap<String, String>> =
            RefCell::new(here.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect());
        let secrets: Vec<(String, String)> =
            secrets.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        let taken = take_secrets(
            &secrets,
            &["discord", "openai", "anthropic"],
            &|entry| Ok(store.borrow().get(entry).cloned()),
            &|entry, secret| {
                store.borrow_mut().insert(entry.to_owned(), secret.to_owned());
                Ok(())
            },
        )
        .unwrap();
        (taken, store.into_inner())
    }

    #[test]
    fn secrets_go_where_nothing_lies_yet() {
        let (taken, store) = take(&[], &[("discord", "token"), ("openai", "key")]);
        assert_eq!(taken.stored, ["discord", "openai"]);
        assert!(taken.same.is_empty() && taken.refused.is_empty());
        assert_eq!(store["discord"], "token");
        assert_eq!(store["openai"], "key");
    }

    #[test]
    fn a_secret_that_lies_here_already_is_never_replaced() {
        let (taken, store) =
            take(&[("discord", "the one here"), ("openai", "key")], &[("discord", "token"), ("openai", "key")]);
        // The same: nothing to do. A different one: refused, with the reason.
        assert_eq!(taken.same, ["openai"]);
        assert!(taken.stored.is_empty());
        assert_eq!(taken.refused.len(), 1);
        assert_eq!(taken.refused[0].0, "discord");
        assert!(taken.refused[0].1.contains("remove it first"), "got {:?}", taken.refused);
        assert_eq!(store["discord"], "the one here");
    }

    #[test]
    fn an_entry_this_program_does_not_know_is_refused() {
        // The access to Matrix too: it never travels along, and if it were in a
        // file, it would not be stored.
        let (taken, store) = take(&[], &[("matrix", "a session"), ("openai", "  ")]);
        assert!(taken.stored.is_empty());
        assert_eq!(taken.refused.len(), 2);
        assert!(store.is_empty());
    }
}
