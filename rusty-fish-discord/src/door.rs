//! The connection to Discord.
//!
//! The fish signs in as a bot and in doing so dials in to Discord from the
//! inside. It needs no open port and no server; an ordinary PC is enough, as
//! long as it is running.
//!
//! Named limits of this door:
//! - Edited and deleted messages, reactions and reply references are not
//!   mirrored.
//! - Stickers and embeds without text do not arrive at the other seat.
//!   Attachments arrive as an address.
//! - Consent cannot yet be withdrawn in the chat.
//! - The AI has a picture of its own only if Discord gives the webhook one; it
//!   appears under its name with the default picture.
//! - The notice to the host when the budget is empty goes out as a direct
//!   message. If it fails (for example because the host accepts no direct
//!   messages from server members), the reason is only in the program output,
//!   and there is no second attempt before the next raise or the next day. The
//!   notice is in English and is not translated.
//!
//! - Only the mention of the bot itself at the beginning of the message
//!   (`<@ID>`) counts as addressing it. For a bot, Discord usually also creates
//!   a role of the same name; whoever picks the role instead of the bot in the
//!   `@` list writes `<@&ID>` and does not address the bot with that.
//!
//! Since 20 November 2026 the fish reads along at all tables of a room, but
//! writes only at those it serves (see `config::at_the_table`). So everyone can
//! bring their own fish. Named limits with that:
//! - The fish do not know each other. What one fish posts, every other one
//!   ignores like everything that comes from a bot or webhook. The answer of
//!   the addressable AI therefore appears only at the tables of the fish that
//!   gave it, and the other fish lack it as context.
//! - Every fish asks for consent for itself, because each passes the sentences
//!   to its own AI service. Whoever writes in a room with two fish is asked
//!   twice.
//! - The announcement to invited people goes out on connecting, not only with
//!   the first translation. If it fails, the reason is in the program output,
//!   and the next start tries again.
//!
//! The budget and the addressable AI are in `rusty-fish-room`. What has to
//! happen after a message is decided, since 21 November 2026, by the household
//! (`rusty-fish-house`); it also keeps the state file. The door hands in what
//! arrived, posts what the household decided, and then has it saved.
//!
//! Since 21 November 2026 one fish serves several profiles over a single
//! connection. Nemesus on that day (translated from German): "Why is it that I
//! cannot let all profiles run at the same time, but have to decide on one?"
//! Until then a profile was a program of its own, and two programs with the
//! same bot would have seen every message and every click twice. Now there is
//! one connection, and every message and every click is assigned to the profile
//! in whose channel it falls. Every profile has its own household, its own AI
//! service and its own lock: a long translation in one profile does not hold up
//! the others. Named limits with that:
//! - A channel belongs to at most one running profile. A second one that names
//!   the same channel is not started.
//! - All profiles of one fish share one bot.
//!
//! Since 23 November 2026 a profile can also have tables at another door (the
//! mixed room, see `rusty_fish_house::between`). Then this door shares the
//! profile's household with the other one. What is to appear at a table of the
//! other door, it hands to that door; what the other one has for a channel of
//! this door, it posts. Named limits with that:
//! - Whoever wrote at the other door appears here with that door after the
//!   name, for example "Robin (Matrix)", and with the default picture of the
//!   webhook.
//! - Only the channels of this door are caught up on.
//!
//! Since 24 November 2026 the fish says here too, at its tables, when it is
//! switched on and when it is switched off (see [`announce`]). Until then it
//! did so only in Matrix rooms; at Discord the dot on the bot counted as the
//! sign.
//!
//! Only channel IDs and reasons for errors get into the output of the program,
//! never the text of a message.

use crate::buttons::{Budget, CONSENT, budget_id, budget_of};
use crate::mention::mention_as_call;
use crate::render::{MESSAGE_LIMIT, chunks, hook_name, hook_name_from, render_in};
use rusty_fish_core::Model;
use rusty_fish_house::between::{Errand, Handed, Lines, Writer, by_door};
use rusty_fish_house::clock::today;
use rusty_fish_house::config::{Config, Door};
use rusty_fish_house::household::{Arrived, HostNotice, Household, Terms};
use rusty_fish_house::served::{label_of, title_of};
use rusty_fish_house::texts::{KEPT_NOTICE, NOT_THE_HOST, invitation, switched};
use rusty_fish_room::{Delivery, Sender};
use serenity::all::{
    ButtonStyle, Channel, ChannelId, ClientBuilder, ComponentInteraction, Context, CreateAllowedMentions,
    CreateButton, CreateInteractionResponse, CreateInteractionResponseMessage, CreateMessage,
    CreateWebhook, EditInteractionResponse, EventHandler, ExecuteWebhook, GatewayIntents,
    GetMessages, Http, HttpError, Interaction, Message, MessageId, Ready, UserId, Webhook,
};
use serenity::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::{Mutex, RwLock};

// What the caller hands over and can say holds for every door and has been in
// the house since 22 November 2026. Under these names it stays reachable here.
pub use rusty_fish_house::served::{Command, OnChange, Profile};

const WEBHOOK_NAME: &str = "Rusty Fish";

/// The answer to a click for which no profile is running at the moment: the
/// button comes from a profile that has been stopped in the meantime.
const NOT_RUNNING: &str = "The profile this button belongs to is not running right now.";

/// This is how long the fish has, when stopping, to say at its tables that it
/// is leaving: whoever switches it off should not have to wait for Discord. The
/// same time limit as at the Matrix door.
const LEAVE_WITHIN: Duration = Duration::from_secs(5);

