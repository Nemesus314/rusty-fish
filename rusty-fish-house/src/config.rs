//! The profile of a fish, as a TOML file. Nothing is tailored to a particular
//! operator: others are meant to run the fish at their own place.
//!
//! Since 21 November 2026 a person carries a name in the profile, given by
//! the host, and their ID at a door is attached to it. The name is the host's
//! label, like an entry in an address book: it never leaves the profile,
//! neither to the AI nor to Discord. `host` and `owner` point at a person by
//! name; the Discord ID in the same place remains valid, the way profiles
//! were written until then.
//!
//! Since 22 November 2026 there are two doors, Discord and Matrix. A table
//! names its door (`discord = "..."` or `matrix = "..."`), a person can carry
//! an ID at each.
//!
//! Since 23 November 2026 the tables of a profile may stand at different
//! doors, even those of one room: the mixed room. The doors of such a profile
//! share its household (see [`crate::between`]).
//!
//! Named limits:
//! - Inside, a person stands under one key: their ID at the first door of
//!   the profile (that of its first table), otherwise the one at another
//!   door where the profile has tables, otherwise their name. An ID at a
//!   door where the profile has no table is only noted alongside.
//! - Consent, question counters and reading marks are attached to the ID, not
//!   to the name and not to the key. That two IDs are the same person is
//!   claimed only by the host; no consent may rest on that. Whoever writes
//!   at both doors in a mixed room is asked at each and has their own
//!   question limit at each.
//! - The host is the host at every door where they carry an ID: it is their
//!   profile, and they entered it themselves.

use rusty_fish_providers::Provider;
use rusty_fish_room::tongue::{Tongue, tongue_of};
use rusty_fish_room::{Formality, Gender, Limits, Room, Seat};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The AI service that translates. If it is not given, OpenAI applies, so
    /// that profiles from before 20 November 2026 run unchanged.
    ///
    /// Decided by Nemesus on 20 November 2026 (translated from German): "The
    /// option to switch AIs in the profile should stay, though."
    pub provider: Provider,
    /// Model that translates. See `rusty-fish models`.
    pub model: String,
    /// An address of one's own instead of that of the service. For a
    /// self-hosted model ("custom") it is required, otherwise an override.
    pub base_url: Option<String>,
    /// The first door of this profile: that of its first table. If all tables
    /// stand at one door, it is that one.
    pub door: Door,
    /// All doors at which this profile has tables, the first one first.
    pub doors: Vec<Door>,
    /// The host's key: their ID at the first door, otherwise the one at
    /// another door of the profile. Whoever starts the fish has consented.
    /// Whether someone is the host is told by [`Config::is_host`]; their ID at
    /// a particular door by [`Config::host_at`].
    pub host: String,
    /// The host as written in the profile: their name or their ID. The window
    /// shows and saves what was entered.
    pub host_written: String,
    /// The call names of the AI. The first is the name under which it appears;
    /// each counts as addressing it. If the list is empty, it only translates.
    /// Nemesus on 18 November 2026 (translated from German): "We can choose
    /// that freely."
    ///
    /// Several, because a guest with a Cyrillic keyboard would have to switch
    /// every time for a Latin name (decided on 19 November 2026).
    pub ai_names: Vec<String>,
    /// What the host allows per day.
    pub limits: Limits,
    /// The rooms as the room logic needs them: each table already carries what
    /// applies there (see [`Written`] for what was entered).
    pub rooms: Vec<Room>,
    /// What the host has entered about individual people. Optional. The key is
    /// the person's ID at the first door of the profile, otherwise the one at
    /// another of its doors; if they have none yet, their name. They cannot
    /// coincide: a Discord ID consists only of digits, a Matrix ID starts with
    /// `@`, a name does neither.
    ///
    /// Decided on 19 November 2026: both channels stay open for both. Nemesus
    /// (translated from German): "She should by all means also be able to see
    /// the channel #tee and join in." His question, because until then the
    /// gender was attached to the seat: "How can we change that?"
    pub people: BTreeMap<String, Person>,
    /// The keys of the people in the order in which they are entered. The
    /// window shows them that way again and finds, after saving, what it sent;
    /// sorted by ID, "9" would come after "42".
    pub people_order: Vec<String>,
    /// From every ID of a person at a door of this profile to their key.
    /// Whoever carries an ID at both doors in a mixed room is found under each
    /// this way.
    pub ids: BTreeMap<String, String>,
    /// What the file says about each seat, by channel. The window shows and
    /// saves what was entered, not what was derived from it.
    pub written: BTreeMap<String, Written>,
}

