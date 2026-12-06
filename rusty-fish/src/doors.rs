//! The doors of a running fish.
//!
//! Since 22 November 2026 the fish has two doors, Discord and Matrix. At
//! which one a profile stands is said by its tables. The fish opens a door as
//! soon as it serves a profile at it, and both run side by side in one
//! program. Here it is written which of the two gets to hear what: a profile
//! goes to its doors, "stop" to all of them.
//!
//! Since 23 November 2026 a profile can have tables at both doors: the mixed
//! room. The doors still know nothing of each other. For such a profile the
//! program opens one household, hands it to both doors and lays the line
//! between them (see `rusty_fish_house::between`). Starting, stopping and
//! reloading go to both.
//!
//! A profile at two doors runs at both or not at all. Half a room, in which
//! one side writes and nothing arrives at the other, would be worse than
//! none:
//! - If a door lacks its access, the profile does not start and says what is
//!   missing.
//! - If a door refuses the profile, or closes while the other one serves it,
//!   the program stops it there too and says so.
//!
//! Named limits:
//! - When a profile at two doors is reloaded, each door takes it up anew for
//!   itself, the one a moment before the other. A message that arrives
//!   exactly in between can still run by the old settings.
//! - A profile that could not be taken up at one door is stopped at the
//!   other, even if it could run there on its own.
//! - If a door is closing because its last profile was stopped, a profile
//!   that is started for it at the same moment can get lost. The program
//!   output then does not name it as served; a second start takes it up. If
//!   it stood at two doors, it is stopped at the other.

use crate::keys;
use crate::lock::Held;
use crate::profiles::{self, BOT};
use crate::secrets;
use crate::stop::{self, Input};
use rusty_fish_core::Secret;
use rusty_fish_house::between::{Handed, Lines, Refused, Shared};
use rusty_fish_house::config::Door;
use rusty_fish_house::household::Household;
use rusty_fish_house::served::{Command, OnChange, Profile, label_of};
use rusty_fish_matrix::session::Access;
use rusty_fish_providers::AnyModel;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// A profile, fully loaded for its doors.
pub type Loaded = Profile<AnyModel>;

/// What a running door reports at the end.
type Running = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// How the program opens a door. In the program these are the real doors
/// with their access from the credential store; in the tests, fakes.
trait Entrance<M> {
    /// Can this door be opened? If not, the message says what is missing.
    fn ready(&self, door: Door) -> Result<(), String>;

    /// Lets the door run until it is closed.
    fn run(
        &self,
        door: Door,
        first: Vec<Profile<M>>,
        lenient: bool,
        commands: UnboundedReceiver<Command<M>>,
        handed: UnboundedReceiver<Handed>,
        on_change: OnChange,
    ) -> Running;
}

/// The real doors.
struct Real {
    home: PathBuf,
}

impl Entrance<AnyModel> for Real {
    fn ready(&self, door: Door) -> Result<(), String> {
        match door {
            Door::Discord => discord_token().map(|_| ()),
            Door::Matrix => matrix_access().map(|_| ()),
        }
    }

    fn run(
        &self,
        door: Door,
        first: Vec<Loaded>,
        lenient: bool,
        commands: UnboundedReceiver<Command<AnyModel>>,
        handed: UnboundedReceiver<Handed>,
        on_change: OnChange,
    ) -> Running {
        match door {
            Door::Discord => Box::pin(async move {
                let token = discord_token()?;
                rusty_fish_discord::door::run(
                    token.expose(),
                    first,
                    lenient,
                    commands,
                    handed,
                    on_change,
                )
                .await
            }),
            Door::Matrix => {
                let store = matrix_store(&self.home);
                Box::pin(async move {
                    let access = matrix_access()?;
                    rusty_fish_matrix::door::run(
                        &access, &store, first, lenient, commands, handed, on_change,
                    )
                    .await
                })
            }
        }
    }
}

/// The bot token for Discord from the credential store.
fn discord_token() -> Result<Secret, String> {
    keys::load(BOT)?.ok_or_else(|| {
        format!("{} not stored; run `rusty-fish key set {BOT}` first", secrets::label(BOT))
    })
}