/// A running profile: its settings, its AI and everything that changes.
struct Served<M> {
    name: Option<String>,
    model: M,
    config: Config,
    /// The name of the AI service, as it stands in the request for consent.
    service: String,
    /// What the fish remembers, and what has to happen after a message. Its
    /// lock keeps the messages of one profile in the order in which they were
    /// written: Discord reports them at the same time, the lock lets them
    /// through one by one. If the profile also stands at another door, it is
    /// the same household as there.
    house: Arc<Mutex<Household>>,
    /// The lines to the other doors, if the profile also stands there.
    lines: Option<Arc<Lines>>,
    /// This profile has been taken out of the run, for example because it was
    /// reloaded. What it still meant to do (tell invited people something,
    /// catch up), it then leaves: the new state does that.
    ///
    /// Measured on 23 November 2026 on a test that failed in one of six runs:
    /// if a profile was reloaded exactly while the old state was posting the
    /// announcement to invited people, the new one read the state file before
    /// the old one had saved, and announced the same thing once more.
    retired: AtomicBool,
    /// Whether the fish has said at the tables of this profile that it is
    /// switched on. Only then does it say, when stopping, that it is leaving.
    said_on: AtomicBool,
    /// The webhooks of the channels the fish has already written in. A lock of
    /// its own: what another door hands over is posted here too, while that
    /// door holds the household's lock.
    hooks: Mutex<HashMap<ChannelId, Webhook>>,
}

/// The fish at the Discord door: the profiles it is serving right now.
struct Fish<M> {
    served: RwLock<Vec<Arc<Served<M>>>>,
    /// The user ID of the bot itself, known from the Ready event on. Zero
    /// means: not yet known. It is needed to recognise the real mention of the
    /// bot at the beginning of a message.
    me: AtomicU64,
    /// Whether the connection is up. Before that the fish can neither announce
    /// nor catch up; that then happens for all profiles at once.
    ready: AtomicBool,
    on_change: OnChange,
}

/// What Discord reports goes to the fish.
struct Handler<M>(Arc<Fish<M>>);

/// Starts the door with the first profiles and runs until the connection ends,
/// stopping is demanded or the last profile is stopped.
///
/// `commands` comes from the caller: when a program is to stop and which
/// profiles it serves, the program knows, not one of its doors. If the channel
/// ends without anyone having demanded stopping, the fish runs on: as a service
/// without a terminal it has nobody to tell it anything.
///
/// `lenient` decides what happens when one of the first profiles cannot be
/// taken in. Strict (`false`): the fish does not start, because the caller
/// demanded exactly these profiles. Lenient (`true`): the profile stays out and
/// says why, and the others run; this is how "all profiles" starts. If none can
/// be taken in, the fish does not start in either case.
///
/// Through `handed` comes what another door hands to this one (see
/// `rusty_fish_house::between`); whoever runs only this one door passes a line
/// with nobody at its other end.
pub async fn run<M>(
    token: &str,
    first: Vec<Profile<M>>,
    lenient: bool,
    commands: UnboundedReceiver<Command<M>>,
    handed: UnboundedReceiver<Handed>,
    on_change: OnChange,
) -> Result<(), String>
where
    M: Model + Send + Sync + 'static,
{
    run_with(Http::new(token), first, lenient, commands, handed, on_change).await
}

/// Like [`run`], with a ready-made access to the API of Discord. This is how
/// the door runs in tests against a simulated counterpart.
pub async fn run_with<M>(
    http: Http,
    first: Vec<Profile<M>>,
    lenient: bool,
    mut commands: UnboundedReceiver<Command<M>>,
    mut handed: UnboundedReceiver<Handed>,
    on_change: OnChange,
) -> Result<(), String>
where
    M: Model + Send + Sync + 'static,
{
    let fish = Arc::new(Fish {
        served: RwLock::new(Vec::new()),
        me: AtomicU64::new(0),
        ready: AtomicBool::new(false),
        on_change,
    });
    // Check everything first, then connect: if a profile does not fit, the fish
    // fails before it shows itself at Discord.
    let mut any = false;
    for profile in first {
        let label = label_of(profile.name.as_deref());
        match fish.start(None, profile, false).await {
            Ok(()) => any = true,
            Err(why) if lenient => eprintln!("rusty-fish: {label}cannot start: {why}"),
            Err(why) => return Err(why),
        }
    }
    if !any {
        return Err("no profile could be started".to_owned());
    }

    // MESSAGE_CONTENT must be switched on in Discord's developer portal,
    // otherwise the messages arrive without text.
    let intents = GatewayIntents::GUILD_MESSAGES | GatewayIntents::MESSAGE_CONTENT;
    let mut client = ClientBuilder::new_with_http(http, intents)
        .event_handler(Handler(fish.clone()))
        .await
        .map_err(|e| format!("cannot set up the Discord connection: {e}"))?;

    // What another door hands to this one. Each errand by itself: the door that
    // hands it over waits for it and so keeps the order of its profile; a
    // second profile should not wait for that. Posting goes through the API,
    // not through the connection: that works as soon as the access is set up.
    tokio::spawn({
        let fish = fish.clone();
        let http = client.http.clone();
        async move {
            while let Some(handed) = handed.recv().await {
                let (fish, http) = (fish.clone(), http.clone());
                tokio::spawn(async move {
                    let done = fish.take(&http, handed.profile.as_deref(), handed.errand).await;
                    let _ = handed.done.send(done);
                });
            }
        }
    });

    // Clean stopping. Measured by Nemesus on 20 November 2026: when the fish
    // was ended hard, the bot still stood as online in Discord for a while,
    // because Discord only notices from the missing heartbeat that it is gone.
    // If it signs off, it is grey at once.
    let stopping = Arc::new(AtomicBool::new(false));
    let shards = client.shard_manager.clone();
    let flag = stopping.clone();
    let http = client.http.clone();
    tokio::spawn(async move {
        loop {
            match commands.recv().await {
                Some(Command::Start(profile)) => {
                    let label = label_of(profile.name.as_deref());
                    if let Err(why) = fish.start(Some(&http), *profile, false).await {
                        eprintln!("rusty-fish: {label}cannot start: {why}");
                    }
                }
                Some(Command::Restart(profile)) => {
                    let label = label_of(profile.name.as_deref());
                    if let Err(why) = fish.restart(&http, *profile).await {
                        eprintln!("rusty-fish: {label}cannot start: {why}");
                    }
                }
                Some(Command::Stop(name)) => {
                    if fish.stop(&http, &name).await == 0 {
                        break;
                    }
                }
                Some(Command::Halt(name, why)) => {
                    let left = fish.stop(&http, &name).await;
                    eprintln!("rusty-fish: {}stopped: {why}", label_of(Some(&name)));
                    if left == 0 {
                        break;
                    }
                }
                Some(Command::StopAll) => break,
                // Nobody can tell the fish anything any more. It runs on.
                None => std::future::pending::<()>().await,
            }
        }
        flag.store(true, Ordering::Relaxed);
        // The door names itself, as the Matrix door does. Measured on 25
        // November 2026 in Linux Mint: on stopping, the same line "stopping"
        // stood in the log twice, once from the fish and once from here
        // (19:47:22, 19:47:48). Nemesus on 26 November 2026, for the wrap-up:
        // fix it.
        eprintln!("rusty-fish: stopping the Discord door");
        // Whoever is still being served now reads that the fish is leaving.
        // Only after that does it sign off: the line goes out through the API,
        // and that needs the access, not the connection, but a fish that is
        // already grey and then still writes would look wrong.
        let leaving: Vec<Arc<Served<M>>> = fish.served.read().await.clone();
        announce(&http, &leaving, false).await;
        shards.shutdown_all().await;
    });

    match client.start().await {
        Ok(()) => Ok(()),
        // After a wanted stop the end of the connection is not an error.
        Err(_) if stopping.load(Ordering::Relaxed) => Ok(()),
        Err(e) => Err(format!("the Discord connection ended: {e}")),
    }
}

