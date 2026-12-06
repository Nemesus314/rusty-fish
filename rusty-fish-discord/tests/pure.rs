//! Tests of the parts of the door that get by without a connection to Discord:
//! the mention of the bot, the grey line, the length of a message and the names
//! a webhook may bear.

use rusty_fish_discord::mention::{mention_as_call, mention_question};
use rusty_fish_discord::render::{
    MESSAGE_LIMIT, chunks, hook_name, hook_name_from, render, render_in,
};
use rusty_fish_house::config::Door;
use rusty_fish_house::texts::{consent_text_in, invitation};
use rusty_fish_room::tongue::Tongue;
use rusty_fish_room::{BUDGET_USED_UP, Delivery, Mark, Reason, Sender};

const ALL: [Tongue; 3] = [Tongue::German, Tongue::English, Tongue::Russian];

fn delivery(text: &str, mark: Mark) -> Delivery {
    Delivery { channel: "222".to_owned(), text: text.to_owned(), mark, from: Sender::Writer }
}

// --- the buttons, since one fish serves several profiles ---------------------

#[test]
fn a_budget_button_says_which_profile_it_belongs_to() {
    use rusty_fish_discord::buttons::{Budget, budget_id, budget_of};

    let raise = budget_id(Budget::Raise, Some("tea-time"));
    let keep = budget_id(Budget::Keep, Some("tea-time"));
    assert_ne!(raise, keep);
    assert_eq!(budget_of(&raise), Some((Budget::Raise, Some("tea-time"))));
    assert_eq!(budget_of(&keep), Some((Budget::Keep, Some("tea-time"))));
    // Two profiles, two different buttons: a click raises only one.
    assert_ne!(raise, budget_id(Budget::Raise, Some("probe")));
    // Discord takes at most 100 characters for the ID of a button, and a
    // profile name has at most 40.
    assert!(budget_id(Budget::Raise, Some(&"n".repeat(40))).chars().count() <= 100);
}

#[test]
fn a_button_without_a_profile_is_still_understood() {
    use rusty_fish_discord::buttons::{Budget, budget_id, budget_of};

    // This is what the button is called with a fish with a single settings file
    // and on notices from before 21 November 2026.
    assert_eq!(budget_id(Budget::Raise, None), "rusty-fish-raise");
    assert_eq!(budget_of("rusty-fish-raise"), Some((Budget::Raise, None)));
    assert_eq!(budget_of("rusty-fish-keep"), Some((Budget::Keep, None)));
}

#[test]
fn what_is_no_budget_button_is_none() {
    use rusty_fish_discord::buttons::{CONSENT, budget_of};

    assert_eq!(budget_of(CONSENT), None);
    assert_eq!(budget_of("rusty-fish-raise:"), None, "a colon without a name");
    assert_eq!(budget_of("someone-elses-button:tea"), None);
    assert_eq!(budget_of(""), None);
}

// --- the real mention --------------------------------------------------------

#[test]
fn a_mention_of_the_bot_at_the_start_is_a_question() {
    assert_eq!(mention_question("<@42> wie spät ist es?", 42), Some("wie spät ist es?"));
    // The old spelling with an exclamation mark.
    assert_eq!(mention_question("<@!42> как дела?", 42), Some("как дела?"));
    assert_eq!(mention_question("   <@42>   hallo  ", 42), Some("hallo"));
    assert_eq!(mention_question("<@42>, hallo", 42), Some("hallo"));
    assert_eq!(mention_question("<@42>: hallo", 42), Some("hallo"));
    // The code ends by itself; a space after it is not needed.
    assert_eq!(mention_question("<@42>hallo", 42), Some("hallo"));
}