/// Where the fish's device keys for Matrix lie: in its own folder, next to
/// the profiles and not inside them.
pub fn matrix_store(home: &Path) -> PathBuf {
    home.join("matrix")
}

/// The access to the Matrix account from the credential store.
pub fn matrix_access() -> Result<Access, String> {
    let secret = keys::load(secrets::MATRIX)?.ok_or_else(|| {
        "the fish is not logged in to Matrix; run `rusty-fish matrix login --user @name:server` \
         first"
            .to_owned()
    })?;
    Access::parse(secret.expose())
}

/// What happens to the running fish.
enum Event {
    /// It is told something, by the window or in the terminal.
    Said(Input),
    /// A door reports which profiles it serves now.
    Serving(Door, Vec<String>),
    /// A door is closed.
    Ended(Door, Result<(), String>),
    /// A door has refused a profile that also stands at another one.
    Refused(Refused),
}

/// An open door: the line to it, and what it is serving right now.
struct Open<M> {
    door: Door,
    to: UnboundedSender<Command<M>>,
    serving: Vec<String>,
}

/// The running fish: its open doors and what lies between them.
struct Fish<M, E> {
    entrance: E,
    events: UnboundedSender<Event>,
    doors: Vec<Open<M>>,
    /// The lines from door to door, for profiles at more than one.
    lines: Arc<Lines>,
    /// The running profiles that stand at more than one door, with their
    /// doors. If one of them closes, they leave at the others too.
    mixed: Vec<(Option<String>, Vec<Door>)>,
}

/// Whether a profile is added or replaces a running one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Start,
    Restart,
}

/// Lets the fish run until it is stopped or its last door is closed.
///
/// - `first`: the profiles it begins with, each for its doors.
/// - `lenient`: as with "all profiles": what cannot be started says why and
///   stays away, and the rest runs. Strict (`false`), the fish stops as soon
///   as a door fails: the caller asked for exactly these profiles.
/// - `load`: loads a profile later, when it is added during the run or
///   changes.
/// - `held`: the lock of this run; its note says which profiles are served,
///   and the window reads it.
pub async fn run(
    first: Vec<Loaded>,
    lenient: bool,
    load: impl Fn(&str) -> Result<Loaded, String>,
    held: Option<Held>,
    home: PathBuf,
) -> Result<(), String> {
    let note = move |names: &[String]| {
        if let Some(held) = &held
            && let Err(why) = held.set_profiles(names)
        {
            eprintln!("rusty-fish: warning: {why}");
        }
    };
    serve(Real { home }, first, lenient, load, note, stop::listen()).await
}

