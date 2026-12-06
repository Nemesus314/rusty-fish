//! The household while running: what changes while the fish runs, and the
//! course of a message. Pure, no network.
//!
//! The work is divided. The household decides what has to happen: what
//! appears at which table, whether consent has to be asked for, whether the
//! host gets a notice. The door delivers it and then says `save`. That way
//! the course is written down once and runs in tests without a network.
//!
//! The order carries a rule from Bismarck (translated from German): "The fish
//! may cough, but never swallow the conversation". Saving happens only after
//! delivering. If the fish crashes in between, the message counts as not
//! read, and the next start catches up on it.

use crate::config::Config;
use crate::invite::{Due, due};
use crate::state::Store;
use crate::texts::{
    KEEP_LABEL, budget_notice, consent_text_at, nothing_to_raise, raise_label, raised_notice,
};
use rusty_fish_core::{Model, Outcome, Request, translate};
use rusty_fish_room::tongue::{Tongue, known_tongue};
use rusty_fish_room::{
    Delivery, House, Incoming, Mark, Metered, RoomState, Sender, Tally, budget_ran_out, converse,
};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::Path;

/// What is fixed for one call: the profile, the name of the AI service and
/// today's date.
///
/// The profile does not belong to the household but comes with every call.
/// That way a door can read it without waiting for the household while the
/// household is having a message translated. It must be the same at every
/// call as at [`Household::open`].
#[derive(Debug, Clone, Copy)]
pub struct Terms<'a> {
    pub config: &'a Config,
    /// The name of the AI service as it stands in the request for consent.
    pub service: &'a str,
    /// UTC date, for example "2026-11-21". From outside, so that no clock runs
    /// here.
    pub today: &'a str,
}

/// A message as a door passes it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrived<'a> {
    /// ID of the channel, as it is in the profile.
    pub channel: &'a str,
    /// ID of the writer, as it is in the profile.
    pub author: &'a str,
    /// The text. A way of addressing the AI that only this door knows (for
    /// example a mention) the door has already translated into the call name.
    pub text: &'a str,
    /// The running number of the message at this door. A message with a number
    /// up to the reading mark of its channel counts as already processed.
    pub mark: u64,
}

/// What the door has to deliver after a message, in this order. After that
/// it says [`Household::save`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "what the household decided has to be delivered, then saved"]
pub struct Steps {
    /// What appears at which table.
    pub deliveries: Vec<Delivery>,
    /// The request for consent, in the language of the table at which the
    /// message was written. There the door delivers it, with a way to consent.
    pub ask_consent: Option<String>,
    /// The notice to the host, and only to the host, that today's budget is
    /// used up.
    pub tell_host: Option<HostNotice>,
}

/// The notice to the host together with the labels of the host's two
/// answers.
///
/// Nemesus on 19 November 2026 (translated from German): "My idea would be a
/// system message that goes only to the host. Right away with the question
/// whether it should be raised again by the same amount, naming the amount".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostNotice {
    pub text: String,
    /// Raise, with the amount. The answer to that is given by
    /// [`Household::raise`].
    pub raise_label: String,
    /// Leave it at that.
    pub keep_label: &'static str,
}

/// Announcements due to invited people, see [`Household::invitations`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use = "say afterwards who was reached, or the invitations come again"]
pub struct Invitations {
    /// To whom, and at which table.
    pub due: Vec<Due>,
    kept: BTreeSet<String>,
}

/// A sentence someone wrote before consenting to the AI.
struct Held {
    channel: String,
    text: String,
}

/// How many sentences per person the fish keeps ready for handing in
/// afterwards. Whoever overlooks the request for a long time and keeps
/// writing gets the last ones handed in after the click, not all: otherwise
/// a flood would come.
pub const HELD_PER_PERSON: usize = 5;