/// What the host has entered about a person.
///
/// Nemesus on 20 November 2026 (translated from German): "whether it would
/// not make more sense to set the mother tongue and the neutral language per
/// Discord number. Then the task would be [...]: Translate everything for a
/// Russian woman, keep away from English."
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Person {
    /// The name the host gives this person. It is only in the profile and in
    /// the window; that way one sees whom a table was built for.
    ///
    /// Nemesus on 21 November 2026 (translated from German): "The names I give
    /// definitely belong in the window in the Windows version. That way one
    /// can see at once whom the tables were built for."
    pub name: Option<String>,
    /// The ID of this person at the Discord door. It may be missing: a table
    /// can be built for someone whose ID one does not have yet. Then
    /// everything already applies at their table; only their own forms as a
    /// writer the fish does not know until it has the ID.
    pub discord: Option<String>,
    /// The ID of this person at the Matrix door, for example
    /// `@robin:example.org`. It may be missing like the one at the Discord door.
    pub matrix: Option<String>,
    /// Grammatical gender, as a hint for the grammar.
    pub gender: Option<Gender>,
    /// How this person is addressed in what they read at their table: familiar
    /// or respectful. `None` means: unknown. Then the form of address follows
    /// the original, unless the language of the table demands a level (see
    /// `rusty_fish_core::asks_for_a_level`).
    ///
    /// Since 23 November 2026, for languages that address friends and elders
    /// differently (see `rusty_fish_core::Formality`).
    pub formality: Option<Formality>,
    /// The mother tongue: at their table, translation goes into it.
    pub lang: Option<String>,
    /// Languages that stay untranslated for this person. `None` means: what
    /// the room says applies. An empty list means: translate everything.
    pub neutral: Option<Vec<String>>,
    /// Has the host invited this person? Then the host's fish also serves
    /// their table, at the host's expense.
    ///
    /// Nemesus on 20 November 2026 (translated from German): "There should
    /// also be the function 'Invite'. And then a tick for who is invited."
    pub invited: bool,
}

/// What the file says about a seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The door at which this table stands.
    pub door: Door,
    pub lang: String,
    pub gender: Option<Gender>,
    /// The person whose table this is: their key in [`Config::people`].
    /// Whoever is entered with a bare Discord or Matrix ID does not have to be under
    /// `[[person]]` for that.
    pub owner: Option<String>,
    /// The owner as written in the profile: their name or their ID.
    pub owner_written: Option<String>,
}

impl Person {
    /// The ID of this person at this door, if they have one there.
    pub fn id_at(&self, door: Door) -> Option<&str> {
        match door {
            Door::Discord => self.discord.as_deref(),
            Door::Matrix => self.matrix.as_deref(),
        }
    }
}

/// The doors this fish knows. A table belongs to exactly one.
pub const DOORS: [&str; 2] = ["discord", "matrix"];

/// A door: the service through which people write with the fish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Door {
    Discord,
    Matrix,
}

impl Door {
    /// The word under which the door stands in the profile.
    pub fn id(self) -> &'static str {
        match self {
            Door::Discord => "discord",
            Door::Matrix => "matrix",
        }
    }

    /// What the door is called in messages.
    pub fn label(self) -> &'static str {
        match self {
            Door::Discord => "Discord",
            Door::Matrix => "Matrix",
        }
    }

    /// Reads an ID of a person at this door.
    fn user_id(self, value: &str, field: &str) -> Result<String, String> {
        match self {
            Door::Discord => discord_id(value, field),
            Door::Matrix => matrix_user_id(value, field),
        }
    }

    /// Does this text look like the ID of a person at this door?
    fn is_user_id(self, value: &str) -> bool {
        match self {
            Door::Discord => is_id(value),
            Door::Matrix => value.starts_with('@'),
        }
    }

    /// What an ID of a person at this door looks like, for messages.
    fn user_id_shape(self) -> &'static str {
        match self {
            Door::Discord => "digits only, not zero",
            Door::Matrix => "like @name:server",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    provider: Option<String>,
    model: String,
    base_url: Option<String>,
    host: String,
    ai_name: Option<RawNames>,
    #[serde(default)]
    limits: RawLimits,
    #[serde(rename = "room", default)]
    rooms: Vec<RawRoom>,
    #[serde(rename = "person", default)]
    people: Vec<RawPerson>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPerson {
    name: Option<String>,
    discord: Option<String>,
    /// The old word for `discord`, from profiles from before 21 November 2026.
    id: Option<String>,
    matrix: Option<String>,
    gender: Option<String>,
    /// "familiar" or "respectful"; if it is not given, the form of address is
    /// unknown.
    formality: Option<String>,
    lang: Option<String>,
    neutral: Option<Vec<String>>,
    #[serde(default)]
    invited: bool,
}

/// `ai_name` may be a single text, as from the beginning, or a list.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawNames {
    One(String),
    Many(Vec<String>),
}

