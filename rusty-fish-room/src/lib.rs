//! Rusty Fish, the room logic.
//!
//! A room consists of seats. Each seat is a channel with a language. What is
//! written at one seat appears at all other seats in their language. So
//! everyone sees only their own language, although all are in the same
//! conversation.
//!
//! This layer knows nothing of Discord or Matrix. The doors stay thin: they
//! hand messages in and deliver what comes out here. That is why the same logic
//! will later carry the Matrix door too.
//!
//! Two rules are fixed here:
//!
//! - From Bismarck (translated from German): "The fish may cough, but never
//!   swallow the conversation — delivery always, honestly marked." Every
//!   message arrives at every other seat, if need be in the original and with
//!   the reason.
//! - Without the writer's consent, no word of theirs goes to an AI. Nemesus on
//!   18 November 2026 (translated from German): "That we of course let the
//!   other person | the other people know that an AI is reading along is, of
//!   course, a matter of honour."
//!
//! On top of that come the budget and the addressable AI, see [`converse`].

use rusty_fish_core::{
    Ask, Line, Model, ModelError, Outcome, Prompt, Reply, Request, addressed_any, ask, translate,
};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

pub use rusty_fish_core::{Formality, Gender};

pub mod tongue;

/// A seat in the room: one channel, one language. Since 20 November 2026 also:
/// the table of one person.
///
/// Nemesus on 20 November 2026 (translated from German): "whether it would not
/// make more sense to set the mother tongue and the neutral language per
/// Discord number. Then the task would be [...]: Translate everything for a
/// Russian woman, keep away from English."
///
/// This layer still knows no Discord numbers. The door enters here what holds
/// at the table: if the table has an owner, these are the owner's mother tongue
/// (`lang`), the owner's untranslated languages (`neutral`) and the owner's
/// form of address (`reader_gender`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    /// ID of the channel, as the door knows it.
    pub channel: String,
    /// Language of the readers at this seat, as a word ("Russian").
    pub lang: String,
    /// Grammatical gender of the person who usually sits at this seat,
    /// optional. It holds for what is read here, and for what is written here
    /// by someone about whom the door knows nothing of its own (see
    /// [`Incoming::author_gender`]).
    ///
    /// Named limits:
    /// - If several people of different gender sit at one seat, the setting is
    ///   left out. Then the AI chooses by itself as before.
    /// - The reader is always "whoever usually sits here". Who is really
    ///   reading along, the fish does not know: if someone watches at the other
    ///   person's seat, they read sentences there whose form of address is
    ///   meant for the other person.
    pub gender: Option<Gender>,
    /// The form of address of the person this table belongs to, if the door
    /// knows it. For what is read here, it takes precedence over the seat's
    /// setting, see [`Seat::reader`].
    ///
    /// A field of its own and not simply entered in `gender`, because the
    /// seat's setting still holds for whoever writes here and about whom the
    /// door knows nothing of its own. The owner reads at their table; whoever
    /// writes there can be someone else.
    pub reader_gender: Option<Gender>,
    /// How the person this table belongs to is addressed: familiar or
    /// respectful, if the host has entered it for them. Without a setting the
    /// form of address follows the original.
    pub reader_formality: Option<Formality>,
    /// Languages that pass through untranslated at this table. `None` means:
    /// the room's setting holds. An empty list means: everything is translated
    /// here. Not everyone in a large group reads English.
    pub neutral: Option<Vec<String>>,
    /// Does this fish write at this table?
    ///
    /// Nemesus on 20 November 2026 (translated from German): "Imagine we are in
    /// a chat with 10 people who each speak a different language. Every Rusty
    /// Fish would translate for the owner of the API. (Splitting the costs,
    /// similar to Pacioli.)"
    ///
    /// Every fish reads along at all tables, but writes only at those it
    /// serves: its host's and those of the invited people. So every fish
    /// translates with its owner's key, nothing appears twice, and the fish do
    /// not have to know each other.
    pub served: bool,
}

impl Seat {
    /// A table with nothing special: no form of address, the room's
    /// untranslated languages, and this fish serves it.
    pub fn new(channel: &str, lang: &str) -> Seat {
        Seat {
            channel: channel.to_owned(),
            lang: lang.to_owned(),
            gender: None,
            reader_gender: None,
            reader_formality: None,
            neutral: None,
            served: true,
        }
    }