/// After how many further messages in the conversation the fish repeats its
/// request for consent when the person keeps writing without having
/// consented.
///
/// Measured by Nemesus on 23 November 2026 as a guest in a Matrix room: the
/// request came once, he did not tap the sign, and after that it did not
/// come again. In his words (translated): "The bot would have to show the
/// button again and again, so that at some point I can click on it as a
/// guest." Not under every message, otherwise the request would be there
/// more often than the conversation; but again as soon as it has slipped out
/// of sight.
pub const ASK_AGAIN_AFTER: usize = 5;

/// Everything that changes while a fish runs.
pub struct Household {
    store: Store,
    states: Vec<RoomState>,
    /// Whom the fish has asked for consent in this run: in which conversation,
    /// and how many messages have arrived there since.
    asked: HashMap<String, (usize, usize)>,
    /// What people wrote before they consented, by ID.
    ///
    /// Measured by Nemesus on 21 November 2026 with a second account: the
    /// first sentence of a guest arrived untranslated, and after the click on
    /// "OK" it stayed that way. The guest thinks they said something; the host
    /// cannot read it. In his words (translated): the sentence "would have to
    /// be handed in afterwards, though, as soon as the user gives his consent".
    ///
    /// The sentences are only in memory, never in a file, and go to no AI
    /// before consent. With the end of the run they are gone.
    held: HashMap<String, VecDeque<Held>>,
}

impl Household {
    /// Opens the state file of the profile. If it is missing, the fish starts
    /// empty. The conversation context always starts empty: it is only in
    /// memory.
    pub fn open(config: &Config, state_path: &Path) -> Result<Household, String> {
        Ok(Household {
            store: Store::open(state_path)?,
            states: config.rooms.iter().map(|_| RoomState::default()).collect(),
            asked: HashMap::new(),
            held: HashMap::new(),
        })
    }

    /// A message has arrived: what has to be delivered?
    ///
    /// `None` if there is nothing to do: the channel belongs to no room, or the
    /// message is already processed, for example because catching up and the
    /// live event overlap. Then nothing changes either.
    ///
    /// What the door has delivered itself it must not pass in again.
    pub async fn message<M: Model + Sync>(
        &mut self,
        model: &M,
        terms: &Terms<'_>,
        msg: &Arrived<'_>,
    ) -> Option<Steps> {
        let config = terms.config;
        let room_index = config.room_index(msg.channel)?;
        if self.store.seen(msg.channel).is_some_and(|seen| seen >= msg.mark) {
            return None;
        }

        // Every message in this conversation pushes an earlier request further
        // out of sight.
        for (room, since) in self.asked.values_mut() {
            if *room == room_index {
                *since += 1;
            }
        }

        // Whoever starts the fish has consented.
        let is_host = config.is_host(msg.author);
        // The consent is for the AI service the request named. After a change
        // of service the fish asks anew.
        let consented = is_host || self.store.has_consented(msg.author, terms.service);
        if consented {
            self.store.settle_service(msg.author, terms.service);
        } else if config.sends_to_ai(msg.channel, msg.author) {
            // Keep ready for the moment of consent (see
            // [`Household::held_back`]). Only where the fish also asks for
            // consent.
            let held = self.held.entry(msg.author.to_owned()).or_default();
            held.push_back(Held { channel: msg.channel.to_owned(), text: msg.text.to_owned() });
            while held.len() > HELD_PER_PERSON {
                held.pop_front();
            }
        }
        let names = call_names(config, msg.author, msg.channel);
        let incoming = Incoming {
            channel: msg.channel,
            author: msg.author,
            text: msg.text,
            consented,
            // The room logic knows no IDs. What the host has entered about
            // this person is passed in here.
            author_gender: config.gender_of(msg.author),
        };
        let house = House { limits: &config.limits, ai_names: &names, today: terms.today };
        let mut tally = self.store.tally();
        let deliveries = converse(
            model,
            &config.rooms[room_index],
            &mut self.states[room_index],
            &mut tally,
            &house,
            &incoming,
            is_host,
        )
        .await;

        // The request goes to the writer's table, even if the fish writes
        // nothing else there: after all it translates the sentences for other
        // tables. It is left out only where the fish would never give anything
        // from this person to the AI anyway (see `Config::sends_to_ai`). At the
        // first sentence of a run, and again as soon as the request is out of
        // sight (see [`ASK_AGAIN_AFTER`]).
        let due = self
            .asked
            .get(msg.author)
            .is_none_or(|(_, since)| *since >= ASK_AGAIN_AFTER);
        let ask_consent = if !consented && config.sends_to_ai(msg.channel, msg.author) && due {
            self.asked.insert(msg.author.to_owned(), (room_index, 0));
            Some(consent_request(model, terms, msg.channel, msg.author, &mut tally).await)
        } else {
            None
        };

        // If something went out untranslated because the budget is empty, the
        // host learns of it, once per exhaustion.
        let tell_host = if budget_ran_out(&deliveries) && tally.notice_due(&config.limits) {
            let step = config.limits.translation_tokens_per_day;
            Some(HostNotice {
                text: budget_notice(tally.allowed_today(&config.limits), step),
                raise_label: raise_label(step),
                keep_label: KEEP_LABEL,
            })
        } else {
            None
        };

        self.store.set_tally(&tally);
        self.store.saw(msg.channel, msg.mark);
        Some(Steps { deliveries, ask_consent, tell_host })
    }