/// Each limit may be missing on its own; then the cautious default applies.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawLimits {
    translation_tokens_per_day: Option<u64>,
    questions_per_guest_per_day: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoom {
    #[serde(default)]
    pass_through: Vec<String>,
    #[serde(default = "default_context_lines")]
    context_lines: usize,
    #[serde(rename = "seat", default)]
    seats: Vec<RawSeat>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSeat {
    /// The channel of this table at the Discord door.
    discord: Option<String>,
    /// The old word for `discord`, from profiles from before 21 November 2026.
    channel: Option<String>,
    /// The room of this table at the Matrix door: its internal ID, which
    /// starts with `!`.
    matrix: Option<String>,
    lang: String,
    gender: Option<String>,
    owner: Option<String>,
}

impl RawSeat {
    /// The door this table names, if it names one.
    fn door(&self) -> Option<Door> {
        if filled(self.matrix.as_deref()).is_some() {
            Some(Door::Matrix)
        } else if filled(self.discord.as_deref()).or(filled(self.channel.as_deref())).is_some() {
            Some(Door::Discord)
        } else {
            None
        }
    }
}

fn default_context_lines() -> usize {
    10
}

impl Config {
    /// Reads and checks the settings. Every error is loud and names the place.
    pub fn parse(text: &str) -> Result<Config, String> {
        let raw: RawConfig = toml::from_str(text).map_err(|e| format!("configuration: {e}"))?;

        let model = raw.model.trim().to_owned();
        if model.is_empty() {
            return Err("configuration: `model` is empty".to_owned());
        }
        // The doors of the profile: those of its tables, that of the first one
        // first. The first decides under which ID a person stands inside.
        let mut doors: Vec<Door> = Vec::new();
        for door in raw.rooms.iter().flat_map(|room| room.seats.iter()).filter_map(RawSeat::door) {
            if !doors.contains(&door) {
                doors.push(door);
            }
        }
        if doors.is_empty() {
            doors.push(Door::Discord);
        }
        let door = doors[0];

        // The people first: `host` and `owner` point at them by name, and what
        // applies at a table depends on its owner.
        let mut people = BTreeMap::new();
        let mut people_order = Vec::new();
        // From the name to the key.
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        // From every ID at a door of the profile to the key.
        let mut ids: BTreeMap<String, String> = BTreeMap::new();
        for (n, person) in raw.people.into_iter().enumerate() {
            let name = read_person_name(person.name.as_deref())?;
            let discord = match (filled(person.discord.as_deref()), filled(person.id.as_deref())) {
                (Some(_), Some(_)) => {
                    return Err(format!(
                        "configuration: person {} has both `discord` and `id`; `id` is the old \
                         word for `discord`, give one of them",
                        n + 1
                    ));
                }
                (Some(id), None) => Some(discord_id(id, "discord")?),
                (None, Some(id)) => Some(discord_id(id, "id")?),
                (None, None) => None,
            };
            let matrix = match filled(person.matrix.as_deref()) {
                Some(id) => Some(matrix_user_id(id, "matrix")?),
                None => None,
            };
            // The ID at a door of the profile, the first door first, otherwise
            // the name. One of them must be there, otherwise the entry would be
            // about nobody.
            let at = |door: &Door| match door {
                Door::Discord => discord.clone(),
                Door::Matrix => matrix.clone(),
            };
            let Some(key) = doors.iter().find_map(at).or_else(|| name.clone()) else {
                return Err(format!(
                    "configuration: person {} needs a `name` or a {} id",
                    n + 1,
                    one_of(&doors, |door| format!("`{}`", door.id()))
                ));
            };
            let here: Vec<String> = doors.iter().filter_map(at).collect();
            let entry = Person {
                // Until 20 November 2026 the gender was required here, because
                // otherwise an entry said nothing. Since a person also carries
                // language and invitation, it is optional like the others.
                gender: read_gender(person.gender.as_deref(), &format!("person {key}"))?,
                formality: read_formality(person.formality.as_deref(), &format!("person {key}"))?,
                lang: person.lang.map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()),
                neutral: person.neutral.map(clean_langs),
                invited: person.invited,
                name: name.clone(),
                discord,
                matrix,
            };
            // Two entries for the same person would be an oversight or a
            // contradiction.
            if people.insert(key.clone(), entry).is_some() {
                return Err(format!("configuration: person {key} is listed twice"));
            }
            // The same for every further ID: it points at one person.
            for id in here {
                if ids.insert(id.clone(), key.clone()).is_some() {
                    return Err(format!("configuration: person {id} is listed twice"));
                }
            }
            if let Some(name) = name
                && names.insert(name.clone(), key.clone()).is_some()
            {
                return Err(format!("configuration: the name {name:?} is used for two people"));
            }
            people_order.push(key);
        }

        // The host: their name or, as from the beginning, their ID. The fish
        // needs the ID in any case: by it the fish recognises at the door who
        // the host is, and to it the fish sends the host's notices. In a
        // profile with two doors, one at either of them is enough.
        let host_written = raw.host.trim().to_owned();
        let host = points_at(&host_written, "host", &doors, &names, &ids)?;
        if !doors.iter().any(|door| door.is_user_id(&host)) {
            return Err(format!(
                "configuration: the host {host_written:?} needs a {} id: add {} to that \
                 `[[person]]`",
                one_of(&doors, |door| door.label().to_owned()),
                one_of(&doors, |door| format!("`{} = \"...\"`", door.id()))
            ));
        }
        if raw.rooms.is_empty() {
            return Err("configuration: no `[[room]]` is defined".to_owned());
        }

        let mut written = BTreeMap::new();
        let mut rooms = Vec::new();
        for (n, room) in raw.rooms.into_iter().enumerate() {
            if room.seats.len() < 2 {
                return Err(format!("configuration: room {} needs at least two seats", n + 1));
            }
            let mut seats = Vec::new();
            for seat in room.seats {
                let at_discord =
                    match (filled(seat.discord.as_deref()), filled(seat.channel.as_deref())) {
                        (Some(_), Some(_)) => {
                            return Err(format!(
                                "configuration: a seat in room {} has both `discord` and \
                                 `channel`; `channel` is the old word for `discord`, give one of \
                                 them",
                                n + 1
                            ));
                        }
                        (Some(id), None) => Some((id, "discord")),
                        (None, Some(id)) => Some((id, "channel")),
                        (None, None) => None,
                    };
                let (seat_door, channel) = match (at_discord, filled(seat.matrix.as_deref())) {
                    (Some(_), Some(_)) => {
                        return Err(format!(
                            "configuration: a seat in room {} has both `discord` and `matrix`; a \
                             seat stands at one door",
                            n + 1
                        ));
                    }
                    (Some((id, field)), None) => (Door::Discord, discord_id(id, field)?),
                    (None, Some(id)) => (Door::Matrix, matrix_room_id(id, "matrix")?),
                    (None, None) => {
                        return Err(format!(
                            "configuration: a seat in room {} needs `discord`, the id of its \
                             Discord channel, or `matrix`, the id of its Matrix room",
                            n + 1
                        ));
                    }
                };
                let lang = seat.lang.trim().to_owned();
                if lang.is_empty() {
                    return Err(format!("configuration: `lang` is empty for channel {channel}"));
                }
                // A channel at two seats would send messages in a circle.
                if written.contains_key(&channel) {
                    return Err(format!("configuration: channel {channel} is used twice"));
                }
                let gender = read_gender(seat.gender.as_deref(), &format!("channel {channel}"))?;
                // An empty owner means the same as a missing one: the table
                // belongs to nobody.
                let owner_written = filled(seat.owner.as_deref()).map(str::to_owned);
                let owner = match &owner_written {
                    None => None,
                    Some(who) => Some(points_at(who, "owner", &doors, &names, &ids)?),
                };
                seats.push(at_the_table(&channel, &lang, gender, owner.as_deref(), &host, &people));
                written.insert(
                    channel,
                    Written { door: seat_door, lang, gender, owner, owner_written },
                );
            }
            rooms.push(Room {
                seats,
                pass_through: room.pass_through,
                context_lines: room.context_lines,
            });
        }

        let base_url = raw.base_url.map(|u| u.trim().to_owned()).filter(|u| !u.is_empty());
        let ai_names = read_names(raw.ai_name)?;
        let defaults = Limits::default();
        let limits = Limits {
            translation_tokens_per_day: raw
                .limits
                .translation_tokens_per_day
                .unwrap_or(defaults.translation_tokens_per_day),
            questions_per_guest_per_day: raw
                .limits
                .questions_per_guest_per_day
                .unwrap_or(defaults.questions_per_guest_per_day),
        };
        // If the service is missing or empty, OpenAI applies: that is how all
        // profiles ran before there was the choice. An unknown one is refused
        // aloud.
        let provider = match raw.provider.as_deref().map(str::trim) {
            None | Some("") => Provider::OpenAi,
            Some(id) => {
                Provider::parse(id).map_err(|why| format!("configuration: `provider`: {why}"))?
            }
        };
        // The one place that decides on the address also checks whether there
        // is one. For a model of one's own it must be in the profile.
        rusty_fish_providers::address(provider, base_url.as_deref())
            .map_err(|why| format!("configuration: {why}"))?;
        Ok(Config {
            provider,
            model,
            base_url,
            door,
            doors,
            host,
            host_written,
            ai_names,
            limits,
            rooms,
            people,
            people_order,
            ids,
            written,
        })
    }

    /// At which door does this table stand?
    pub fn door_of(&self, channel: &str) -> Option<Door> {
        self.written.get(channel).map(|written| written.door)
    }

    /// Does this profile stand at more than one door?
    pub fn is_mixed(&self) -> bool {
        self.doors.len() > 1
    }

    /// The key of the person with this ID. Whoever is not entered stands under
    /// their ID itself.
    pub fn key_of<'a>(&'a self, user: &'a str) -> &'a str {
        self.ids.get(user).map_or(user, String::as_str)
    }

    /// Is this the host's ID, at whichever door?
    pub fn is_host(&self, user: &str) -> bool {
        self.key_of(user) == self.host
    }

    /// The host's ID at this door, if they carry one there.
    pub fn host_at(&self, door: Door) -> Option<&str> {
        match self.people.get(&self.host) {
            Some(person) => person.id_at(door),
            // Not under `[[person]]`: then the key is their ID.
            None => door.is_user_id(&self.host).then_some(self.host.as_str()),
        }
    }

    /// The door at which the host gets their notices: that of their own table
    /// (the first in the profile that belongs to them), if they carry an ID
    /// there; otherwise the first door at which they carry one.
    pub fn host_door(&self) -> Door {
        let own = self
            .rooms
            .iter()
            .flat_map(|room| room.seats.iter())
            .filter(|seat| self.owner_of(&seat.channel) == Some(self.host.as_str()))
            .filter_map(|seat| self.door_of(&seat.channel))
            .find(|door| self.host_at(*door).is_some());
        own.or_else(|| self.doors.iter().copied().find(|door| self.host_at(*door).is_some()))
            .unwrap_or(self.door)
    }

    /// The address of the service that is really used: the own one from the
    /// profile, otherwise that of the service. The request for consent names
    /// the service after this address.
    pub fn service_address(&self) -> String {
        // That there is one has been checked by `parse`.
        rusty_fish_providers::address(self.provider, self.base_url.as_deref())
            .unwrap_or_default()
    }

    /// A channel that this profile and the other one both name, if there is
    /// one. Two such profiles must not run at the same time: every message in
    /// this channel would be translated and delivered twice.
    pub fn shared_channel(&self, other: &Config) -> Option<&str> {
        self.rooms
            .iter()
            .flat_map(|room| room.seats.iter())
            .map(|seat| seat.channel.as_str())
            .find(|channel| other.room_index(channel).is_some())
    }

    /// Where the AI service of this profile reads: on this computer, in the
    /// own network or outside. It is judged by the address that is really used
    /// (see [`crate::place`]).
    pub fn ai_place(&self) -> crate::place::Place {
        crate::place::place_of(&self.service_address())
    }

    /// The grammatical gender the host has entered for this person.
    pub fn gender_of(&self, user: &str) -> Option<Gender> {
        self.people.get(self.key_of(user)).and_then(|p| p.gender)
    }

    /// The grammatical gender for someone who writes at this channel or is
    /// addressed there as the writer: first what is given for the person,
    /// otherwise what is given for the seat, otherwise none. The owner's form
    /// of address does not apply here; it applies to what is read at their
    /// table (see [`Seat::reader`]).
    pub fn gender_for(&self, user: &str, channel: &str) -> Option<Gender> {
        self.gender_of(user).or_else(|| self.seat_of(channel).and_then(|s| s.gender))
    }

    /// The name under which the AI appears: its first call name.
    pub fn ai_name(&self) -> Option<&str> {
        self.ai_names.first().map(String::as_str)
    }

    /// In which room is this channel?
    pub fn room_index(&self, channel: &str) -> Option<usize> {
        self.rooms.iter().position(|r| r.seats.iter().any(|s| s.channel == channel))
    }

    /// The seat at this channel, with what applies there.
    pub fn seat_of(&self, channel: &str) -> Option<&Seat> {
        self.rooms.iter().flat_map(|r| r.seats.iter()).find(|s| s.channel == channel)
    }

    /// Into which language is translated at this channel? The owner's mother
    /// tongue, otherwise the language of the seat.
    pub fn lang_of(&self, channel: &str) -> Option<&str> {
        self.seat_of(channel).map(|s| s.lang.as_str())
    }

    /// The language of the fixed texts at this table: German, English or
    /// Russian, depending on the language of the table; for every other one
    /// English.
    pub fn tongue_at(&self, channel: &str) -> Tongue {
        tongue_of(self.lang_of(channel).unwrap_or(""))
    }

    /// Does this fish write to this channel? A channel outside every room is
    /// not served.
    pub fn serves(&self, channel: &str) -> bool {
        self.seat_of(channel).is_some_and(|s| s.served)
    }

    /// Whose table is this channel? The key of the person in
    /// [`Config::people`]: their Discord or Matrix ID, otherwise their name.
    pub fn owner_of(&self, channel: &str) -> Option<&str> {
        self.written.get(channel).and_then(|w| w.owner.as_deref())
    }

    /// The name the host gave the person with this key.
    pub fn name_of(&self, key: &str) -> Option<&str> {
        self.people.get(key).and_then(|p| p.name.as_deref())
    }

    /// May this person address the AI of this fish at this channel?
    ///
    /// Nemesus on 22 November 2026 (translated from German), after the first
    /// run with two fish in one room: "actually it should not be the case that
    /// I, as Nemesus, can address the Russian Pesce fish. Just as little
    /// should Nemitest be able to address the fish in the German channel."
    ///
    /// Everyone brings their own AI and pays for it. So those who may address
    /// it are the ones this fish is there for: the host and whomever the host
    /// has invited. Until then, anyone who wrote at a served table was allowed
    /// to; in the run with two fish, one thereby used up the tokens of the
    /// other.
    ///
    /// Two cases in which the fish cannot tell the people apart and therefore
    /// still lets anyone ask who writes at this table (the question limit per
    /// guest applies):
    /// - The table has no owner. Profiles from before 20 November 2026 are
    ///   like that.
    /// - The table belongs to an invited person whose ID is still missing.
    ///   Whoever writes there is presumably that person; the fish cannot know.
    pub fn may_ask(&self, user: &str, channel: &str) -> bool {
        if self.ai_names.is_empty() {
            return false;
        }
        // Only at a table this fish writes to: otherwise the one asking could
        // never read the answer there.
        if !self.seat_of(channel).is_some_and(|seat| seat.served) {
            return false;
        }
        let user = self.key_of(user);
        if user == self.host || self.people.get(user).is_some_and(|person| person.invited) {
            return true;
        }
        // The ID that can be missing is the one at the door of this table.
        let door = self.door_of(channel).unwrap_or(self.door);
        match self.owner_of(channel) {
            None => true,
            Some(owner) => {
                self.people.get(owner).is_some_and(|p| p.invited && p.id_at(door).is_none())
            }
        }
    }

    /// Would this fish give the AI what this person writes at this channel?
    ///
    /// Only then does it ask them for consent there. That is the case when it
    /// serves another table in the same room (for that one it translates it)
    /// or when this person may address the AI here (then a question can go to
    /// it, see [`Config::may_ask`]).
    ///
    /// Why not simply at every table: if everyone brings their own fish, each
    /// fish serves only its host's table. Whoever writes there as a guest
    /// would otherwise get from this fish a request for consent for an AI
    /// that never reads a word of theirs.
    pub fn sends_to_ai(&self, channel: &str, user: &str) -> bool {
        let Some(room) = self.room_index(channel).map(|n| &self.rooms[n]) else { return false };
        room.seats.iter().any(|seat| seat.served && seat.channel != channel)
            || self.may_ask(user, channel)
    }
}