    /// How the person reading at this table is addressed: with the owner's form
    /// of address, otherwise with the seat's, otherwise without a hint.
    pub fn reader(&self) -> Option<Gender> {
        self.reader_gender.or(self.gender)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub seats: Vec<Seat>,
    /// Languages that pass through untranslated.
    pub pass_through: Vec<String>,
    /// How many earlier messages the AI sees as context. Every line adds to the
    /// cost of every translation, hence a setting.
    pub context_lines: usize,
}

/// What the room remembers: the last messages, in the original.
#[derive(Debug, Clone, Default)]
pub struct RoomState {
    recent: VecDeque<(String, String)>,
}

/// A message that was written at a seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming<'a> {
    pub channel: &'a str,
    /// ID of the writer. It never reaches the AI.
    pub author: &'a str,
    pub text: &'a str,
    /// Has the writer consented to an AI reading their sentences?
    pub consented: bool,
    /// Grammatical gender of the writer themselves, if the door knows it for
    /// this person. It takes precedence over the seat's setting.
    ///
    /// Decided on 19 November 2026: both channels stay open to both. Nemesus
    /// (translated from German): "She should by all means be able to see the
    /// channel #tee too and join in." If the gender depended on the seat alone,
    /// whoever writes at the other person's seat would get that person's forms.
    pub author_gender: Option<Gender>,
}

/// How a delivery is to be marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// The text is a translation.
    Translated,
    /// The text is the original, and that is right: it is already in the seat's
    /// language or in an untranslated language.
    Original,
    /// The text is the original although it should have been translated.
    Untranslated(Reason),
    /// A fixed notice from the fish, for example a refusal. Not a contribution
    /// to the conversation.
    Notice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The writer has not yet consented to the AI.
    NoConsent,
    /// The fish coughed. The reason is given with it.
    Failed(String),
}

/// Whom a delivery comes from. The door posts it under the fitting name: the
/// person's or the AI's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender {
    /// The person who wrote the message.
    Writer,
    /// The AI, under the name the host gave it.
    Assistant,
}

/// What is to appear at a seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub channel: String,
    pub text: String,
    pub mark: Mark,
    pub from: Sender,
}

/// Distributes a message to all other seats of the room and afterwards
/// remembers it as context for the following ones.
pub async fn relay<M: Model + Sync>(
    model: &M,
    room: &Room,
    state: &mut RoomState,
    msg: &Incoming<'_>,
) -> Vec<Delivery> {
    let Some(origin) = room.seats.iter().find(|s| s.channel == msg.channel) else {
        return Vec::new();
    };

    // Without consent: deliver, honestly marked, and remember nothing. What is
    // not remembered cannot reach the AI as context later either.
    if !msg.consented {
        return room
            .seats
            .iter()
            // The original, too, goes only to tables this fish serves.
            .filter(|s| s.channel != msg.channel && s.served)
            .map(|s| Delivery {
                channel: s.channel.clone(),
                text: msg.text.to_owned(),
                mark: Mark::Untranslated(Reason::NoConsent),
                from: Sender::Writer,
            })
            .collect();
    }

    let context = state.lines();
    let piece = Piece {
        origin: msg.channel,
        speaker: msg.author,
        writer_gender: writer_gender(msg, origin),
        text: msg.text,
        from: Sender::Writer,
    };
    let out = spread(model, room, &context, &piece).await;
    drop(context);
    state.remember(msg.author, msg.text, room.context_lines);
    out
}

/// The grammatical gender of whoever writes: first the setting for the person,
/// otherwise that of the seat written at, otherwise none.
fn writer_gender(msg: &Incoming<'_>, seat: &Seat) -> Option<Gender> {
    msg.author_gender.or(seat.gender)
}

/// A text on its way to the other seats.
struct Piece<'a> {
    /// The channel where the text originated. It does not go there again.
    origin: &'a str,
    speaker: &'a str,
    /// Gender of the writer, if it is set for the writer themselves or for
    /// their seat. The AI as a writer has none.
    writer_gender: Option<Gender>,
    text: &'a str,
    from: Sender,
}