/// The run itself, with the doors that `entrance` opens.
async fn serve<M, E>(
    entrance: E,
    first: Vec<Profile<M>>,
    lenient: bool,
    load: impl Fn(&str) -> Result<Profile<M>, String>,
    note: impl Fn(&[String]),
    mut said: UnboundedReceiver<Input>,
) -> Result<(), String>
where
    M: Clone + Send + 'static,
    E: Entrance<M>,
{
    let (events, mut happened) = unbounded_channel::<Event>();
    let lines = Lines::new();
    let mut refused = lines.listen_for_refusals();
    let mut fish =
        Fish { entrance, events: events.clone(), doors: Vec::new(), lines, mixed: Vec::new() };

    // Check everything first, then connect: if an access is missing, the fish
    // fails before it shows itself anywhere. A profile at two doors needs both
    // accesses.
    let mut waiting: Vec<(Door, Vec<Profile<M>>)> = Vec::new();
    for profile in first {
        let label = label_of(profile.name.as_deref());
        match fish.split(profile) {
            Ok(parts) => {
                for (door, part) in parts {
                    match waiting.iter_mut().find(|(d, _)| *d == door) {
                        Some((_, list)) => list.push(part),
                        None => waiting.push((door, vec![part])),
                    }
                }
            }
            Err(why) if lenient => eprintln!("rusty-fish: {label}cannot start: {why}"),
            Err(why) => return Err(why),
        }
    }
    for (door, list) in waiting {
        fish.open(door, list, lenient);
    }
    if fish.doors.is_empty() {
        return Err("there is no profile that can be started".to_owned());
    }

    // What the fish is told and what its doors refuse goes into the same
    // queue as what they report otherwise.
    tokio::spawn({
        let events = events.clone();
        async move {
            while let Some(input) = said.recv().await {
                if events.send(Event::Said(input)).is_err() {
                    break;
                }
            }
        }
    });
    tokio::spawn({
        let events = events.clone();
        async move {
            while let Some(refusal) = refused.recv().await {
                if events.send(Event::Refused(refusal)).is_err() {
                    break;
                }
            }
        }
    });
    drop(events);

    let mut stopping = false;
    let mut failed: Option<String> = None;
    while let Some(event) = happened.recv().await {
        match event {
            Event::Serving(door, names) => {
                if let Some(open) = fish.doors.iter_mut().find(|open| open.door == door) {
                    open.serving = names;
                }
                note(&fish.serving());
            }
            Event::Ended(door, ended) => {
                fish.doors.retain(|open| open.door != door);
                fish.lines.close(door);
                if let Err(why) = &ended {
                    if !fish.doors.is_empty() {
                        eprintln!("rusty-fish: the {} door is closed: {why}", door.label());
                    }
                    failed.get_or_insert(why.clone());
                    // Strict: a failed door stops the whole fish.
                    if !lenient && !stopping {
                        stopping = true;
                        fish.tell_all(|| Command::StopAll);
                    }
                }
                // What also stood at this door leaves at the others with it.
                if !stopping {
                    fish.stop_orphans(door, ended.as_ref().err());
                }
                note(&fish.serving());
                if fish.doors.is_empty() {
                    break;
                }
            }
            Event::Refused(refusal) => {
                // The door has already said its reason.
                let name = Some(refusal.profile.clone());
                if let Some(doors) = fish.forget(&name) {
                    let why = format!(
                        "the {} door cannot serve it ({}), and a profile with tables at two \
                         doors runs at both or not at all",
                        refusal.door.label(),
                        refusal.why
                    );
                    fish.halt(&refusal.profile, &doors, refusal.door, &why);
                }
            }
            Event::Said(Input::StopAll) => {
                stopping = true;
                eprintln!("rusty-fish: stopping");
                fish.tell_all(|| Command::StopAll);
            }
            Event::Said(Input::Stop(name)) => {
                fish.forget(&Some(name.clone()));
                // To the doors that serve it. If none knows it, all should
                // hear it: each then says that it was not running there.
                if !fish.tell_serving(&name) {
                    fish.tell_all(|| Command::Stop(name.clone()));
                }
            }
            Event::Said(Input::Start(name)) => {
                let started = load(&name).and_then(|profile| fish.place(profile, How::Start));
                if let Err(why) = started {
                    eprintln!("rusty-fish: [{name}] cannot start: {why}");
                }
            }
            // If the changed profile cannot be loaded, or one of its doors lacks
            // its access, the previous one keeps running: better the old state
            // than none.
            Event::Said(Input::Restart(name)) => {
                let restarted = load(&name).and_then(|profile| fish.place(profile, How::Restart));
                if let Err(why) = restarted {
                    eprintln!("rusty-fish: [{name}] cannot restart: {why}");
                }
            }
        }
    }

    match failed {
        // After a wanted stop the end of a door is not an error.
        Some(why) if !stopping || !lenient => Err(why),
        _ => Ok(()),
    }
}