/// What applies at a table. If it has an owner, the owner's details take
/// precedence: their mother tongue over the language of the seat, their
/// untranslated languages over those of the room, their form of address over
/// that of the seat.
///
/// A table is served
/// - if it has no owner (that is how profiles from before 20 November 2026
///   keep running unchanged),
/// - if it belongs to the host,
/// - or if its owner is invited.
///
/// For all other tables, their owner's fish translates.
fn at_the_table(
    channel: &str,
    lang: &str,
    gender: Option<Gender>,
    owner: Option<&str>,
    host: &str,
    people: &BTreeMap<String, Person>,
) -> Seat {
    // The owner does not have to be under `[[person]]`. Then nothing is known
    // about them: seat and room stay as they are, and they are not invited.
    let person = owner.and_then(|id| people.get(id));
    let served = match owner {
        None => true,
        Some(id) => id == host || person.is_some_and(|p| p.invited),
    };
    Seat {
        channel: channel.to_owned(),
        lang: person.and_then(|p| p.lang.clone()).unwrap_or_else(|| lang.to_owned()),
        // What is given for the seat stays: it still applies to whoever writes
        // here and has no entry of their own (person before seat).
        gender,
        // At the table it is the owner who reads. If the door does not know
        // their form of address, the room logic falls back on that of the seat.
        reader_gender: person.and_then(|p| p.gender),
        // How the owner is addressed applies to what they read here.
        reader_formality: person.and_then(|p| p.formality),
        neutral: person.and_then(|p| p.neutral.clone()),
        served,
    }
}

