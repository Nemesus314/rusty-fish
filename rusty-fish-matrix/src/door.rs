//! The connection to Matrix.
//!
//! The fish logs in as an ordinary account and dials in to its server from the
//! inside, as with Discord: no open port, no server of its own, an ordinary PC
//! is enough as long as it runs. A table is a Matrix room into which the host
//! has invited the fish's account.
//!
//! What has to happen after a message is decided by the household
//! (`rusty-fish-house`), the same one as at the Discord door. This door hands
//! in what arrived, posts what the household decided, and has it saved
//! afterwards. No rule is written here a second time.
//!
//! What is different in Matrix from Discord:
//! - The fish cannot write under someone else's name. A delivery is its
//!   message, and the name of the writer is in front of it (`render`).
//! - There are no buttons. Under the request for consent and under the notice
//!   about the used-up budget there are signs that one taps (`signs`).
//! - There is no mark for bots on the account. The fish sends as a "notice"
//!   and passes over all notices and everything of its own; that way it also
//!   passes over every other fish and every bot that keeps to the rule.
//! - A room can be end-to-end encrypted. Then the fish is a member with device
//!   keys of its own (`session`) and reads along like every member. The
//!   encryption reaches as far as the fish: what it sends off to be translated
//!   goes to the host's AI service after that.
//! - Matrix does not count messages. The household's reading mark is therefore
//!   the time of the message in milliseconds; if two came with the same time
//!   or one with an earlier time (the clocks of two servers never run quite
//!   alike), the door counts on instead of swallowing one.
//!
//! Named limits of this first version:
//! - Edited and deleted messages are not mirrored, nor are pictures, files and
//!   voice messages. Other people's reactions stay where they are.
//! - What is caught up is what the server hands over at the next connect: at
//!   most [`CATCH_UP`] messages per room. If there were more, the output of
//!   the program says so. What was written while only this one profile was
//!   stopped and the fish went on running for others is not caught up.
//! - After a new login the fish is a new device. What was written in an
//!   encrypted room before that, it cannot read.
//! - If it cannot decrypt a message, that is in the output of the program, and
//!   nothing appears at the other table.
//! - Consent cannot yet be withdrawn in the chat.
//! - The notice to the host when the budget is used up goes into a room for
//!   two that the fish creates for it; the host must accept the invitation to
//!   it. The notice is English and is not translated.
//! - All profiles of one fish share one account, and a room belongs to at most
//!   one running profile.
//!
//! Since 23 November 2026 a profile can also have tables at another door (the
//! mixed room, see `rusty_fish_house::between`). Then this door shares the
//! household of the profile with the other one. What is to appear at a table
//! of the other door, it hands to that door; what the other one has for a room
//! of this door, it posts. Named limits there:
//! - This door does not pass on the picture of a writer: it lies behind the
//!   login of their server.
//! - Attachments from the other door arrive as an address.
//!
//! Only IDs and reasons for errors get into the output of the program, never
//! the text of a message.

use crate::mention::mention_as_call;
use crate::render::{Rendered, plain, render_in, shown_name, without_quote};
use crate::session::{Access, connect};
use crate::signs::{Ask, Budget, CONSENT_KEY, notice, reaction};
use matrix_sdk::config::SyncSettings;
use matrix_sdk::ruma::api::client::filter::FilterDefinition;
use matrix_sdk::ruma::api::client::sync::sync_events::v3::Filter;
use matrix_sdk::ruma::events::reaction::OriginalSyncReactionEvent;
use matrix_sdk::ruma::events::room::encrypted::OriginalSyncRoomEncryptedEvent;
use matrix_sdk::ruma::events::room::member::StrippedRoomMemberEvent;
use matrix_sdk::ruma::events::room::message::{
    MessageType, OriginalSyncRoomMessageEvent, Relation,
};
use matrix_sdk::ruma::{
    EventId, OwnedEventId, OwnedRoomId, OwnedUserId, RoomId, UInt, UserId,
};
use matrix_sdk::sync::SyncResponse;
use matrix_sdk::{Client, LoopCtrl, Room, RoomState};
use rusty_fish_core::Model;
use rusty_fish_house::between::{Errand, Handed, Lines, Writer, by_door};
use rusty_fish_house::clock::today;
use rusty_fish_house::config::{Config, Door};
use rusty_fish_house::household::{Arrived, HostNotice, Household, Terms};
use rusty_fish_house::served::{label_of, title_of};
use rusty_fish_house::texts::{KEPT_NOTICE, invitation_at, switched};
use rusty_fish_room::{Delivery, Sender};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Mutex, Notify, RwLock, watch};

pub use rusty_fish_house::served::{Command, OnChange, Profile};

/// The name in front of what the AI says, if the host gave it none.
const FISH_NAME: &str = "Rusty Fish";

/// This many messages per room the server hands over after a pause.
pub const CATCH_UP: u32 = 100;

/// This many messages a profile remembers as already handled, so that one
/// reported twice is not translated twice.
const REMEMBERED: usize = 1000;

/// This long the fish takes when it is switched off to say in its rooms that
/// it is leaving. After that it leaves, even if that did not arrive
/// everywhere: whoever switches it off should not wait for a server.
const LEAVE_WITHIN: Duration = Duration::from_secs(5);

/// This long an errand from another door waits for this one to be connected to
/// its server. After that it fails and says so.
const CONNECT_WITHIN: Duration = Duration::from_secs(30);

/// A profile while it runs: its settings, its AI and everything that changes.
struct Served<M> {
    name: Option<String>,
    model: M,
    config: Config,
    /// The name of the AI service as it stands in the request for consent.
    service: String,
    /// Since when the fish has been serving this profile, in milliseconds. In
    /// a room it has never served, it begins here and not with what was
    /// written there earlier.
    since: u64,
    /// When the fish entered which room in this run. When it enters a room,
    /// the server shows it what was last written there; that is older than its
    /// entry and is not translated.
    entered: std::sync::Mutex<HashMap<OwnedRoomId, u64>>,
    /// Whether the fish has said at the tables of this profile that it is
    /// switched on. Only then does it say, when stopped, that it is leaving.
    said_on: AtomicBool,
    /// This profile has been taken out of the run, for instance because it was
    /// reloaded. What it still meant to do (announce something to the invited,
    /// catch up), it then leaves: the new instance does that.
    ///
    /// Measured on 23 November 2026 with a test that failed in one of six
    /// runs: if a profile was reloaded at exactly the moment when the old
    /// instance was posting the announcement to the invited, the new one read
    /// the state file before the old one had saved, and announced the same
    /// thing once more.
    retired: AtomicBool,
    /// What the fish remembers, and what has to happen after a message. Its
    /// lock lets the messages of the profile through one at a time. If the
    /// profile also stands at another door, it is the same household as there.
    house: Arc<Mutex<Household>>,
    /// The lines to the other doors, if the profile stands there too.
    lines: Option<Arc<Lines>>,
    /// What only this door remembers. Whoever needs both locks takes this one
    /// first.
    inner: Mutex<Inner>,
}

