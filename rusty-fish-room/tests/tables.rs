//! Tests of the tables: what holds at a table, which tables a fish serves, and
//! in which language the fish itself speaks. No door, no network.

use rusty_fish_core::{Model, ModelError, Prompt, Reply};
use rusty_fish_room::tongue::{Tongue, no_answer, no_questions_left, tongue_of};
use rusty_fish_room::{
    Delivery, Formality, Gender, House, Incoming, Limits, Mark, NO_ANSWER, NO_QUESTIONS_LEFT,
    Reason, Room, RoomState, Seat, Sender, Tally, converse, relay,
};
use std::future::Future;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

struct Fake {
    answer: Result<String, String>,
    asked: Mutex<Vec<Prompt>>,
}

impl Fake {
    fn says(text: &str) -> Self {
        Fake { answer: Ok(text.to_owned()), asked: Mutex::new(Vec::new()) }
    }

    fn fails(why: &str) -> Self {
        Fake { answer: Err(why.to_owned()), asked: Mutex::new(Vec::new()) }
    }

    fn prompts(&self) -> Vec<Prompt> {
        self.asked.lock().unwrap().clone()
    }

    fn is_question(prompt: &Prompt) -> bool {
        prompt.user.contains("<message ")
    }

    fn questions(&self) -> usize {
        self.prompts().iter().filter(|p| Fake::is_question(p)).count()
    }

    fn translations(&self) -> Vec<Prompt> {
        self.prompts().into_iter().filter(|p| !Fake::is_question(p)).collect()
    }
}

impl Model for Fake {
    async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
        self.asked.lock().unwrap().push(prompt.clone());
        match &self.answer {
            Ok(text) => Ok(Reply { text: text.clone(), tokens: Some(10) }),
            Err(why) => Err(ModelError(why.clone())),
        }
    }
}

fn now<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    match f.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("the fake model must answer at once"),
    }
}

fn from<'a>(channel: &'a str, author: &'a str, text: &'a str) -> Incoming<'a> {
    Incoming { channel, author, text, consented: true, author_gender: None }
}

fn room(seats: Vec<Seat>) -> Room {
    Room { seats, pass_through: vec!["English".to_owned()], context_lines: 5 }
}

fn channels(out: &[Delivery]) -> Vec<&str> {
    out.iter().map(|d| d.channel.as_str()).collect()
}

/// The prompt that was to translate into this language.
fn prompt_into<'a>(prompts: &'a [Prompt], lang: &str) -> &'a Prompt {
    prompts
        .iter()
        .find(|p| p.system.contains(&format!("into {lang}")))
        .unwrap_or_else(|| panic!("no prompt translates into {lang}"))
}

// --- What holds at a table ---------------------------------------------------

#[test]
fn a_table_keeps_its_own_untranslated_languages() {
    let fake = Fake::says("x");
    let room = room(vec![
        Seat::new("de", "German"),
        // For this table nothing stays untranslated.
        Seat { neutral: Some(vec![]), ..Seat::new("ru", "Russian") },
        // This table has no setting of its own: the room's holds.
        Seat::new("ko", "Korean"),
        Seat { neutral: Some(vec!["Spanish".to_owned()]), ..Seat::new("fr", "French") },
    ]);
    let mut state = RoomState::default();
    let out = now(relay(&fake, &room, &mut state, &from("de", "n", "Hallo zusammen")));
    assert_eq!(channels(&out), ["ru", "ko", "fr"]);

    let prompts = fake.prompts();
    let ru = prompt_into(&prompts, "Russian");
    assert!(!ru.system.contains("English"), "nothing stays untranslated here: {}", ru.system);
    let ko = prompt_into(&prompts, "Korean");
    assert!(ko.system.contains("English"), "the room's languages apply: {}", ko.system);
    let fr = prompt_into(&prompts, "French");
    assert!(fr.system.contains("Spanish"), "the table's own languages apply: {}", fr.system);
    assert!(!fr.system.contains("English"), "and replace the room's: {}", fr.system);
}

#[test]
fn tables_share_a_translation_only_when_everything_agrees() {
    let fake = Fake::says("Привет");
    let room = room(vec![
        Seat::new("de", "German"),
        Seat::new("ru1", "Russian"),
        Seat::new("ru2", " russian"),
        // Same language, but different untranslated languages.
        Seat { neutral: Some(vec![]), ..Seat::new("ru3", "Russian") },
        // Same language, but a different form of address.
        Seat { gender: Some(Gender::Female), ..Seat::new("ru4", "Russian") },
        // The order and spelling of the untranslated languages make no
        // difference.
        Seat { neutral: Some(vec![" english ".to_owned()]), ..Seat::new("ru5", "Russian") },
    ]);
    let mut state = RoomState::default();
    let out = now(relay(&fake, &room, &mut state, &from("de", "n", "Hallo")));
    assert_eq!(out.len(), 5);
    assert_eq!(fake.prompts().len(), 3, "one paid translation per kind of table");
}

