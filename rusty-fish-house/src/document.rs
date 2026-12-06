//! The editable document of a profile: the same settings as in the TOML file,
//! but as JSON, so that a user interface can display and change them.
//!
//! Nemesus on 20 November 2026 (translated from German): "You open the Win
//! program and get a window with all profiles. You can edit each one and save
//! it afterwards."
//!
//! One truth: a document is never checked here, but always by
//! [`Config::parse`]. For that the document is first turned into TOML and then
//! read like any file written by hand. That way the window cannot save
//! anything the fish would refuse at start, and there is no second check that
//! could differ from the first.

use crate::config::{Config, DOORS};
use rusty_fish_room::{Formality, Gender, Limits};
use serde::{Deserialize, Serialize};

/// The settings of a profile in the form that goes out via JSON. IDs and
/// gender are texts here, the way a person types them; whether they are right
/// is decided only by [`Document::check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// The name of the profile. It is not in the file but is its file name; on
    /// saving, the name from the command applies, not this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The ID of the AI service, for example "openai" or "anthropic". If it is
    /// missing in a document, "openai" applies, as in a file.
    #[serde(default = "default_provider")]
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub base_url: Option<String>,
    pub host: String,
    #[serde(default)]
    pub ai_names: Vec<String>,
    #[serde(default)]
    pub limits: DocLimits,
    pub rooms: Vec<DocRoom>,
    #[serde(default)]
    pub people: Vec<DocPerson>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocLimits {
    pub translation_tokens_per_day: u64,
    pub questions_per_guest_per_day: u32,
}