/// A list of languages as a person types it: whitespace removed, empty
/// entries removed. The order stays.
fn clean_langs(langs: Vec<String>) -> Vec<String> {
    langs.into_iter().map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect()
}

/// Reads the call names of the AI.
///
/// - If the value is missing, the list is empty or there is a single empty
///   text, then the AI cannot be addressed. That is how it was from the
///   beginning.
/// - An empty entry in a list is refused aloud: whoever writes a list means
///   every entry, and an empty one is an oversight.
fn read_names(raw: Option<RawNames>) -> Result<Vec<String>, String> {
    match raw {
        None => Ok(Vec::new()),
        Some(RawNames::One(name)) => {
            let name = name.trim();
            Ok(if name.is_empty() { Vec::new() } else { vec![name.to_owned()] })
        }
        Some(RawNames::Many(names)) => {
            let mut out = Vec::new();
            for (n, name) in names.iter().enumerate() {
                let name = name.trim();
                if name.is_empty() {
                    return Err(format!("configuration: entry {} of `ai_name` is empty", n + 1));
                }
                out.push(name.to_owned());
            }
            Ok(out)
        }
    }
}

/// Reads what is given for the grammatical gender of a seat or a person.
/// Allowed are "female" and "male"; everything else is refused aloud, so
/// that a typo does not silently become "not given". `whose` names the place
/// in the error message, for example "channel 222" or "person 777".
fn read_gender(value: Option<&str>, whose: &str) -> Result<Option<Gender>, String> {
    let Some(value) = value else { return Ok(None) };
    match value.trim().to_ascii_lowercase().as_str() {
        "female" => Ok(Some(Gender::Female)),
        "male" => Ok(Some(Gender::Male)),
        _ => Err(format!(
            "configuration: `gender` for {whose} must be \"female\" or \"male\", got {value:?}"
        )),
    }
}