#[test]
fn other_mentions_are_no_question() {
    assert_eq!(mention_question("hallo <@42>, wie geht es?", 42), None, "middle of a sentence");
    assert_eq!(mention_question("<@43> hallo", 42), None, "another user");
    assert_eq!(mention_question("<@420> hallo", 42), None, "an id that only starts the same");
    assert_eq!(mention_question("<@4> hallo", 42), None);
    assert_eq!(mention_question("<@&42> hallo", 42), None, "a role");
    assert_eq!(mention_question("<#42> hallo", 42), None, "a channel");
    assert_eq!(mention_question("<@42>", 42), None, "nothing asked");
    assert_eq!(mention_question("<@42> , : ", 42), None, "nothing asked");
    assert_eq!(mention_question("<@42 hallo", 42), None, "not closed");
    assert_eq!(mention_question("hallo", 42), None);
    assert_eq!(mention_question("", 42), None);
    // As long as the bot does not know its own ID, nothing addresses it.
    assert_eq!(mention_question("<@0> hallo", 0), None);
}

#[test]
fn the_room_gets_the_call_name_instead_of_the_discord_code() {
    assert_eq!(
        mention_as_call("<@42> wie spät ist es?", 42, "Fish").as_deref(),
        Some("Fish, wie spät ist es?")
    );
    assert_eq!(mention_as_call("<@!42>: как дела?", 42, "Fish").as_deref(), Some("Fish, как дела?"));
    assert_eq!(mention_as_call("hallo <@42>", 42, "Fish"), None);
    assert_eq!(mention_as_call("<@43> hallo", 42, "Fish"), None);
    // What comes out of this, the core's rule for addressing understands.
    let handed = mention_as_call("<@42> hallo?", 42, "Fish").unwrap();
    assert_eq!(rusty_fish_core::addressed_any(&handed, &["Fish", "Фиш"]), Some("hallo?"));
}

// --- what a delivery looks like -----------------------------------------------

#[test]
fn a_notice_is_shown_as_it_is() {
    assert_eq!(render(&delivery("No questions left.", Mark::Notice)), "No questions left.");
}

#[test]
fn a_translation_and_a_fitting_original_carry_no_note() {
    assert_eq!(render(&delivery("Привет", Mark::Translated)), "Привет");
    assert_eq!(render(&delivery("See you", Mark::Original)), "See you");
}

#[test]
fn an_untranslated_message_says_why() {
    let no_consent = render(&delivery("Привет", Mark::Untranslated(Reason::NoConsent)));
    assert!(no_consent.starts_with("Привет\n-# "), "got {no_consent:?}");
    assert!(no_consent.contains("not translated"));

    let failed =
        render(&delivery("Hallo", Mark::Untranslated(Reason::Failed("HTTP 429: quota".into()))));
    assert!(failed.starts_with("Hallo\n-# "), "got {failed:?}");
    assert!(failed.contains("HTTP 429: quota"));
}

#[test]
fn a_long_reason_is_cut_but_the_message_never_is() {
    let long = "x".repeat(500);
    let out = render(&delivery("Hallo", Mark::Untranslated(Reason::Failed(long))));
    assert!(out.starts_with("Hallo\n"));
    assert!(out.chars().count() < 250, "the note must stay short: {}", out.chars().count());
}

#[test]
fn chunks_lose_nothing_and_respect_the_limit() {
    let text = "я".repeat(25) + "\n" + &"b".repeat(30);
    let parts = chunks(&text, 10);
    assert!(parts.iter().all(|p| p.chars().count() <= 10));
    assert_eq!(parts.concat(), text);
    assert_eq!(chunks("short", 10), ["short"]);
    assert!(chunks("", 10).is_empty());
}

#[test]
fn hook_names_are_ones_discord_accepts() {
    assert_eq!(hook_name("Robin"), "Robin");
    assert_eq!(hook_name("  "), "Guest");
    assert!(!hook_name("Discord Fan").to_lowercase().contains("discord"));
    assert!(!hook_name("clyde").to_lowercase().contains("clyde"));
    assert_eq!(hook_name(&"ä".repeat(200)).chars().count(), 80);
}