struct Inner {
    /// The most recently handled messages, by their ID.
    handled: HashSet<OwnedEventId>,
    handled_order: VecDeque<OwnedEventId>,
}

impl Inner {
    fn remember(&mut self, event: OwnedEventId) {
        if self.handled.insert(event.clone()) {
            self.handled_order.push_back(event);
            while self.handled_order.len() > REMEMBERED {
                if let Some(old) = self.handled_order.pop_front() {
                    self.handled.remove(&old);
                }
            }
        }
    }
}

/// A message of a person, as the door heard it.
struct Heard {
    room: OwnedRoomId,
    event: OwnedEventId,
    sender: OwnedUserId,
    /// The time of the message as the writer's server states it.
    at: u64,
    text: String,
    /// Does the message name the fish in its field for mentions?
    mentioned: bool,
    /// Can this message be an old one that the server is only showing once
    /// more (after a new login, or because the fish has only just entered the
    /// room)? Then it counts only if it is newer than the reading mark.
    maybe_old: bool,
}

/// A running profile in the fish's list. The sender belongs to the entry: when
/// the profile leaves the list, its queue ends, and whoever works through it
/// stops of their own accord.
struct Entry<M> {
    served: Arc<Served<M>>,
    queue: UnboundedSender<Heard>,
}

/// What the fish knows about a message of its own that asks something.
struct Asked {
    ask: Ask,
    /// The signs it has set under it itself.
    signs: Vec<OwnedEventId>,
}

/// The fish at the Matrix door: its account and the profiles it serves.
struct Fish<M> {
    client: Client,
    me: OwnedUserId,
    served: RwLock<Vec<Entry<M>>>,
    /// Whether the connection is up. Before that the fish can neither announce
    /// anything nor enter rooms.
    ready: watch::Sender<bool>,
    /// The rooms the fish was already in at the last sync with the server.
    /// `None` before the first sync of an empty store: then everything that
    /// comes can be old.
    known: std::sync::Mutex<Option<HashSet<OwnedRoomId>>>,
    /// The rooms the fish has entered in this run and that the server has not
    /// yet shown it since. What the server brings along when it first shows
    /// them can be old.
    fresh: std::sync::Mutex<HashSet<OwnedRoomId>>,
    /// The fish's own messages of this run that ask something.
    asked: Mutex<HashMap<OwnedEventId, Asked>>,
    on_change: OnChange,
}