impl<M, E> Fish<M, E>
where
    M: Clone + Send + 'static,
    E: Entrance<M>,
{
    /// Turns a profile into what each of its doors gets. If it stands at one,
    /// it is the profile itself. If it stands at several, each gets the same
    /// profile with the same household.
    ///
    /// Fails before any door hears anything if one of the doors cannot be
    /// opened: the message says what is missing.
    fn split(&mut self, profile: Profile<M>) -> Result<Vec<(Door, Profile<M>)>, String> {
        let doors = profile.config.doors.clone();
        for door in &doors {
            if self.doors.iter().any(|open| open.door == *door) {
                continue;
            }
            self.entrance.ready(*door).map_err(|why| {
                if doors.len() > 1 {
                    format!(
                        "{why} (this profile has tables at {}; it runs at all of them or not at \
                         all)",
                        doors.iter().map(|d| d.label()).collect::<Vec<_>>().join(" and ")
                    )
                } else {
                    why
                }
            })?;
        }
        // Whether it ran at several doors so far is decided anew with this state.
        if doors.len() < 2 {
            self.forget(&profile.name);
            return Ok(vec![(profile.config.door, profile)]);
        }
        let house = Household::open(&profile.config, &profile.state_path)?;
        let shared = Shared { house: Arc::new(Mutex::new(house)), lines: self.lines.clone() };
        self.forget(&profile.name);
        self.mixed.push((profile.name.clone(), doors.clone()));
        Ok(doors
            .into_iter()
            .map(|door| {
                let part = Profile {
                    name: profile.name.clone(),
                    config: profile.config.clone(),
                    state_path: profile.state_path.clone(),
                    model: profile.model.clone(),
                    service: profile.service.clone(),
                    shared: Some(shared.clone()),
                };
                (door, part)
            })
            .collect())
    }

    /// Opens a door with its first profiles. Everything further the door
    /// reports itself as an event.
    fn open(&mut self, door: Door, first: Vec<Profile<M>>, lenient: bool) {
        let (to, commands) = unbounded_channel();
        let handed = self.lines.open(door);
        let on_change: OnChange = {
            let events = self.events.clone();
            Box::new(move |names: &[String]| {
                let _ = events.send(Event::Serving(door, names.to_vec()));
            })
        };
        let running = self.entrance.run(door, first, lenient, commands, handed, on_change);
        let events = self.events.clone();
        tokio::spawn(async move {
            let ended = running.await;
            let _ = events.send(Event::Ended(door, ended));
        });
        self.doors.push(Open { door, to, serving: Vec::new() });
    }

    /// Hands a profile to its doors during the run: newly added, or in place
    /// of the running one of the same name.
    fn place(&mut self, profile: Profile<M>, how: How) -> Result<(), String> {
        let name = profile.name.clone();
        let parts = self.split(profile)?;
        // If the profile no longer stands at a door after the change, it leaves
        // there.
        if let (How::Restart, Some(name)) = (how, name.as_deref()) {
            for open in &self.doors {
                let stays = parts.iter().any(|(door, _)| *door == open.door);
                if !stays && open.serving.iter().any(|served| served == name) {
                    let _ = open.to.send(Command::Stop(name.to_owned()));
                }
            }
        }
        for (door, part) in parts {
            match self.doors.iter().find(|open| open.door == door) {
                Some(open) => {
                    let part = Box::new(part);
                    let _ = open.to.send(match how {
                        How::Start => Command::Start(part),
                        How::Restart => Command::Restart(part),
                    });
                }
                None => self.open(door, vec![part], false),
            }
        }
        Ok(())
    }

    /// This profile no longer counts as one that runs at several doors.
    /// Returns the doors it stood at, if it was one.
    fn forget(&mut self, name: &Option<String>) -> Option<Vec<Door>> {
        let at = self.mixed.iter().position(|(mixed, _)| mixed == name)?;
        Some(self.mixed.remove(at).1)
    }

    /// A door is closed. What also stood at it is stopped at the others.
    fn stop_orphans(&mut self, closed: Door, failed: Option<&String>) {
        let why = format!(
            "the {} door is closed{}, and a profile with tables at two doors runs at both or not \
             at all",
            closed.label(),
            failed.map(|why| format!(" ({why})")).unwrap_or_default()
        );
        let orphans: Vec<Option<String>> = self
            .mixed
            .iter()
            .filter(|(_, doors)| doors.contains(&closed))
            .map(|(name, _)| name.clone())
            .collect();
        for name in orphans {
            let doors = self.forget(&name).unwrap_or_default();
            match &name {
                Some(name) => self.halt(name, &doors, closed, &why),
                // Without a name a single profile cannot be stopped; it is then
                // the only one, and the fish stops.
                None => {
                    self.tell_all(|| Command::StopAll);
                    if !self.doors.is_empty() {
                        eprintln!("rusty-fish: stopped: {why}");
                    }
                }
            }
        }
    }

    /// Says "stop NAME" to the doors that serve this profile. Returns whether
    /// one heard it.
    fn tell_serving(&self, name: &str) -> bool {
        let mut told = false;
        for open in &self.doors {
            if open.serving.iter().any(|served| served == name) {
                let _ = open.to.send(Command::Stop(name.to_owned()));
                told = true;
            }
        }
        told
    }

    /// Stops a profile at the doors it stood at, except the one that no
    /// longer serves it. Not by what the doors have reported as served: a
    /// report can still be on its way. The door itself says the reason, as
    /// the last line about this profile; this way it stands in the window at
    /// its card and not before a "serving" that wipes it away.
    fn halt(&self, name: &str, doors: &[Door], except: Door, why: &str) {
        for open in &self.doors {
            if open.door != except && doors.contains(&open.door) {
                let _ = open.to.send(Command::Halt(name.to_owned(), why.to_owned()));
            }
        }
    }

    /// Says the same to all open doors.
    fn tell_all(&self, command: impl Fn() -> Command<M>) {
        for open in &self.doors {
            let _ = open.to.send(command());
        }
    }

    /// Which profiles the fish serves now, across all doors. One at two doors
    /// is listed once.
    fn serving(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for name in self.doors.iter().flat_map(|open| open.serving.iter()) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }
}

