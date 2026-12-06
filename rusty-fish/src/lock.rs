//! One bot, one fish.
//!
//! Discord reports every message to every connection that has logged in with
//! the same bot token. If two fish ran with the same bot, each of them would
//! translate and deliver every message: everything would be there twice, and
//! it would be paid for twice as well. That is why a running fish holds an
//! exclusive lock on a file named after the bot entry in the store, and a
//! second start fails aloud before it shows itself to Discord.
//!
//! The lock belongs to the operating system. If the fish crashes, it is free
//! without anyone having to clean up. Which profile is running is written in
//! a file next to it; that file is believed only while the lock is really
//! taken.
//!
//! Named limit: as long as there is only one bot entry (`discord`), at most
//! one profile runs at a time. Several profiles side by side need either a
//! bot of their own each or one fish that serves several profiles.

use serde_json::json;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The sentence by which the user interface recognises that a fish is
/// already running.
pub const ALREADY_RUNNING: &str = "another Rusty Fish is already running with this bot";

/// Who holds the lock right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// The names of the profiles this fish is serving right now. Empty if it
    /// was started with `--config`. Since 21 November 2026 there can be
    /// several; the fish rewrites the list when one is added or leaves.
    pub profiles: Vec<String>,
    pub pid: u32,
    /// Start time in seconds since 1 January 1970.
    pub started: u64,
}

/// The held lock. It ends when this value ends.
#[derive(Debug)]
pub struct Held {
    _file: File,
    info: PathBuf,
    pid: u32,
    started: u64,
}

impl Held {
    /// Writes anew which profiles this fish serves. The lock itself stays as
    /// it is.
    pub fn set_profiles(&self, profiles: &[String]) -> Result<(), String> {
        let who = Running { profiles: profiles.to_vec(), pid: self.pid, started: self.started };
        write_info(&self.info, &who)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // Only tidiness: the file is believed only while the lock is taken anyway.
        let _ = std::fs::remove_file(&self.info);
    }
}

fn paths(profiles: &Path, bot: &str) -> (PathBuf, PathBuf) {
    let dir = profiles.join(".locks");
    (dir.join(format!("{bot}.lock")), dir.join(format!("{bot}.running.json")))
}

/// Takes the lock for this bot or fails with [`ALREADY_RUNNING`].
pub fn acquire(profiles: &Path, bot: &str, who: &Running) -> Result<Held, String> {
    let (lock_path, info_path) = paths(profiles, bot);
    if let Some(dir) = lock_path.parent() {
        crate::profiles::create_private(dir)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| format!("cannot open {}: {e}", lock_path.display()))?;

    // A few short tries: whoever is only looking whether a fish is running
    // (see `running`) holds the lock for a moment themselves.
    let mut tries = 0;
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                tries += 1;
                if tries >= 5 {
                    let by = match read_info(&info_path) {
                        Some(Running { profiles, pid, .. }) if profiles.is_empty() => {
                            format!(" (process {pid})")
                        }
                        Some(Running { profiles, pid, .. }) => {
                            let names: Vec<String> =
                                profiles.iter().map(|name| format!("\"{name}\"")).collect();
                            let word = if names.len() == 1 { "profile" } else { "profiles" };
                            format!(" ({word} {}, process {pid})", names.join(", "))
                        }
                        None => String::new(),
                    };
                    return Err(format!("{ALREADY_RUNNING}{by}"));
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(TryLockError::Error(e)) => {
                return Err(format!("cannot lock {}: {e}", lock_path.display()));
            }
        }
    }

    write_info(&info_path, who)?;
    Ok(Held { _file: file, info: info_path, pid: who.pid, started: who.started })
}

/// Writes the note so that nobody reads half of it: first next to it, then
/// rename. The window reads it while the fish is rewriting it.
fn write_info(info_path: &Path, who: &Running) -> Result<(), String> {
    let note = json!({ "profiles": who.profiles, "pid": who.pid, "started": who.started });
    let mut tmp = info_path.to_path_buf().into_os_string();
    tmp.push(".tmp");
    std::fs::write(&tmp, note.to_string())
        .and_then(|()| std::fs::rename(&tmp, info_path))
        .map_err(|e| format!("cannot write {}: {e}", info_path.display()))
}

/// Who is running with this bot right now, if anyone is.
pub fn running(profiles: &Path, bot: &str) -> Option<Running> {
    let (lock_path, info_path) = paths(profiles, bot);
    // If the file does not exist, no fish has ever run here.
    let file = OpenOptions::new().read(true).write(true).open(&lock_path).ok()?;
    match file.try_lock() {
        // Free: nobody is running, whatever the note says.
        Ok(()) => {
            let _ = file.unlock();
            None
        }
        // Taken: now, and only now, the note is believed.
        Err(TryLockError::WouldBlock) => {
            let unknown = Running { profiles: Vec::new(), pid: 0, started: 0 };
            Some(read_info(&info_path).unwrap_or(unknown))
        }
        Err(TryLockError::Error(_)) => None,
    }
}