/// Reads how a person is addressed. Allowed are "familiar" and "respectful".
/// If it is missing, empty or says "unknown", as the window calls the
/// default, the form of address is unknown. Everything else is refused
/// aloud, so that a typo does not silently become "not given".
fn read_formality(value: Option<&str>, whose: &str) -> Result<Option<Formality>, String> {
    let Some(value) = filled(value) else { return Ok(None) };
    match value.to_ascii_lowercase().as_str() {
        "unknown" => Ok(None),
        "familiar" => Ok(Some(Formality::Familiar)),
        "respectful" => Ok(Some(Formality::Respectful)),
        _ => Err(format!(
            "configuration: `formality` for {whose} must be \"familiar\" or \"respectful\", got \
             {value:?}; leave it out if you do not know"
        )),
    }
}

/// An entered text without whitespace around it; an empty one counts as none.
fn filled(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// Does this text look like an ID, that is, digits only?
fn is_id(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|c| c.is_ascii_digit())
}

/// Reads the name the host gives a person. An empty one counts as none.
///
/// A name made of digits only is refused: at `host` and `owner` it could not
/// be told apart from an ID.
fn read_person_name(value: Option<&str>) -> Result<Option<String>, String> {
    let Some(name) = filled(value) else { return Ok(None) };
    if is_id(name) {
        return Err(format!(
            "configuration: the name {name:?} consists of digits only; that would be taken for \
             an id"
        ));
    }
    // The same for the ID at the Matrix door: it starts with `@`.
    if name.starts_with('@') {
        return Err(format!(
            "configuration: the name {name:?} starts with @; that would be taken for a Matrix id"
        ));
    }
    // On one line: the name appears in lists and selection fields of the window.
    Ok(Some(name.split_whitespace().collect::<Vec<_>>().join(" ")))
}