impl<M> Fish<M>
where
    M: Model + Send + Sync + 'static,
{
    /// Takes a profile into the run. If the connection is already up (`http`),
    /// the fish announces at once who is invited and catches up on what was
    /// missed in the channels of this profile.
    ///
    /// `said_on`: the fish has already said at these tables that it is switched
    /// on (a profile that is only reloaded).
    async fn start(
        &self,
        http: Option<&Arc<Http>>,
        profile: Profile<M>,
        said_on: bool,
    ) -> Result<(), String> {
        // If this door refuses a profile that also stands at another one, the
        // program must hear of it: it then stops the profile everywhere.
        let shared = profile.shared.as_ref().map(|shared| shared.lines.clone());
        let name = profile.name.clone();
        let started = self.take_in(http, profile, said_on).await;
        if let (Err(why), Some(lines), Some(name)) = (&started, shared, name) {
            lines.refuse(Door::Discord, &name, why);
        }
        started
    }

    async fn take_in(
        &self,
        http: Option<&Arc<Http>>,
        profile: Profile<M>,
        said_on: bool,
    ) -> Result<(), String> {
        if !profile.config.doors.contains(&Door::Discord) {
            return Err(format!(
                "this profile stands at the {} door, not at Discord",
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
            house,
            lines,
            retired: AtomicBool::new(false),
            said_on: AtomicBool::new(said_on),
            hooks: Mutex::new(HashMap::new()),
        });
        // Checking and taking in under one lock, together with the question
        // whether the connection is up: otherwise a profile could come in
        // exactly between connecting and catching up and would be left without
        // both.
        let ready = {
            let mut list = self.served.write().await;
            for other in list.iter() {
                if served.name.is_some() && other.name == served.name {
                    return Err("this profile is already running".to_owned());
                }
                // One channel in two profiles: every message would be
                // translated twice, delivered twice and paid for twice.
                if let Some(channel) = other.config.shared_channel(&served.config) {
                    return Err(format!(
                        "channel {channel} already belongs to {}, which is running",
                        other.title()
                    ));
                }
            }
            list.push(served.clone());
            self.told(&list);
            self.ready.load(Ordering::Relaxed)
        };
        served.say("serving");
        if ready && let Some(http) = http {
            served.look_at_channels(http).await;
            announce(http, std::slice::from_ref(&served), true).await;
            served.tell_the_invited(http).await;
            served.catch_up(http, self.me.load(Ordering::Relaxed)).await;
        }
        Ok(())
    }

    /// Takes a profile in anew: the running one of the same name goes, this one
    /// comes, with freshly read settings and freshly opened state. What the old
    /// one saved, the new one finds.
    ///
    /// If the new one cannot be taken in, for example because after the change
    /// it shares a channel with another running profile, neither of the two
    /// runs afterwards: the old one would no longer be valid, and the new one
    /// is not allowed to.
    async fn restart(&self, http: &Arc<Http>, profile: Profile<M>) -> Result<(), String> {
        // Reloaded is not switched off and on again: nothing about it is
        // written at the tables if it already says there that the fish is
        // there.
        let mut said_on = false;
        let mut gone: Vec<Arc<Served<M>>> = Vec::new();
        if let Some(name) = profile.name.as_deref() {
            let mut list = self.served.write().await;
            gone = list.iter().filter(|s| s.name.as_deref() == Some(name)).cloned().collect();
            said_on = gone.iter().any(|served| served.said_on.load(Ordering::SeqCst));
            list.retain(|served| served.name.as_deref() != Some(name));
        }
        // The old state leaves what it still meant to do, and what it is doing
        // right now it finishes: only then does the new one read the state
        // file. So the new one really finds what the old one saved.
        for old in &gone {
            old.retired.store(true, Ordering::Relaxed);
        }
        for old in &gone {
            drop(old.house.lock().await);
        }
        let started = self.start(Some(http), profile, said_on).await;
        if started.is_err() {
            let list = self.served.read().await;
            self.told(&list);
        }
        started
    }

    /// Takes a profile out of the run and says at its tables that the fish is
    /// off there. Returns how many are still running.
    async fn stop(&self, http: &Arc<Http>, name: &str) -> usize {
        let (gone, left) = {
            let mut list = self.served.write().await;
            let gone: Vec<Arc<Served<M>>> =
                list.iter().filter(|s| s.name.as_deref() == Some(name)).cloned().collect();
            for old in &gone {
                old.retired.store(true, Ordering::Relaxed);
            }
            list.retain(|served| served.name.as_deref() != Some(name));
            if gone.is_empty() {
                eprintln!("rusty-fish: {}was not running", label_of(Some(name)));
            } else {
                eprintln!("rusty-fish: {}no longer serving", label_of(Some(name)));
                self.told(&list);
            }
            (gone, list.len())
        };
        // Without the lock of the list: the other profiles should not wait
        // until Discord has accepted the line.
        announce(http, &gone, false).await;
        left
    }

    /// Tells the caller which profiles are running now.
    fn told(&self, list: &[Arc<Served<M>>]) {
        let names: Vec<String> = list.iter().filter_map(|s| s.name.clone()).collect();
        (self.on_change)(&names);
    }

    /// The profile this channel belongs to.
    async fn at(&self, channel: &str) -> Option<Arc<Served<M>>> {
        let list = self.served.read().await;
        list.iter().find(|s| s.config.room_index(channel).is_some()).cloned()
    }

    /// The profile a button on the notice about the empty budget belongs to.
    /// Without a name on the button, one only if just one is running at all.
    async fn named(&self, name: Option<&str>) -> Option<Arc<Served<M>>> {
        let list = self.served.read().await;
        match name {
            Some(name) => list.iter().find(|s| s.name.as_deref() == Some(name)).cloned(),
            None if list.len() == 1 => list.first().cloned(),
            None => None,
        }
    }

    /// Does what another door has handed to this one: deliveries for channels
    /// of this door, or the notice to the host, who reads here.
    async fn take(&self, http: &Http, profile: Option<&str>, errand: Errand) -> Result<(), String> {
        let Some(served) = self.named(profile).await else {
            return Err("this profile is not running at the Discord door".to_owned());
        };
        match errand {
            Errand::Deliver { deliveries, writer } => {
                if served.post_all(http, &deliveries, &writer).await {
                    Ok(())
                } else {
                    Err("not everything arrived; see the lines above".to_owned())
                }
            }
            Errand::TellHost(notice) => served.notify_host(http, &notice).await,
        }
    }
}

#[async_trait]
impl<M> EventHandler for Handler<M>
where
    M: Model + Send + Sync + 'static,
{
    async fn ready(&self, ctx: Context, ready: Ready) {
        let fish = &self.0;
        eprintln!("rusty-fish: connected to Discord as {}", ready.user.name);
        // Remember before catching up, so that missed mentions count too.
        fish.me.store(ready.user.id.get(), Ordering::Relaxed);
        // Under the lock of the list, see `Fish::start`.
        let served = {
            let list = fish.served.write().await;
            fish.ready.store(true, Ordering::Relaxed);
            list.clone()
        };
        for profile in served {
            // First check whether the bot sees the channels of this profile.
            profile.look_at_channels(&ctx.http).await;
            // Then say that the fish is there: before everything it catches up
            // on. Once per run of a profile; if Discord rebuilds the
            // connection, the line is not there a second time.
            announce(&ctx.http, std::slice::from_ref(&profile), true).await;
            // First the announcement, then the catching up: whoever is invited
            // should read what the fish does here before the first translations
            // come.
            profile.tell_the_invited(&ctx.http).await;
            profile.catch_up(&ctx.http, ready.user.id.get()).await;
        }
    }

    async fn message(&self, ctx: Context, msg: Message) {
        // What the fish itself has posted must not come in again.
        if msg.author.bot || msg.webhook_id.is_some() {
            return;
        }
        // A channel outside every room is no business of the fish. Checked
        // before any lock of a profile, so that such a message does not wait.
        let Some(profile) = self.0.at(&msg.channel_id.to_string()).await else { return };
        profile.handle(&ctx.http, &msg, self.0.me.load(Ordering::Relaxed)).await;
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        let Interaction::Component(click) = interaction else { return };
        let id = click.data.custom_id.as_str();
        // Only the ID of the button, no text. Measured on 19 November 2026: a
        // click on the consent did not arrive, and without this line it could
        // not be seen whether Discord had reported it at all.
        eprintln!("rusty-fish: click received on {id}");
        let (profile, choice) = if id == CONSENT {
            // The request is in a channel, and that belongs to one profile.
            (self.0.at(&click.channel_id.to_string()).await, None)
        } else if let Some((choice, name)) = budget_of(id) {
            (self.0.named(name).await, Some(choice))
        } else {
            return;
        };
        let Some(profile) = profile else {
            // The button comes from a profile that is not running right now.
            let response = CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new().content(NOT_RUNNING).ephemeral(true),
            );
            if let Err(why) = click.create_response(&ctx.http, response).await {
                eprintln!("rusty-fish: cannot answer a click without a running profile: {why}");
            }
            return;
        };
        match choice {
            None => profile.consent_clicked(&ctx.http, &click).await,
            Some(choice) => profile.budget_clicked(&ctx.http, &click, choice).await,
        }
    }
}