fn read_info(path: &Path) -> Option<Running> {
    let text = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(Running {
        profiles: match v["profiles"].as_array() {
            Some(names) => names.iter().filter_map(|n| n.as_str().map(str::to_owned)).collect(),
            // This is how a fish from before 21 November 2026 wrote it: one
            // name or none.
            None => v["profile"].as_str().map(str::to_owned).into_iter().collect(),
        },
        pid: u32::try_from(v["pid"].as_u64()?).ok()?,
        started: v["started"].as_u64()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rusty-fish-lock-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn who(profile: Option<&str>) -> Running {
        Running {
            profiles: profile.map(str::to_owned).into_iter().collect(),
            pid: 4242,
            started: 1_800_000_000,
        }
    }

    #[test]
    fn nobody_runs_in_a_fresh_folder() {
        let dir = temp("fresh");
        assert_eq!(running(&dir, "discord"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_second_fish_with_the_same_bot_is_refused() {
        let dir = temp("second");
        let first = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        let err = acquire(&dir, "discord", &who(Some("other"))).unwrap_err();
        assert!(err.contains(ALREADY_RUNNING), "got {err}");
        // The first one keeps running and is still the one that is named.
        assert_eq!(running(&dir, "discord"), Some(who(Some("tea"))));
        drop(first);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn after_the_first_has_ended_the_next_may_start() {
        let dir = temp("next");
        let first = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        drop(first);
        assert_eq!(running(&dir, "discord"), None);
        let second = acquire(&dir, "discord", &who(None)).unwrap();
        assert_eq!(running(&dir, "discord"), Some(who(None)));
        drop(second);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn looking_does_not_take_the_lock_away() {
        let dir = temp("look");
        for _ in 0..3 {
            assert_eq!(running(&dir, "discord"), None);
        }
        let held = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        for _ in 0..3 {
            assert!(running(&dir, "discord").is_some());
        }
        drop(held);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_stale_note_without_a_lock_is_not_believed() {
        let dir = temp("stale");
        // This is what it looks like after a crash: the note is still there,
        // nobody holds the lock any more.
        let held = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        let note = std::fs::read(dir.join(".locks").join("discord.running.json")).unwrap();
        drop(held);
        std::fs::write(dir.join(".locks").join("discord.running.json"), note).unwrap();
        assert_eq!(running(&dir, "discord"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn another_bot_is_another_lock() {
        let dir = temp("otherbot");
        let a = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        let b = acquire(&dir, "discord-2", &who(Some("coffee"))).unwrap();
        assert_eq!(running(&dir, "discord-2"), Some(who(Some("coffee"))));
        drop((a, b));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_fish_says_which_profiles_it_serves_as_they_come_and_go() {
        let dir = temp("several");
        let held = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();

        held.set_profiles(&names(&["tea", "probe"])).unwrap();
        let now = running(&dir, "discord").unwrap();
        assert_eq!(now.profiles, ["tea", "probe"]);
        // Who the fish is and since when it has been running does not change.
        assert_eq!((now.pid, now.started), (4242, 1_800_000_000));

        // A second fish is refused and learns who all is running.
        let err = acquire(&dir, "discord", &who(Some("other"))).unwrap_err();
        assert!(err.contains("profiles \"tea\", \"probe\""), "got {err}");

        held.set_profiles(&names(&["probe"])).unwrap();
        assert_eq!(running(&dir, "discord").unwrap().profiles, ["probe"]);
        drop(held);
        assert_eq!(running(&dir, "discord"), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_note_from_before_several_profiles_is_still_understood() {
        let dir = temp("oldnote");
        let held = acquire(&dir, "discord", &who(Some("tea"))).unwrap();
        // This is how a fish from before 21 November 2026 wrote it.
        let note = dir.join(".locks").join("discord.running.json");
        std::fs::write(&note, r#"{"profile": "tea", "pid": 7, "started": 9}"#).unwrap();
        assert_eq!(running(&dir, "discord").unwrap().profiles, ["tea"]);
        std::fs::write(&note, r#"{"profile": null, "pid": 7, "started": 9}"#).unwrap();
        assert!(running(&dir, "discord").unwrap().profiles.is_empty());
        drop(held);
        let _ = std::fs::remove_dir_all(dir);
    }
}