/// Brings a text to all seats except the one where it originated, each in the
/// seat's language.
async fn spread<M: Model + Sync>(
    model: &M,
    room: &Room,
    context: &[Line<'_>],
    piece: &Piece<'_>,
) -> Vec<Delivery> {
    let text = piece.text;

    // One language, one paid translation, even if several seats read it. This
    // holds only for seats where the same would come out: same language, same
    // untranslated languages and same form of address. "Hast du geschlafen?"
    // reads differently in Russian to a woman than to a man, and an English
    // sentence is left standing only where English is read.
    type Kind = (String, Vec<String>, Option<Gender>, Option<Formality>);
    let mut done: Vec<(Kind, String, Mark)> = Vec::new();
    let mut out = Vec::new();
    // Only to tables this fish serves. For the others, their owner's fish
    // translates, with the owner's key.
    for seat in room.seats.iter().filter(|s| s.channel != piece.origin && s.served) {
        let lang = seat.lang.trim();
        // The table's own untranslated languages, otherwise the room's.
        let untranslated = seat.neutral.as_ref().unwrap_or(&room.pass_through);
        let pass_through: Vec<&str> = untranslated.iter().map(String::as_str).collect();
        // For the comparison it counts which languages they are, not how and in
        // which order they are written.
        let mut same: Vec<String> = untranslated
            .iter()
            .map(|l| l.trim().to_lowercase())
            .filter(|l| !l.is_empty())
            .collect();
        same.sort();
        same.dedup();
        let reader = seat.reader();
        let key: Kind = (lang.to_lowercase(), same, reader, seat.reader_formality);
        let (translated, mark) = match done.iter().find(|(k, _, _)| *k == key) {
            Some((_, translated, mark)) => (translated.clone(), mark.clone()),
            None => {
                let request = Request {
                    speaker: piece.speaker,
                    text,
                    target_lang: lang,
                    pass_through: &pass_through,
                    context,
                    writer_gender: piece.writer_gender,
                    reader_gender: reader,
                    // What people write to each other keeps its form of
                    // address, unless the host has entered one for the reader
                    // at this table.
                    informal: false,
                    reader_formality: seat.reader_formality,
                };
                let (translated, mark) = match translate(model, &request).await {
                    Ok(Outcome::Translated(t)) => (t, Mark::Translated),
                    Ok(Outcome::Skip) => (text.to_owned(), Mark::Original),
                    // The fish coughs: the original goes out, with the reason.
                    Err(e) => (text.to_owned(), Mark::Untranslated(Reason::Failed(e.to_string()))),
                };
                done.push((key, translated.clone(), mark.clone()));
                (translated, mark)
            }
        };
        out.push(Delivery {
            channel: seat.channel.clone(),
            text: translated,
            mark,
            from: piece.from,
        });
    }
    out
}

impl RoomState {
    fn lines(&self) -> Vec<Line<'_>> {
        self.recent.iter().map(|(speaker, text)| Line { speaker, text }).collect()
    }

    fn remember(&mut self, author: &str, text: &str, limit: usize) {
        self.recent.push_back((author.to_owned(), text.to_owned()));
        while self.recent.len() > limit {
            self.recent.pop_front();
        }
    }
}

// ---------------------------------------------------------------------------
// The budget
//
// Nemesus on 18 November 2026 (translated from German): "What would matter here
// is being able to set a limit. Say I am the host... Not that someone keeps
// putting questions to the AI that then run through my API."
//
// Two separate pots per day: tokens for translating the messages of people, and
// questions per guest. Separate, so that questions never empty the pot for
// translating: the conversation itself comes first.
// ---------------------------------------------------------------------------

/// What the host allows per day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Tokens for translating the messages of people, for everyone together.
    pub translation_tokens_per_day: u64,
    /// Questions to the AI per guest. The host themselves has no limit.
    pub questions_per_guest_per_day: u32,
}

impl Default for Limits {
    /// Cautious defaults. 100 000 tokens are roughly enough for a few hundred
    /// messages with context; ten questions per guest stop someone who asks all
    /// the time. Both are estimates, not measurements.
    fn default() -> Self {
        Limits { translation_tokens_per_day: 100_000, questions_per_guest_per_day: 10 }
    }
}

/// The counter of one day. The door keeps it in its state file so that it
/// survives a restart. It holds IDs and numbers, no text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    /// The day that is being counted, as a UTC date ("2026-11-19").
    pub day: String,
    pub translation_tokens: u64,
    pub questions: BTreeMap<String, u32>,
    /// What the host has released today on top of the daily amount.
    pub raised_tokens: u64,
    /// Whether the host has already been notified of the current exhaustion.
    pub host_notified: bool,
}

impl Tally {
    /// How many tokens are allowed today in total: the daily amount that is set
    /// plus what the host has added today.
    pub fn allowed_today(&self, limits: &Limits) -> u64 {
        limits.translation_tokens_per_day.saturating_add(self.raised_tokens)
    }

    /// Is today's budget used up, and would there be something to add? With a
    /// daily amount of zero the host wants no translation; "raise by another 0
    /// tokens" would be nonsense.
    fn used_up(&self, limits: &Limits) -> bool {
        limits.translation_tokens_per_day > 0 && self.tokens_left(limits) == 0
    }

