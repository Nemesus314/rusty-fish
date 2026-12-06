//! The whole door against a simulated Discord in the same process: no network
//! to the outside, no account, no real AI.
//!
//! Simulated are the two sides through which a bot talks to Discord: the API (a
//! server that accepts requests and remembers them) and the connection through
//! which Discord reports what happens (a WebSocket through which the test hands
//! in messages and clicks). What is tested is the interplay that otherwise
//! shows only on a real server.
//!
//! Since 23 November 2026, with the mixed room. The Matrix door is not part of
//! this: in its place the test stands at the other end of the line, just as in
//! `rusty-fish-matrix/tests/mixed.rs` the other way round.
//!
//! What the fake cannot do: it does not check whether Discord would accept a
//! request (permissions, lengths, forbidden names), and it does not throttle.

use futures_util::{SinkExt, StreamExt};
use rusty_fish_core::{Model, ModelError, Prompt, Reply};
use rusty_fish_discord::buttons::CONSENT;
use rusty_fish_discord::door::{Command, Profile, look_at, run_with};
use rusty_fish_house::between::{Errand, Lines, Shared, Writer, no_line};
use rusty_fish_house::config::{Config, Door};
use rusty_fish_house::household::{Arrived, HostNotice, Household, Terms};
use rusty_fish_house::texts::switched;
use rusty_fish_room::tongue::Tongue;
use rusty_fish_room::{Mark, Reason};
use serde_json::{Value, json};
use serenity::all::HttpBuilder;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::Message as Frame;
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A conversation at two doors: the host reads German in a Discord channel,
/// their guest English in a Matrix room.
const MIXED: &str = r#"
model = "some-model"
host = "nemo"
ai_name = "Fish"

[[room]]

  [[room.seat]]
  discord = "111"
  lang = "German"
  owner = "nemo"

  [[room.seat]]
  matrix = "!english:localhost"
  lang = "English"
  owner = "robin"

[[person]]
name = "nemo"
discord = "100"

[[person]]
name = "robin"
matrix = "@robin:localhost"
invited = true
"#;

/// A conversation at Discord only, as from the beginning.
const PLAIN: &str = r#"
model = "some-model"
host = "100"

[[room]]

  [[room.seat]]
  channel = "111"
  lang = "German"

  [[room.seat]]
  channel = "222"
  lang = "English"
"#;

/// Two profiles side by side need channels of their own. Here the host reads
/// Russian, and the second table belongs to someone who brings their own fish:
/// this fish does not write there.
const OTHERS: &str = r#"
model = "some-model"
host = "nemo"

[[room]]

  [[room.seat]]
  discord = "333"
  lang = "Russian"
  owner = "nemo"

  [[room.seat]]
  discord = "444"
  lang = "English"
  owner = "kim"

[[person]]
name = "nemo"
discord = "100"

[[person]]
name = "kim"
discord = "200"
"#;

/// Is this a line for switching on or off? Then in which language, and which of
/// the two.
fn switch_line(body: &Value) -> Option<(Tongue, bool)> {
    // The small grey print of Discord.
    let said = body["content"].as_str()?.strip_prefix("-# ")?;
    [Tongue::German, Tongue::English, Tongue::Russian]
        .into_iter()
        .flat_map(|tongue| [(tongue, true), (tongue, false)])
        .find(|(tongue, on)| said == switched(*tongue, *on))
}

/// Fake of an AI: answers at once, always the same, and keeps count.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<Prompt>>>);

impl Model for Fake {
    async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
        self.0.lock().unwrap().push(prompt.clone());
        Ok(Reply { text: "TRANSLATED".to_owned(), tokens: Some(10) })
    }
}