    /// Writes the state file. After delivering, not before.
    pub fn save(&self) -> Result<(), String> {
        self.store.save()
    }

    /// Up to where this channel is processed. From there the door catches up
    /// on what was written while the fish was not running.
    pub fn seen(&self, channel: &str) -> Option<u64> {
        self.store.seen(channel)
    }

    /// This person has consented: for themselves and for nobody else, and to
    /// the AI service the request named, no other. Saved at once.
    ///
    /// Nemesus on 19 November 2026: whoever consents should know where their
    /// sentences go. Until 21 November 2026 a consent nevertheless stayed valid
    /// when the host changed the service afterwards.
    pub fn consent(&mut self, user: &str, service: &str) -> Result<(), String> {
        self.store.consent(user, service);
        self.store.save()
    }

    /// Hands in afterwards what this person wrote before consenting: the
    /// translations of their last sentences, for the tables at which they
    /// arrived untranslated. To be called right after [`Household::consent`];
    /// the door delivers the result under the person's name and then says
    /// `save`.
    ///
    /// Only what is new comes back: a translation, or the AI's answer if one
    /// of the sentences addressed it. A sentence that was already in the
    /// language of the other table does not appear a second time, and neither
    /// does one that could not be translated even now: both are already there
    /// in the original.
    ///
    /// Without valid consent nothing comes back, and nothing goes to the AI.
    ///
    /// Named limits: at most [`HELD_PER_PERSON`] sentences, only from this
    /// run, and without attachments. In the conversation context the sentences
    /// handed in afterwards stand behind what has been written in the
    /// meantime.
    pub async fn held_back<M: Model + Sync>(
        &mut self,
        model: &M,
        terms: &Terms<'_>,
        user: &str,
    ) -> Vec<Delivery> {
        if !self.store.has_consented(user, terms.service) {
            return Vec::new();
        }
        let Some(held) = self.held.remove(user) else { return Vec::new() };
        let config = terms.config;
        let mut tally = self.store.tally();
        let mut out = Vec::new();
        for item in &held {
            // The profile cannot have changed since the sentence, but a channel
            // without a room would still be no reason to fail here.
            let Some(room_index) = config.room_index(&item.channel) else { continue };
            let names = call_names(config, user, &item.channel);
            let house = House { limits: &config.limits, ai_names: &names, today: terms.today };
            let incoming = Incoming {
                channel: &item.channel,
                author: user,
                text: &item.text,
                consented: true,
                author_gender: config.gender_of(user),
            };
            let deliveries = converse(
                model,
                &config.rooms[room_index],
                &mut self.states[room_index],
                &mut tally,
                &house,
                &incoming,
                config.is_host(user),
            )
            .await;
            out.extend(
                deliveries
                    .into_iter()
                    .filter(|d| d.mark == Mark::Translated || d.from == Sender::Assistant),
            );
        }
        self.store.set_tally(&tally);
        out
    }