impl<M> Served<M>
where
    M: Model + Send + Sync + 'static,
{
    /// What this profile is called in an error message.
    fn title(&self) -> String {
        title_of(self.name.as_deref())
    }

    /// A line into the program output, with the name of the profile before it.
    /// Channel IDs and reasons for errors, never the text of a message.
    fn say(&self, text: impl std::fmt::Display) {
        eprintln!("rusty-fish: {}{text}", label_of(self.name.as_deref()));
    }

    /// What is fixed for one call of the household.
    fn terms<'a>(&'a self, today: &'a str) -> Terms<'a> {
        Terms { config: &self.config, service: &self.service, today }
    }

    /// Someone has pressed the button under the request for consent.
    async fn consent_clicked(&self, http: &Http, click: &ComponentInteraction) {
        // Discord wants an answer within three seconds, otherwise it tells the
        // person "This interaction failed". The lock can be taken for longer
        // while a message is being translated. So acknowledge first (visible
        // only to the one who clicked), then save.
        if let Err(why) = click.defer_ephemeral(http).await {
            self.say(format_args!("cannot acknowledge the consent click: {why}"));
        }

        // Whoever presses consents for themselves, for nobody else.
        let user = click.user.id.to_string();
        // The lock stays until the end: what is handed in now should stand
        // before what the same person writes right after.
        let mut house = self.house.lock().await;
        let saved = house.consent(&user, &self.service);
        let reply = match saved {
            Ok(()) => {
                self.say("consent stored");
                "✓"
            }
            Err(why) => {
                self.say(why);
                "⚠"
            }
        };
        let edit = EditInteractionResponse::new().content(reply);
        if let Err(why) = click.edit_response(http, edit).await {
            self.say(format_args!("cannot confirm the consent: {why}"));
        }

        // What this person wrote before the click arrived untranslated. Now
        // that they have consented, it is handed in translated: otherwise they
        // think they said something, and nobody could read it.
        let today = today();
        let held = house.held_back(&self.model, &self.terms(&today), &user).await;
        if held.is_empty() {
            return;
        }
        // Only the number, no text.
        self.say(format_args!("handing in {} delivery(ies) written before consent", held.len()));
        let name = click
            .member
            .as_ref()
            .and_then(|m| m.nick.clone())
            .or_else(|| click.user.global_name.clone())
            .unwrap_or_else(|| click.user.name.clone());
        let writer = Writer {
            door: Door::Discord,
            name,
            face: Some(click.user.face()),
            attachments: String::new(),
        };
        self.deliver(http, &held, &writer).await;
        if let Err(why) = house.save() {
            self.say(why);
        }
    }

    /// Posts deliveries, each at the door of its table: those for channels of
    /// this door here; the others it hands to the door where their table
    /// stands, and waits for that. Returns whether everything arrived.
    async fn deliver(&self, http: &Http, deliveries: &[Delivery], writer: &Writer) -> bool {
        let (mine, others) = by_door(&self.config, Door::Discord, deliveries);
        let mut delivered = self.post_all(http, &mine, writer).await;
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

    /// Posts deliveries in channels of this door: what a person wrote, under
    /// their name and picture; what the AI says, under the name the host gave
    /// it. Returns whether everything arrived.
    ///
    /// Whoever wrote at another door appears with that door after the name, for
    /// example "Robin (Matrix)", and without a picture of their own if that
    /// door provides none that Discord can fetch (decided by Nemesus on 23
    /// November 2026).
    async fn post_all(&self, http: &Http, deliveries: &[Delivery], writer: &Writer) -> bool {
        let assistant = hook_name(self.config.ai_name().unwrap_or(WEBHOOK_NAME));
        let shown = match writer.door {
            Door::Discord => hook_name(&writer.name),
            other => hook_name_from(&writer.name, other),
        };
        let mut hooks = self.hooks.lock().await;
        let mut delivered = true;
        for delivery in deliveries {
            // The grey line is in the language of the table where it appears,
            // not in that of the table where it was written.
            let rendered = render_in(delivery, self.config.tongue_at(&delivery.channel));
            let (name, avatar, body) = match delivery.from {
                Sender::Writer => {
                    (shown.as_str(), writer.face.as_deref(), rendered + &writer.attachments)
                }
                Sender::Assistant => (assistant.as_str(), None, rendered),
            };
            let posted = post(http, &mut hooks, &delivery.channel, name, avatar, &body).await;
            if let Err(why) = posted {
                delivered = false;
                self.say(format_args!("cannot deliver to channel {}: {why}", delivery.channel));
            }
        }
        delivered
    }

    /// Someone has pressed a button on the notice about the empty budget.
    async fn budget_clicked(&self, http: &Http, click: &ComponentInteraction, choice: Budget) {
        // Only the host's click counts: it is their key and their money.
        if self.config.host_at(Door::Discord) != Some(click.user.id.to_string().as_str()) {
            let response = CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new().content(NOT_THE_HOST).ephemeral(true),
            );
            if let Err(why) = click.create_response(http, response).await {
                self.say(format_args!("cannot answer a click on the budget notice: {why}"));
            }
            return;
        }

        // Discord wants an answer within three seconds. The lock can be taken
        // for longer while a message is being translated. So acknowledge first,
        // then calculate, then replace the notice.
        if let Err(why) = click.defer(http).await {
            self.say(format_args!("cannot acknowledge the host's click: {why}"));
        }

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

        // The answer replaces the notice and takes the buttons away, so that no
        // old button is left standing.
        let edit = EditInteractionResponse::new().content(text).components(Vec::new());
        if let Err(why) = click.edit_response(http, edit).await {
            self.say(format_args!("cannot answer the host: {why}"));
        }
    }

    /// Tells the host, and only the host, that today's budget is used up, and
    /// asks whether they want to raise by the same amount: as a direct message
    /// with two buttons.
    ///
    /// The buttons carry the name of the profile, and the notice names it: if
    /// several profiles are running, the host must know which one is empty, and
    /// the fish which one it is to raise.
    async fn notify_host(&self, http: &Http, notice: &HostNotice) -> Result<(), String> {
        let id = self.config.host_at(Door::Discord).map(str::parse::<u64>);
        let Some(Ok(id)) = id else {
            return Err("the host has no Discord id in this profile".to_owned());
        };
        let name = self.name.as_deref();
        let content = match name {
            // `-# ` is a small grey line in Discord.
            Some(name) => format!("{}\n-# Profile: {name}", notice.text),
            None => notice.text.clone(),
        };
        let message = CreateMessage::new()
            .content(content)
            .button(
                CreateButton::new(budget_id(Budget::Raise, name))
                    .label(notice.raise_label.as_str())
                    .style(ButtonStyle::Success),
            )
            .button(
                CreateButton::new(budget_id(Budget::Keep, name))
                    .label(notice.keep_label)
                    .style(ButtonStyle::Secondary),
            );
        let sent = match UserId::new(id).create_dm_channel(http).await {
            Ok(dm) => dm.id.send_message(http, message).await.map(|_| ()),
            Err(why) => Err(why),
        };
        sent.map_err(|why| why.to_string())
    }

    /// A message from a channel of this profile: distribute it to all other
    /// seats of the room. `me` is the user ID of the bot.
    async fn handle(&self, http: &Http, msg: &Message, me: u64) {
        // What the fish itself has posted must not come in again. Checked here
        // too, because catching up bypasses `message`.
        if msg.author.bot || msg.webhook_id.is_some() {
            return;
        }
        let channel = msg.channel_id.to_string();

        let mut house = self.house.lock().await;

        let author = msg.author.id.to_string();
        // The real mention of the bot at the beginning counts like its call
        // name. The household gets the call name for it instead of the Discord
        // code; so neither the AI nor the other seats see the code. Without a
        // call name the function is off, and the message stays as it is.
        let called =
            self.config.ai_name().and_then(|name| mention_as_call(&msg.content, me, name));
        let arrived = Arrived {
            channel: &channel,
            author: &author,
            text: called.as_deref().unwrap_or(&msg.content),
            // Discord counts messages with a number that grows.
            mark: msg.id.get(),
        };
        let today = today();
        // Nothing to do, for example because catching up and the live report
        // overlap.
        let Some(steps) = house.message(&self.model, &self.terms(&today), &arrived).await else {
            return;
        };

        // What a person wrote appears under their name and picture. What the AI
        // says appears under the name the host gave it.
        let writer = Writer {
            door: Door::Discord,
            name: display_name(msg),
            face: Some(msg.author.face()),
            attachments: msg.attachments.iter().map(|a| format!("\n{}", a.url)).collect(),
        };
        let delivered = self.deliver(http, &steps.deliveries, &writer).await;
        // If something did not arrive, the writer should see it on their
        // message.
        if !delivered {
            let _ = msg.react(http, '⚠').await;
        }

        // The request for consent goes to the writer's table.
        if let Some(text) = &steps.ask_consent {
            self.ask_consent(http, msg.channel_id, text).await;
        }

        // If the budget is empty, the host learns of it, at the door where they
        // read.
        if let Some(notice) = &steps.tell_host {
            let door = self.config.host_door();
            let told = match &self.lines {
                Some(lines) if door != Door::Discord => {
                    lines.hand(door, self.name.as_deref(), Errand::TellHost(notice.clone())).await
                }
                _ => self.notify_host(http, notice).await,
            };
            if let Err(why) = told {
                self.say(format_args!("cannot tell the host that the budget is used up: {why}"));
            }
        }

        // Only now, after posting: if the fish crashes before, the message
        // counts as not read, and the next start catches up on it.
        if let Err(why) = house.save() {
            self.say(why);
        }
    }

    /// Checks whether the bot sees every channel of this profile, and says
    /// where not and what is to be done then.
    ///
    /// From the first real run of a mixed room on 23 November 2026: the profile
    /// had the ID of the server instead of the channel, and before that the bot
    /// was not on the server. Both looked the same. From Discord, silently,
    /// nothing arrived, and what was to go there failed only at the first
    /// sentence with "cannot list webhooks ...: Unknown Channel". The Matrix
    /// door says at the start in which room the fish is missing; this one now
    /// does so too.
    ///
    /// The profile runs on all the same: a channel can be added later, and the
    /// other tables should not wait for it.
    async fn look_at_channels(&self, http: &Http) {
        for seat in self.config.rooms.iter().flat_map(|room| room.seats.iter()) {
            if self.config.door_of(&seat.channel) != Some(Door::Discord) {
                continue;
            }
            if let Err(why) = look_at(http, &seat.channel).await {
                self.say(format_args!("cannot see channel {}: {why}", seat.channel));
            }
        }
    }

    /// Tells invited people at their table that this fish now serves them: once
    /// per person, remembered in the state file.
    ///
    /// Nemesus on 20 November 2026 (translated from German): "There should also
    /// be the function 'Invite'. And then a tick for who is invited. That could
    /// then be announced by system message."
    async fn tell_the_invited(&self, http: &Http) {
        let mut house = self.house.lock().await;
        // Taken out of the run in the meantime: the new state does that.
        if self.retired.load(Ordering::Relaxed) {
            return;
        }
        // Nothing due and nobody to forget: the file stays as it is.
        let Some(pending) = house.invitations(&self.config) else { return };

        let mut reached = Vec::new();
        for invite in &pending.due {
            // Whoever's table stands at another door is told by the other door.
            // Here they are not remembered.
            if self.config.door_of(&invite.channel) != Some(Door::Discord) {
                continue;
            }
            let Ok(id) = invite.channel.parse::<u64>() else { continue };
            let channel = ChannelId::new(id);
            let host = self.host_name(http, channel).await;
            let text = invitation(self.config.tongue_at(&invite.channel), host.as_deref());
            // As the bot itself, not under someone else's name: it is its
            // announcement. The host's display name is freely chosen and must
            // not ping anyone.
            let message =
                CreateMessage::new().content(text).allowed_mentions(CreateAllowedMentions::new());
            match channel.send_message(http, message).await {
                Ok(_) => {
                    reached.push(invite.person.clone());
                    self.say(format_args!("invitation announced in channel {}", invite.channel));
                }
                // Not remembered: the next start tries again.
                Err(why) => self.say(format_args!(
                    "cannot announce the invitation in channel {}: {why}",
                    invite.channel
                )),
            }
        }

        if let Err(why) = house.invitations_told(pending, &reached) {
            self.say(why);
        }
    }

    /// The name under which the host appears on the server of this channel, as
    /// far as Discord provides it. Otherwise their general display name,
    /// otherwise nothing: then the announcement names nobody.
    async fn host_name(&self, http: &Http, channel: ChannelId) -> Option<String> {
        // Without an ID of the host at this door the announcement names nobody.
        let host = UserId::new(self.config.host_at(Door::Discord)?.parse::<u64>().ok()?);
        if let Ok(Channel::Guild(place)) = channel.to_channel(http).await
            && let Ok(member) = place.guild_id.member(http, host).await
        {
            return Some(member.display_name().to_owned());
        }
        let user = host.to_user(http).await.ok()?;
        Some(user.global_name.unwrap_or(user.name))
    }

    /// Posts the request for consent, with a button. The wording comes from the
    /// household, in the language of the table.
    async fn ask_consent(&self, http: &Http, channel_id: ChannelId, text: &str) {
        // "OK" instead of a sentence: a sentence like "I agree" has a gender in
        // some languages, and the fish does not know who presses.
        let message = CreateMessage::new()
            .content(text)
            .button(CreateButton::new(CONSENT).label("OK").style(ButtonStyle::Success));
        if let Err(why) = channel_id.send_message(http, message).await {
            self.say(format_args!("cannot ask for consent in channel {channel_id}: {why}"));
        }
    }

    /// Catches up on what was written while the fish was not serving this
    /// profile. With two mirrored channels nothing would otherwise arrive at
    /// the other one.
    async fn catch_up(&self, http: &Http, me: u64) {
        let marks: Vec<(String, u64)> = {
            let house = self.house.lock().await;
            self.config
                .rooms
                .iter()
                .flat_map(|r| r.seats.iter())
                // Only the channels of this door; the rooms of another one,
                // that door catches up on.
                .filter(|s| self.config.door_of(&s.channel) == Some(Door::Discord))
                .filter_map(|s| house.seen(&s.channel).map(|id| (s.channel.clone(), id)))
                .collect()
        };

        let mut missed: Vec<Message> = Vec::new();
        for (channel, mut after) in marks {
            let Ok(id) = channel.parse::<u64>() else { continue };
            loop {
                let page = ChannelId::new(id)
                    .messages(http, GetMessages::new().after(MessageId::new(after)).limit(100))
                    .await;
                match page {
                    Ok(page) if page.is_empty() => break,
                    Ok(page) => {
                        let full = page.len() == 100;
                        after = page.iter().map(|m| m.id.get()).max().unwrap_or(after);
                        missed.extend(page);
                        if !full {
                            break;
                        }
                    }
                    Err(why) => {
                        self.say(format_args!("cannot catch up on channel {channel}: {why}"));
                        break;
                    }
                }
            }
        }

        // Across all channels in the order in which they were written.
        missed.sort_by_key(|m| m.id);
        // Only messages from people are counted. The fish's own mirrored
        // messages are in the history too, but are skipped; until 19 November
        // 2026 the report counted them as well and was misleading because of
        // it.
        let from_people =
            missed.iter().filter(|m| !m.author.bot && m.webhook_id.is_none()).count();
        if from_people > 0 {
            self.say(format_args!("catching up on {from_people} missed message(s)"));
        }
        for msg in &missed {
            // Taken out of the run in the meantime: the new state catches up,
            // from the reading mark on that this one has saved.
            if self.retired.load(Ordering::Relaxed) {
                break;
            }
            self.handle(http, msg, me).await;
        }
    }
}