impl Default for DocLimits {
    /// The same defaults as in the room logic, not typed out a second time.
    fn default() -> Self {
        let limits = Limits::default();
        DocLimits {
            translation_tokens_per_day: limits.translation_tokens_per_day,
            questions_per_guest_per_day: limits.questions_per_guest_per_day,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocRoom {
    #[serde(default)]
    pub pass_through: Vec<String>,
    #[serde(default = "default_context_lines")]
    pub context_lines: usize,
    pub seats: Vec<DocSeat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocSeat {
    /// The door this table belongs to: "discord" or "matrix". If it is not
    /// given, "discord" applies.
    #[serde(default = "default_door")]
    pub door: String,
    /// The ID of the channel at this door.
    pub channel: String,
    pub lang: String,
    /// `null`, "female" or "male".
    #[serde(default)]
    pub gender: Option<String>,
    /// The person whose table this is: their name, as under `people`, or their
    /// ID at the door of the profile. `null` if the table belongs to nobody.
    #[serde(default)]
    pub owner: Option<String>,
    /// Does this fish write to this table? Computed, not set: it is only in
    /// the list of profiles. On saving it is ignored, so that a window can send
    /// an entry of the list back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub served: Option<bool>,
}

/// What the host enters about a person. A name or an ID is required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocPerson {
    /// The name the host gives this person, or `null`.
    #[serde(default)]
    pub name: Option<String>,
    /// The ID at the Discord door, or `null`. Until 21 November 2026 the field
    /// was called `id`; it is still accepted that way.
    #[serde(default, alias = "id")]
    pub discord: Option<String>,
    /// The ID at the Matrix door, for example "@robin:example.org", or `null`.
    #[serde(default)]
    pub matrix: Option<String>,
    /// `null`, "female" or "male".
    #[serde(default)]
    pub gender: Option<String>,
    /// How this person is addressed: `null` (as in the original), "familiar"
    /// or "respectful". If the field is missing, as in a document from before
    /// 23 November 2026, `null` applies; and when nothing is given it is not
    /// written out, so that an older window still reads the document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formality: Option<String>,
    /// The mother tongue, or `null`.
    #[serde(default)]
    pub lang: Option<String>,
    /// Languages that stay untranslated for this person. `null` means: what
    /// the room says applies. An empty list means: translate everything.
    #[serde(default)]
    pub neutral: Option<Vec<String>>,
    /// Invited by the host: the host's fish serves this table too.
    #[serde(default)]
    pub invited: bool,
}

impl DocPerson {
    /// A person about whom only the Discord ID is entered.
    pub fn new(id: &str) -> DocPerson {
        DocPerson {
            name: None,
            discord: Some(id.to_owned()),
            matrix: None,
            gender: None,
            formality: None,
            lang: None,
            neutral: None,
            invited: false,
        }
    }

    /// A person about whom only the name is entered.
    pub fn named(name: &str) -> DocPerson {
        DocPerson { name: Some(name.to_owned()), discord: None, ..DocPerson::new("") }
    }
}

impl DocSeat {
    /// A seat without an owner and without a form of address.
    pub fn new(channel: &str, lang: &str) -> DocSeat {
        DocSeat {
            door: default_door(),
            channel: channel.to_owned(),
            lang: lang.to_owned(),
            gender: None,
            owner: None,
            served: None,
        }
    }
}

fn default_context_lines() -> usize {
    10
}

fn default_door() -> String {
    "discord".to_owned()
}

fn default_provider() -> String {
    "openai".to_owned()
}

/// What a gender is called in the document and in the TOML file.
fn gender_word(gender: Gender) -> &'static str {
    match gender {
        Gender::Female => "female",
        Gender::Male => "male",
    }
}

/// What a form of address is called in the document and in the TOML file.
fn formality_word(formality: Formality) -> &'static str {
    match formality {
        Formality::Familiar => "familiar",
        Formality::Respectful => "respectful",
    }
}

impl From<&Config> for Document {
    /// Settings that were read and checked become the document for the window.
    fn from(config: &Config) -> Self {
        Document {
            name: None,
            provider: config.provider.id().to_owned(),
            model: config.model.clone(),
            base_url: config.base_url.clone(),
            // What is shown is what was entered: the name, if there is one there.
            host: config.host_written.clone(),
            ai_names: config.ai_names.clone(),
            limits: DocLimits {
                translation_tokens_per_day: config.limits.translation_tokens_per_day,
                questions_per_guest_per_day: config.limits.questions_per_guest_per_day,
            },
            rooms: config
                .rooms
                .iter()
                .map(|room| DocRoom {
                    pass_through: room.pass_through.clone(),
                    context_lines: room.context_lines,
                    seats: room
                        .seats
                        .iter()
                        .map(|seat| {
                            // What is shown is what was entered, not what was
                            // derived from it: whoever has "German" at the table
                            // of a Russian should find that again.
                            let written = config.written.get(&seat.channel);
                            DocSeat {
                                // Each table names its own door.
                                door: written.map_or(config.door, |w| w.door).id().to_owned(),
                                channel: seat.channel.clone(),
                                lang: written.map_or_else(|| seat.lang.clone(), |w| w.lang.clone()),
                                gender: written
                                    .map_or(seat.gender, |w| w.gender)
                                    .map(|g| gender_word(g).to_owned()),
                                owner: written.and_then(|w| w.owner_written.clone()),
                                served: None,
                            }
                        })
                        .collect(),
                })
                .collect(),
            // In the order in which they are entered, not sorted by ID: the
            // window should find again what it sent.
            people: config
                .people_order
                .iter()
                .filter_map(|key| config.people.get(key))
                .map(|person| DocPerson {
                    name: person.name.clone(),
                    discord: person.discord.clone(),
                    matrix: person.matrix.clone(),
                    gender: person.gender.map(|g| gender_word(g).to_owned()),
                    formality: person.formality.map(|f| formality_word(f).to_owned()),
                    lang: person.lang.clone(),
                    neutral: person.neutral.clone(),
                    invited: person.invited,
                })
                .collect(),
        }
    }
}

impl Document {
    /// Reads a document as the user interface sends it.
    pub fn from_json(json: &str) -> Result<Document, String> {
        serde_json::from_str(json).map_err(|e| format!("the profile is not a valid JSON document: {e}"))
    }