    /// The host wants to raise today's budget. Adds exactly one daily amount,
    /// but only if it is used up: a double click does not raise twice. What
    /// comes back is the answer to the host and whether saving succeeded.
    ///
    /// Whether it is really the host who asks is checked by the door: it knows
    /// who presses.
    pub fn raise(&mut self, terms: &Terms<'_>) -> (String, Result<(), String>) {
        let limits = &terms.config.limits;
        let mut tally = self.store.tally();
        // Since the notice went out, a new day may have begun.
        tally.start_day(terms.today);
        let raised = tally.raise(limits);
        let (allowed, left) = (tally.allowed_today(limits), tally.tokens_left(limits));
        self.store.set_tally(&tally);
        let saved = self.store.save();
        let text =
            if raised { raised_notice(allowed, left) } else { nothing_to_raise(allowed, left) };
        (text, saved)
    }

    /// Who has to be told now that they are invited: once per person, at their
    /// table. `None` if nothing is due and nobody has to be forgotten; then the
    /// state file stays as it is.
    ///
    /// The wording is given by `texts::invitation`. The door delivers it and
    /// then says with [`Household::invitations_told`] whom it has reached.
    pub fn invitations(&self, config: &Config) -> Option<Invitations> {
        let (now, kept) = due(config, self.store.told());
        if now.is_empty() && kept == *self.store.told() {
            return None;
        }
        Some(Invitations { due: now, kept })
    }

    /// Remembers whom the announcement has reached, and saves. Whoever it has
    /// not reached stays unremembered: the next start tries again.
    pub fn invitations_told(
        &mut self,
        pending: Invitations,
        reached: &[String],
    ) -> Result<(), String> {
        let mut told = pending.kept;
        told.extend(reached.iter().cloned());
        self.store.set_told(told);
        self.store.save()
    }
}

/// The call names under which this person can address the AI at this
/// channel. For someone this fish is not there for, there are none (see
/// [`Config::may_ask`]): what they write is then an ordinary message, even
/// if it begins with the call name. No question goes to the AI, and none is
/// counted.
fn call_names<'a>(config: &'a Config, user: &str, channel: &str) -> Vec<&'a str> {
    if config.may_ask(user, channel) {
        config.ai_names.iter().map(String::as_str).collect()
    } else {
        Vec::new()
    }
}

/// The request for consent in the language of the table.
///
/// In German, English and Russian the request is fixed in the program: it
/// costs nothing and arrives even when the AI fails. For every other
/// language the AI translates the English version, as it did for all until
/// 20 November 2026.
async fn consent_request<M: Model + Sync>(
    model: &M,
    terms: &Terms<'_>,
    channel: &str,
    author: &str,
    tally: &mut Tally,
) -> String {
    let config = terms.config;
    let lang = config.lang_of(channel).unwrap_or("English");
    // The wording depends on the door of this table: at Matrix the table is a
    // room, and the server does not belong to the host.
    let door = config.door_of(channel).unwrap_or(config.door);
    if let Some(tongue) = known_tongue(lang) {
        return consent_text_at(door, tongue, terms.service);
    }
    let base = consent_text_at(door, Tongue::English, terms.service);
    let request = Request {
        speaker: "fish",
        text: &base,
        target_lang: lang,
        pass_through: &[],
        context: &[],
        writer_gender: None,
        // The request addresses the person who has just written: first what is
        // given for them, otherwise what is given for the seat.
        reader_gender: config.gender_for(author, channel),
        // Decided by Nemesus on 19 November 2026: the greeting uses the familiar
        // form ("du").
        informal: true,
        // The request addresses a guest about whom the fish knows nothing yet;
        // an entered form of address applies to what people write to them.
        reader_formality: None,
    };
    // This translation also counts against the translation pot. If it is
    // empty, the fish asks in English.
    let meter = Metered::new(model, tally.tokens_left(&config.limits));
    let translated = translate(&meter, &request).await;
    tally.spend(meter.used());
    match translated {
        Ok(Outcome::Translated(text)) => text,
        // Rather ask in English than not at all.
        _ => base,
    }
}