/// Says at the tables of these profiles that the fish is switched on or off:
/// one line per table, in the language of the table, with the same words as in
/// a Matrix room.
///
/// Nemesus on 24 November 2026, after the first real run under Linux: he had
/// stopped the fish and expected at his table the line that until then existed
/// only in Matrix. In his words (translated): "Please retrofit it so that the
/// line comes in Discord too". Until then the rule was: at Discord a bot turns
/// grey, that is enough. But the dot on the bot only says whether the whole
/// fish is running, not whether it serves this table: with `--profile` the bot
/// is green even where the fish does not serve.
///
/// The same rules as at the Matrix door:
/// - "on" once per run of a profile, as soon as the connection is up; "off"
///   only where "on" was said.
/// - Only at the tables of this door, and only where this fish writes: at the
///   table of another fish it says nothing.
/// - A profile that is only reloaded says nothing.
/// - As the bot itself, in the small grey print of Discord (`-# `), and without
///   pinging anyone.
///
/// Named limits: if the fish ends without being stopped (the PC goes off, the
/// network is gone), nothing is written. On switching off it has
/// [`LEAVE_WITHIN`]; what has not arrived by then stays unsaid and is in the
/// program output. What is still written within this time limit it still
/// translates, even if the line is already there. If the bot does not see a
/// channel, the line fails there like everything else, and the fish runs on.
/// The tests use a simulated Discord; the lines were also seen at the real
/// Discord on 24 November 2026 (see GUIDE.md).
async fn announce<M>(http: &Arc<Http>, profiles: &[Arc<Served<M>>], on: bool)
where
    M: Model + Send + Sync + 'static,
{
    let word = if on { "on" } else { "off" };
    // All channels at once: on switching off there is little time.
    let mut posts = tokio::task::JoinSet::new();
    for served in profiles {
        let due = if on {
            // A profile that has been taken out of the run in the meantime says
            // nothing any more; otherwise once per run.
            !served.retired.load(Ordering::Relaxed)
                && !served.said_on.swap(true, Ordering::SeqCst)
        } else {
            // Whoever never said that they are there does not say that they are
            // leaving.
            served.said_on.swap(false, Ordering::SeqCst)
        };
        if !due {
            continue;
        }
        for seat in served.config.rooms.iter().flat_map(|room| room.seats.iter()) {
            if served.config.door_of(&seat.channel) != Some(Door::Discord)
                || !served.config.serves(&seat.channel)
            {
                continue;
            }
            // What is not an ID, `look_at_channels` has already said.
            let Some(id) = seat.channel.parse::<u64>().ok().filter(|id| *id > 0) else { continue };
            let text = format!("-# {}", switched(served.config.tongue_at(&seat.channel), on));
            let label = label_of(served.name.as_deref());
            let channel = seat.channel.clone();
            let http = http.clone();
            posts.spawn(async move {
                let message =
                    CreateMessage::new().content(text).allowed_mentions(CreateAllowedMentions::new());
                let sent = ChannelId::new(id).send_message(http.as_ref(), message).await;
                (label, channel, sent.err().map(|why| why.to_string()))
            });
        }
    }
    let all = async {
        while let Some(done) = posts.join_next().await {
            if let Ok((label, channel, Some(why))) = done {
                eprintln!(
                    "rusty-fish: {label}cannot say in channel {channel} that the fish is \
                     switched {word}: {why}"
                );
            }
        }
    };
    let limit = if on { Duration::from_secs(60) } else { LEAVE_WITHIN };
    if tokio::time::timeout(limit, all).await.is_err() {
        eprintln!("rusty-fish: not every channel was told in time that the fish is switched {word}");
    }
}