/// Starts the door with the first profiles and runs until the connection ends,
/// a stop is asked for or the last profile is stopped.
///
/// `access` is the access from the credential store, `store` the folder with
/// the fish's device keys. `commands` and `lenient` mean the same as at the
/// Discord door. Through `handed` comes what another door hands to this one
/// (see `rusty_fish_house::between`); whoever runs only this one door passes a
/// line with nobody at its other end.
pub async fn run<M>(
    access: &Access,
    store: &Path,
    first: Vec<Profile<M>>,
    lenient: bool,
    mut commands: UnboundedReceiver<Command<M>>,
    mut handed: UnboundedReceiver<Handed>,
    on_change: OnChange,
) -> Result<(), String>
where
    M: Model + Send + Sync + 'static,
{
    // Open the store and set the session; this does not talk to the server
    // yet.
    let client = connect(access, store).await?;
    // If the fish has been connected with this store before, the store knows
    // its rooms, and the server hands over only what is new.
    let known: Option<HashSet<OwnedRoomId>> = if client.rooms().is_empty() {
        None
    } else {
        Some(client.joined_rooms().iter().map(|room| room.room_id().to_owned()).collect())
    };
    let fish = Arc::new(Fish {
        me: access.user_id().to_owned(),
        client: client.clone(),
        served: RwLock::new(Vec::new()),
        ready: watch::channel(false).0,
        known: std::sync::Mutex::new(known),
        fresh: std::sync::Mutex::new(HashSet::new()),
        asked: Mutex::new(HashMap::new()),
        on_change,
    });

    // Check everything first, then connect: if a profile does not fit, the
    // fish fails before it shows itself at Matrix.
    let mut any = false;
    for profile in first {
        let label = label_of(profile.name.as_deref());
        match Fish::start(&fish, profile, false).await {
            Ok(()) => any = true,
            Err(why) if lenient => eprintln!("rusty-fish: {label}cannot start: {why}"),
            Err(why) => return Err(why),
        }
    }
    if !any {
        return Err("no profile could be started".to_owned());
    }

    client.add_event_handler({
        let fish = fish.clone();
        move |event: OriginalSyncRoomMessageEvent, room: Room| {
            let fish = fish.clone();
            async move { fish.hear(event, room).await }
        }
    });
    client.add_event_handler({
        let fish = fish.clone();
        move |event: OriginalSyncReactionEvent, room: Room| {
            let fish = fish.clone();
            async move { fish.sign_set(event, room).await }
        }
    });
    client.add_event_handler({
        let fish = fish.clone();
        move |event: StrippedRoomMemberEvent, room: Room| {
            let fish = fish.clone();
            async move { fish.invited(event, room).await }
        }
    });
    client.add_event_handler({
        let fish = fish.clone();
        move |event: OriginalSyncRoomEncryptedEvent, room: Room| {
            let fish = fish.clone();
            async move { fish.unreadable(event, room).await }
        }
    });

    // What another door hands to this one. Each errand on its own: the door
    // that hands it over waits for it and so keeps the order of its profile; a
    // second profile should not wait for that.
    tokio::spawn({
        let fish = fish.clone();
        async move {
            while let Some(handed) = handed.recv().await {
                let fish = fish.clone();
                tokio::spawn(async move {
                    let done = fish.take(handed.profile.as_deref(), handed.errand).await;
                    let _ = handed.done.send(done);
                });
            }
        }
    });

    // What the running fish is told.
    let stop = Arc::new(Notify::new());
    tokio::spawn({
        let fish = fish.clone();
        let stop = stop.clone();
        async move {
            loop {
                match commands.recv().await {
                    Some(Command::Start(profile)) => {
                        let label = label_of(profile.name.as_deref());
                        if let Err(why) = Fish::start(&fish, *profile, false).await {
                            eprintln!("rusty-fish: {label}cannot start: {why}");
                        }
                    }
                    Some(Command::Restart(profile)) => {
                        let label = label_of(profile.name.as_deref());
                        if let Err(why) = Fish::restart(&fish, *profile).await {
                            eprintln!("rusty-fish: {label}cannot start: {why}");
                        }
                    }
                    Some(Command::Stop(name)) => {
                        if fish.stop(&name).await == 0 {
                            break;
                        }
                    }
                    Some(Command::Halt(name, why)) => {
                        let left = fish.stop(&name).await;
                        eprintln!("rusty-fish: {}stopped: {why}", label_of(Some(&name)));
                        if left == 0 {
                            break;
                        }
                    }
                    Some(Command::StopAll) => break,
                    // Nobody can tell the fish anything any more. It keeps
                    // running.
                    None => std::future::pending::<()>().await,
                }
            }
            eprintln!("rusty-fish: stopping the Matrix door");
            // Whoever is still being served now reads that the fish is
            // leaving.
            let leaving: Vec<Arc<Served<M>>> =
                fish.served.read().await.iter().map(|entry| entry.served.clone()).collect();
            let leaving: Vec<&Served<M>> = leaving.iter().map(Arc::as_ref).collect();
            fish.announce(&leaving, false).await;
            stop.notify_one();
        }
    });

    // Per room the server hands over at most this many messages after a pause;
    // without a number it would be only ten, depending on the server.
    let mut filter = FilterDefinition::with_lazy_loading();
    filter.room.timeline.limit = Some(UInt::from(CATCH_UP));
    let settings = SyncSettings::default()
        .filter(Filter::FilterDefinition(filter))
        .timeout(Duration::from_secs(30));

    let listening = client.sync_with_result_callback(settings, |result| {
        let fish = fish.clone();
        async move {
            match result {
                Ok(response) => {
                    fish.synced(&response).await;
                    Ok(LoopCtrl::Continue)
                }
                // The server no longer knows the access: trying again would
                // not help.
                Err(why) if logged_out(&why) => Err(why),
                // Everything else is probably the network. The library tries
                // again after a pause.
                Err(why) => {
                    eprintln!("rusty-fish: the Matrix connection stumbled: {why}");
                    Ok(LoopCtrl::Continue)
                }
            }
        }
    });
    tokio::select! {
        ended = listening => match ended {
            Ok(()) => Ok(()),
            Err(why) if logged_out(&why) => Err(
                "the Matrix server no longer accepts the stored access; log in to Matrix again"
                    .to_owned(),
            ),
            Err(why) => Err(format!("the Matrix connection ended: {why}")),
        },
        // After a wanted stop the end is not an error.
        () = stop.notified() => Ok(()),
    }
}