/// Whether a fish is running right now. Then nobody else may touch the
/// store of the device keys.
pub fn fish_is_running(home: &Path) -> bool {
    crate::lock::running(&home.join("profiles"), profiles::BOT).is_some()
}

#[cfg(test)]
mod tests {
    //! The run with fakes in place of the doors: no network, no account, no
    //! credential store. What is tested is what the program says to the doors.

    use super::*;
    use rusty_fish_house::config::Config;
    use std::collections::HashMap;
    use std::sync::Mutex as Lock;
    use std::time::Duration;
    use tokio::sync::Notify;

    /// A conversation at two doors.
    const TEA: &str = r#"
model = "m"
host = "nemo"

[[room]]
  [[room.seat]]
  discord = "111"
  lang = "German"
  owner = "nemo"

  [[room.seat]]
  matrix = "!english:localhost"
  lang = "English"

[[person]]
name = "nemo"
discord = "100"
"#;

    /// The same profile after the host has replaced the Matrix table with a
    /// Discord channel.
    const TEA_AT_DISCORD: &str = r#"
model = "m"
host = "100"

[[room]]
  [[room.seat]]
  discord = "111"
  lang = "German"

  [[room.seat]]
  discord = "112"
  lang = "English"
"#;

    const AT_DISCORD: &str = r#"
model = "m"
host = "100"

[[room]]
  [[room.seat]]
  discord = "211"
  lang = "German"

  [[room.seat]]
  discord = "212"
  lang = "English"
"#;

    const AT_MATRIX: &str = r#"
model = "m"
host = "@nemo:localhost"

[[room]]
  [[room.seat]]
  matrix = "!a:localhost"
  lang = "German"

  [[room.seat]]
  matrix = "!b:localhost"
  lang = "English"
"#;

    /// Fakes in place of the doors. They remember what they are told.
    #[derive(Clone, Default)]
    struct Fakes {
        log: Arc<Lock<Vec<String>>>,
        /// Doors without access.
        missing: Arc<Lock<Vec<Door>>>,
        /// Profiles that a door refuses.
        refusing: Arc<Lock<Vec<(Door, String)>>>,
        /// The households that were handed to the doors.
        houses: Arc<Lock<Vec<(Door, String, Arc<Mutex<Household>>)>>>,
        /// Makes a door fail as if its connection had broken off.
        breaks: Arc<Lock<HashMap<Door, Arc<Notify>>>>,
    }

    impl Fakes {
        fn said(&self, line: String) {
            self.log.lock().unwrap().push(line);
        }

        fn log(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }

        fn breaker(&self, door: Door) -> Arc<Notify> {
            self.breaks.lock().unwrap().entry(door).or_default().clone()
        }