/// The name under which someone appears on this server.
fn display_name(msg: &Message) -> String {
    msg.member
        .as_ref()
        .and_then(|m| m.nick.clone())
        .or_else(|| msg.author.global_name.clone())
        .unwrap_or_else(|| msg.author.name.clone())
}

/// Posts a text under someone else's name in a channel. Without a picture the
/// default picture of the webhook is used.
async fn post(
    http: &Http,
    hooks: &mut HashMap<ChannelId, Webhook>,
    channel: &str,
    name: &str,
    avatar: Option<&str>,
    body: &str,
) -> Result<(), String> {
    let id = channel.parse::<u64>().map_err(|_| "not a channel id".to_owned())?;
    let channel_id = ChannelId::new(id);
    if !hooks.contains_key(&channel_id) {
        hooks.insert(channel_id, find_or_create_hook(http, channel_id).await?);
    }
    for part in chunks(body, MESSAGE_LIMIT) {
        let mut message = ExecuteWebhook::new()
            .content(part)
            .username(name)
            // A mirrored message must not ping anyone a second time.
            .allowed_mentions(CreateAllowedMentions::new());
        if let Some(url) = avatar {
            message = message.avatar_url(url);
        }
        if let Err(why) = hooks[&channel_id].execute(http, false, message).await {
            // Perhaps the webhook was deleted. Search anew next time.
            hooks.remove(&channel_id);
            return Err(why.to_string());
        }
    }
    Ok(())
}

