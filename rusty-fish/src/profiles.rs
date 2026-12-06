//! Profiles: several saved settings, each with its own state.
//!
//! Nemesus on 20 November 2026 (translated from German): "We could save
//! profiles. Then we would no longer need to clone bots. You open the Windows
//! program and get a window with all profiles. Each one you can edit and then
//! save. Saved profiles you can start."
//!
//! A profile is a settings file in the known format, `<name>.toml`, with its
//! state file `<name>.state.json` next to it. This program is the only reader
//! and writer of these files. A user interface talks to it only through the
//! commands `rusty-fish profile …` and exchanges JSON. This way the same
//! profile later also runs on a server without a screen.

use crate::lock;
use rusty_fish_house::clock::utc_date;
use rusty_fish_house::config::Config;
use rusty_fish_house::document::Document;
use rusty_fish_house::state::Store;
use rusty_fish_house::texts::service_name;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The bot entry in the store, after which the lock is named.
pub const BOT: &str = "discord";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Other,
}

pub fn this_os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::MacOs
    } else {
        Os::Other
    }
}

/// The folder in which Rusty Fish keeps its things. `get` reads an
/// environment variable; a parameter, so the tests do not have to change the
/// environment of the process.
///
/// `RUSTY_FISH_HOME` replaces the whole folder, for tests and special cases.
/// Deliberately without a library of its own: there are three cases.
pub fn home(get: &dyn Fn(&str) -> Option<String>, os: Os) -> Result<PathBuf, String> {
    // Set to empty counts as not set.
    let set = |key: &str| get(key).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    if let Some(explicit) = set("RUSTY_FISH_HOME") {
        return Ok(PathBuf::from(explicit));
    }
    let found = match os {
        Os::Windows => set("APPDATA").map(|appdata| PathBuf::from(appdata).join("rusty-fish")),
        Os::MacOs => set("HOME").map(|home| {
            PathBuf::from(home).join("Library").join("Application Support").join("rusty-fish")
        }),
        Os::Other => set("XDG_CONFIG_HOME")
            .map(|config| PathBuf::from(config).join("rusty-fish"))
            .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".config").join("rusty-fish"))),
    };
    // Better to fail aloud than to keep profiles in a guessed place.
    found.ok_or_else(|| {
        "cannot tell where to keep the profiles on this system; set RUSTY_FISH_HOME to a folder"
            .to_owned()
    })
}

/// Names that Windows reserves for devices. A file `con.toml` cannot be
/// created there.
const DEVICE_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Checks a profile name: only a-z, 0-9, hyphen and underscore, 1 to 40
/// characters. The name becomes a file name, hence so narrow.
pub fn valid_name(name: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if name.is_empty() || name.len() > 40 || !name.chars().all(allowed) {
        return Err(format!(
            "a profile name may use only a-z, 0-9, '-' and '_', and be 1 to 40 characters long; \
             got {name:?}"
        ));
    }
    if DEVICE_NAMES.contains(&name) {
        return Err(format!("{name:?} is a name Windows keeps for devices; choose another one"));
    }
    Ok(())
}

/// Timestamp for file names in the trash, in UTC: "20261120-070102".
pub fn stamp(seconds_since_epoch: u64) -> String {
    let date = utc_date(seconds_since_epoch).replace('-', "");
    let of_day = seconds_since_epoch % 86_400;
    format!("{date}-{:02}{:02}{:02}", of_day / 3_600, of_day % 3_600 / 60, of_day % 60)
}

fn no_such_profile(name: &str) -> String {
    format!("there is no profile named \"{name}\"")
}

/// Reads the ID of an entry in the trash: the name of the profile and when
/// it was deleted, for example `tea-time-20261120-070102` or, with two
/// deletions in the same second, `tea-time-20261120-070102-2`.
///
/// The ID is the file name without extension. It comes from outside (from
/// the window or from the terminal); everything that does not look like this
/// is refused, so that nobody points with it to a file outside the trash.
fn trashed(id: &str) -> Result<(String, String), String> {
    let not_one = || format!("{id:?} is no entry of the trash");
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if id.is_empty() || id.len() > 80 || !id.chars().all(allowed) {
        return Err(not_one());
    }
    let digits = |part: &str, len: usize| part.len() == len && part.chars().all(|c| c.is_ascii_digit());
    let parts: Vec<&str> = id.split('-').collect();
    let n = parts.len();
    // With a counter at the end, or without.
    let stamp_at = if n >= 4
        && digits(parts[n - 3], 8)
        && digits(parts[n - 2], 6)
        && parts[n - 1].chars().all(|c| c.is_ascii_digit())
        && !digits(parts[n - 1], 6)
    {
        n - 3
    } else if n >= 3 && digits(parts[n - 2], 8) && digits(parts[n - 1], 6) {
        n - 2
    } else {
        return Err(not_one());
    };
    let name = parts[..stamp_at].join("-");
    valid_name(&name).map_err(|_| not_one())?;
    let (date, time) = (parts[stamp_at], parts[stamp_at + 1]);
    let deleted = format!(
        "{}-{}-{} {}:{}:{} UTC",
        &date[..4],
        &date[4..6],
        &date[6..],
        &time[..2],
        &time[2..4],
        &time[4..]
    );
    Ok((name, deleted))
}

/// Creates a folder of the fish, together with everything above it that is
/// still missing.
///
/// On Unix for the fish's account only (0700). The profiles and their state
/// hold names and IDs of people; on a server with several accounts nobody
/// else should read them. Until 24 November 2026 the folders were created
/// there with the usual permissions (measured: 0755, files 0644), and only
/// the guide advised `chmod 700`.
///
/// Named limit: a folder that already exists stays as it is. Whoever puts
/// the fish into an open folder with `RUSTY_FISH_HOME` has opened it
/// themselves; the folders inside it the fish still creates closed. On
/// Windows, what the user's folder prescribes anyway applies.
pub fn create_private(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    let created = {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    };
    #[cfg(not(unix))]
    let created = std::fs::create_dir_all(dir);
    created.map_err(|e| format!("cannot create {}: {e}", dir.display()))
}

/// Writes a file so that a crash in the middle leaves no half file under the
/// right name: first write next to it, then rename.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = path.to_owned().into_os_string();
    tmp.push(".tmp");
    let done = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The profile folder.
#[derive(Debug, Clone)]
pub struct Folder {
    dir: PathBuf,
}

impl Folder {
    pub fn at(dir: PathBuf) -> Folder {
        Folder { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn config_path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.toml"))
    }

    pub fn state_path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.state.json"))
    }

    /// All profiles, as the JSON that `profile list --json` prints.
    pub fn list(&self) -> Result<Value, String> {
        let names = self.names()?;
        let running = lock::running(&self.dir, BOT).map(|r| r.profiles).unwrap_or_default();
        let profiles: Vec<Value> =
            names.iter().map(|name| self.entry(name, running.contains(name))).collect();
        Ok(json!({ "dir": self.dir.to_string_lossy(), "profiles": profiles }))
    }