    /// Writes the document as a TOML file in the format the fish reads.
    /// Unchecked: what comes out here must first go through [`Config::parse`].
    ///
    /// Named limit: comments that someone has written into the file by hand do
    /// not survive saving from the window.
    pub fn to_toml(&self) -> String {
        let mut out = String::from(
            "# Rusty Fish profile. Saved by the program; change it there or by hand.\n",
        );
        // The service is always there, even if it is the default service: whoever
        // reads the file should not have to know what applies when nothing is
        // given.
        out.push_str(&format!("provider = {}\n", quote(&self.provider)));
        out.push_str(&format!("model = {}\n", quote(&self.model)));
        // An empty address means the same as on reading: none, so the default
        // service.
        if let Some(url) = self.base_url.as_deref().filter(|u| !u.trim().is_empty()) {
            out.push_str(&format!("base_url = {}\n", quote(url)));
        }
        out.push_str(&format!("host = {}\n", quote(&self.host)));
        if !self.ai_names.is_empty() {
            out.push_str(&format!("ai_name = {}\n", list(&self.ai_names)));
        }

        out.push_str("\n[limits]\n");
        out.push_str(&format!(
            "translation_tokens_per_day = {}\n",
            self.limits.translation_tokens_per_day
        ));
        out.push_str(&format!(
            "questions_per_guest_per_day = {}\n",
            self.limits.questions_per_guest_per_day
        ));

        for room in &self.rooms {
            out.push_str("\n[[room]]\n");
            out.push_str(&format!("pass_through = {}\n", list(&room.pass_through)));
            out.push_str(&format!("context_lines = {}\n", room.context_lines));
            for seat in &room.seats {
                out.push_str("\n  [[room.seat]]\n");
                // The table names its door: the channel stands under its name.
                // A door that does not exist is refused by `check` beforehand.
                out.push_str(&format!("  {} = {}\n", seat.door.trim(), quote(&seat.channel)));
                out.push_str(&format!("  lang = {}\n", quote(&seat.lang)));
                if let Some(gender) = &seat.gender {
                    out.push_str(&format!("  gender = {}\n", quote(gender)));
                }
                // An empty owner means the same as on reading: none. `served` is
                // never written: it is computed, not set.
                if let Some(owner) = seat.owner.as_deref().filter(|o| !o.trim().is_empty()) {
                    out.push_str(&format!("  owner = {}\n", quote(owner)));
                }
            }
        }

        for person in &self.people {
            out.push_str("\n[[person]]\n");
            if let Some(name) = person.name.as_deref().filter(|n| !n.trim().is_empty()) {
                out.push_str(&format!("name = {}\n", quote(name)));
            }
            if let Some(id) = person.discord.as_deref().filter(|d| !d.trim().is_empty()) {
                out.push_str(&format!("discord = {}\n", quote(id)));
            }
            if let Some(id) = person.matrix.as_deref().filter(|m| !m.trim().is_empty()) {
                out.push_str(&format!("matrix = {}\n", quote(id)));
            }
            if let Some(gender) = &person.gender {
                out.push_str(&format!("gender = {}\n", quote(gender)));
            }
            // Only if set: when nothing is given the form of address follows
            // the original, and the profile is in the file as before
            // 23 November 2026.
            if let Some(formality) = person.formality.as_deref().filter(|f| !f.trim().is_empty()) {
                out.push_str(&format!("formality = {}\n", quote(formality)));
            }
            if let Some(lang) = person.lang.as_deref().filter(|l| !l.trim().is_empty()) {
                out.push_str(&format!("lang = {}\n", quote(lang)));
            }
            // An empty list is written: it means "translate everything" and is
            // something other than nothing given.
            if let Some(neutral) = &person.neutral {
                out.push_str(&format!("neutral = {}\n", list(neutral)));
            }
            // Only if set, so that a profile without invitations is in the file
            // as before 20 November 2026.
            if person.invited {
                out.push_str("invited = true\n");
            }
        }
        out
    }

    /// The same document, extended by whether this fish serves each seat. That
    /// is how it appears in the list of profiles.
    pub fn with_served(mut self, config: &Config) -> Document {
        // The rule is in one place, in `Config::parse`. Here its result is only
        // read off.
        for seat in self.rooms.iter_mut().flat_map(|room| room.seats.iter_mut()) {
            seat.served = Some(config.serves(&seat.channel));
        }
        self
    }

    /// Checks the document with the same check as every settings file and
    /// returns the text that may be saved, together with the settings read.
    pub fn check(&self) -> Result<(String, Config), String> {
        for seat in self.rooms.iter().flat_map(|room| room.seats.iter()) {
            let door = seat.door.trim();
            if !DOORS.contains(&door) {
                return Err(format!(
                    "configuration: the door {door:?} is not built; this fish knows: {}",
                    DOORS.join(", ")
                ));
            }
        }
        let toml = self.to_toml();
        let config = Config::parse(&toml)?;
        Ok((toml, config))
    }
}

/// A text as a TOML string in double quotes. By hand, because the rules are
/// few: quotes, backslash and control characters are escaped, everything else
/// stays as it is.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|item| quote(item)).collect();
    format!("[{}]", quoted.join(", "))
}