#[test]
fn the_owners_form_is_for_reading_and_the_seats_form_stays_for_writing() {
    let room = room(vec![
        Seat::new("de", "German"),
        // The seat says "male", but the table belongs to a woman.
        Seat {
            gender: Some(Gender::Male),
            reader_gender: Some(Gender::Female),
            ..Seat::new("ru", "Russian")
        },
    ]);
    let mut state = RoomState::default();

    // What is read here addresses the owner, a woman.
    let fake = Fake::says("x");
    let _ = now(relay(&fake, &room, &mut state, &from("de", "n", "Hast du geschlafen?")));
    let p = fake.prompts().pop().unwrap();
    assert!(p.system.contains("The reader of your translation is a woman"), "got: {}", p.system);

    // Whoever writes here and is unknown to the door keeps the seat's setting.
    let fake = Fake::says("x");
    let _ = now(relay(&fake, &room, &mut state, &from("ru", "a", "Я устал.")));
    let p = fake.prompts().pop().unwrap();
    assert!(p.system.contains("The writer of the text is a man."), "got: {}", p.system);

    // The setting for the person themselves still takes precedence over any
    // setting of the seat.
    let fake = Fake::says("x");
    let mut msg = from("ru", "b", "Я устала.");
    msg.author_gender = Some(Gender::Female);
    let _ = now(relay(&fake, &room, &mut state, &msg));
    let p = fake.prompts().pop().unwrap();
    assert!(p.system.contains("The writer of the text is a woman."), "got: {}", p.system);
}

#[test]
fn without_an_owners_form_the_seats_form_addresses_the_reader() {
    let seat = Seat { gender: Some(Gender::Male), ..Seat::new("ru", "Russian") };
    assert_eq!(seat.reader(), Some(Gender::Male));
    assert_eq!(Seat::new("ru", "Russian").reader(), None);
    let owned = Seat { reader_gender: Some(Gender::Female), ..seat };
    assert_eq!(owned.reader(), Some(Gender::Female));
}

#[test]
fn tables_with_the_same_form_for_the_reader_share_a_translation() {
    // Where the form of address comes from, the owner or the seat, makes no
    // difference.
    let fake = Fake::says("Привет");
    let room = room(vec![
        Seat::new("de", "German"),
        Seat { gender: Some(Gender::Female), ..Seat::new("ru1", "Russian") },
        Seat {
            gender: Some(Gender::Male),
            reader_gender: Some(Gender::Female),
            ..Seat::new("ru2", "Russian")
        },
    ]);
    let mut state = RoomState::default();
    let out = now(relay(&fake, &room, &mut state, &from("de", "n", "Hallo")));
    assert_eq!(out.len(), 2);
    assert_eq!(fake.prompts().len(), 1);
}

// --- Which tables this fish serves -------------------------------------------

fn three_tables() -> Room {
    room(vec![
        Seat::new("de", "German"),
        Seat { served: false, ..Seat::new("ru", "Russian") },
        Seat::new("ko", "Korean"),
    ])
}

#[test]
fn a_table_this_fish_does_not_serve_gets_nothing() {
    let fake = Fake::says("x");
    let mut state = RoomState::default();
    let out = now(relay(&fake, &three_tables(), &mut state, &from("de", "n", "Hallo")));
    assert_eq!(channels(&out), ["ko"]);
    assert_eq!(fake.prompts().len(), 1, "no call for a table that is not served");
}

#[test]
fn what_is_written_at_such_a_table_still_reaches_the_served_ones() {
    let fake = Fake::says("x");
    let mut state = RoomState::default();
    let out = now(relay(&fake, &three_tables(), &mut state, &from("ru", "a", "Привет")));
    assert_eq!(channels(&out), ["de", "ko"]);
    assert!(out.iter().all(|d| d.mark == Mark::Translated));
}

#[test]
fn without_consent_the_original_goes_only_to_served_tables() {
    let fake = Fake::says("x");
    let mut state = RoomState::default();
    let mut msg = from("de", "n", "Hallo");
    msg.consented = false;
    let out = now(relay(&fake, &three_tables(), &mut state, &msg));
    assert_eq!(channels(&out), ["ko"]);
    assert_eq!(out[0].mark, Mark::Untranslated(Reason::NoConsent));
    assert!(fake.prompts().is_empty());
}

struct Setup {
    limits: Limits,
    state: RoomState,
    tally: Tally,
}