        /// Takes up a profile or refuses it, like a real door.
        fn take(&self, door: Door, how: &str, profile: Profile<()>, serving: &mut Vec<String>) {
            let name = profile.name.clone().unwrap_or_default();
            if self.refusing.lock().unwrap().contains(&(door, name.clone())) {
                self.said(format!("{} refuses {name}", door.label()));
                if let Some(shared) = &profile.shared {
                    shared.lines.refuse(door, &name, "refused by the test");
                }
                return;
            }
            let shared = match profile.shared {
                Some(shared) => {
                    self.houses.lock().unwrap().push((door, name.clone(), shared.house));
                    "shared"
                }
                None => "alone",
            };
            self.said(format!("{} {how} {name} {shared}", door.label()));
            serving.retain(|served| *served != name);
            serving.push(name);
        }
    }

    impl Entrance<()> for Fakes {
        fn ready(&self, door: Door) -> Result<(), String> {
            if self.missing.lock().unwrap().contains(&door) {
                Err(format!("no access to {}", door.label()))
            } else {
                Ok(())
            }
        }

        fn run(
            &self,
            door: Door,
            first: Vec<Profile<()>>,
            _lenient: bool,
            mut commands: UnboundedReceiver<Command<()>>,
            _handed: UnboundedReceiver<Handed>,
            on_change: OnChange,
        ) -> Running {
            let me = self.clone();
            let broken = self.breaker(door);
            Box::pin(async move {
                let mut serving = Vec::new();
                for profile in first {
                    me.take(door, "starts", profile, &mut serving);
                }
                on_change(&serving);
                if serving.is_empty() {
                    return Err("no profile could be started".to_owned());
                }
                loop {
                    let command = tokio::select! {
                        command = commands.recv() => command,
                        () = broken.notified() => {
                            me.said(format!("{} breaks", door.label()));
                            return Err(format!("the {} connection ended", door.label()));
                        }
                    };
                    match command {
                        Some(Command::Start(profile)) => {
                            me.take(door, "starts", *profile, &mut serving);
                        }
                        Some(Command::Restart(profile)) => {
                            me.take(door, "restarts", *profile, &mut serving);
                        }
                        Some(Command::Halt(name, why)) => {
                            me.said(format!("{} halts {name}: {why}", door.label()));
                            me.said(format!("{} stops {name}", door.label()));
                            serving.retain(|served| *served != name);
                            if serving.is_empty() {
                                break;
                            }
                        }
                        Some(Command::Stop(name)) => {
                            me.said(format!("{} stops {name}", door.label()));
                            serving.retain(|served| *served != name);
                            if serving.is_empty() {
                                break;
                            }
                        }
                        Some(Command::StopAll) | None => break,
                    }
                    on_change(&serving);
                }
                me.said(format!("{} closes", door.label()));
                Ok(())
            })
        }
    }

    /// A running fish in the test: what it is told, what it notes as served,
    /// and how it ends.
    struct Run {
        fakes: Fakes,
        say: UnboundedSender<Input>,
        noted: Arc<Lock<Vec<String>>>,
        files: Arc<Lock<HashMap<String, String>>>,
        ended: tokio::task::JoinHandle<Result<(), String>>,
    }