    /// Adds exactly one daily amount, but only if the budget is used up.
    /// Returns whether it was raised. So a double click by the host does not
    /// raise twice.
    ///
    /// Nemesus on 19 November 2026 (translated from German): "Right away with
    /// the question whether it should raise it again by the same amount, naming
    /// the amount".
    pub fn raise(&mut self, limits: &Limits) -> bool {
        if !self.used_up(limits) {
            return false;
        }
        self.raised_tokens = self.raised_tokens.saturating_add(limits.translation_tokens_per_day);
        // A new exhaustion is to be reported again.
        self.host_notified = false;
        true
    }

    /// Is a notice to the host due? True exactly once per exhaustion: the call
    /// remembers that the host was notified.
    pub fn notice_due(&mut self, limits: &Limits) -> bool {
        if self.host_notified || !self.used_up(limits) {
            return false;
        }
        self.host_notified = true;
        true
    }

    /// Starts at zero as soon as the date changes. The date comes from outside
    /// so that this layer needs no clock.
    pub fn start_day(&mut self, today: &str) {
        if self.day != today {
            *self = Tally { day: today.to_owned(), ..Tally::default() };
        }
    }

    /// How many tokens are still free for translating today.
    pub fn tokens_left(&self, limits: &Limits) -> u64 {
        self.allowed_today(limits).saturating_sub(self.translation_tokens)
    }

    pub fn spend(&mut self, tokens: u64) {
        self.translation_tokens = self.translation_tokens.saturating_add(tokens);
    }

    /// May this guest still ask today?
    pub fn may_ask(&self, guest: &str, limits: &Limits) -> bool {
        self.questions.get(guest).copied().unwrap_or(0) < limits.questions_per_guest_per_day
    }

    pub fn asked(&mut self, guest: &str) {
        let count = self.questions.entry(guest.to_owned()).or_insert(0);
        *count = count.saturating_add(1);
    }
}

/// Rough estimate when the provider reports no usage: three characters per
/// token.
fn estimate(chars: usize) -> u64 {
    (chars as u64).div_ceil(3)
}

/// What the AI reports when the translation pot is empty. It appears as the
/// reason on the message delivered untranslated.
pub const BUDGET_USED_UP: &str = "today's translation budget is used up";

/// Did something in these deliveries go out untranslated because the budget was
/// empty? The door asks this in order to notify the host.
pub fn budget_ran_out(deliveries: &[Delivery]) -> bool {
    // Recognised by the reason the counter itself sets. A failure of the
    // provider carries a different reason and does not count here.
    deliveries.iter().any(|d| match &d.mark {
        Mark::Untranslated(Reason::Failed(why)) => why.contains(BUDGET_USED_UP),
        _ => false,
    })
}

/// Counts at the border to the AI, because every call passes there, the failed
/// one too. If nothing is left, no call takes place.
///
/// Named limits:
/// - The limit is soft: it is checked before the call and counted after it. The
///   last call of the day can overdraw the pot.
/// - If the provider reports no usage, it is estimated from the number of
///   characters (three characters per token). That is rough and differs from
///   script to script.
/// - A failed call counts with the estimate of its prompt, because nobody here
///   knows whether the provider charged for it.
pub struct Metered<'a, M> {
    model: &'a M,
    left: u64,
    used: AtomicU64,
}

impl<'a, M> Metered<'a, M> {
    pub fn new(model: &'a M, left: u64) -> Self {
        Metered { model, left, used: AtomicU64::new(0) }
    }

    /// What was used through this counter.
    pub fn used(&self) -> u64 {
        self.used.load(Ordering::Relaxed)
    }
}

impl<M: Model + Sync> Model for Metered<'_, M> {
    async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
        if self.used() >= self.left {
            return Err(ModelError(BUDGET_USED_UP.to_owned()));
        }
        let asked = estimate(prompt.system.chars().count() + prompt.user.chars().count());
        let result = self.model.complete(prompt).await;
        let spent = match &result {
            Ok(reply) => {
                reply.tokens.unwrap_or_else(|| asked + estimate(reply.text.chars().count()))
            }
            Err(_) => asked,
        };
        self.used.fetch_add(spent, Ordering::Relaxed);
        result
    }
}

// ---------------------------------------------------------------------------
// The conversation with budget and addressable AI
// ---------------------------------------------------------------------------

/// The ID under which the AI stands in the room as a speaker. It cannot
/// coincide with any person's ID.
pub const ASSISTANT: &str = "rusty-fish:assistant";

/// The refusal when a guest has no questions left for today, in English. The
/// German and the Russian version are in [`tongue`]; which one is chosen
/// follows the language of the table where the question was asked.
pub const NO_QUESTIONS_LEFT: &str =
    "I can't answer right now: your questions to me for today are used up.";