impl Setup {
    fn new(questions: u32) -> Self {
        Setup {
            limits: Limits { translation_tokens_per_day: 100_000, questions_per_guest_per_day: questions },
            state: RoomState::default(),
            tally: Tally::default(),
        }
    }

    fn say(&mut self, fake: &Fake, room: &Room, msg: &Incoming<'_>) -> Vec<Delivery> {
        let names = ["Fish"];
        let house = House { limits: &self.limits, ai_names: &names, today: "2026-11-20" };
        now(converse(fake, room, &mut self.state, &mut self.tally, &house, msg, false))
    }
}

#[test]
fn the_ai_answers_only_at_tables_this_fish_serves() {
    let fake = Fake::says("ANSWER");
    let mut s = Setup::new(5);
    let out = s.say(&fake, &three_tables(), &from("de", "guest", "Fish, bist du da?"));
    // The question goes to the served table, the answer to the asker's table
    // and to the served one; the one not served gets nothing.
    assert!(channels(&out).iter().all(|c| *c != "ru"), "got {:?}", channels(&out));
    let answers: Vec<&str> =
        out.iter().filter(|d| d.from == Sender::Assistant).map(|d| d.channel.as_str()).collect();
    assert_eq!(answers, ["de", "ko"]);
}

#[test]
fn a_question_at_a_table_this_fish_does_not_serve_is_not_answered() {
    // The asker could never read the answer at their table. Their message
    // itself goes to the served tables like any other.
    let fake = Fake::says("x");
    let mut s = Setup::new(5);
    let out = s.say(&fake, &three_tables(), &from("ru", "guest", "Fish, ты здесь?"));
    assert_eq!(channels(&out), ["de", "ko"]);
    assert!(out.iter().all(|d| d.from == Sender::Writer));
    assert_eq!(fake.questions(), 0, "no call to the AI");
    assert_eq!(s.tally.questions.get("guest"), None, "and nothing counted");
    assert_eq!(fake.translations().len(), 2);
}

// --- In which language the fish itself speaks --------------------------------

#[test]
fn the_three_languages_are_recognised_however_they_are_written() {
    for word in ["German", "german", " Deutsch ", "de", "DE", "de-AT", "deu", "ger", "Немецкий"] {
        assert_eq!(tongue_of(word), Tongue::German, "{word:?}");
    }
    for word in ["Russian", "russisch", "ru", "RU", "ru_RU", "rus", "Русский", " русский "] {
        assert_eq!(tongue_of(word), Tongue::Russian, "{word:?}");
    }
    for word in ["English", "englisch", "en", "en-GB", "eng", "Английский"] {
        assert_eq!(tongue_of(word), Tongue::English, "{word:?}");
    }
}

#[test]
fn every_other_language_gets_english() {
    for word in ["Korean", "한국어", "fr", "", "   ", "Klingon", "ruanda"] {
        assert_eq!(tongue_of(word), Tongue::English, "{word:?}");
    }
}

#[test]
fn the_fixed_texts_exist_in_all_three_languages() {
    assert_eq!(no_questions_left(Tongue::English), NO_QUESTIONS_LEFT);
    assert_eq!(no_answer(Tongue::English), NO_ANSWER);
    for text in [no_questions_left(Tongue::German), no_answer(Tongue::German)] {
        assert!(text.starts_with("Ich k"), "got {text:?}");
    }
    assert!(no_questions_left(Tongue::Russian).contains("вопрос"));
    assert!(no_answer(Tongue::Russian).contains("ответ"));
    // Three different texts, not the same one three times.
    let all = [Tongue::German, Tongue::English, Tongue::Russian].map(no_questions_left);
    assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
}

#[test]
fn the_refusal_comes_in_the_language_of_the_askers_table() {
    for (channel, tongue) in [("de", Tongue::German), ("ru", Tongue::Russian), ("ko", Tongue::English)] {
        let fake = Fake::says("x");
        let room = room(vec![
            Seat::new("de", "German"),
            Seat::new("ru", "Russian"),
            Seat::new("ko", "Korean"),
        ]);
        let mut s = Setup::new(0);
        let out = s.say(&fake, &room, &from(channel, "guest", "Fish, hello?"));
        let notice = out.iter().find(|d| d.mark == Mark::Notice).expect("a refusal");
        assert_eq!(notice.channel, channel);
        assert_eq!(notice.text, no_questions_left(tongue), "at table {channel}");
    }
}