/// Does the bot see this channel? If not, the message says what the cause is
/// and what is to be done.
pub async fn look_at(http: &Http, channel: &str) -> Result<(), String> {
    let id = channel.parse::<u64>().ok().filter(|id| *id > 0);
    let Some(id) = id else { return Err("this is not a channel id".to_owned()) };
    match ChannelId::new(id).to_channel(http).await {
        // A direct message has no webhooks; there the fish cannot write under
        // someone else's name.
        Ok(Channel::Private(_)) => Err(
            "this is a direct message, not a channel on a server; the fish needs a text channel"
                .to_owned(),
        ),
        Ok(_) => Ok(()),
        Err(why) => Err(why_not(&why)),
    }
}

/// The errors of Discord that are due to a wrong entry in the profile or to
/// missing access, in words that say what is to be done. Every other error
/// stays as Discord names it.
fn why_not(error: &serenity::Error) -> String {
    const UNKNOWN_CHANNEL: isize = 10003;
    const MISSING_ACCESS: isize = 50001;
    let code = match error {
        serenity::Error::Http(HttpError::UnsuccessfulRequest(response)) => response.error.code,
        _ => 0,
    };
    match code {
        UNKNOWN_CHANNEL => "Discord knows no channel with this id that the bot can see. Put the \
                            id of the channel there (right-click the channel, Copy Channel ID), \
                            not the id of the server, and bring the bot onto that server (the \
                            link is in the Discord window)"
            .to_owned(),
        MISSING_ACCESS => "the bot may not see this channel. Add the bot to the channel if it \
                           is private, or bring it onto that server (the link is in the Discord \
                           window)"
            .to_owned(),
        _ => error.to_string(),
    }
}

async fn find_or_create_hook(http: &Http, channel: ChannelId) -> Result<Webhook, String> {
    let existing = channel.webhooks(http).await.map_err(|e| match why_not(&e) {
        // Discord gives only its own name for the error: then the permission is
        // most likely what is missing.
        plain if plain == e.to_string() => {
            format!("cannot list webhooks (is the permission Manage Webhooks granted?): {e}")
        }
        clear => clear,
    })?;
    let ours = existing
        .into_iter()
        .find(|h| h.token.is_some() && h.name.as_deref() == Some(WEBHOOK_NAME));
    match ours {
        Some(hook) => Ok(hook),
        None => channel
            .create_webhook(http, CreateWebhook::new(WEBHOOK_NAME))
            .await
            .map_err(|e| format!("cannot create a webhook: {e}")),
    }
}