/// Decided by Nemesus on 23 November 2026: whoever writes in a Matrix room
/// appears at Discord with the door after the name.
#[test]
fn a_writer_from_another_door_carries_that_door_behind_the_name() {
    assert_eq!(hook_name_from("Robin", Door::Matrix), "Robin (Matrix)");
    assert_eq!(hook_name_from("  ", Door::Matrix), "Guest (Matrix)");
    // A long name is shortened, not the addition.
    let long = hook_name_from(&"ä".repeat(200), Door::Matrix);
    assert_eq!(long.chars().count(), 80);
    assert!(long.ends_with(" (Matrix)"), "got {long}");
    // Here too no word that Discord forbids in names.
    assert!(!hook_name_from("Discord Fan", Door::Matrix).to_lowercase().contains("discord"));
}

// --- the grey line in three languages ----------------------------------------

#[test]
fn a_translation_carries_no_note_in_any_language() {
    for tongue in ALL {
        assert_eq!(render_in(&delivery("Привет", Mark::Translated), tongue), "Привет");
        assert_eq!(render_in(&delivery("See you", Mark::Original), tongue), "See you");
        assert_eq!(render_in(&delivery("A notice.", Mark::Notice), tongue), "A notice.");
    }
}

#[test]
fn the_grey_line_speaks_the_language_of_the_table() {
    let no_consent = delivery("Привет", Mark::Untranslated(Reason::NoConsent));
    let en = render_in(&no_consent, Tongue::English);
    assert_eq!(en, render(&no_consent), "English is what it always said");
    let de = render_in(&no_consent, Tongue::German);
    assert!(de.starts_with("Привет\n-# nicht übersetzt: "), "got {de:?}");
    assert!(de.contains("zugestimmt"));
    let ru = render_in(&no_consent, Tongue::Russian);
    assert!(ru.starts_with("Привет\n-# не переведено: "), "got {ru:?}");
    assert!(ru.contains("соглас"));
}

#[test]
fn a_used_up_budget_is_said_in_the_language_of_the_table() {
    let out = delivery("Hallo", Mark::Untranslated(Reason::Failed(BUDGET_USED_UP.to_owned())));
    assert_eq!(render_in(&out, Tongue::English), render(&out));
    let de = render_in(&out, Tongue::German);
    assert!(de.starts_with("Hallo\n-# nicht übersetzt: "), "got {de:?}");
    assert!(de.contains("Kontingent") && !de.contains("budget"), "got {de:?}");
    let ru = render_in(&out, Tongue::Russian);
    assert!(ru.starts_with("Hallo\n-# не переведено: "), "got {ru:?}");
    assert!(ru.contains("лимит") && !ru.contains("budget"), "got {ru:?}");
}

#[test]
fn any_other_reason_stays_as_the_service_gave_it() {
    let out = delivery("Hallo", Mark::Untranslated(Reason::Failed("HTTP 429: quota".into())));
    assert_eq!(render_in(&out, Tongue::German), "Hallo\n-# nicht übersetzt: HTTP 429: quota");
    assert_eq!(render_in(&out, Tongue::Russian), "Hallo\n-# не переведено: HTTP 429: quota");
    assert_eq!(render_in(&out, Tongue::English), "Hallo\n-# not translated: HTTP 429: quota");
    // The reason is shortened, the message never.
    let long = delivery("Hallo", Mark::Untranslated(Reason::Failed("x".repeat(500))));
    for tongue in ALL {
        let text = render_in(&long, tongue);
        assert!(text.starts_with("Hallo\n") && text.chars().count() < 250);
    }
}

#[test]
fn every_fixed_text_fits_into_one_discord_message() {
    let service = "a-rather-long-host-name.of-some-ai-service.example";
    for tongue in ALL {
        assert!(consent_text_in(tongue, service).chars().count() < MESSAGE_LIMIT);
        assert!(invitation(tongue, Some(&"z".repeat(5000))).chars().count() < MESSAGE_LIMIT);
    }
}