    /// The names of all saved profiles, sorted.
    pub fn names(&self) -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        match std::fs::read_dir(&self.dir) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let file = entry.file_name().to_string_lossy().into_owned();
                    // A profile is a file `<name>.toml` with a valid name.
                    // Everything else in the folder (states, trash, locks, foreign
                    // files) is not one.
                    let Some(name) = file.strip_suffix(".toml") else { continue };
                    if valid_name(name).is_ok() && entry.path().is_file() {
                        names.push(name.to_owned());
                    }
                }
            }
            // The folder exists only once the first profile is saved.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot read {}: {e}", self.dir.display())),
        }
        names.sort();
        Ok(names)
    }

    /// One entry of the list. A broken profile does not break off the list:
    /// it appears with `ok: false` and the reason.
    fn entry(&self, name: &str, running: bool) -> Value {
        let path = self.config_path(name);
        let mut entry = json!({
            "name": name,
            "path": path.to_string_lossy(),
            "ok": false,
            "error": null,
            "usage": null,
            "running": running,
        });
        let config = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))
            .and_then(|text| Config::parse(&text));
        let config = match config {
            Ok(config) => config,
            Err(why) => {
                entry["error"] = json!(why);
                return entry;
            }
        };

        // The same fields as in the editable document, not listed by hand once
        // more. In addition, per seat, whether this fish serves it: that is
        // computed and therefore stands only here, not in the document.
        let document = Document::from(&config).with_served(&config);
        if let Ok(Value::Object(fields)) = serde_json::to_value(document) {
            for (key, value) in fields {
                entry[key.as_str()] = value;
            }
        }
        entry["ok"] = json!(true);
        // Where the sentences go: the service, as the request for consent names
        // it, and whether it stands on this computer, in one's own network or
        // outside. Computed, therefore only here and not in the document.
        entry["ai"] = json!({
            "service": service_name(&config.service_address()),
            "place": config.ai_place().id(),
        });

        let state = self.state_path(name);
        if state.exists() {
            match Store::open(&state) {
                Ok(store) => {
                    let tally = store.tally();
                    // Without a date nothing was ever counted.
                    if !tally.day.is_empty() {
                        entry["usage"] = json!({
                            "day": tally.day,
                            "translation_tokens": tally.translation_tokens,
                            "allowed_today": tally.allowed_today(&config.limits),
                        });
                    }
                }
                // With a damaged state the fish does not start. The list should
                // say so instead of keeping quiet about it until the start.
                Err(why) => {
                    entry["ok"] = json!(false);
                    entry["error"] = json!(why);
                }
            }
        }
        entry
    }

    /// The editable document of a profile.
    pub fn show(&self, name: &str) -> Result<Document, String> {
        valid_name(name)?;
        let text = self.read_config(name)?;
        let mut document = Document::from(&Config::parse(&text)?);
        document.name = Some(name.to_owned());
        Ok(document)
    }

    /// The text of the settings file of a profile.
    pub fn read_config(&self, name: &str) -> Result<String, String> {
        let path = self.config_path(name);
        std::fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                no_such_profile(name)
            } else {
                format!("cannot read {}: {e}", path.display())
            }
        })
    }

    /// Checks a document and writes it as `<name>.toml`. Only when the check
    /// is passed is anything written; the state stays untouched.
    ///
    /// The name comes from the command. A `name` in the document is ignored,
    /// so that "save under a new name" can send the same document.
    pub fn save(&self, name: &str, json: &str) -> Result<(), String> {
        valid_name(name)?;
        // One truth: the document becomes TOML and is then read like any file.
        // What the fish would refuse at the start is never saved.
        let (toml, _) = Document::from_json(json)?.check()?;
        create_private(&self.dir)?;
        write_whole(&self.config_path(name), toml.as_bytes())
    }

    /// Moves a profile together with its state to the trash. Nothing is
    /// erased. Returns the place of the moved settings file.
    pub fn delete(&self, name: &str, stamp: &str) -> Result<PathBuf, String> {
        valid_name(name)?;
        let config = self.config_path(name);
        if !config.is_file() {
            return Err(no_such_profile(name));
        }
        // Taking the files away from a running fish would mean that it writes
        // its state to a place that no longer exists.
        if lock::running(&self.dir, BOT).is_some_and(|r| r.profiles.iter().any(|p| p == name)) {
            return Err(format!("profile \"{name}\" is running; stop it before deleting it"));
        }

        let trash = self.trash_dir();
        create_private(&trash)?;
        // Two deletions in the same second must not overwrite each other.
        let mut base = format!("{name}-{stamp}");
        let mut n = 1;
        while trash.join(format!("{base}.toml")).exists()
            || trash.join(format!("{base}.state.json")).exists()
        {
            n += 1;
            base = format!("{name}-{stamp}-{n}");
        }

        let moved = trash.join(format!("{base}.toml"));
        std::fs::rename(&config, &moved)
            .map_err(|e| format!("cannot move {}: {e}", config.display()))?;
        let state = self.state_path(name);
        if state.exists() {
            std::fs::rename(&state, trash.join(format!("{base}.state.json")))
                .map_err(|e| format!("cannot move {}: {e}", state.display()))?;
        }
        Ok(moved)
    }

    fn trash_dir(&self) -> PathBuf {
        self.dir.join("trash")
    }

    /// What lies in the trash, as the JSON that `profile trash --json` prints:
    /// the most recently deleted first.
    ///
    /// Nemesus on 23 November 2026 (translated from German): "is there also a
    /// way to bring the deleted profile back from the trash or to delete it
    /// for good?" Until then both worked only by hand in the folder.
    pub fn trash(&self) -> Result<Value, String> {
        let trash = self.trash_dir();
        let mut found: Vec<(String, String, String, bool)> = Vec::new();
        match std::fs::read_dir(&trash) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let file = entry.file_name().to_string_lossy().into_owned();
                    let Some(id) = file.strip_suffix(".toml") else { continue };
                    // What does not look as if `delete` put it there is not an
                    // entry: the window should offer nothing that the program
                    // cannot bring back afterwards.
                    let Ok((name, deleted)) = trashed(id) else { continue };
                    let state = trash.join(format!("{id}.state.json")).is_file();
                    found.push((id.to_owned(), name, deleted, state));
                }
            }
            // The folder exists only once the first profile is deleted.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot read {}: {e}", trash.display())),
        }
        // By the time, the newest first; if equal, by name.
        found.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
        let deleted: Vec<Value> = found
            .into_iter()
            .map(|(id, name, deleted, state)| {
                json!({ "id": id, "name": name, "deleted": deleted, "state": state })
            })
            .collect();
        Ok(json!({ "dir": trash.to_string_lossy(), "deleted": deleted }))
    }

    /// Brings a deleted profile together with its state back from the trash,
    /// under its old name or under `name`. Returns the name under which it
    /// now stands.
    ///
    /// It is moved, not copied: afterwards it no longer lies in the trash. A
    /// profile that already exists under the name is never replaced.
    pub fn restore(&self, id: &str, name: Option<&str>) -> Result<String, String> {
        let (old_name, _) = trashed(id)?;
        let name = name.unwrap_or(&old_name);
        valid_name(name)?;
        let trash = self.trash_dir();
        let config = trash.join(format!("{id}.toml"));
        if !config.is_file() {
            return Err(format!("there is nothing named \"{id}\" in the trash"));
        }
        if self.config_path(name).exists() || self.state_path(name).exists() {
            return Err(format!(
                "a profile named \"{name}\" already exists; put this one back under another name"
            ));
        }
        // First the state, then the settings: a profile counts as there only
        // once its settings file is there.
        let state = trash.join(format!("{id}.state.json"));
        if state.is_file() {
            std::fs::rename(&state, self.state_path(name))
                .map_err(|e| format!("cannot move {}: {e}", state.display()))?;
        }
        std::fs::rename(&config, self.config_path(name))
            .map_err(|e| format!("cannot move {}: {e}", config.display()))?;
        Ok(name.to_owned())
    }

    /// Erases a profile in the trash for good: its settings and what the fish
    /// has remembered about it. That cannot be undone.
    ///
    /// Named limit: the log of the profile in the folder `logs` stays where it
    /// is. It belongs to the name, not to this one deletion, and the window
    /// continues it when there is a profile of this name again.
    pub fn erase(&self, id: &str) -> Result<(), String> {
        trashed(id)?;
        let trash = self.trash_dir();
        let config = trash.join(format!("{id}.toml"));
        if !config.is_file() {
            return Err(format!("there is nothing named \"{id}\" in the trash"));
        }
        let state = trash.join(format!("{id}.state.json"));
        if state.is_file() {
            std::fs::remove_file(&state)
                .map_err(|e| format!("cannot erase {}: {e}", state.display()))?;
        }
        std::fs::remove_file(&config).map_err(|e| format!("cannot erase {}: {e}", config.display()))
    }

    /// Takes an existing settings file byte for byte as a profile, together
    /// with the state file next to it, if there is one.
    ///
    /// Byte for byte, not read and rewritten: this way the comments of the
    /// file are kept until it is saved from the window for the first time. A
    /// file the fish cannot read is taken all the same and appears in the list
    /// with its error.
    pub fn import(&self, source: &Path, name: &str) -> Result<(), String> {
        valid_name(name)?;
        if self.config_path(name).exists() || self.state_path(name).exists() {
            return Err(format!("a profile named \"{name}\" already exists"));
        }
        let settings = std::fs::read(source)
            .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
        // The state lies next to the settings, as `run --config` puts it.
        let source_state = source.with_extension("state.json");
        let state = if source_state.is_file() {
            Some(
                std::fs::read(&source_state)
                    .map_err(|e| format!("cannot read {}: {e}", source_state.display()))?,
            )
        } else {
            None
        };

        create_private(&self.dir)?;
        // First the state, then the settings: a profile counts as there only
        // once its settings file is there.
        if let Some(state) = state {
            write_whole(&self.state_path(name), &state)?;
        }
        write_whole(&self.config_path(name), &settings)
    }

    /// All profiles with their state as one document, for moving to another
    /// computer and as a backup. Returns the document and the number of
    /// profiles in it.
    ///
    /// Nemesus on 24 November 2026 (translated from German): "How about an
    /// import export function? Then I could transfer all the profiles I have
    /// set up with one click?"
    ///
    /// The document holds no secret and nothing about the fish's Matrix
    /// account: those one stores anew at the new place. Decided by him on the
    /// same day, after a version with secrets had been discussed ("then we do
    /// it the way you suggest", translated). The names of the two commands,
    /// `profile export` and `profile import` without `--name`, he confirmed
    /// ("Yes, leave it like that", translated).
    ///
    /// Settings and state are in it as text, character for character as in
    /// the files: this way the comments of a settings file are kept, as with
    /// [`Folder::import`]. The trash does not travel along.
    pub fn export(&self, now: u64) -> Result<(String, usize), String> {
        let names = self.names()?;
        if names.is_empty() {
            return Err(format!("there is no profile to export in {}", self.dir.display()));
        }
        let mut profiles = Vec::new();
        for name in &names {
            let settings = self.read_config(name)?;
            let state_path = self.state_path(name);
            let state = match std::fs::read_to_string(&state_path) {
                Ok(text) => Value::String(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Null,
                Err(e) => return Err(format!("cannot read {}: {e}", state_path.display())),
            };
            profiles.push(json!({ "name": name, "settings": settings, "state": state }));
        }
        let of_day = now % 86_400;
        let written = format!(
            "{}T{:02}:{:02}:{:02}Z",
            utc_date(now),
            of_day / 3_600,
            of_day % 3_600 / 60,
            of_day % 60
        );
        // The head comes first, so that one can see from a file what it is and
        // from when, without leafing through all the profiles. The library would
        // sort the fields alphabetically and put the profiles in between; that
        // is why the outer brace is set by hand. A JSON string never contains a
        // line break, so the replacing only indents the frame.
        let list = serde_json::to_string_pretty(&profiles)
            .map_err(|e| format!("cannot write the profiles down: {e}"))?
            .replace('\n', "\n  ");
        let text = format!(
            "{{\n  \"format\": {},\n  \"version\": {EXPORT_VERSION},\n  \"written\": {},\n  \
             \"program\": {},\n  \"profiles\": {list}\n}}\n",
            json!(EXPORT_FORMAT),
            json!(written),
            json!(env!("CARGO_PKG_VERSION")),
        );
        Ok((text, names.len()))
    }

    /// Takes up the profiles of a document from [`Folder::export`], each under
    /// its name.
    ///
    /// The rules come from Pacioli's export, as Neo wrote them down for the
    /// fish on 24 November 2026:
    /// - The form has to match exactly. A later one is not read: it would
    ///   have to be guessed.
    /// - No silent renaming and no silent replacing. If a name already exists
    ///   here, this profile is refused and named with its reason; the others
    ///   are taken up. Whoever wants to replace a profile deletes it
    ///   themselves first (it goes to the trash).
    /// - First everything is checked, then written: a document that cannot be
    ///   read changes nothing.
    pub fn import_all(&self, document: &str) -> Result<Imported, String> {
        let not_one = "this is not a file written by `rusty-fish profile export`";
        let document: Value = serde_json::from_str(document.trim_start_matches('\u{feff}'))
            .map_err(|_| not_one.to_owned())?;
        if document["format"] != EXPORT_FORMAT {
            return Err(not_one.to_owned());
        }
        if document["version"] != EXPORT_VERSION {
            return Err(format!(
                "this file is written in form {} of the export; this program reads form \
                 {EXPORT_VERSION} only. Nothing was changed",
                document["version"]
            ));
        }
        let entries = document["profiles"].as_array().ok_or_else(|| not_one.to_owned())?;

        let mut taken: Vec<(String, &str, Option<&str>)> = Vec::new();
        let mut refused = Vec::new();
        for entry in entries {
            let name = match entry["name"].as_str() {
                Some(name) => name.to_owned(),
                // Without a name one cannot even say what was refused.
                None => return Err(not_one.to_owned()),
            };
            let why = if let Err(why) = valid_name(&name) {
                Some(why)
            } else if taken.iter().any(|(seen, _, _)| *seen == name) {
                Some("the file holds this name twice".to_owned())
            } else if self.config_path(&name).exists() || self.state_path(&name).exists() {
                Some(
                    "a profile of this name already exists here; delete it first to replace it"
                        .to_owned(),
                )
            } else {
                None
            };
            let state = match &entry["state"] {
                Value::Null => Some(None),
                Value::String(text) => Some(Some(text.as_str())),
                _ => None,
            };
            match (why, entry["settings"].as_str(), state) {
                (Some(why), _, _) => refused.push((name, why)),
                (None, Some(settings), Some(state)) => taken.push((name, settings, state)),
                (None, _, _) => refused.push((name, "its settings or its state cannot be read".to_owned())),
            }
        }

        let mut created = Vec::new();
        if !taken.is_empty() {
            create_private(&self.dir)?;
        }
        for (name, settings, state) in taken {
            // First the state, then the settings: a profile counts as there
            // only once its settings file is there.
            let written = match state {
                Some(state) => write_whole(&self.state_path(&name), state.as_bytes()),
                None => Ok(()),
            }
            .and_then(|()| write_whole(&self.config_path(&name), settings.as_bytes()));
            if let Err(why) = written {
                return Err(if created.is_empty() {
                    why
                } else {
                    format!("{why}; taken before that: {}", created.join(", "))
                });
            }
            created.push(name);
        }
        Ok(Imported { created, refused })
    }
}