/// Whom `host` or `owner` points at: the key of the person.
///
/// An ID at a door of the profile is valid, as Discord's digits were from
/// the beginning; this person does not have to be under `[[person]]`. If
/// they are there, the ID points at their key. Everything else is a name and
/// must be there, otherwise a typo would be a table for nobody.
fn points_at(
    value: &str,
    field: &str,
    doors: &[Door],
    names: &BTreeMap<String, String>,
    ids: &BTreeMap<String, String>,
) -> Result<String, String> {
    let value = value.trim();
    if let Some(door) = doors.iter().find(|door| door.is_user_id(value)) {
        let id = door.user_id(value, field)?;
        return Ok(ids.get(&id).cloned().unwrap_or(id));
    }
    let name = value.split_whitespace().collect::<Vec<_>>().join(" ");
    names.get(&name).cloned().ok_or_else(|| {
        format!(
            "configuration: `{field}` must be the name of a `[[person]]` or a {}, got {value:?}",
            one_of(doors, |door| format!("{} id ({})", door.label(), door.user_id_shape()))
        )
    })
}

/// An enumeration over the doors of a profile, for messages: with one door
/// only its word, with several with "or" in between.
fn one_of(doors: &[Door], word: impl Fn(Door) -> String) -> String {
    doors.iter().map(|door| word(*door)).collect::<Vec<_>>().join(" or ")
}