/// The beginning of the notice when the AI could not answer, in English. The
/// other versions are in [`tongue`].
pub const NO_ANSWER: &str = "I could not answer";

/// What the host has laid down for the room, plus today's date.
#[derive(Debug, Clone)]
pub struct House<'a> {
    pub limits: &'a Limits,
    /// The call names of the AI. The first is the name under which it appears
    /// and which it bears in the prompt; each one counts as addressing it.
    /// Without call names it cannot be addressed.
    pub ai_names: &'a [&'a str],
    /// UTC date, for example "2026-11-19".
    pub today: &'a str,
}

/// A message in the room, with everything that belongs to it:
///
/// 1. It is distributed to the other seats. That counts against the translation
///    pot; if the pot is empty, the message goes out untranslated and marked.
/// 2. If it addresses the AI by name, the AI answers once, in the language of
///    the seat where the question was asked. The answer appears at every seat
///    in that seat's language and is remembered as context like any message.
///
/// The question and the translating of its answer do not go through the
/// translation pot. They are limited by the number of questions per guest.
pub async fn converse<M: Model + Sync>(
    model: &M,
    room: &Room,
    state: &mut RoomState,
    tally: &mut Tally,
    house: &House<'_>,
    msg: &Incoming<'_>,
    is_host: bool,
) -> Vec<Delivery> {
    tally.start_day(house.today);
    let Some(seat) = room.seats.iter().find(|s| s.channel == msg.channel) else {
        return Vec::new();
    };

    // Whether the AI is addressed is decided by a call name at the beginning,
    // not by the AI. Every call name counts; who it is, the first one says.
    let name = house
        .ai_names
        .first()
        .copied()
        .filter(|_| addressed_any(msg.text, house.ai_names).is_some());
    // Without the asker's consent no question goes to the AI either.
    let name = name.filter(|_| msg.consented);
    // Whoever asks at a table this fish does not serve could never read the
    // answer there: the fish writes nothing at such tables. Then there is no
    // question, no call and no counter. The message itself goes to the served
    // tables like any other.
    let name = name.filter(|_| seat.served);
    // What the fish itself says is in the language of the table where it
    // appears.
    let tongue = tongue::tongue_of(&seat.lang);

    // The context of the question is the conversation before it. In a moment
    // the question itself is remembered; it must not be in the prompt twice.
    let before: Vec<(String, String)> = match name {
        Some(_) => state.recent.iter().cloned().collect(),
        None => Vec::new(),
    };

    // 1. The message itself, through the translation pot.
    let meter = Metered::new(model, tally.tokens_left(house.limits));
    let mut out = relay(&meter, room, state, msg).await;
    tally.spend(meter.used());

    // 2. The AI's answer, if it was addressed.
    let Some(name) = name else { return out };
    let notice = |text: String| Delivery {
        channel: msg.channel.to_owned(),
        text,
        mark: Mark::Notice,
        from: Sender::Assistant,
    };

    if !is_host {
        if !tally.may_ask(msg.author, house.limits) {
            out.push(notice(tongue::no_questions_left(tongue).to_owned()));
            return out;
        }
        // Counting happens before the call: a failed attempt, too, can have
        // cost something.
        tally.asked(msg.author);
    }

    let context: Vec<Line<'_>> =
        before.iter().map(|(speaker, text)| Line { speaker, text }).collect();
    let question = Ask {
        name,
        own_speaker: ASSISTANT,
        speaker: msg.author,
        text: msg.text,
        answer_lang: &seat.lang,
        context: &context,
        asker_gender: writer_gender(msg, seat),
    };
    let answer = match ask(model, &question).await {
        Ok(answer) => answer,
        Err(e) => {
            let why: String = e.to_string().chars().take(120).collect();
            // The reason stays as the service reports it.
            out.push(notice(format!("{}: {why}", tongue::no_answer(tongue))));
            return out;
        }
    };

    // At the asker's seat the answer stands as the AI gave it. To the other
    // seats it goes like a person's message, in their language. This does not
    // run through the translation pot: questions must never empty it. It is
    // limited by the number of questions.
    out.push(Delivery {
        channel: msg.channel.to_owned(),
        text: answer.clone(),
        mark: Mark::Original,
        from: Sender::Assistant,
    });
    let context = state.lines();
    let piece = Piece {
        origin: msg.channel,
        speaker: ASSISTANT,
        // Named limit: the AI has no gender set. If it speaks about itself in a
        // language like Russian, it chooses the form.
        writer_gender: None,
        text: &answer,
        from: Sender::Assistant,
    };
    out.extend(spread(model, room, &context, &piece).await);
    drop(context);
    state.remember(ASSISTANT, &answer, room.context_lines);
    out
}