/// By what the fish recognises a document of `profile export`.
pub const EXPORT_FORMAT: &str = "rusty-fish-profiles";
/// The form of the document. Another one is not read.
pub const EXPORT_VERSION: u64 = 1;
/// A file of profiles does not get bigger than this; anything above is not
/// read into memory in the first place.
pub const EXPORT_LIMIT: u64 = 16 * 1024 * 1024;

/// What happened when a document with several profiles was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The names of the profiles that are there now.
    pub created: Vec<String>,
    /// The refused ones, each with its reason.
    pub refused: Vec<(String, String)>,
}

impl Imported {
    /// As the JSON that `profile import --json` prints.
    pub fn json(&self) -> Value {
        let refused: Vec<Value> =
            self.refused.iter().map(|(name, why)| json!({ "name": name, "why": why })).collect();
        json!({ "created": self.created, "refused": refused })
    }
}

/// Whether this text is a document of `profile export`, in whatever form.
pub fn is_export(text: &str) -> bool {
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        .is_ok_and(|document| document["format"] == EXPORT_FORMAT)
}

/// Writes a new file and never replaces an existing one in doing so. On Unix
/// readable for this account only (0600): a file of profiles holds names and
/// IDs of people.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("{} already exists; choose another name, nothing is replaced", path.display())
        } else {
            format!("cannot write {}: {e}", path.display())
        }
    })?;
    file.write_all(bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::Running;

    fn temp(name: &str) -> Folder {
        let dir =
            std::env::temp_dir().join(format!("rusty-fish-prof-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Folder::at(dir.join("profiles"))
    }

    fn clean(folder: &Folder) {
        let _ = std::fs::remove_dir_all(folder.dir().parent().unwrap());
    }

    const DOC: &str = r#"{
        "name": "ignored",
        "model": "some-model",
        "base_url": null,
        "host": "100",
        "ai_names": ["Fish", "Фиш"],
        "limits": {"translation_tokens_per_day": 5000, "questions_per_guest_per_day": 2},
        "rooms": [{"pass_through": ["English"], "context_lines": 6, "seats": [
            {"channel": "111", "lang": "German", "gender": "male"},
            {"channel": "222", "lang": "Russian", "gender": "female"}
        ]}],
        "people": [{"id": "100", "gender": "male"}]
    }"#;

    /// The profiles hold names and IDs of people. On a server with several
    /// accounts nobody else should read them.
    #[test]
    #[cfg(unix)]
    fn the_folders_the_fish_creates_are_for_its_account_only() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;

        let f = temp("private");
        let home = f.dir().parent().unwrap().to_path_buf();
        f.save("tea", DOC).unwrap();
        assert_eq!(mode(&home), 0o700, "the fish's folder");
        assert_eq!(mode(f.dir()), 0o700, "the profiles");
        f.delete("tea", "20261124-010203").unwrap();
        assert_eq!(mode(&f.dir().join("trash")), 0o700, "the trash");
        let who = Running { profiles: Vec::new(), pid: 1, started: 1 };
        let held = lock::acquire(f.dir(), BOT, &who).unwrap();
        assert_eq!(mode(&f.dir().join(".locks")), 0o700, "the locks");
        drop(held);
        clean(&f);

        // A folder that already existed stays as it is; what the fish creates
        // inside it is still for the fish only.
        let f = temp("open-home");
        let home = f.dir().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
        f.save("tea", DOC).unwrap();
        assert_eq!(mode(&home), 0o755);
        assert_eq!(mode(f.dir()), 0o700);
        clean(&f);
    }

    /// A settings file as someone writes it by hand: with a comment and with
    /// the line endings of Windows.
    const BY_HAND: &str = "# tea in the evening\r\nmodel = \"some-model\"\r\nhost = \"100\"\r\n\r\n[[room]]\r\n  [[room.seat]]\r\n  discord = \"111\"\r\n  lang = \"German\"\r\n  [[room.seat]]\r\n  discord = \"222\"\r\n  lang = \"Russian\"\r\n";

    /// A folder with three profiles: one from the window, one written by hand,
    /// one with state.
    fn three(name: &str) -> Folder {
        let f = temp(name);
        f.save("rooms", DOC).unwrap();
        f.save("tea", DOC).unwrap();
        std::fs::write(f.state_path("tea"), "{\"agreed\":[\"100\"],\"read\":{\"111\":\"9\"}}").unwrap();
        let by_hand = f.dir().parent().unwrap().join("by-hand.toml");
        std::fs::write(&by_hand, BY_HAND).unwrap();
        f.import(&by_hand, "evening").unwrap();
        f
    }

    #[test]
    fn all_profiles_travel_in_one_file_and_arrive_as_they_were() {
        let here = three("export-here");
        let (document, count) = here.export(1_800_000_000).unwrap();
        assert_eq!(count, 3);

        let head: Value = serde_json::from_str(&document).unwrap();
        assert_eq!(head["format"], "rusty-fish-profiles");
        assert_eq!(head["version"], 1);
        assert_eq!(head["written"], "2027-01-15T08:00:00Z");
        assert_eq!(head["program"], env!("CARGO_PKG_VERSION"));
        assert!(is_export(&document));
        // The head comes first, before the profiles.
        assert!(
            document.starts_with(
                "{\n  \"format\": \"rusty-fish-profiles\",\n  \"version\": 1,\n  \"written\": \"2027-01-15T08:00:00Z\",\n"
            ),
            "got {}",
            &document[..120]
        );

        // The other computer: there not even the folder exists yet.
        let there = temp("export-there");
        let imported = there.import_all(&document).unwrap();
        assert_eq!(imported.created, ["evening", "rooms", "tea"]);
        assert!(imported.refused.is_empty());
        for name in ["evening", "rooms", "tea"] {
            assert_eq!(
                std::fs::read(there.config_path(name)).unwrap(),
                std::fs::read(here.config_path(name)).unwrap(),
                "{name}"
            );
        }
        // What was written by hand stays character for character, comment included.
        assert_eq!(std::fs::read_to_string(there.config_path("evening")).unwrap(), BY_HAND);
        // The state travels along where there is one, and only there.
        assert_eq!(
            std::fs::read(there.state_path("tea")).unwrap(),
            std::fs::read(here.state_path("tea")).unwrap()
        );
        assert!(!there.state_path("rooms").exists());
        // And back: the same document once more.
        assert_eq!(there.export(1_800_000_000).unwrap().0, document);
        clean(&here);
        clean(&there);
    }

    #[test]
    fn a_name_that_exists_is_refused_and_nothing_is_replaced() {
        let here = three("export-clash-here");
        let (document, _) = here.export(1_800_000_000).unwrap();
        let there = temp("export-clash-there");
        let other = DOC.replace("some-model", "another-model");
        there.save("tea", &other).unwrap();
        let before = std::fs::read(there.config_path("tea")).unwrap();

        let imported = there.import_all(&document).unwrap();
        assert_eq!(imported.created, ["evening", "rooms"]);
        assert_eq!(imported.refused.len(), 1);
        let (name, why) = &imported.refused[0];
        assert_eq!(name, "tea");
        assert!(why.contains("already exists here"), "got {why}");
        // The profile here is as it was and has not received the foreign state.
        assert_eq!(std::fs::read(there.config_path("tea")).unwrap(), before);
        assert!(!there.state_path("tea").exists());
        // No profile under a made-up name.
        assert_eq!(there.names().unwrap(), ["evening", "rooms", "tea"]);

        // A second time nothing more is taken up, and nothing breaks.
        let again = there.import_all(&document).unwrap();
        assert!(again.created.is_empty());
        assert_eq!(again.refused.len(), 3);
        assert_eq!(
            again.json()["refused"][0],
            json!({"name": "evening", "why": "a profile of this name already exists here; delete it first to replace it"})
        );

        // Whoever wants to replace deletes first themselves; the old one lies in
        // the trash.
        there.delete("tea", "20261124-010203").unwrap();
        let replaced = there.import_all(&document).unwrap();
        assert_eq!(replaced.created, ["tea"]);
        assert_eq!(
            std::fs::read(there.config_path("tea")).unwrap(),
            std::fs::read(here.config_path("tea")).unwrap()
        );
        clean(&here);
        clean(&there);
    }

    #[test]
    fn a_file_in_another_form_is_not_guessed_at() {
        let here = three("export-form-here");
        let (document, _) = here.export(1_800_000_000).unwrap();
        let there = temp("export-form-there");

        let later = document.replace("\"version\": 1", "\"version\": 2");
        assert_ne!(later, document);
        let why = there.import_all(&later).unwrap_err();
        assert!(why.contains("form 2"), "got {why}");
        assert!(why.contains("Nothing was changed"), "got {why}");

        for other in ["", "not json", BY_HAND, "{}", "[1, 2]", "{\"format\": \"something-else\", \"version\": 1}"] {
            let why = there.import_all(other).unwrap_err();
            assert!(why.contains("not a file written by `rusty-fish profile export`"), "got {why}");
            assert!(!is_export(other));
        }
        let no_list = "{\"format\": \"rusty-fish-profiles\", \"version\": 1}";
        assert!(there.import_all(no_list).is_err());
        // None of this has created anything, not even the folder.
        assert!(!there.dir().exists());

        // A BOM put in front (for example from PowerShell) is not part of it.
        let with_bom = format!("\u{feff}{document}");
        assert!(is_export(&with_bom));
        assert_eq!(there.import_all(&with_bom).unwrap().created.len(), 3);
        clean(&here);
        clean(&there);
    }

    #[test]
    fn names_from_a_file_are_checked_like_any_other() {
        let there = temp("export-names");
        let entry = |name: &str| json!({"name": name, "settings": BY_HAND, "state": null});
        let document = json!({
            "format": "rusty-fish-profiles",
            "version": 1,
            "profiles": [
                entry("../outside"),
                entry("con"),
                entry("fine"),
                entry("fine"),
                {"name": "no-settings", "state": null},
                {"name": "odd-state", "settings": BY_HAND, "state": {"agreed": []}},
            ],
        })
        .to_string();
        let imported = there.import_all(&document).unwrap();
        assert_eq!(imported.created, ["fine"]);
        let refused: Vec<&str> = imported.refused.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(refused, ["../outside", "con", "fine", "no-settings", "odd-state"]);
        assert!(imported.refused[2].1.contains("twice"), "got {}", imported.refused[2].1);
        assert_eq!(there.names().unwrap(), ["fine"]);
        assert!(!there.dir().parent().unwrap().join("outside.toml").exists());

        // An entry without a name: then it is not such a file.
        let nameless = json!({"format": "rusty-fish-profiles", "version": 1, "profiles": [{"settings": ""}]});
        assert!(there.import_all(&nameless.to_string()).is_err());
        clean(&there);
    }

    #[test]
    fn an_empty_folder_has_nothing_to_export() {
        let f = temp("export-empty");
        let why = f.export(1_800_000_000).unwrap_err();
        assert!(why.contains("no profile to export"), "got {why}");
        clean(&f);
    }

    #[test]
    fn a_new_file_never_replaces_one_that_is_there() {
        let f = temp("export-file");
        let home = f.dir().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join("profiles.json");
        write_new(&file, b"first").unwrap();
        let why = write_new(&file, b"second").unwrap_err();
        assert!(why.contains("already exists"), "got {why}");
        assert_eq!(std::fs::read(&file).unwrap(), b"first");
        // The file holds names and IDs of people.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        clean(&f);
    }

    #[test]
    fn the_list_says_where_the_ai_of_a_profile_reads() {
        let f = temp("ai-place");
        f.save("outside", DOC).unwrap();
        let own = DOC.replace(
            "\"base_url\": null,",
            "\"provider\": \"custom\", \"base_url\": \"http://localhost:11434/v1\",",
        );
        f.save("own", &own).unwrap();

        let v = f.list().unwrap();
        let by_name = |name: &str| {
            v["profiles"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap().clone()
        };
        // The service is called what the request for consent calls it.
        assert_eq!(by_name("outside")["ai"], json!({"service": "api.openai.com", "place": "outside"}));
        assert_eq!(
            by_name("own")["ai"],
            json!({"service": "localhost:11434", "place": "this_machine"})
        );
        clean(&f);
    }

    // --- Names ---------------------------------------------------------

    #[test]
    fn names_that_make_safe_file_names_pass() {
        for name in ["tea", "tea-time_2", "0", &"a".repeat(40)] {
            assert!(valid_name(name).is_ok(), "{name:?} should pass");
        }
    }

    #[test]
    fn other_names_are_refused_with_the_rule_spelled_out() {
        let long = "a".repeat(41);
        for name in ["", "Tea", "tea time", "tée", "a/b", "a\\b", "..", ".hidden", "tea.toml", &long] {
            let err = valid_name(name).expect_err(&format!("{name:?} should be refused"));
            assert!(err.contains("a-z"), "the message should name the rule: {err}");
        }
    }

    #[test]
    fn names_windows_keeps_for_devices_are_refused() {
        for name in ["con", "nul", "prn", "aux", "com1", "lpt9"] {
            assert!(valid_name(name).is_err(), "{name:?} should be refused");
        }
        assert!(valid_name("console").is_ok());
        assert!(valid_name("com10").is_ok());
    }

    // --- Folder --------------------------------------------------------

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn the_folder_follows_each_systems_custom() {
        let win = env(&[("APPDATA", "C:\\Users\\x\\AppData\\Roaming"), ("HOME", "/ignored")]);
        assert_eq!(
            home(&win, Os::Windows).unwrap(),
            PathBuf::from("C:\\Users\\x\\AppData\\Roaming").join("rusty-fish")
        );

        let mac = env(&[("HOME", "/Users/x")]);
        assert_eq!(
            home(&mac, Os::MacOs).unwrap(),
            PathBuf::from("/Users/x").join("Library").join("Application Support").join("rusty-fish")
        );

        let xdg = env(&[("XDG_CONFIG_HOME", "/cfg"), ("HOME", "/home/x")]);
        assert_eq!(home(&xdg, Os::Other).unwrap(), PathBuf::from("/cfg").join("rusty-fish"));

        let plain = env(&[("HOME", "/home/x")]);
        assert_eq!(
            home(&plain, Os::Other).unwrap(),
            PathBuf::from("/home/x").join(".config").join("rusty-fish")
        );
    }

    #[test]
    fn an_explicit_home_replaces_the_folder_everywhere() {
        let set = env(&[("RUSTY_FISH_HOME", "/elsewhere"), ("APPDATA", "C:\\x"), ("HOME", "/h")]);
        for os in [Os::Windows, Os::MacOs, Os::Other] {
            assert_eq!(home(&set, os).unwrap(), PathBuf::from("/elsewhere"));
        }
        // Set to empty counts as not set.
        let empty = env(&[("RUSTY_FISH_HOME", " "), ("HOME", "/h")]);
        assert_eq!(home(&empty, Os::Other).unwrap(), PathBuf::from("/h").join(".config").join("rusty-fish"));
    }

    #[test]
    fn without_any_hint_the_folder_is_an_error_not_a_guess() {
        let nothing = env(&[]);
        for os in [Os::Windows, Os::MacOs, Os::Other] {
            assert!(home(&nothing, os).is_err());
        }
    }

    #[test]
    fn stamps_sort_by_time_and_fit_in_a_file_name() {
        assert_eq!(stamp(0), "19700101-000000");
        // 20 November 2026, 07:01:02 UTC
        assert_eq!(stamp(1_795_158_062), "20261120-070102");
    }

    // --- Saving and showing ---------------------------------------------

    #[test]
    fn a_saved_profile_can_be_shown_again() {
        let f = temp("saveshow");
        f.save("tea", DOC).unwrap();
        assert!(f.config_path("tea").exists());

        let doc = f.show("tea").unwrap();
        // The name comes from the command, not from the document.
        assert_eq!(doc.name.as_deref(), Some("tea"));
        assert_eq!(doc.model, "some-model");
        assert_eq!(doc.ai_names, ["Fish", "Фиш"]);
        assert_eq!(doc.limits.translation_tokens_per_day, 5000);
        assert_eq!(doc.rooms[0].seats[1].gender.as_deref(), Some("female"));

        // What lies on the disk the fish reads like any settings file.
        let text = std::fs::read_to_string(f.config_path("tea")).unwrap();
        Config::parse(&text).unwrap();
        clean(&f);
    }

    #[test]
    fn saving_leaves_the_state_alone() {
        let f = temp("state");
        f.save("tea", DOC).unwrap();
        let state = br#"{"consented":["7"],"last_seen":{"111":50}}"#;
        std::fs::write(f.state_path("tea"), state).unwrap();
        f.save("tea", &DOC.replace("some-model", "another-model")).unwrap();
        assert_eq!(std::fs::read(f.state_path("tea")).unwrap(), state);
        assert_eq!(f.show("tea").unwrap().model, "another-model");
        clean(&f);
    }

    #[test]
    fn a_document_that_would_not_start_is_not_written() {
        let f = temp("refuse");
        // New: no file comes into being.
        let err = f.save("tea", &DOC.replace("\"host\": \"100\"", "\"host\": \"me\"")).unwrap_err();
        assert!(err.contains("host"), "got {err}");
        assert!(!f.config_path("tea").exists());

        // Existing: the old version stays byte for byte.
        f.save("tea", DOC).unwrap();
        let before = std::fs::read(f.config_path("tea")).unwrap();
        assert!(f.save("tea", "{ not json").is_err());
        assert!(f.save("tea", &DOC.replace("\"222\"", "\"111\"")).is_err());
        assert_eq!(std::fs::read(f.config_path("tea")).unwrap(), before);
        // No half file is left lying next to it either.
        let leftovers: Vec<_> = std::fs::read_dir(f.dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n != "tea.toml")
            .collect();
        assert!(leftovers.is_empty(), "left behind: {leftovers:?}");
        clean(&f);
    }

    #[test]
    fn a_bad_name_is_refused_before_anything_is_touched() {
        let f = temp("badname");
        assert!(f.save("Tea Time", DOC).is_err());
        assert!(f.show("../tea").is_err());
        assert!(f.delete("a/b", "x").is_err());
        assert!(!f.dir().exists(), "nothing may be created for a refused name");
        clean(&f);
    }

    #[test]
    fn showing_a_missing_profile_says_which_one() {
        let f = temp("missing");
        let err = f.show("tea").unwrap_err();
        assert!(err.contains("tea"), "got {err}");
        clean(&f);
    }

    // --- List ------------------------------------------------------------

    #[test]
    fn an_empty_or_missing_folder_lists_nothing() {
        let f = temp("empty");
        let v = f.list().unwrap();
        assert_eq!(v["profiles"].as_array().unwrap().len(), 0);
        assert_eq!(v["dir"], f.dir().to_string_lossy().as_ref());
        clean(&f);
    }

    #[test]
    fn the_list_shows_sound_and_broken_profiles_side_by_side() {
        let f = temp("list");
        f.save("tea", DOC).unwrap();
        f.save("coffee", &DOC.replace("some-model", "other-model")).unwrap();
        std::fs::write(f.config_path("broken"), "model = \"m\"\nhots = \"1\"\n").unwrap();
        // What is not a profile is passed over.
        std::fs::write(f.dir().join("notes.txt"), "x").unwrap();
        std::fs::write(f.dir().join("Bad Name.toml"), "x").unwrap();

        let v = f.list().unwrap();
        let profiles = v["profiles"].as_array().unwrap();
        let names: Vec<&str> = profiles.iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["broken", "coffee", "tea"]);

        let broken = &profiles[0];
        assert_eq!(broken["ok"], false);
        assert!(broken["error"].as_str().unwrap().contains("hots"));
        assert_eq!(broken["running"], false);
        assert!(broken["usage"].is_null());

        let tea = &profiles[2];
        assert_eq!(tea["ok"], true);
        assert!(tea["error"].is_null());
        assert_eq!(tea["path"], f.config_path("tea").to_string_lossy().as_ref());
        assert_eq!(tea["model"], "some-model");
        assert!(tea["base_url"].is_null());
        assert_eq!(tea["host"], "100");
        assert_eq!(tea["ai_names"][1], "Фиш");
        assert_eq!(tea["limits"]["translation_tokens_per_day"], 5000);
        assert_eq!(tea["limits"]["questions_per_guest_per_day"], 2);
        assert_eq!(tea["rooms"][0]["context_lines"], 6);
        assert_eq!(tea["rooms"][0]["pass_through"][0], "English");
        assert_eq!(tea["rooms"][0]["seats"][0]["channel"], "111");
        assert_eq!(tea["rooms"][0]["seats"][1]["gender"], "female");
        assert_eq!(tea["people"][0]["discord"], "100");
        assert_eq!(tea["people"][0]["gender"], "male");
        // Without a state file there is no usage to show.
        assert!(tea["usage"].is_null());
        assert_eq!(tea["running"], false);
        clean(&f);
    }

    #[test]
    fn the_list_shows_todays_use_from_the_state() {
        let f = temp("usage");
        f.save("tea", DOC).unwrap();
        std::fs::write(
            f.state_path("tea"),
            r#"{"day":"2026-11-20","translation_tokens":1234,"raised_tokens":5000}"#,
        )
        .unwrap();
        let v = f.list().unwrap();
        let usage = &v["profiles"][0]["usage"];
        assert_eq!(usage["day"], "2026-11-20");
        assert_eq!(usage["translation_tokens"], 1234);
        // Daily amount 5000 plus 5000 added on top.
        assert_eq!(usage["allowed_today"], 10000);
        clean(&f);
    }

    #[test]
    fn a_damaged_state_does_not_hide_the_profile() {
        let f = temp("badstate");
        f.save("tea", DOC).unwrap();
        std::fs::write(f.state_path("tea"), "{ not json").unwrap();
        let v = f.list().unwrap();
        let tea = &v["profiles"][0];
        assert_eq!(tea["ok"], false);
        assert!(tea["error"].as_str().unwrap().contains("damaged"));
        // The settings themselves are readable and stay visible.
        assert_eq!(tea["model"], "some-model");
        clean(&f);
    }

    #[test]
    fn the_list_marks_the_profile_that_is_running() {
        let f = temp("running");
        f.save("tea", DOC).unwrap();
        f.save("coffee", DOC).unwrap();
        let who = Running { profiles: vec!["tea".to_owned()], pid: 1, started: 1 };
        let held = lock::acquire(f.dir(), BOT, &who).unwrap();
        let v = f.list().unwrap();
        assert_eq!(v["profiles"][0]["name"], "coffee");
        assert_eq!(v["profiles"][0]["running"], false);
        assert_eq!(v["profiles"][1]["running"], true);
        drop(held);
        assert_eq!(f.list().unwrap()["profiles"][1]["running"], false);
        clean(&f);
    }

    // --- Tables, mother tongues, invitations (since 20 November 2026) ------

    /// Host 42 with a table of their own, 9 invited, 11 with a fish of their own.
    const TABLES: &str = r#"{
        "model": "some-model",
        "host": "42",
        "rooms": [{"pass_through": ["English"], "context_lines": 2, "seats": [
            {"channel": "7", "lang": "German", "owner": "42"},
            {"channel": "8", "lang": "Russian", "owner": "9"},
            {"channel": "10", "lang": "Korean", "owner": "11"}
        ]}],
        "people": [
            {"id": "42", "gender": "male", "lang": "German"},
            {"id": "9", "lang": "Русский", "neutral": ["English"], "invited": true},
            {"id": "11", "lang": "Korean"}
        ]
    }"#;

    #[test]
    fn the_list_says_for_every_table_whether_the_fish_serves_it() {
        let f = temp("served");
        f.save("tea", TABLES).unwrap();
        let v = f.list().unwrap();
        let tea = &v["profiles"][0];
        assert_eq!(tea["ok"], true, "got {tea}");
        let seats = tea["rooms"][0]["seats"].as_array().unwrap();
        let served: Vec<&Value> = seats.iter().map(|s| &s["served"]).collect();
        assert_eq!(served, [&json!(true), &json!(true), &json!(false)]);
        let owners: Vec<&Value> = seats.iter().map(|s| &s["owner"]).collect();
        assert_eq!(owners, [&json!("42"), &json!("9"), &json!("11")]);
        // The people are there as they were entered, with all fields.
        assert_eq!(
            tea["people"],
            json!([
                {"name": null, "discord": "42", "matrix": null, "gender": "male", "lang": "German", "neutral": null, "invited": false},
                {"name": null, "discord": "9", "matrix": null, "gender": null, "lang": "Русский", "neutral": ["English"], "invited": true},
                {"name": null, "discord": "11", "matrix": null, "gender": null, "lang": "Korean", "neutral": null, "invited": false},
            ])
        );
        clean(&f);
    }

    #[test]
    fn showing_a_profile_gives_the_new_fields_but_nothing_computed() {
        let f = temp("showtables");
        f.save("tea", TABLES).unwrap();
        let v = serde_json::to_value(f.show("tea").unwrap()).unwrap();
        let seat = &v["rooms"][0]["seats"][1];
        assert_eq!(seat["owner"], "9");
        // At the seat stands what was entered, not the mother tongue of the owner.
        assert_eq!(seat["lang"], "Russian");
        assert!(!seat.as_object().unwrap().contains_key("served"), "only the list says so");
        assert_eq!(v["people"][1]["invited"], true);
        assert_eq!(v["people"][1]["neutral"], json!(["English"]));
        // What `show` prints, `save` accepts again unchanged.
        let before = std::fs::read(f.config_path("tea")).unwrap();
        f.save("tea", &v.to_string()).unwrap();
        assert_eq!(std::fs::read(f.config_path("tea")).unwrap(), before);
        clean(&f);
    }

    #[test]
    fn an_entry_of_the_list_can_be_saved_again_without_its_computed_part() {
        // `served` is computed. If it comes back, it is ignored. The other
        // fields of the list (path, usage, ...) do not belong to the document
        // and are still refused aloud.
        let f = temp("listback");
        f.save("tea", TABLES).unwrap();
        let before = std::fs::read(f.config_path("tea")).unwrap();
        let entry = f.list().unwrap()["profiles"][0].clone();
        let doc = json!({
            "model": entry["model"], "host": entry["host"],
            "rooms": entry["rooms"], "people": entry["people"],
        });
        assert_eq!(doc["rooms"][0]["seats"][2]["served"], false);
        f.save("tea", &doc.to_string()).unwrap();
        assert_eq!(std::fs::read(f.config_path("tea")).unwrap(), before);
        assert!(f.save("tea", &entry.to_string()).is_err());
        clean(&f);
    }

    #[test]
    fn a_profile_from_before_the_tables_reads_as_it_always_did() {
        let f = temp("oldprofile");
        std::fs::create_dir_all(f.dir()).unwrap();
        // This is how the program wrote a profile before 20 November 2026.
        let old = "provider = \"openai\"\nmodel = \"some-model\"\nhost = \"100\"\n\n[limits]\n\
                   translation_tokens_per_day = 5000\nquestions_per_guest_per_day = 2\n\n[[room]]\n\
                   pass_through = [\"English\"]\ncontext_lines = 6\n\n  [[room.seat]]\n  \
                   channel = \"111\"\n  lang = \"German\"\n  gender = \"male\"\n\n  [[room.seat]]\n  \
                   channel = \"222\"\n  lang = \"Russian\"\n  gender = \"female\"\n\n[[person]]\n\
                   id = \"100\"\ngender = \"male\"\n";
        std::fs::write(f.config_path("tea"), old).unwrap();

        let v = f.list().unwrap();
        let tea = &v["profiles"][0];
        assert_eq!(tea["ok"], true, "got {tea}");
        for seat in tea["rooms"][0]["seats"].as_array().unwrap() {
            assert!(seat["owner"].is_null());
            assert_eq!(seat["served"], true, "every table is served, as before");
        }
        assert_eq!(
            tea["people"],
            json!([{"name": null, "discord": "100", "matrix": null, "gender": "male", "lang": null, "neutral": null, "invited": false}])
        );

        let doc = f.show("tea").unwrap();
        assert_eq!(doc.rooms[0].seats[1].gender.as_deref(), Some("female"));
        assert_eq!(doc.rooms[0].seats[1].owner, None);
        // If it is saved unchanged, it means the same as before.
        let before = Config::parse(old).unwrap();
        f.save("tea", &serde_json::to_string(&doc).unwrap()).unwrap();
        let after = Config::parse(&std::fs::read_to_string(f.config_path("tea")).unwrap()).unwrap();
        assert_eq!(after, before);
        clean(&f);
    }

    // --- Deleting --------------------------------------------------------

    #[test]
    fn deleting_moves_profile_and_state_to_the_trash() {
        let f = temp("delete");
        f.save("tea", DOC).unwrap();
        std::fs::write(f.state_path("tea"), "{}").unwrap();
        let config_bytes = std::fs::read(f.config_path("tea")).unwrap();

        let moved = f.delete("tea", "20261120-070102").unwrap();
        assert!(!f.config_path("tea").exists());
        assert!(!f.state_path("tea").exists());
        let trash = f.dir().join("trash");
        assert_eq!(moved, trash.join("tea-20261120-070102.toml"));
        assert_eq!(std::fs::read(&moved).unwrap(), config_bytes);
        assert!(trash.join("tea-20261120-070102.state.json").exists());
        // The trash is not a profile.
        assert_eq!(f.list().unwrap()["profiles"].as_array().unwrap().len(), 0);
        clean(&f);
    }

    // --- the trash, since 23 November 2026 ---------------------------------

    #[test]
    fn the_trash_lists_what_was_deleted_the_latest_first() {
        let f = temp("trash-list");
        assert_eq!(f.trash().unwrap()["deleted"], json!([]), "no trash folder yet");
        for name in ["tea", "tea-time"] {
            f.save(name, DOC).unwrap();
        }
        std::fs::write(f.state_path("tea"), "{}").unwrap();
        f.delete("tea", "20261120-070102").unwrap();
        f.delete("tea-time", "20261121-080000").unwrap();
        // A second profile of the same name, deleted in the same second.
        f.save("tea", DOC).unwrap();
        f.delete("tea", "20261120-070102").unwrap();
        // What does not come from `delete` is not an entry.
        std::fs::write(f.dir().join("trash").join("notes.toml"), "x").unwrap();
        std::fs::write(f.dir().join("trash").join("readme.txt"), "x").unwrap();

        let trash = f.trash().unwrap();
        assert_eq!(trash["dir"], f.dir().join("trash").to_string_lossy().into_owned());
        assert_eq!(
            trash["deleted"],
            json!([
                { "id": "tea-time-20261121-080000", "name": "tea-time",
                  "deleted": "2026-11-21 08:00:00 UTC", "state": false },
                { "id": "tea-20261120-070102", "name": "tea",
                  "deleted": "2026-11-20 07:01:02 UTC", "state": true },
                { "id": "tea-20261120-070102-2", "name": "tea",
                  "deleted": "2026-11-20 07:01:02 UTC", "state": false },
            ])
        );
        clean(&f);
    }

    #[test]
    fn a_deleted_profile_comes_back_with_its_state() {
        let f = temp("trash-restore");
        f.save("tea", DOC).unwrap();
        let state = br#"{"consented":["7"]}"#;
        std::fs::write(f.state_path("tea"), state).unwrap();
        let config = std::fs::read(f.config_path("tea")).unwrap();
        f.delete("tea", "20261120-070102").unwrap();

        assert_eq!(f.restore("tea-20261120-070102", None).unwrap(), "tea");
        assert_eq!(std::fs::read(f.config_path("tea")).unwrap(), config);
        assert_eq!(std::fs::read(f.state_path("tea")).unwrap(), state);
        // Moved, not copied: the trash is empty afterwards.
        assert_eq!(f.trash().unwrap()["deleted"], json!([]));
        assert_eq!(f.names().unwrap(), ["tea"]);
        // A second time there is nothing to bring back.
        let err = f.restore("tea-20261120-070102", None).unwrap_err();
        assert!(err.contains("nothing named \"tea-20261120-070102\" in the trash"), "got {err}");
        clean(&f);
    }

    #[test]
    fn putting_back_never_replaces_a_profile_that_is_there() {
        let f = temp("trash-taken");
        f.save("tea", DOC).unwrap();
        f.delete("tea", "20261120-070102").unwrap();
        // Meanwhile there is a profile of this name again.
        f.save("tea", DOC).unwrap();
        let err = f.restore("tea-20261120-070102", None).unwrap_err();
        assert!(err.contains("a profile named \"tea\" already exists"), "got {err}");
        assert!(err.contains("under another name"), "the message says what to do: {err}");
        // Under another name it works.
        assert_eq!(f.restore("tea-20261120-070102", Some("tea-old")).unwrap(), "tea-old");
        assert_eq!(f.names().unwrap(), ["tea", "tea-old"]);
        // A name the program does not accept, not here either.
        f.delete("tea-old", "20261122-090000").unwrap();
        assert!(f.restore("tea-old-20261122-090000", Some("Tea Old")).is_err());
        clean(&f);
    }

    #[test]
    fn erasing_removes_settings_and_state_for_good() {
        let f = temp("trash-erase");
        f.save("tea", DOC).unwrap();
        std::fs::write(f.state_path("tea"), "{}").unwrap();
        f.save("probe", DOC).unwrap();
        f.delete("tea", "20261120-070102").unwrap();
        f.delete("probe", "20261120-070103").unwrap();

        f.erase("tea-20261120-070102").unwrap();
        let trash = f.dir().join("trash");
        assert!(!trash.join("tea-20261120-070102.toml").exists());
        assert!(!trash.join("tea-20261120-070102.state.json").exists());
        // The other entry stays.
        let left = f.trash().unwrap();
        assert_eq!(left["deleted"].as_array().unwrap().len(), 1);
        assert_eq!(left["deleted"][0]["name"], "probe");
        let err = f.erase("tea-20261120-070102").unwrap_err();
        assert!(err.contains("nothing named"), "got {err}");
        clean(&f);
    }

    #[test]
    fn only_entries_of_the_trash_can_be_put_back_or_erased() {
        let f = temp("trash-ids");
        f.save("tea", DOC).unwrap();
        // A saved profile is not an entry of the trash, and no path leads out of
        // the folder.
        for id in [
            "tea",
            "../tea",
            "..\\tea",
            "tea-20261120-070102/../../tea",
            "tea-2026112-070102",
            "-20261120-070102",
            "TEA-20261120-070102",
            "",
        ] {
            let err = f.erase(id).unwrap_err();
            assert!(err.contains("is no entry of the trash"), "{id:?}: {err}");
            assert!(f.restore(id, None).is_err(), "{id:?}");
        }
        assert!(f.config_path("tea").exists(), "nothing happened to the saved profile");
        clean(&f);
    }

    #[test]
    fn a_running_profile_is_not_deleted() {
        let f = temp("delrun");
        f.save("tea", DOC).unwrap();
        f.save("coffee", DOC).unwrap();
        let who = Running { profiles: vec!["tea".to_owned()], pid: 1, started: 1 };
        let held = lock::acquire(f.dir(), BOT, &who).unwrap();
        let err = f.delete("tea", "s").unwrap_err();
        assert!(err.contains("running"), "got {err}");
        assert!(f.config_path("tea").exists());
        // Another profile may go in the meantime.
        f.delete("coffee", "s").unwrap();
        drop(held);
        f.delete("tea", "s").unwrap();
        clean(&f);
    }

    #[test]
    fn deleting_what_is_not_there_is_an_error() {
        let f = temp("delmissing");
        let err = f.delete("tea", "s").unwrap_err();
        assert!(err.contains("tea"), "got {err}");
        clean(&f);
    }

    // --- Importing -------------------------------------------------------

    #[test]
    fn importing_copies_settings_and_state_byte_for_byte() {
        let f = temp("import");
        let outside = f.dir().parent().unwrap().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let source = outside.join("rusty-fish.toml");
        // With a comment and Windows line endings: none of it may change.
        let settings = "# mein Kommentar\r\nmodel = \"m\"\r\nhost = \"1\"\r\n\r\n[[room]]\r\n[[room.seat]]\r\nchannel = \"111\"\r\nlang = \"German\"\r\n[[room.seat]]\r\nchannel = \"222\"\r\nlang = \"Russian\"\r\n";
        std::fs::write(&source, settings).unwrap();
        std::fs::write(outside.join("rusty-fish.state.json"), r#"{"consented":["7"]}"#).unwrap();

        f.import(&source, "tea").unwrap();
        assert_eq!(std::fs::read(f.config_path("tea")).unwrap(), settings.as_bytes());
        assert_eq!(std::fs::read(f.state_path("tea")).unwrap(), br#"{"consented":["7"]}"#);
        // The source stays where it is.
        assert!(source.exists());
        assert_eq!(f.show("tea").unwrap().model, "m");
        clean(&f);
    }

    #[test]
    fn importing_without_a_state_brings_no_state() {
        let f = temp("importnostate");
        let outside = f.dir().parent().unwrap().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let source = outside.join("x.toml");
        std::fs::write(&source, "anything").unwrap();
        f.import(&source, "tea").unwrap();
        assert!(!f.state_path("tea").exists());
        clean(&f);
    }

    #[test]
    fn importing_refuses_a_taken_name_and_an_unreadable_file() {
        let f = temp("importrefuse");
        f.save("tea", DOC).unwrap();
        let before = std::fs::read(f.config_path("tea")).unwrap();
        let outside = f.dir().parent().unwrap().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let source = outside.join("x.toml");
        std::fs::write(&source, "other").unwrap();

        let err = f.import(&source, "tea").unwrap_err();
        assert!(err.contains("already"), "got {err}");
        assert_eq!(std::fs::read(f.config_path("tea")).unwrap(), before);

        let err = f.import(&outside.join("gibt-es-nicht.toml"), "new").unwrap_err();
        assert!(err.contains("gibt-es-nicht"), "got {err}");
        assert!(!f.config_path("new").exists());
        clean(&f);
    }
}