fn folder(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("rusty-fish-discord-door-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn user(id: &str, name: &str, shown: &str) -> Value {
    json!({ "id": id, "username": name, "discriminator": "0", "global_name": shown, "avatar": null })
}

/// A message as Discord reports it.
fn message(id: u64, channel: &str, author: Value, content: &str) -> Value {
    json!({
        "id": id.to_string(), "channel_id": channel, "author": author, "content": content,
        "timestamp": "2026-11-23T10:00:00+00:00", "edited_timestamp": null, "tts": false,
        "mention_everyone": false, "mentions": [], "mention_roles": [], "attachments": [],
        "embeds": [], "pinned": false, "type": 0,
    })
}

/// The simulated Discord.
struct Discord {
    rest: MockServer,
    /// What Discord reports to the door: kind of event and content.
    events: UnboundedSender<(String, Value)>,
    /// Is set as soon as the bot has signed in over the connection.
    identified: Arc<tokio::sync::Notify>,
}

impl Discord {
    async fn start() -> Discord {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gateway = format!("ws://{}", listener.local_addr().unwrap());
        let (events, to_send) = unbounded_channel::<(String, Value)>();
        let identified = Arc::new(tokio::sync::Notify::new());
        tokio::spawn(serve_gateway(listener, to_send, gateway.clone(), identified.clone()));

        let rest = MockServer::start().await;
        let bot = user("999", "fish", "Fish");
        let from_the_fish = message(5000, "111", bot.clone(), "");
        let answers = [
            ("GET", r"^/api/v10/gateway$", 200, json!({ "url": gateway })),
            // Every channel the door asks about is a text channel on a server
            // the bot sees. A test that needs it otherwise puts its answer
            // before this one.
            (
                "GET",
                r"^/api/v10/channels/\d+$",
                200,
                json!({ "id": "111", "type": 0, "guild_id": "1", "name": "table" }),
            ),
            // The fish's webhook is already there.
            (
                "GET",
                r"^/api/v10/channels/\d+/webhooks$",
                200,
                json!([{ "id": "900", "type": 1, "guild_id": "1", "channel_id": "111",
                         "name": "Rusty Fish", "avatar": null, "token": "hook-token",
                         "application_id": null }]),
            ),
            ("POST", r"^/api/v10/webhooks/900/hook-token$", 204, Value::Null),
            ("POST", r"^/api/v10/channels/\d+/messages$", 200, from_the_fish.clone()),
            ("POST", r"^/api/v10/interactions/\d+/[^/]+/callback$", 204, Value::Null),
            ("PATCH", r"^/api/v10/webhooks/\d+/[^/]+/messages/@original$", 200, from_the_fish),
            (
                "POST",
                r"^/api/v10/users/@me/channels$",
                200,
                json!({ "id": "777", "type": 1, "last_message_id": null,
                        "recipients": [user("100", "nemo", "Nemo")] }),
            ),
        ];
        for (verb, route, status, body) in answers {
            let answer = match body {
                Value::Null => ResponseTemplate::new(status),
                body => ResponseTemplate::new(status).set_body_json(body),
            };
            Mock::given(method(verb)).and(path_regex(route)).respond_with(answer).mount(&rest).await;
        }
        // Nothing else exists here; the door should not need it.
        Mock::given(path("/never")).respond_with(ResponseTemplate::new(404)).mount(&rest).await;
        Discord { rest, events, identified }
    }

    /// The door's access to this API.
    fn http(&self) -> serenity::all::Http {
        HttpBuilder::new("not-a-real-token")
            .proxy(self.rest.uri())
            .ratelimiter_disabled(true)
            .build()
    }

    /// Discord reports something to the door.
    fn tell(&self, kind: &str, data: Value) {
        self.events.send((kind.to_owned(), data)).unwrap();
    }

    /// What the door asked Discord about, without posting anything.
    async fn asked(&self) -> Vec<String> {
        self.rest
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .filter(|request| request.method.as_str() == "GET")
            .map(|request| request.url.path().to_owned())
            .collect()
    }

    /// Discord answers the question about this channel with an error.
    async fn refuses_channel(&self, channel: &str, status: u16, code: i64, message: &str) {
        Mock::given(method("GET"))
            .and(path(format!("/api/v10/channels/{channel}")))
            .respond_with(
                ResponseTemplate::new(status)
                    .set_body_json(json!({ "message": message, "code": code })),
            )
            .with_priority(1)
            .mount(&self.rest)
            .await;
    }

    /// What the door posted at Discord: verb, path, content. Without the
    /// questions about the connection and about webhooks, and since 24 November
    /// 2026 without the lines for switching on and off: those are in
    /// [`Self::lines`] and have their own tests.
    async fn sent(&self) -> Vec<(String, String, Value)> {
        let mut out = Vec::new();
        for request in self.rest.received_requests().await.unwrap_or_default() {
            let verb = request.method.as_str().to_owned();
            if verb == "GET" {
                continue;
            }
            let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            if switch_line(&body).is_some() {
                continue;
            }
            out.push((verb, request.url.path().to_owned(), body));
        }
        out
    }

    /// The lines for switching on and off, in the order in which they arrived:
    /// channel, language, on or off. Only what the bot itself posts in a
    /// channel, not what comes through a webhook under someone else's name.
    async fn lines(&self) -> Vec<(String, Tongue, bool)> {
        let mut out = Vec::new();
        for request in self.rest.received_requests().await.unwrap_or_default() {
            let path = request.url.path();
            let channel = path
                .strip_prefix("/api/v10/channels/")
                .and_then(|rest| rest.strip_suffix("/messages"));
            let (Some(channel), "POST") = (channel, request.method.as_str()) else { continue };
            let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            if let Some((tongue, on)) = switch_line(&body) {
                // The line pings nobody.
                assert_eq!(body["allowed_mentions"]["parse"], json!([]), "got {body}");
                out.push((channel.to_owned(), tongue, on));
            }
        }
        out
    }

    async fn lines_at_least(&self, count: usize) -> Vec<(String, Tongue, bool)> {
        for _ in 0..300 {
            let all = self.lines().await;
            if all.len() >= count {
                return all;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the door said {:?}, expected {count} lines", self.lines().await);
    }

    async fn sent_at_least(&self, count: usize) -> Vec<(String, String, Value)> {
        for _ in 0..300 {
            let all = self.sent().await;
            if all.len() >= count {
                return all;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let asked: Vec<String> = self
            .rest
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|request| format!("{} {}", request.method, request.url.path()))
            .collect();
        panic!("the door sent {:?}, expected {count}; it asked: {asked:#?}", self.sent().await);
    }
}

/// The connection: greets the bot, accepts its sign-in, answers its heartbeat
/// and reports what the test hands in.
async fn serve_gateway(
    listener: TcpListener,
    mut to_send: UnboundedReceiver<(String, Value)>,
    gateway: String,
    identified: Arc<tokio::sync::Notify>,
) {
    // One connection is enough; if the bot rebuilds it, the loop accepts it.
    while let Ok((stream, _)) = listener.accept().await {
        let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else { continue };
        let hello = json!({ "op": 10, "d": { "heartbeat_interval": 45000 } });
        if socket.send(Frame::Text(hello.to_string())).await.is_err() {
            continue;
        }
        let mut sequence = 0u64;
        loop {
            tokio::select! {
                frame = socket.next() => {
                    let Some(Ok(frame)) = frame else { break };
                    let Frame::Text(text) = frame else { continue };
                    let Ok(said) = serde_json::from_str::<Value>(&text) else { continue };
                    match said["op"].as_u64() {
                        // The sign-in: Discord answers with "ready".
                        Some(2) => {
                            sequence += 1;
                            let ready = json!({ "op": 0, "t": "READY", "s": sequence, "d": {
                                "v": 10, "user": { "id": "999", "username": "fish",
                                    "discriminator": "0", "global_name": null, "avatar": null,
                                    "bot": true },
                                "guilds": [], "session_id": "session",
                                "resume_gateway_url": gateway, "shard": [0, 1],
                                "application": { "id": "999", "flags": 0 },
                            }});
                            if socket.send(Frame::Text(ready.to_string())).await.is_err() {
                                break;
                            }
                            identified.notify_one();
                        }
                        // The heartbeat is acknowledged.
                        Some(1) => {
                            let ack = json!({ "op": 11 });
                            if socket.send(Frame::Text(ack.to_string())).await.is_err() {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                event = to_send.recv() => {
                    let Some((kind, data)) = event else { return };
                    sequence += 1;
                    let event = json!({ "op": 0, "t": kind, "s": sequence, "d": data });
                    if socket.send(Frame::Text(event.to_string())).await.is_err() {
                        break;
                    }
                }
            }
        }
    }
}

/// Waits until this many errands have arrived at the Matrix end of the line.
async fn handed_at_least(
    seen: &Arc<Mutex<Vec<(Option<String>, Errand)>>>,
    count: usize,
) -> Vec<(Option<String>, Errand)> {
    for _ in 0..300 {
        let all = seen.lock().unwrap().clone();
        if all.len() >= count {
            return all;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the Matrix end of the line got {:?}, expected {count}", seen.lock().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_at_discord_alone_takes_its_course_as_before() {
    let discord = Discord::start().await;
    let dir = folder("plain");
    let fake = Fake::default();
    let profile = Profile {
        name: Some("plain".to_owned()),
        config: Config::parse(PLAIN).unwrap(),
        state_path: dir.join("plain.state.json"),
        model: fake.clone(),
        service: "ai.example".to_owned(),
        shared: None,
    };
    let (to_door, commands) = unbounded_channel();
    let http = discord.http();
    let door = tokio::spawn(async move {
        run_with(http, vec![profile], false, commands, no_line(), Box::new(|_| {})).await
    });
    tokio::time::timeout(Duration::from_secs(10), discord.identified.notified())
        .await
        .expect("the bot identifies itself");

    // On connecting the door checks whether the bot sees its channels.
    for _ in 0..100 {
        if discord.asked().await.iter().filter(|path| path.contains("/channels/")).count() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let asked = discord.asked().await;
    assert!(asked.contains(&"/api/v10/channels/111".to_owned()), "got {asked:?}");
    assert!(asked.contains(&"/api/v10/channels/222".to_owned()), "got {asked:?}");

    // The host writes: at the other table the translation appears under their
    // name and with their picture.
    discord.tell("MESSAGE_CREATE", message(6001, "111", user("100", "nemo", "Nemo"), "Guten Morgen"));
    let all = discord.sent_at_least(1).await;
    assert_eq!(all.len(), 1, "got {all:?}");
    let (verb, path, body) = &all[0];
    assert_eq!((verb.as_str(), path.as_str()), ("POST", "/api/v10/webhooks/900/hook-token"));
    assert_eq!(body["content"], "TRANSLATED");
    assert_eq!(body["username"], "Nemo");
    assert!(body["avatar_url"].as_str().is_some_and(|url| url.starts_with("https://")), "got {body}");
    assert_eq!(fake.0.lock().unwrap().len(), 1);

    // A guest is asked for consent, with a button, at their table.
    discord.tell("MESSAGE_CREATE", message(6002, "222", user("555", "guest", "Guest"), "Hello"));
    let all = discord.sent_at_least(3).await;
    assert_eq!(all[1].1, "/api/v10/webhooks/900/hook-token");
    assert!(all[1].2["content"].as_str().unwrap().starts_with("Hello\n-# nicht übersetzt"));
    assert_eq!(all[2].1, "/api/v10/channels/222/messages");
    assert!(all[2].2["content"].as_str().unwrap().contains("In this channel"), "got {:?}", all[2]);
    assert_eq!(all[2].2["components"][0]["components"][0]["custom_id"], CONSENT);

    to_door.send(Command::StopAll).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), door).await;
    assert_eq!(ended.expect("the door stops when told").unwrap(), Ok(()));
    let state = std::fs::read_to_string(dir.join("plain.state.json")).unwrap();
    assert!(state.contains("6002"), "the reading mark is the id of the message: {state}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_discord_door_shares_a_household_and_hands_over_what_belongs_to_matrix() {
    let discord = Discord::start().await;
    let dir = folder("mixed");

    // --- what the program sets up for a profile at two doors --------------------
    let config = Config::parse(MIXED).unwrap();
    let state_path = dir.join("tea.state.json");
    let lines = Lines::new();
    let to_discord = lines.open(Door::Discord);
    let mut at_matrix = lines.open(Door::Matrix);
    let house = Arc::new(tokio::sync::Mutex::new(Household::open(&config, &state_path).unwrap()));
    let shared = Shared { house: house.clone(), lines: lines.clone() };

    // The Matrix end of the line: remembers what arrives, and says it has been
    // posted.
    let seen: Arc<Mutex<Vec<(Option<String>, Errand)>>> = Arc::default();
    tokio::spawn({
        let seen = seen.clone();
        async move {
            while let Some(handed) = at_matrix.recv().await {
                seen.lock().unwrap().push((handed.profile.clone(), handed.errand.clone()));
                let _ = handed.done.send(Ok(()));
            }
        }
    });

    let fake = Fake::default();
    let profile = Profile {
        name: Some("tea".to_owned()),
        config: config.clone(),
        state_path: state_path.clone(),
        model: fake.clone(),
        service: "ai.example".to_owned(),
        shared: Some(shared),
    };
    let (to_door, commands) = unbounded_channel();
    let http = discord.http();
    let door = tokio::spawn(async move {
        run_with(http, vec![profile], false, commands, to_discord, Box::new(|_| {})).await
    });
    tokio::time::timeout(Duration::from_secs(10), discord.identified.notified())
        .await
        .expect("the bot identifies itself");

    // --- Discord to Matrix ---------------------------------------------------------
    // The host writes in the channel. In the channel itself nothing appears;
    // for the Matrix room the delivery arrives at the other end of the line.
    discord.tell("MESSAGE_CREATE", message(6001, "111", user("100", "nemo", "Nemo"), "Guten Morgen"));
    let handed = handed_at_least(&seen, 1).await;
    let (profile, errand) = &handed[0];
    assert_eq!(profile.as_deref(), Some("tea"));
    let Errand::Deliver { deliveries, writer } = errand else { panic!("got {errand:?}") };
    assert_eq!(deliveries.len(), 1);
    assert_eq!(deliveries[0].channel, "!english:localhost");
    assert_eq!(deliveries[0].text, "TRANSLATED");
    assert_eq!(deliveries[0].mark, Mark::Translated);
    assert_eq!((writer.door, writer.name.as_str()), (Door::Discord, "Nemo"));
    assert!(writer.face.is_some(), "Discord gives a picture anyone can fetch");
    assert!(discord.sent().await.is_empty(), "nothing is posted at Discord: {:?}", discord.sent().await);

    // --- Matrix to Discord ---------------------------------------------------------
    // The guest writes in the Matrix room before they have consented. The
    // Matrix door asks the shared household and hands the Discord door what
    // appears in the channel.
    let terms = Terms { config: &config, service: "ai.example", today: "2026-11-23" };
    let robin = Writer {
        door: Door::Matrix,
        name: "Robin".to_owned(),
        face: None,
        attachments: String::new(),
    };
    {
        let mut house = house.lock().await;
        let arrived = Arrived {
            channel: "!english:localhost",
            author: "@robin:localhost",
            text: "Hello",
            mark: 1_800_000_000_000,
        };
        let steps = house.message(&fake, &terms, &arrived).await.unwrap();
        assert_eq!(steps.deliveries[0].channel, "111");
        assert_eq!(steps.deliveries[0].mark, Mark::Untranslated(Reason::NoConsent));
        assert!(steps.ask_consent.is_some(), "the request goes to the guest's own table");
        let errand = Errand::Deliver { deliveries: steps.deliveries, writer: robin.clone() };
        assert_eq!(lines.hand(Door::Discord, Some("tea"), errand).await, Ok(()));
        house.save().unwrap();
    }
    let all = discord.sent_at_least(1).await;
    assert_eq!(all.len(), 1, "got {all:?}");
    let (verb, path, body) = &all[0];
    assert_eq!((verb.as_str(), path.as_str()), ("POST", "/api/v10/webhooks/900/hook-token"));
    // Under the name from the Matrix room, with the door after it, without a
    // picture.
    assert_eq!(body["username"], "Robin (Matrix)");
    assert!(body.get("avatar_url").is_none(), "got {body}");
    // The grey line is in the language of the table where it appears.
    assert!(body["content"].as_str().unwrap().starts_with("Hello\n-# nicht übersetzt"), "got {body}");

    // After their consent (in the Matrix room) the sentence follows,
    // translated.
    {
        let mut house = house.lock().await;
        house.consent("@robin:localhost", "ai.example").unwrap();
        let held = house.held_back(&fake, &terms, "@robin:localhost").await;
        assert_eq!(held.len(), 1);
        let errand = Errand::Deliver { deliveries: held, writer: robin.clone() };
        assert_eq!(lines.hand(Door::Discord, Some("tea"), errand).await, Ok(()));
        house.save().unwrap();
    }
    let all = discord.sent_at_least(2).await;
    assert_eq!(all[1].2["content"], "TRANSLATED");
    assert_eq!(all[1].2["username"], "Robin (Matrix)");

    // --- a guest at Discord: request with a button, then the click --------------------
    discord.tell("MESSAGE_CREATE", message(6002, "111", user("555", "guest", "Gast"), "Hallo"));
    let handed = handed_at_least(&seen, 2).await;
    let Errand::Deliver { deliveries, writer } = &handed[1].1 else { panic!("got {handed:?}") };
    assert_eq!(deliveries[0].mark, Mark::Untranslated(Reason::NoConsent));
    assert_eq!(writer.name, "Gast");
    let all = discord.sent_at_least(3).await;
    assert_eq!(all[2].1, "/api/v10/channels/111/messages");
    assert!(all[2].2["content"].as_str().unwrap().contains("In diesem Kanal"), "got {:?}", all[2]);
    assert_eq!(all[2].2["components"][0]["components"][0]["custom_id"], CONSENT);

    discord.tell(
        "INTERACTION_CREATE",
        json!({
            "id": "8001", "application_id": "999", "type": 3, "token": "click-token",
            "version": 1, "channel_id": "111", "locale": "en-US", "entitlements": [],
            "attachment_size_limit": 1_000_000,
            "data": { "custom_id": CONSENT, "component_type": 2 },
            "user": user("555", "guest", "Gast"),
            "message": message(5000, "111", user("999", "fish", "Fish"), "the request"),
        }),
    );
    let handed = handed_at_least(&seen, 3).await;
    let Errand::Deliver { deliveries, writer } = &handed[2].1 else { panic!("got {handed:?}") };
    assert_eq!(deliveries[0].channel, "!english:localhost");
    assert_eq!(deliveries[0].mark, Mark::Translated);
    assert_eq!(writer.name, "Gast");

    // --- the notice about the empty budget, handed over by the Matrix door -----------
    // The host's table stands at Discord; there they read the notice.
    assert_eq!(config.host_door(), Door::Discord);
    let notice = HostNotice {
        text: "the budget is used up".to_owned(),
        raise_label: "Raise by 100,000".to_owned(),
        keep_label: "Leave it",
    };
    assert_eq!(lines.hand(Door::Discord, Some("tea"), Errand::TellHost(notice)).await, Ok(()));
    let all = discord.sent().await;
    let dm = all.iter().find(|(_, path, _)| path == "/api/v10/channels/777/messages");
    let (_, _, body) = dm.unwrap_or_else(|| panic!("no message to the host among {all:?}"));
    assert!(body["content"].as_str().unwrap().contains("the budget is used up"));
    assert!(body["content"].as_str().unwrap().contains("Profile: tea"));

    // --- one state for both doors ---------------------------------------------------
    let state: Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    assert_eq!(state["last_seen"]["111"], 6002);
    assert_eq!(state["last_seen"]["!english:localhost"], 1_800_000_000_000u64);
    assert_eq!(state["consented"], json!(["555", "@robin:localhost"]));

    to_door.send(Command::StopAll).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), door).await;
    assert_eq!(ended.expect("the door stops when told").unwrap(), Ok(()));
    let _ = std::fs::remove_dir_all(&dir);
}

fn plain(dir: &std::path::Path, fake: &Fake) -> Profile<Fake> {
    Profile {
        name: Some("plain".to_owned()),
        config: Config::parse(PLAIN).unwrap(),
        state_path: dir.join("plain.state.json"),
        model: fake.clone(),
        service: "ai.example".to_owned(),
        shared: None,
    }
}

/// Nemesus on 24 November 2026, after the first real run under Linux: he
/// stopped the fish and looked at his Discord table for the line that until
/// then existed only in Matrix. In his words (translated): "Please retrofit it
/// so that the line comes in Discord too".
#[tokio::test(flavor = "multi_thread")]
async fn the_fish_says_at_its_discord_tables_when_it_is_switched_on_and_off() {
    let discord = Discord::start().await;
    let dir = folder("switched");
    let fake = Fake::default();
    let (to_door, commands) = unbounded_channel();
    let http = discord.http();
    let profile = plain(&dir, &fake);
    let door = tokio::spawn(async move {
        run_with(http, vec![profile], false, commands, no_line(), Box::new(|_| {})).await
    });

    // As soon as the connection is up: one line per table, in that table's
    // language.
    let mut on = discord.lines_at_least(2).await;
    on.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        on,
        [("111".to_owned(), Tongue::German, true), ("222".to_owned(), Tongue::English, true)]
    );

    // Translating goes on as before, and the line is not there a second time.
    discord.tell("MESSAGE_CREATE", message(6001, "111", user("100", "nemo", "Nemo"), "Guten Morgen"));
    let all = discord.sent_at_least(1).await;
    assert_eq!(all[0].2["content"], "TRANSLATED");
    assert_eq!(discord.lines().await.len(), 2);

    // Stopped, on `stop` or on the signal of a server: both arrive as the same
    // command. When the door is closed, the lines are already there; the fish
    // says it before it closes the connection.
    to_door.send(Command::StopAll).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), door).await;
    assert_eq!(ended.expect("the door stops when told").unwrap(), Ok(()));
    let mut off = discord.lines().await.split_off(2);
    off.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        off,
        [("111".to_owned(), Tongue::German, false), ("222".to_owned(), Tongue::English, false)]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same rules as at the Matrix door: reloaded is not switched off and on; a
/// profile that comes or goes says so at its own tables and only there; and at
/// the table of another fish this one says nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_reload_says_nothing_and_a_profile_speaks_at_its_own_tables_only() {
    let discord = Discord::start().await;
    let dir = folder("switched-own");
    let fake = Fake::default();
    let (to_door, commands) = unbounded_channel();
    let http = discord.http();
    let profile = plain(&dir, &fake);
    // The door says, when it changes, which profiles it serves. From that the
    // test sees that a command has arrived before it goes on.
    let changes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = changes.clone();
    let door = tokio::spawn(async move {
        let on_change = Box::new(move |_: &[String]| {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        run_with(http, vec![profile], false, commands, no_line(), on_change).await
    });
    let changed = |count: usize| {
        let changes = changes.clone();
        async move {
            for _ in 0..300 {
                if changes.load(std::sync::atomic::Ordering::SeqCst) >= count {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("the door did not take the command");
        }
    };
    assert_eq!(discord.lines_at_least(2).await.len(), 2);

    // Reloaded, for example after a change in the window. That the new state is
    // running is shown by the translation after it; at the tables there is
    // nothing new.
    to_door.send(Command::Restart(Box::new(plain(&dir, &fake)))).unwrap();
    changed(2).await;
    discord.tell("MESSAGE_CREATE", message(6001, "111", user("100", "nemo", "Nemo"), "Guten Morgen"));
    let all = discord.sent_at_least(1).await;
    assert_eq!(all[0].2["content"], "TRANSLATED");
    assert_eq!(discord.lines().await.len(), 2, "got {:?}", discord.lines().await);

    // A second profile joins during the run: "on" at its table, in that table's
    // language. At the table of Kim, who brings her own fish, nothing.
    let others = Profile {
        name: Some("others".to_owned()),
        config: Config::parse(OTHERS).unwrap(),
        state_path: dir.join("others.state.json"),
        model: fake.clone(),
        service: "ai.example".to_owned(),
        shared: None,
    };
    assert!(!others.config.serves("444"), "the table of someone with a fish of their own");
    to_door.send(Command::Start(Box::new(others))).unwrap();
    let lines = discord.lines_at_least(3).await;
    assert_eq!(lines[2], ("333".to_owned(), Tongue::Russian, true));

    // It goes again: "off" at its table. The other profile runs on and says
    // nothing.
    to_door.send(Command::Stop("others".to_owned())).unwrap();
    let lines = discord.lines_at_least(4).await;
    assert_eq!(lines[3], ("333".to_owned(), Tongue::Russian, false));
    assert!(!door.is_finished(), "the other profile is still served");

    // A profile that is already gone says nothing more when the fish is
    // stopped.
    to_door.send(Command::StopAll).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), door).await;
    assert_eq!(ended.expect("the door stops when told").unwrap(), Ok(()));
    let mut last = discord.lines().await.split_off(4);
    last.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        last,
        [("111".to_owned(), Tongue::German, false), ("222".to_owned(), Tongue::English, false)]
    );
    assert!(discord.lines().await.iter().all(|(channel, _, _)| channel != "444"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A channel the bot does not reach does not hold up the fish: the other tables
/// read their line, and it runs and stops as usual.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_that_cannot_be_said_does_not_stop_the_fish() {
    let discord = Discord::start().await;
    // At the second table Discord accepts nothing.
    Mock::given(method("POST"))
        .and(path("/api/v10/channels/222/messages"))
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({ "message": "Missing Access", "code": 50001 })),
        )
        .with_priority(1)
        .mount(&discord.rest)
        .await;
    let dir = folder("switched-refused");
    let fake = Fake::default();
    let (to_door, commands) = unbounded_channel();
    let http = discord.http();
    let profile = plain(&dir, &fake);
    let door = tokio::spawn(async move {
        run_with(http, vec![profile], false, commands, no_line(), Box::new(|_| {})).await
    });

    // It is tried at both tables.
    assert_eq!(discord.lines_at_least(2).await.len(), 2);
    discord.tell("MESSAGE_CREATE", message(6001, "111", user("100", "nemo", "Nemo"), "Guten Morgen"));
    assert_eq!(discord.sent_at_least(1).await[0].2["content"], "TRANSLATED");

    to_door.send(Command::StopAll).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), door).await;
    assert_eq!(ended.expect("the door stops when told").unwrap(), Ok(()));
    assert_eq!(discord.lines().await.len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

/// From the first real run of a mixed room on 23 November 2026: the profile had
/// the ID of the server instead of the channel, and before that the bot was not
/// on the server. The output only said "Unknown Channel", and only at the first
/// sentence. Now the door checks at the start and says what is to be done.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_the_bot_cannot_see_is_named_with_what_to_do() {
    let discord = Discord::start().await;
    let http = discord.http();

    // A text channel on a server the bot sees.
    assert_eq!(look_at(&http, "111").await, Ok(()));

    // The ID of a server, or a channel on a server without the bot.
    discord.refuses_channel("404", 404, 10003, "Unknown Channel").await;
    let why = look_at(&http, "404").await.unwrap_err();
    assert!(why.contains("knows no channel with this id"), "got {why}");
    assert!(why.contains("not the id of the server"), "got {why}");
    assert!(why.contains("bring the bot onto that server"), "got {why}");

    // A private channel the bot does not belong to.
    discord.refuses_channel("403", 403, 50001, "Missing Access").await;
    let why = look_at(&http, "403").await.unwrap_err();
    assert!(why.contains("may not see this channel"), "got {why}");
    assert!(why.contains("Add the bot to the channel"), "got {why}");

    // A direct message is not a table.
    Mock::given(method("GET"))
        .and(path("/api/v10/channels/777"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "777", "type": 1, "last_message_id": null,
            "recipients": [user("100", "nemo", "Nemo")],
        })))
        .with_priority(1)
        .mount(&discord.rest)
        .await;
    let why = look_at(&http, "777").await.unwrap_err();
    assert!(why.contains("direct message"), "got {why}");

    // What is not an ID, Discord is not even asked about.
    assert_eq!(look_at(&http, "!room:example.org").await, Err("this is not a channel id".to_owned()));
    assert_eq!(look_at(&http, "0").await, Err("this is not a channel id".to_owned()));

    // Another error stays as Discord names it.
    discord.refuses_channel("500", 500, 0, "Internal Server Error").await;
    let why = look_at(&http, "500").await.unwrap_err();
    assert!(why.contains("Internal Server Error"), "got {why}");
}