    fn folder(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rusty-fish-doors-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn profile(dir: &Path, name: &str, text: &str) -> Result<Profile<()>, String> {
        Ok(Profile {
            name: Some(name.to_owned()),
            config: Config::parse(text)?,
            state_path: dir.join(format!("{name}.state.json")),
            model: (),
            service: "ai.example".to_owned(),
            shared: None,
        })
    }

    fn start(test: &str, fakes: Fakes, first: &[(&str, &str)], lenient: bool) -> Run {
        let dir = folder(test);
        let files: Arc<Lock<HashMap<String, String>>> = Arc::default();
        for (name, text) in first {
            files.lock().unwrap().insert((*name).to_owned(), (*text).to_owned());
        }
        let first: Vec<Profile<()>> =
            first.iter().map(|(name, text)| profile(&dir, name, text).unwrap()).collect();
        let (say, said) = unbounded_channel();
        let noted: Arc<Lock<Vec<String>>> = Arc::default();
        let ended = tokio::spawn({
            let (fakes, files, noted) = (fakes.clone(), files.clone(), noted.clone());
            async move {
                let load = move |name: &str| {
                    let text = files.lock().unwrap().get(name).cloned();
                    profile(&dir, name, &text.ok_or("there is no such profile")?)
                };
                let note = move |names: &[String]| *noted.lock().unwrap() = names.to_vec();
                serve(fakes, first, lenient, load, note, said).await
            }
        });
        Run { fakes, say, noted, files, ended }
    }

    impl Run {
        /// Waits until the doors have heard all of this, in any order.
        async fn until(&self, lines: &[&str]) {
            for _ in 0..500 {
                let log = self.fakes.log();
                if lines.iter().all(|line| log.iter().any(|said| said == line)) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("expected {lines:?} among {:#?}", self.fakes.log());
        }

        async fn until_noted(&self, names: &[&str]) {
            for _ in 0..500 {
                if *self.noted.lock().unwrap() == names {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("expected {names:?} to be noted, got {:?}", self.noted.lock().unwrap());
        }

        async fn end(self) -> Result<(), String> {
            tokio::time::timeout(Duration::from_secs(5), self.ended)
                .await
                .expect("the fish ends when told")
                .unwrap()
        }
    }

    #[tokio::test]
    async fn a_profile_at_one_door_goes_to_that_door_alone_as_before() {
        let run = start("one", Fakes::default(), &[("plain", AT_DISCORD)], false);
        run.until(&["Discord starts plain alone"]).await;
        run.until_noted(&["plain"]).await;
        // A second one is added during the run and opens its own door.
        run.files.lock().unwrap().insert("rooms".to_owned(), AT_MATRIX.to_owned());
        run.say.send(Input::Start("rooms".to_owned())).unwrap();
        run.until(&["Matrix starts rooms alone"]).await;
        run.until_noted(&["plain", "rooms"]).await;
        assert!(run.fakes.houses.lock().unwrap().is_empty(), "no door was handed a household");
        run.say.send(Input::Stop("rooms".to_owned())).unwrap();
        run.until(&["Matrix stops rooms", "Matrix closes"]).await;
        assert!(!run.fakes.log().contains(&"Discord stops rooms".to_owned()));
        run.say.send(Input::StopAll).unwrap();
        assert_eq!(run.end().await, Ok(()));
    }

    #[tokio::test]
    async fn a_profile_at_two_doors_goes_to_both_with_one_household() {
        let run = start("both", Fakes::default(), &[("tea", TEA)], false);
        run.until(&["Discord starts tea shared", "Matrix starts tea shared"]).await;
        {
            let houses = run.fakes.houses.lock().unwrap();
            assert_eq!(houses.len(), 2);
            assert!(Arc::ptr_eq(&houses[0].2, &houses[1].2), "both doors hold the same household");
        }
        // In the note for the window it is listed once.
        run.until_noted(&["tea"]).await;

        // Reloading arrives at both, with a fresh shared household.
        run.say.send(Input::Restart("tea".to_owned())).unwrap();
        run.until(&["Discord restarts tea shared", "Matrix restarts tea shared"]).await;
        {
            let houses = run.fakes.houses.lock().unwrap();
            assert_eq!(houses.len(), 4);
            assert!(Arc::ptr_eq(&houses[2].2, &houses[3].2));
            assert!(!Arc::ptr_eq(&houses[0].2, &houses[2].2), "reloading opens the state anew");
        }

        // Stopping too.
        run.say.send(Input::Stop("tea".to_owned())).unwrap();
        run.until(&["Discord stops tea", "Matrix stops tea"]).await;
        assert_eq!(run.end().await, Ok(()));
    }

    #[tokio::test]
    async fn without_the_access_to_one_door_the_profile_does_not_start_at_the_other() {
        let fakes = Fakes::default();
        fakes.missing.lock().unwrap().push(Door::Matrix);

        // Strict: the fish does not start and says what is missing.
        let run = start("access-strict", fakes.clone(), &[("tea", TEA)], false);
        let why = run.end().await.unwrap_err();
        assert!(why.contains("no access to Matrix"), "got {why}");
        assert!(why.contains("tables at Discord and Matrix"), "got {why}");
        assert!(fakes.log().is_empty(), "no door heard of it: {:?}", fakes.log());

        // Lenient: the profile stays away entirely, the others run.
        let run = start("access-lenient", fakes.clone(), &[("tea", TEA), ("plain", AT_DISCORD)], true);
        run.until(&["Discord starts plain alone"]).await;
        run.until_noted(&["plain"]).await;
        // During the run too: no half start.
        run.say.send(Input::Start("tea".to_owned())).unwrap();
        run.say.send(Input::StopAll).unwrap();
        assert_eq!(run.end().await, Ok(()));
        assert!(!fakes.log().iter().any(|line| line.contains("tea")), "got {:?}", fakes.log());
    }

    #[tokio::test]
    async fn refused_at_one_door_the_profile_is_stopped_at_the_other() {
        let fakes = Fakes::default();
        fakes.refusing.lock().unwrap().push((Door::Matrix, "tea".to_owned()));
        let first = [("plain", AT_DISCORD), ("rooms", AT_MATRIX)];
        let run = start("refused", fakes, &first, true);
        run.until(&["Discord starts plain alone", "Matrix starts rooms alone"]).await;
        run.files.lock().unwrap().insert("tea".to_owned(), TEA.to_owned());
        run.say.send(Input::Start("tea".to_owned())).unwrap();
        run.until(&["Discord starts tea shared", "Matrix refuses tea", "Discord stops tea"]).await;
        // The door that stops it says the reason: this way it stands at the card.
        run.until(&[concat!(
            "Discord halts tea: the Matrix door cannot serve it (refused by the test), ",
            "and a profile with tables at two doors runs at both or not at all"
        )])
            .await;
        // The other profiles keep running.
        run.until_noted(&["plain", "rooms"]).await;
        run.say.send(Input::StopAll).unwrap();
        assert_eq!(run.end().await, Ok(()));
    }

    #[tokio::test]
    async fn when_one_door_breaks_the_profile_is_stopped_at_the_other() {
        let fakes = Fakes::default();
        let run = start("breaks", fakes.clone(), &[("tea", TEA), ("plain", AT_DISCORD)], true);
        run.until(&["Discord starts tea shared", "Matrix starts tea shared"]).await;
        run.until_noted(&["tea", "plain"]).await;
        fakes.breaker(Door::Matrix).notify_one();
        run.until(&["Matrix breaks", "Discord stops tea"]).await;
        run.until(&[concat!(
            "Discord halts tea: the Matrix door is closed (the Matrix connection ended), ",
            "and a profile with tables at two doors runs at both or not at all"
        )])
            .await;
        // What stands only at the other door keeps running.
        run.until_noted(&["plain"]).await;
        assert!(!fakes.log().contains(&"Discord stops plain".to_owned()));
        run.say.send(Input::StopAll).unwrap();
        // After a wanted stop the failed door is not an error.
        assert_eq!(run.end().await, Ok(()));
    }

    #[tokio::test]
    async fn a_reloaded_profile_can_leave_a_door() {
        let first = [("tea", TEA), ("rooms", AT_MATRIX)];
        let run = start("leaves", Fakes::default(), &first, true);
        run.until(&["Discord starts tea shared", "Matrix starts tea shared"]).await;
        run.until_noted(&["tea", "rooms"]).await;
        // The host replaces the Matrix table with a Discord channel.
        run.files.lock().unwrap().insert("tea".to_owned(), TEA_AT_DISCORD.to_owned());
        run.say.send(Input::Restart("tea".to_owned())).unwrap();
        run.until(&["Matrix stops tea", "Discord restarts tea alone"]).await;
        // If the Matrix door breaks after that, it no longer concerns this profile.
        run.fakes.breaker(Door::Matrix).notify_one();
        run.until(&["Matrix breaks"]).await;
        run.until_noted(&["tea"]).await;
        assert!(!run.fakes.log().contains(&"Discord stops tea".to_owned()));
        run.say.send(Input::StopAll).unwrap();
        assert_eq!(run.end().await, Ok(()));
    }
}