/// Does this error say that the server no longer knows the access?
fn logged_out(error: &matrix_sdk::Error) -> bool {
    use matrix_sdk::ruma::api::error::ErrorKind;
    matches!(error.client_api_error_kind(), Some(ErrorKind::UnknownToken { .. }))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl<M> Fish<M>
where
    M: Model + Send + Sync + 'static,
{
    /// Takes a profile into the run. If the connection is already up, the fish
    /// enters the rooms it is invited to straight away and announces who is
    /// invited; otherwise both happen as soon as it is up.
    ///
    /// `said_on`: the fish has already said at these tables that it is
    /// switched on (a profile that is only being reloaded).
    async fn start(
        fish: &Arc<Fish<M>>,
        profile: Profile<M>,
        said_on: bool,
    ) -> Result<(), String> {
        // If this door refuses a profile that also stands at another one, the
        // program must hear of it: it then stops the profile everywhere.
        let shared = profile.shared.as_ref().map(|shared| shared.lines.clone());
        let name = profile.name.clone();
        let started = Fish::take_in(fish, profile, said_on).await;
        if let (Err(why), Some(lines), Some(name)) = (&started, shared, name) {
            lines.refuse(Door::Matrix, &name, why);
        }
        started
    }

    async fn take_in(
        fish: &Arc<Fish<M>>,
        profile: Profile<M>,
        said_on: bool,
    ) -> Result<(), String> {
        if !profile.config.doors.contains(&Door::Matrix) {
            return Err(format!(
                "this profile stands at the {} door, not at Matrix",
                profile.config.door.label()
            ));
        }
        // A profile at two doors brings its household along; otherwise this
        // door keeps it alone.
        let (house, lines) = match profile.shared {
            Some(shared) => (shared.house, Some(shared.lines)),
            None => {
                let house = Household::open(&profile.config, &profile.state_path)?;
                (Arc::new(Mutex::new(house)), None)
            }
        };
        let served = Arc::new(Served {
            name: profile.name,
            model: profile.model,
            config: profile.config,
            service: profile.service,
            since: now_ms(),
            entered: std::sync::Mutex::new(HashMap::new()),
            said_on: AtomicBool::new(said_on),
            retired: AtomicBool::new(false),
            house,
            lines,
            inner: Mutex::new(Inner {
                handled: HashSet::new(),
                handled_order: VecDeque::new(),
            }),
        });
        let (queue, heard) = unbounded_channel();
        {
            let mut list = fish.served.write().await;
            for other in list.iter().map(|entry| &entry.served) {
                if served.name.is_some() && other.name == served.name {
                    return Err("this profile is already running".to_owned());
                }
                // One room in two profiles: every message would be translated
                // twice, delivered twice and paid for twice.
                if let Some(room) = other.config.shared_channel(&served.config) {
                    return Err(format!(
                        "room {room} already belongs to {}, which is running",
                        title_of(other.name.as_deref())
                    ));
                }
            }
            list.push(Entry { served: served.clone(), queue });
            fish.told(&list);
        }
        served.say("serving");
        tokio::spawn(work(fish.clone(), served, heard));
        Ok(())
    }

    /// Takes a profile in anew: the running one of the same name goes, this
    /// one comes, with freshly read settings and freshly opened state. If the
    /// new one cannot be taken in, neither of the two runs afterwards, as at
    /// the Discord door.
    async fn restart(fish: &Arc<Fish<M>>, profile: Profile<M>) -> Result<(), String> {
        // Reloaded is not switched off and on again: nothing is said about it
        // at the tables if it already says there that the fish is here.
        let mut said_on = false;
        let mut gone: Vec<Arc<Served<M>>> = Vec::new();
        if let Some(name) = profile.name.as_deref() {
            let mut list = fish.served.write().await;
            gone = list
                .iter()
                .filter(|entry| entry.served.name.as_deref() == Some(name))
                .map(|entry| entry.served.clone())
                .collect();
            said_on = gone.iter().any(|served| served.said_on.load(Ordering::SeqCst));
            list.retain(|entry| entry.served.name.as_deref() != Some(name));
        }
        // The old instance leaves what it still meant to do, and finishes what
        // it is doing right now: only then does the new one read the state
        // file. That way the new one really finds what the old one saved.
        for old in &gone {
            old.retired.store(true, Ordering::SeqCst);
        }
        for old in &gone {
            drop(old.house.lock().await);
        }
        let started = Fish::start(fish, profile, said_on).await;
        if started.is_err() {
            let list = fish.served.read().await;
            fish.told(&list);
        }
        started
    }

    /// Takes a profile out of the run. Returns how many are still running.
    async fn stop(&self, name: &str) -> usize {
        let (gone, left) = {
            let mut list = self.served.write().await;
            let gone: Vec<Arc<Served<M>>> = list
                .iter()
                .filter(|entry| entry.served.name.as_deref() == Some(name))
                .map(|entry| entry.served.clone())
                .collect();
            list.retain(|entry| entry.served.name.as_deref() != Some(name));
            for old in &gone {
                old.retired.store(true, Ordering::SeqCst);
            }
            if gone.is_empty() {
                eprintln!("rusty-fish: {}was not running at the Matrix door", label_of(Some(name)));
            } else {
                eprintln!("rusty-fish: {}no longer serving", label_of(Some(name)));
                self.told(&list);
            }
            (gone, list.len())
        };
        let gone: Vec<&Served<M>> = gone.iter().map(Arc::as_ref).collect();
        self.announce(&gone, false).await;
        left
    }

    /// Says at the tables of these profiles that the fish is switched on or
    /// off, in the language of the table.
    ///
    /// Nemesus on 23 November 2026, after the first day with the Matrix door:
    /// the fish was in the list of members even when it was off. In Discord a
    /// bot turns grey; at matrix.org nobody shows who is online. Therefore the
    /// fish says so itself.
    ///
    /// Named limits: if the fish ends without being stopped (the PC goes off,
    /// the network drops, the server no longer accepts the access), nothing is
    /// said. When it is switched off it has [`LEAVE_WITHIN`]; what has not
    /// arrived by then stays unsaid and is in the output of the program.
    async fn announce(&self, profiles: &[&Served<M>], on: bool) {
        let word = if on { "on" } else { "off" };
        // All rooms at once: when switching off there is little time.
        let mut posts = tokio::task::JoinSet::new();
        for served in profiles {
            let due = if on {
                // Once per run of a profile.
                !served.said_on.swap(true, Ordering::SeqCst)
            } else {
                // Whoever never said that it is here does not say that it is
                // leaving.
                served.said_on.swap(false, Ordering::SeqCst)
            };
            if !due {
                continue;
            }
            for seat in served.config.rooms.iter().flat_map(|room| room.seats.iter()) {
                // Only at the tables of this door, and only where the fish
                // writes.
                if served.config.door_of(&seat.channel) != Some(Door::Matrix)
                    || !served.config.serves(&seat.channel)
                {
                    continue;
                }
                // Where the fish is not, it can say nothing; that is already
                // in the output of the program.
                let Ok(room) = self.room(&seat.channel) else { continue };
                let text = plain(switched(served.config.tongue_at(&seat.channel), on));
                let content = notice(&text.body, &text.html, None);
                let label = label_of(served.name.as_deref());
                let channel = seat.channel.clone();
                posts.spawn(async move {
                    let sent = room.send_raw("m.room.message", content).await;
                    (label, channel, sent.err().map(|why| why.to_string()))
                });
            }
        }
        let all = async {
            while let Some(done) = posts.join_next().await {
                if let Ok((label, channel, Some(why))) = done {
                    eprintln!(
                        "rusty-fish: {label}cannot say in room {channel} that the fish is \
                         switched {word}: {why}"
                    );
                }
            }
        };
        let limit = if on { Duration::from_secs(60) } else { LEAVE_WITHIN };
        if tokio::time::timeout(limit, all).await.is_err() {
            eprintln!(
                "rusty-fish: not every room was told in time that the fish is switched {word}"
            );
        }
    }

    /// Tells the caller which profiles are running now.
    fn told(&self, list: &[Entry<M>]) {
        let names: Vec<String> = list.iter().filter_map(|e| e.served.name.clone()).collect();
        (self.on_change)(&names);
    }

    /// The profile this room belongs to, and its queue.
    async fn at(&self, room: &RoomId) -> Option<(Arc<Served<M>>, UnboundedSender<Heard>)> {
        let list = self.served.read().await;
        list.iter()
            .find(|entry| entry.served.config.room_index(room.as_str()).is_some())
            .map(|entry| (entry.served.clone(), entry.queue.clone()))
    }

    /// The profile a notice about the used-up budget belongs to. Without a
    /// name on the notice, one only if just one is running at all.
    async fn named(&self, name: Option<&str>) -> Option<Arc<Served<M>>> {
        let list = self.served.read().await;
        match name {
            Some(name) => list
                .iter()
                .find(|entry| entry.served.name.as_deref() == Some(name))
                .map(|entry| entry.served.clone()),
            None if list.len() == 1 => list.first().map(|entry| entry.served.clone()),
            None => None,
        }
    }

    /// Can what now comes from this room be old?
    fn maybe_old(&self, room: &RoomId) -> bool {
        if self.fresh.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(room) {
            return true;
        }
        let known = self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        known.as_ref().is_none_or(|rooms| !rooms.contains(room))
    }

    /// A sync with the server is done.
    async fn synced(&self, response: &SyncResponse) {
        // What the server no longer handed over should at least be stated: the
        // fish has then swallowed something.
        for (room, update) in &response.rooms.joined {
            if update.timeline.limited
                && !self.maybe_old(room)
                && let Some((served, _)) = self.at(room).await
            {
                served.say(format_args!(
                    "more than {CATCH_UP} messages were missed in room {room}; the oldest are \
                     not caught up"
                ));
            }
        }
        // A room just entered has now been shown; what comes from it from now
        // on is new.
        {
            let mut fresh = self.fresh.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            for room in response.rooms.joined.keys() {
                fresh.remove(room);
            }
        }
        let joined: HashSet<OwnedRoomId> =
            self.client.joined_rooms().iter().map(|room| room.room_id().to_owned()).collect();
        *self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(joined);
        if !*self.ready.borrow() {
            eprintln!("rusty-fish: connected to Matrix as {}", self.me);
            self.ready.send_replace(true);
        }
    }

    /// Someone has written in a room.
    async fn hear(&self, event: OriginalSyncRoomMessageEvent, room: Room) {
        // What the fish itself posted must not come in again.
        if event.sender == self.me {
            return;
        }
        // A room outside every profile is none of the fish's business.
        let Some((_, queue)) = self.at(room.room_id()).await else { return };
        // An edit is not a new message.
        if matches!(event.content.relates_to, Some(Relation::Replacement(_))) {
            return;
        }
        // Text only. A notice comes from a bot, also from another fish; this
        // version does not mirror pictures and files.
        let MessageType::Text(text) = &event.content.msgtype else { return };
        let body = match event.content.relates_to {
            Some(Relation::Reply { .. }) => without_quote(&text.body),
            _ => text.body.as_str(),
        };
        let heard = Heard {
            room: room.room_id().to_owned(),
            event: event.event_id,
            sender: event.sender,
            at: u64::from(event.origin_server_ts.0),
            text: body.to_owned(),
            mentioned: event
                .content
                .mentions
                .as_ref()
                .is_some_and(|mentions| mentions.user_ids.contains(&self.me)),
            maybe_old: self.maybe_old(room.room_id()),
        };
        // The sync with the server does not wait for the translation: the
        // message goes into the queue of its profile.
        let _ = queue.send(heard);
    }

    /// Someone has set a sign under a message.
    async fn sign_set(&self, event: OriginalSyncReactionEvent, room: Room) {
        if event.sender == self.me {
            return;
        }
        let target = &event.content.relates_to.event_id;
        let key = event.content.relates_to.key.as_str();
        // People set signs under messages all the time. The server is asked
        // only where it can be an answer to the fish: an "OK" in a room of a
        // profile, or a sign of a host outside of one (the budget notice is in
        // a room for two).
        let look_up = if self.at(room.room_id()).await.is_some() {
            key.trim() == CONSENT_KEY
        } else {
            let list = self.served.read().await;
            list.iter().any(|entry| {
                entry.served.config.host_at(Door::Matrix) == Some(event.sender.as_str())
            })
        };
        let Some(ask) = self.asked_by(&room, target, look_up).await else { return };
        let at = u64::from(event.origin_server_ts.0);
        match &ask {
            Ask::Consent { .. } => {
                // The request stands in a room, and that room belongs to a
                // profile.
                let Some((served, _)) = self.at(room.room_id()).await else { return };
                // An old sign that the server is only showing once more is not
                // a new consent.
                if self.maybe_old(room.room_id()) && at <= served.since {
                    return;
                }
                if ask.agrees(key, &served.service) {
                    served.consent_given(self, &room, &event.sender).await;
                }
            }
            Ask::Budget { profile, .. } => {
                let Some(choice) = ask.budget_choice(key) else { return };
                let Some(served) = self.named(profile.as_deref()).await else {
                    eprintln!(
                        "rusty-fish: a sign was set on a budget notice, but its profile is not \
                         running"
                    );
                    return;
                };
                if self.maybe_old(room.room_id()) && at <= served.since {
                    return;
                }
                // Only the host's sign counts: it is their key and their
                // money.
                if served.config.host_at(Door::Matrix) != Some(event.sender.as_str()) {
                    served.say("someone who is not the host set a sign on the budget notice");
                    return;
                }
                served.budget_chosen(self, &room, target, choice).await;
            }
        }
    }

    /// What the message a sign points at asks, if it comes from the fish and
    /// asks something. From the memory of this run, otherwise from the message
    /// itself: that way a request holds even after a restart.
    async fn asked_by(&self, room: &Room, target: &EventId, look_up: bool) -> Option<Ask> {
        if let Some(asked) = self.asked.lock().await.get(target) {
            return Some(asked.ask.clone());
        }
        if !look_up {
            return None;
        }
        let event = room.event(target, None).await.ok()?;
        let event: serde_json::Value = event.raw().deserialize_as().ok()?;
        if event.get("sender")?.as_str()? != self.me.as_str() {
            return None;
        }
        Ask::from_content(event.get("content")?)
    }

    /// The fish has been invited into a room. It enters it if it is a table of
    /// a running profile, and otherwise not.
    async fn invited(&self, event: StrippedRoomMemberEvent, room: Room) {
        if event.state_key != self.me || room.state() != RoomState::Invited {
            return;
        }
        match self.at(room.room_id()).await {
            Some((served, _)) => served.enter(self, &room).await,
            None => eprintln!(
                "rusty-fish: invited to room {}, which is no table of a running profile; not \
                 joining",
                room.room_id()
            ),
        }
    }

    /// A message the fish could not decrypt.
    async fn unreadable(&self, event: OriginalSyncRoomEncryptedEvent, room: Room) {
        if event.sender == self.me || self.maybe_old(room.room_id()) {
            return;
        }
        if let Some((served, _)) = self.at(room.room_id()).await {
            served.say(format_args!(
                "cannot decrypt a message in room {} from {}: its sender's app did not give the \
                 fish the key",
                room.room_id(),
                event.sender
            ));
        }
    }

    /// The room with this ID, if the fish is in it.
    fn room(&self, channel: &str) -> Result<Room, String> {
        let id = RoomId::parse(channel).map_err(|_| "not a room id".to_owned())?;
        match self.client.get_room(&id) {
            Some(room) if room.state() == RoomState::Joined => Ok(room),
            _ => Err(format!("the fish is not in this room; invite {} there", self.me)),
        }
    }

    /// Posts a message of the fish. If it asks something, the fish sets the
    /// signs under it that one taps, and remembers them.
    async fn post(&self, room: &Room, text: &Rendered, ask: Option<Ask>) -> Result<(), String> {
        let content = notice(&text.body, &text.html, ask.as_ref());
        let sent = room.send_raw("m.room.message", content).await.map_err(|e| e.to_string())?;
        let Some(ask) = ask else { return Ok(()) };
        let event = sent.response.event_id;
        let mut signs = Vec::new();
        for key in ask.keys() {
            match room.send_raw("m.reaction", reaction(event.as_str(), key)).await {
                Ok(sent) => signs.push(sent.response.event_id),
                Err(why) => return Err(format!("the request is there, but not its sign: {why}")),
            }
        }
        self.asked.lock().await.insert(event, Asked { ask, signs });
        Ok(())
    }

    /// Carries out what another door has handed to this one: deliveries for
    /// tables of this door, or the notice to the host, who reads here.
    async fn take(&self, profile: Option<&str>, errand: Errand) -> Result<(), String> {
        let Some(served) = self.named(profile).await else {
            return Err("this profile is not running at the Matrix door".to_owned());
        };
        // The other door can be connected sooner than this one.
        let mut ready = self.ready.subscribe();
        let connected = matches!(
            tokio::time::timeout(CONNECT_WITHIN, ready.wait_for(|ready| *ready)).await,
            Ok(Ok(_))
        );
        if !connected {
            return Err("the Matrix door is not connected yet".to_owned());
        }
        match errand {
            Errand::Deliver { deliveries, writer } => {
                if served.post_all(self, &deliveries, &writer).await {
                    Ok(())
                } else {
                    Err("not everything arrived; see the lines above".to_owned())
                }
            }
            Errand::TellHost(notice) => served.notify_host(self, &notice).await,
        }
    }

    /// The name under which someone appears in this room.
    async fn name_in(&self, room: &Room, user: &UserId) -> String {
        match room.get_member_no_sync(user).await {
            Ok(Some(member)) => member.name().to_owned(),
            _ => user.localpart().to_owned(),
        }
    }
}

/// Works through what was written in the rooms of a profile, one after the
/// other, until the profile leaves the list.
async fn work<M>(fish: Arc<Fish<M>>, served: Arc<Served<M>>, mut heard: UnboundedReceiver<Heard>)
where
    M: Model + Send + Sync + 'static,
{
    // Only once the connection is up. Until then, what the server hands over
    // piles up.
    let mut ready = fish.ready.subscribe();
    if ready.wait_for(|ready| *ready).await.is_err() {
        return;
    }
    // First the rooms and the announcement, then what is caught up: whoever is
    // invited should read what the fish does here before the first
    // translations come.
    served.settle(&fish).await;

    let mut batch = Vec::new();
    while let Some(first) = heard.recv().await {
        batch.push(first);
        while let Ok(more) = heard.try_recv() {
            batch.push(more);
        }
        // The server hands over room by room. Across all rooms the order in
        // which things were written holds.
        batch.sort_by_key(|heard| heard.at);
        if batch.len() > 1 {
            served.say(format_args!("{} messages waiting", batch.len()));
        }
        for heard in batch.drain(..) {
            served.handle(&fish, heard).await;
        }
    }
}

impl<M> Served<M>
where
    M: Model + Send + Sync + 'static,
{
    /// A line into the output of the program, with the name of the profile in
    /// front. IDs and reasons for errors, never the text of a message.
    fn say(&self, text: impl std::fmt::Display) {
        eprintln!("rusty-fish: {}{text}", label_of(self.name.as_deref()));
    }

    /// What is fixed for one call of the household.
    fn terms<'a>(&'a self, today: &'a str) -> Terms<'a> {
        Terms { config: &self.config, service: &self.service, today }
    }

    /// From the first real run on 22 November 2026: the profile held the IDs
    /// of two spaces. To Matrix a space is a room too; the fish joined and
    /// reported nothing; nobody can write there.
    fn not_a_table(&self, room: &RoomId) {
        self.say(format_args!(
            "{room} is a space, not a room: nobody can write there; put the id of a room in its \
             place"
        ));
    }

    /// Enters a room the fish is invited to. Right after the invitation the
    /// server sometimes does not know the room completely yet; hence more than
    /// one attempt.
    async fn enter(&self, fish: &Fish<M>, room: &Room) {
        if room.is_space() {
            self.not_a_table(room.room_id());
            return;
        }
        // Noted before asking: what is written from now on counts.
        let asked = now_ms();
        // Until the server has shown the room, everything from it can be old.
        let fresh = |is: bool| {
            let mut fresh = fish.fresh.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if is {
                fresh.insert(room.room_id().to_owned());
            } else {
                fresh.remove(room.room_id());
            }
        };
        fresh(true);
        let mut wait = Duration::from_secs(1);
        for attempt in 1..=3 {
            match room.join().await {
                Ok(()) => {
                    self.entered
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(room.room_id().to_owned(), asked);
                    self.say(format_args!("joined room {}", room.room_id()));
                    return;
                }
                Err(why) if attempt == 3 => {
                    fresh(false);
                    self.say(format_args!("cannot join room {}: {why}", room.room_id()));
                }
                Err(_) => {
                    tokio::time::sleep(wait).await;
                    wait *= 2;
                }
            }
        }
    }

    /// The connection is up: enter the rooms of this profile that the fish is
    /// invited to, say in which ones it is missing, and announce to the
    /// invited that it serves them.
    async fn settle(&self, fish: &Fish<M>) {
        if self.retired.load(Ordering::SeqCst) {
            return;
        }
        for seat in self.config.rooms.iter().flat_map(|room| room.seats.iter()) {
            // A table at another door is not a room of this door.
            if self.config.door_of(&seat.channel) != Some(Door::Matrix) {
                continue;
            }
            let Ok(id) = RoomId::parse(&seat.channel) else { continue };
            match fish.client.get_room(&id) {
                Some(room) if room.is_space() => self.not_a_table(room.room_id()),
                Some(room) if room.state() == RoomState::Joined => {}
                Some(room) if room.state() == RoomState::Invited => self.enter(fish, &room).await,
                _ => self.say(format_args!(
                    "the fish is not in room {}; invite {} there",
                    seat.channel, fish.me
                )),
            }
        }
        if self.retired.load(Ordering::SeqCst) {
            return;
        }
        fish.announce(&[self], true).await;
        self.tell_the_invited(fish).await;
    }

    /// Announces to the invited at their table that this fish serves them now:
    /// once per person, noted in the state file.
    async fn tell_the_invited(&self, fish: &Fish<M>) {
        let mut house = self.house.lock().await;
        // Taken out of the run in the meantime: the new instance does that.
        if self.retired.load(Ordering::SeqCst) {
            return;
        }
        // Nothing due and nobody to forget: the file stays as it is.
        let Some(pending) = house.invitations(&self.config) else { return };

        let mut reached = Vec::new();
        for invite in &pending.due {
            // Whoever has their table at another door is told by the other
            // door. Here they stay unnoted.
            if self.config.door_of(&invite.channel) != Some(Door::Matrix) {
                continue;
            }
            let sent = match fish.room(&invite.channel) {
                Ok(room) => {
                    // Without an ID of the host at this door the announcement
                    // names nobody.
                    let host = self.config.host_at(Door::Matrix);
                    let host = match host.map(UserId::parse) {
                        Some(Ok(host)) => Some(fish.name_in(&room, &host).await),
                        _ => None,
                    };
                    let text = invitation_at(
                        Door::Matrix,
                        self.config.tongue_at(&invite.channel),
                        host.as_deref(),
                    );
                    fish.post(&room, &plain(&text), None).await
                }
                Err(why) => Err(why),
            };
            match sent {
                Ok(()) => {
                    reached.push(invite.person.clone());
                    self.say(format_args!("invitation announced in room {}", invite.channel));
                }
                // Not noted: the next start tries again.
                Err(why) => self.say(format_args!(
                    "cannot announce the invitation in room {}: {why}",
                    invite.channel
                )),
            }
        }

        if let Err(why) = house.invitations_told(pending, &reached) {
            self.say(why);
        }
    }

    /// A message from a room of this profile: distribute it to all other seats
    /// of the room.
    async fn handle(&self, fish: &Fish<M>, heard: Heard) {
        let channel = heard.room.as_str();
        let mut inner = self.inner.lock().await;

        // The same message reported a second time.
        if inner.handled.contains(&heard.event) {
            return;
        }
        let mut house = self.house.lock().await;
        let seen = house.seen(channel);
        // Where the fish begins in a room without a reading mark: at its entry
        // if it entered the room in this run, otherwise at the start of this
        // profile.
        let begun = self
            .entered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&heard.room)
            .copied()
            .unwrap_or(self.since);
        if heard.maybe_old && heard.at <= seen.unwrap_or(begun) {
            return;
        }
        // Matrix does not count; the door does. The time of the message, but
        // always above the reading mark: two messages in the same millisecond,
        // or one from a server whose clock runs slow, should not count as
        // already read.
        let mark = heard.at.max(seen.map_or(0, |seen| seen + 1));

        let Ok(here) = fish.room(channel) else {
            self.say(format_args!("heard a message in room {channel}, but the fish is not in it"));
            return;
        };
        // The mention of the fish at the start counts like its call name. The
        // household gets the call name for it; that way neither the AI nor the
        // other seats see the fish's ID. Without a call name the function is
        // off, and the message stays as it is.
        let called = match self.config.ai_name() {
            Some(name) => {
                let shown = fish.name_in(&here, &fish.me).await;
                let own = [shown.as_str(), fish.me.localpart(), fish.me.as_str()];
                mention_as_call(&heard.text, heard.mentioned, &own, name)
            }
            None => None,
        };
        let arrived = Arrived {
            channel,
            author: heard.sender.as_str(),
            text: called.as_deref().unwrap_or(&heard.text),
            mark,
        };
        let today = today();
        let Some(steps) = house.message(&self.model, &self.terms(&today), &arrived).await else {
            return;
        };
        inner.remember(heard.event.clone());

        let writer = self.writer(fish, &here, &heard.sender).await;
        let delivered = self.deliver(fish, &steps.deliveries, &writer).await;
        // If something did not arrive, the writer should see it at their
        // message.
        if !delivered {
            let _ = here.send_raw("m.reaction", reaction(heard.event.as_str(), "⚠")).await;
        }

        // The request for consent goes to the writer's table.
        if let Some(text) = &steps.ask_consent {
            let ask = Ask::Consent { service: self.service.clone() };
            if let Err(why) = fish.post(&here, &plain(text), Some(ask)).await {
                self.say(format_args!("cannot ask for consent in room {channel}: {why}"));
            }
        }

        // If the budget is used up, the host learns of it, at the door where
        // they read.
        if let Some(notice) = &steps.tell_host {
            let door = self.config.host_door();
            let told = match &self.lines {
                Some(lines) if door != Door::Matrix => {
                    lines.hand(door, self.name.as_deref(), Errand::TellHost(notice.clone())).await
                }
                _ => self.notify_host(fish, notice).await,
            };
            if let Err(why) = told {
                self.say(format_args!("cannot tell the host that the budget is used up: {why}"));
            }
        }

        // Only now, after posting: if the fish crashes before that, the
        // message counts as not read.
        if let Err(why) = house.save() {
            self.say(why);
        }
    }

    /// The writer as they appear in this room. Their picture stays here:
    /// another door could not fetch it from Matrix.
    async fn writer(&self, fish: &Fish<M>, room: &Room, user: &UserId) -> Writer {
        Writer {
            door: Door::Matrix,
            name: fish.name_in(room, user).await,
            face: None,
            attachments: String::new(),
        }
    }

    /// Posts deliveries, each at the door of its table: those for rooms of
    /// this door here; the others it hands to the door where their table
    /// stands, and waits for that. Returns whether everything arrived.
    async fn deliver(&self, fish: &Fish<M>, deliveries: &[Delivery], writer: &Writer) -> bool {
        let (mine, others) = by_door(&self.config, Door::Matrix, deliveries);
        let mut delivered = self.post_all(fish, &mine, writer).await;
        for (door, deliveries) in others {
            let errand = Errand::Deliver { deliveries, writer: writer.clone() };
            let handed = match &self.lines {
                Some(lines) => lines.hand(door, self.name.as_deref(), errand).await,
                None => Err("this profile was started at one door only".to_owned()),
            };
            if let Err(why) = handed {
                delivered = false;
                self.say(format_args!("cannot deliver through the {} door: {why}", door.label()));
            }
        }
        delivered
    }

    /// Posts deliveries in rooms of this door: what a person wrote, with their
    /// name in front; what the AI says, with the name the host gave it.
    /// Returns whether everything arrived.
    async fn post_all(&self, fish: &Fish<M>, deliveries: &[Delivery], writer: &Writer) -> bool {
        let assistant = self.config.ai_name().unwrap_or(FISH_NAME);
        let mut delivered = true;
        for delivery in deliveries {
            let name = match delivery.from {
                Sender::Writer => writer.name.as_str(),
                Sender::Assistant => assistant,
            };
            // What was attached to the message stands as an address under what
            // the person wrote. This door itself hands in no attachments; they
            // come from another one.
            let with_attachments;
            let delivery = if delivery.from == Sender::Writer && !writer.attachments.is_empty() {
                with_attachments = Delivery {
                    text: format!("{}{}", delivery.text, writer.attachments),
                    ..delivery.clone()
                };
                &with_attachments
            } else {
                delivery
            };
            // The marking is in the language of the table where it appears,
            // not in that of the table where it was written.
            let parts = render_in(delivery, self.config.tongue_at(&delivery.channel), name);
            let sent = match fish.room(&delivery.channel) {
                Ok(room) => {
                    let mut sent = Ok(());
                    for part in &parts {
                        sent = fish.post(&room, part, None).await;
                        if sent.is_err() {
                            break;
                        }
                    }
                    sent
                }
                Err(why) => Err(why),
            };
            if let Err(why) = sent {
                delivered = false;
                self.say(format_args!("cannot deliver to room {}: {why}", delivery.channel));
            }
        }
        delivered
    }

    /// Someone has set the sign under the request for consent.
    async fn consent_given(&self, fish: &Fish<M>, asked_in: &Room, user: &UserId) {
        // Whoever sets the sign agrees for themselves, for nobody else. The
        // lock stays until the end: what is handed in now should stand before
        // what the same person writes right afterwards.
        let mut house = self.house.lock().await;
        match house.consent(user.as_str(), &self.service) {
            Ok(()) => self.say("consent stored"),
            Err(why) => {
                self.say(why);
                return;
            }
        }

        // What this person wrote before that arrived untranslated. Now it is
        // handed in translated.
        let today = today();
        let held = house.held_back(&self.model, &self.terms(&today), user.as_str()).await;
        if held.is_empty() {
            return;
        }
        // Only the number, no text.
        self.say(format_args!("handing in {} delivery(ies) written before consent", held.len()));
        // Their name as it appears at one of the tables it goes to. If
        // everything goes to tables of another door, their name in the room
        // where they agreed counts.
        let writer = match held.iter().find_map(|d| fish.room(&d.channel).ok()) {
            Some(room) => fish.name_in(&room, user).await,
            None if self.config.is_mixed() => fish.name_in(asked_in, user).await,
            None => user.localpart().to_owned(),
        };
        let writer = Writer {
            door: Door::Matrix,
            name: shown_name(&writer),
            face: None,
            attachments: String::new(),
        };
        self.deliver(fish, &held, &writer).await;
        if let Err(why) = house.save() {
            self.say(why);
        }
    }

    /// Tells the host, and only the host, that today's budget is used up, and
    /// asks whether they want to raise it by the same amount: in a room for
    /// two, with two signs to tap.
    async fn notify_host(&self, fish: &Fish<M>, notice: &HostNotice) -> Result<(), String> {
        let host = self.config.host_at(Door::Matrix).map(UserId::parse);
        let Some(Ok(host)) = host else {
            return Err("the host has no Matrix id in this profile".to_owned());
        };
        let room = match fish.client.get_dm_room(&host) {
            Some(room) if room.state() == RoomState::Joined => Ok(room),
            _ => fish.client.create_dm(&host).await.map_err(|e| e.to_string()),
        };
        let name = self.name.as_deref();
        // If several profiles are running, the host must know which one is
        // empty.
        let text = match name {
            Some(name) => Rendered {
                body: format!("{}\n(Profile: {name})", notice.text),
                html: format!(
                    "{}<br><em>Profile: {}</em>",
                    crate::render::escape(&notice.text),
                    crate::render::escape(name)
                ),
            },
            None => plain(&notice.text),
        };
        let ask = Ask::Budget {
            profile: name.map(str::to_owned),
            raise: notice.raise_label.clone(),
            keep: notice.keep_label.to_owned(),
        };
        match room {
            Ok(room) => fish.post(&room, &text, Some(ask)).await,
            Err(why) => Err(why),
        }
    }

    /// The host has chosen at the notice about the used-up budget.
    async fn budget_chosen(&self, fish: &Fish<M>, room: &Room, notice: &EventId, choice: Budget) {
        let text = match choice {
            Budget::Keep => KEPT_NOTICE.to_owned(),
            Budget::Raise => {
                let mut house = self.house.lock().await;
                let today = today();
                let (text, saved) = house.raise(&self.terms(&today));
                if let Err(why) = saved {
                    self.say(why);
                }
                text
            }
        };
        if let Err(why) = fish.post(room, &plain(&text), None).await {
            self.say(format_args!("cannot answer the host: {why}"));
        }
        // Take away the fish's own signs under the notice so that no old one
        // stays. Only those from this run are known.
        let signs = fish.asked.lock().await.remove(notice).map(|asked| asked.signs);
        for sign in signs.into_iter().flatten() {
            let _ = room.redact(&sign, None, None).await;
        }
    }
}