/// The ID of a person at Matrix: `@name:server`. The form is checked, not
/// whether the account exists.
fn matrix_user_id(value: &str, field: &str) -> Result<String, String> {
    let value = value.trim();
    let shaped = value
        .strip_prefix('@')
        .and_then(|rest| rest.split_once(':'))
        .is_some_and(|(name, server)| !name.is_empty() && !server.is_empty());
    if shaped && !value.chars().any(char::is_whitespace) {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "configuration: `{field}` must be a Matrix user id like @name:server, got {value:?}"
        ))
    }
}

/// The ID of a room at Matrix: it starts with `!`. Newer rooms no longer
/// carry a server name after it, so none is required. An alias
/// (`#name:server`) is not an ID: tomorrow it can point at another room.
fn matrix_room_id(value: &str, field: &str) -> Result<String, String> {
    let value = value.trim();
    if value.len() > 1 && value.starts_with('!') && !value.chars().any(char::is_whitespace) {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "configuration: `{field}` must be the internal id of a Matrix room, which starts \
             with ! (not its #alias), got {value:?}"
        ))
    }
}

/// Discord IDs are numbers. A channel name like "#general" is not one.
fn discord_id(value: &str, field: &str) -> Result<String, String> {
    let value = value.trim();
    match value.parse::<u64>() {
        Ok(n) if n > 0 => Ok(value.to_owned()),
        _ => Err(format!(
            "configuration: `{field}` must be a Discord id (digits only, not zero), got {value:?}"
        )),
    }
}
