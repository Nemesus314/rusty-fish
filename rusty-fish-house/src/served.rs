//! What the caller hands to a door and what it can tell the door while it
//! runs.
//!
//! Until 22 November 2026 these types were in the Discord door. With the
//! second door they belong here: both doors accept the same profile and
//! understand the same words, and the program does not have to know which
//! door it is speaking to at the moment.

use crate::between::Shared;
use crate::config::Config;
use std::path::PathBuf;

/// A profile as the caller hands it to a door: fully checked, with the AI
/// that translates for it.
pub struct Profile<M> {
    /// The name of the profile. `None` if the fish was started with a single
    /// settings file.
    pub name: Option<String>,
    pub config: Config,
    pub state_path: PathBuf,
    pub model: M,
    /// The name of the AI service that `model` speaks to. It comes from the
    /// caller, because only the caller knows the address that is really used.
    pub service: String,
    /// If the profile stands at more than one door: what it shares there with
    /// the others. `None` means: it stands at one door, and that door runs its
    /// household alone, as from the beginning.
    pub shared: Option<Shared>,
}

/// What the caller can tell a running door.
pub enum Command<M> {
    /// Serve one more profile without disturbing the running ones.
    Start(Box<Profile<M>>),
    /// Take a profile in anew, for example after it was changed: the running
    /// one of the same name goes, this one comes. The door never stops while
    /// doing so, even if it is its only profile.
    Restart(Box<Profile<M>>),
    /// Stop serving a profile. If it was the last one, the door stops.
    Stop(String),
    /// Stop serving a profile because it does not run at another door: its
    /// name and the reason. The door says the reason as the last line about
    /// this profile (`[name] stopped: ...`); that is how it appears in the
    /// window on the profile's card.
    Halt(String, String),
    /// Stop.
    StopAll,
}

/// Called when it changes which profiles a door serves, with their names.
/// That way the caller can tell others, for example the window.
pub type OnChange = Box<dyn Fn(&[String]) + Send + Sync>;

/// What a profile is called in the program output: `[tea-time] ` before the
/// line, or nothing if it has no name.
pub fn label_of(name: Option<&str>) -> String {
    name.map(|name| format!("[{name}] ")).unwrap_or_default()
}

/// What a profile is called in an error message.
pub fn title_of(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("profile \"{name}\""),
        None => "the running settings file".to_owned(),
    }
}