#[test]
fn a_failed_answer_is_said_in_the_language_of_the_askers_table() {
    struct Half(Fake);
    impl Model for Half {
        async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
            if Fake::is_question(prompt) {
                Err(ModelError("provider down".to_owned()))
            } else {
                self.0.complete(prompt).await
            }
        }
    }
    let half = Half(Fake::says("x"));
    let room = room(vec![Seat::new("de", "German"), Seat::new("ru", "Russian")]);
    let mut state = RoomState::default();
    let mut tally = Tally::default();
    let limits = Limits { translation_tokens_per_day: 100_000, questions_per_guest_per_day: 3 };
    let names = ["Fish"];
    let house = House { limits: &limits, ai_names: &names, today: "2026-11-20" };
    let msg = from("ru", "guest", "Fish, ты здесь?");
    let out = now(converse(&half, &room, &mut state, &mut tally, &house, &msg, false));
    let notice = out.iter().find(|d| d.mark == Mark::Notice).expect("a notice");
    assert!(notice.text.starts_with(no_answer(Tongue::Russian)), "got {:?}", notice.text);
    assert!(notice.text.contains("provider down"), "the reason stays as the service gave it");
}

#[test]
fn a_failed_translation_keeps_its_reason_untouched() {
    // The technical reason stays as the service reports it; only on display is
    // anything translated, and then only the fixed part before it.
    let fake = Fake::fails("HTTP 429: quota");
    let room = room(vec![Seat::new("de", "German"), Seat::new("ru", "Russian")]);
    let mut state = RoomState::default();
    let out = now(relay(&fake, &room, &mut state, &from("de", "n", "Hallo")));
    assert_eq!(out[0].mark, Mark::Untranslated(Reason::Failed("HTTP 429: quota".to_owned())));
}

// --- the form of address at the table, since 23 November 2026 ------------------

#[test]
fn the_owners_formality_goes_with_what_is_read_at_their_table() {
    let room = room(vec![
        Seat::new("de", "German"),
        Seat { reader_formality: Some(Formality::Respectful), ..Seat::new("ko", "Korean") },
    ]);
    let mut state = RoomState::default();

    // What is read at her table addresses her respectfully.
    let fake = Fake::says("x");
    let _ = now(relay(&fake, &room, &mut state, &from("de", "n", "Hast du heute Zeit?")));
    let p = prompt_into(&fake.prompts(), "Korean").clone();
    assert!(p.system.contains("addressed respectfully"), "got: {}", p.system);

    // What she writes goes to the other table without this hint: someone reads
    // there for whom nothing is entered.
    let fake = Fake::says("x");
    let _ = now(relay(&fake, &room, &mut state, &from("ko", "a", "안녕하세요")));
    let p = prompt_into(&fake.prompts(), "German").clone();
    assert!(!p.system.contains("addressed respectfully"), "got: {}", p.system);
    assert!(!p.system.contains("familiar way"), "got: {}", p.system);
}

#[test]
fn tables_with_a_different_formality_get_translations_of_their_own() {
    let room = room(vec![
        Seat::new("de", "German"),
        Seat::new("ko1", "Korean"),
        Seat::new("ko2", "Korean"),
        Seat { reader_formality: Some(Formality::Respectful), ..Seat::new("ko3", "Korean") },
        Seat { reader_formality: Some(Formality::Familiar), ..Seat::new("ko4", "Korean") },
        Seat { reader_formality: Some(Formality::Respectful), ..Seat::new("ko5", "Korean") },
    ]);
    let mut state = RoomState::default();
    let fake = Fake::says("x");
    let out = now(relay(&fake, &room, &mut state, &from("de", "n", "Kommst du mit?")));
    assert_eq!(channels(&out), ["ko1", "ko2", "ko3", "ko4", "ko5"]);
    // Three kinds of table: no setting, respectful, familiar. Tables that are
    // alike share one paid translation.
    let prompts = fake.prompts();
    assert_eq!(prompts.len(), 3, "one paid translation per kind of table");
    assert_eq!(prompts.iter().filter(|p| p.system.contains("addressed respectfully")).count(), 1);
    assert_eq!(prompts.iter().filter(|p| p.system.contains("familiar way")).count(), 1);
    // Where nothing is entered, in a language with levels the everyday polite
    // one holds, and only there.
    let safe = "ordinary polite everyday forms";
    assert_eq!(prompts.iter().filter(|p| p.system.contains(safe)).count(), 1);

    // At a Russian table without an entry there is nothing of that.
    let plain = Room {
        seats: vec![Seat::new("de", "German"), Seat::new("ru", "Russian")],
        pass_through: vec!["English".to_owned()],
        context_lines: 5,
    };
    let fake = Fake::says("x");
    let _ = now(relay(&fake, &plain, &mut RoomState::default(), &from("de", "n", "Kommst du?")));
    assert!(!fake.prompts()[0].system.contains(safe), "got: {}", fake.prompts()[0].system);
}
