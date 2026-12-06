//! What the fish itself says: its fixed texts. Pure, no network.
//!
//! How a text looks at a door (a grey line, a button, the length of a
//! message) is decided by the door. Here is only the wording.

use crate::config::Door;
use rusty_fish_room::tongue::Tongue;
use rusty_fish_room::{BUDGET_USED_UP, Mark, Reason};

// ---------------------------------------------------------------------------
// The notice to the host when the translation budget is empty
//
// Nemesus on 19 November 2026 (translated from German): "My idea would be a
// system message that goes only to the host. Right away with the question
// whether it should be raised again by the same amount, naming the amount".
// ---------------------------------------------------------------------------

/// A number with thousands separators, as is usual in English: 100,000.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The direct message to the host. `allowed` is what was allowed in total
/// today, `step` the configured daily amount by which it would be raised.
/// Tokens are named, not money: the fish does not know the providers' prices.
pub fn budget_notice(allowed: u64, step: u64) -> String {
    format!(
        "Rusty Fish: today's translation budget of {} tokens is used up. Messages still \
         arrive, untranslated and marked. Do you want to raise today's budget by another {} \
         tokens?",
        grouped(allowed),
        grouped(step)
    )
}

/// Label of the button for raising, with the amount.
pub fn raise_label(step: u64) -> String {
    format!("Raise by {}", grouped(step))
}

/// Label of the button with which the host leaves it at that.
pub const KEEP_LABEL: &str = "Leave it";

/// Confirmation after raising, with the new figures for the day.
pub fn raised_notice(allowed: u64, left: u64) -> String {
    format!(
        "Raised. Today's translation budget is now {} tokens, {} of them are left. \
         Translation continues with the next message.",
        grouped(allowed),
        grouped(left)
    )
}

/// Answer when there is nothing to raise: a second click, or a new day has
/// begun in the meantime.
pub fn nothing_to_raise(allowed: u64, left: u64) -> String {
    format!(
        "Nothing to raise: {} of today's {} tokens are still left.",
        grouped(left),
        grouped(allowed)
    )
}

/// Answer when the host leaves it at that.
pub const KEPT_NOTICE: &str = "Left as it is. Messages keep arriving, untranslated and marked, \
    until the new day begins (UTC).";

/// Answer to someone who is not the host and presses anyway.
pub const NOT_THE_HOST: &str = "Only the host can decide this.";

/// The name of the AI service as a person recognises it: the hostname from
/// the address, without protocol and path.
pub fn service_name(base_url: &str) -> String {
    let url = base_url.trim();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest).to_owned()
}

/// The text with which the fish asks for consent, in English. In German and
/// Russian it exists as a fixed text ([`consent_text_in`]). For every other
/// language this version is translated by the AI; it contains no word of a
/// person, which is why it may go to the AI before consent.
///
/// Decided by Nemesus on 19 November 2026 ("Yes, add it", translated from
/// German): the request says that the host has chosen the AI service, and
/// names it. Whoever consents should know where their sentences go.
pub fn consent_text(service: &str) -> String {
    consent_text_at(Door::Discord, Tongue::English, service)
}

/// The words in which the fixed texts differ from door to door.
///
/// Since 22 November 2026, with the Matrix door. At Discord a table stands
/// in a channel on the host's server. At Matrix it is a room, and the server
/// usually belongs to someone else: "the host of this server" would point at
/// the wrong person there. The "OK" button is, at Matrix, a sign below the
/// message that one taps.
struct Words {
    /// "In this channel", at the start of the sentence.
    here: &'static str,
    /// Who chose the AI service, fitted into the sentence of the language.
    chosen_by: &'static str,
    /// "Press OK".
    press: &'static str,
    /// "of this channel", as a genitive after "language".
    of_here: &'static str,
}

fn words(door: Door, tongue: Tongue) -> Words {
    match (door, tongue) {
        (Door::Discord, Tongue::English) => Words {
            here: "In this channel",
            chosen_by: "the host of this server",
            press: "Press OK",
            of_here: "of this channel",
        },
        (Door::Matrix, Tongue::English) => Words {
            here: "In this room",
            chosen_by: "the host who runs this bot",
            press: "Press OK below this message",
            of_here: "of this room",
        },
        (Door::Discord, Tongue::German) => Words {
            here: "In diesem Kanal",
            chosen_by: "den der Gastgeber dieses Servers gewählt hat",
            press: "Drücke OK",
            of_here: "dieses Kanals",
        },
        (Door::Matrix, Tongue::German) => Words {
            here: "In diesem Raum",
            chosen_by: "den der Gastgeber gewählt hat, der diesen Bot betreibt",
            press: "Drücke OK unter dieser Nachricht",
            of_here: "dieses Raums",
        },
        (Door::Discord, Tongue::Russian) => Words {
            here: "В этом канале",
            chosen_by: "хозяин этого сервера",
            press: "Нажми OK",
            of_here: "этого канала",
        },
        (Door::Matrix, Tongue::Russian) => Words {
            here: "В этой комнате",
            chosen_by: "хозяин этого бота",
            press: "Нажми OK под этим сообщением",
            of_here: "этой комнаты",
        },
    }
}

// ---------------------------------------------------------------------------
// The fixed texts of the fish in the chat, in three languages
//
// Decided by Nemesus on 20 November 2026 (translated from German): "From
// that it would then follow that we set the thing up in three languages.
// [...] German, English (default) and Russian." The choice follows the
// language of the table where the text appears; every other language gets
// English.
//
// A fixed text needs no AI: it arrives even when the AI fails or the budget
// is empty, and it costs nothing.
//
// Named limit: no native speaker has checked the Russian yet.
// ---------------------------------------------------------------------------

/// The honest marking of a delivery that goes out untranslated, in the
/// language of the table where it appears: for example "not translated:
/// today's translation budget is used up". For everything that needs no
/// marking, `None`.
///
/// The technical reason for an error stays as the service reports it; only
/// the fixed part before it is translated. How the line looks, for example
/// small and grey, is decided by the door.
pub fn untranslated_note(mark: &Mark, tongue: Tongue) -> Option<String> {
    let why: String = match mark {
        Mark::Translated | Mark::Original | Mark::Notice => return None,
        Mark::Untranslated(Reason::NoConsent) => no_consent(tongue).to_owned(),
        Mark::Untranslated(Reason::Failed(why)) => match budget_used_up(tongue) {
            // Recognised by the reason the counter itself sets, as in
            // `rusty_fish_room::budget_ran_out`.
            Some(fixed) if why.contains(BUDGET_USED_UP) => fixed.to_owned(),
            // The reason is shortened, the message never.
            _ => why.chars().take(120).map(|c| if c == '\n' { ' ' } else { c }).collect(),
        },
    };
    Some(format!("{}: {why}", not_translated(tongue)))
}

/// The beginning of the grey line.
fn not_translated(tongue: Tongue) -> &'static str {
    match tongue {
        Tongue::German => "nicht übersetzt",
        Tongue::English => "not translated",
        Tongue::Russian => "не переведено",
    }
}

/// The reason when the writer has not yet consented to the AI. Without "he"
/// or "she": the fish does not know who wrote.
fn no_consent(tongue: Tongue) -> &'static str {
    match tongue {
        Tongue::German => "wer das geschrieben hat, hat der KI-Übersetzung noch nicht zugestimmt",
        Tongue::English => "the writer has not agreed to AI translation yet",
        Tongue::Russian => "пока нет согласия автора на перевод с помощью ИИ",
    }
}

/// The reason when the day's budget is used up. For English `None`: there
/// the reason stays as the counter sets it, it is already English
/// ([`BUDGET_USED_UP`]).
fn budget_used_up(tongue: Tongue) -> Option<&'static str> {
    match tongue {
        Tongue::German => Some("das heutige Kontingent für Übersetzungen ist verbraucht"),
        Tongue::English => None,
        Tongue::Russian => Some("лимит переводов на сегодня исчерпан"),
    }
}

/// The request for consent as a fixed text, in the familiar form ("du"),
/// with the name of the AI service. For every other language the AI
/// translates the English version.
///
/// The three versions say the same as [`consent_text`]: who the fish is,
/// that an AI translates, whose AI it is, that it reads along, that nothing
/// goes to it before consent, what happens until then, and since
/// 21 November 2026: that the last messages are translated after all once
/// consent is given. Whoever consents also consents to that. The button is
/// called "OK" in every language.
///
/// In Russian without a past tense of writing: that would have a gender,
/// and the fish does not know who is reading.
pub fn consent_text_in(tongue: Tongue, service: &str) -> String {
    consent_text_at(Door::Discord, tongue, service)
}

/// The request for consent as it reads at this door. For Discord it is word
/// for word [`consent_text_in`]; the differences are in [`Words`].
pub fn consent_text_at(door: Door, tongue: Tongue, service: &str) -> String {
    let Words { here, chosen_by, press, .. } = words(door, tongue);
    match tongue {
        // Until 19 November 2026 it only said "an AI translates in between. To do
        // that, the AI reads what you write here", without saying whose AI.
        Tongue::English => format!(
            "Hello! I am Rusty Fish, a translation bot. {here} everyone writes in their \
             own language, and an AI translates in between. The AI is an outside service chosen \
             by {chosen_by} ({service}). To translate, it reads what you write here. \
             Nothing you write is sent to it before you agree. {press} to agree. Until then \
             your messages are passed on untranslated; once you agree, the last of them are \
             translated after all."
        ),
        Tongue::German => format!(
            "Hallo! Ich bin Rusty Fish, ein Übersetzungsbot. {here} schreibt jeder in \
             seiner eigenen Sprache, und eine KI übersetzt dazwischen. Die KI ist ein fremder \
             Dienst, {chosen_by} ({service}). Zum Übersetzen \
             liest sie, was du hier schreibst. Nichts von dem, was du schreibst, geht an sie, \
             bevor du zustimmst. {press}, um zuzustimmen. Bis dahin werden deine Nachrichten \
             unübersetzt weitergegeben; nach deiner Zustimmung werden die letzten nachträglich \
             übersetzt."
        ),
        Tongue::Russian => format!(
            "Привет! Я Rusty Fish, бот-переводчик. {here} каждый пишет на своём языке, а \
             ИИ переводит. ИИ — это внешний сервис, который выбрал {chosen_by} \
             ({service}). Чтобы переводить, он читает то, что ты здесь пишешь. Ничего из того, \
             что ты пишешь, не отправляется ему, пока ты не согласишься. {press}, чтобы \
             согласиться. До тех пор твои сообщения передаются без перевода; после твоего \
             согласия последние из них будут переведены."
        ),
    }
}

/// The announcement to an invited person, at their table.
///
/// Nemesus on 20 November 2026 (translated from German): "There should also
/// be the function 'Invite'. And then a tick for who is invited. That could
/// then be announced by system message."
///
/// `host` is the display name of the host, as far as the fish knows it. If
/// it does not know it, nobody is named there. The announcement says who
/// invites, that what the others write appears here, in the language of this
/// table, and who pays for the translation.
///
/// Without "he" or "she" for the host: the fish knows only the host's name.
/// In Russian there is therefore the present tense with a name
/// ("приглашает"), and the impersonal form without a name
/// ("тебя пригласили").
pub fn invitation(tongue: Tongue, host: Option<&str>) -> String {
    invitation_at(Door::Discord, tongue, host)
}

/// The announcement to an invited person as it reads at this door. For
/// Discord it is word for word [`invitation`].
pub fn invitation_at(door: Door, tongue: Tongue, host: Option<&str>) -> String {
    // For the one who reads it, their table is a channel or a room; that is
    // also what the request for consent calls it.
    let of_here = words(door, tongue).of_here;
    match (tongue, shown_name(host)) {
        (Tongue::German, Some(host)) => format!(
            "Hallo! Ich bin Rusty Fish, ein Übersetzungsbot. {host} hat dich eingeladen: Ab jetzt \
             erscheint hier, was die anderen schreiben, in der Sprache {of_here}. Die Kosten \
             der Übersetzung trägt {host}."
        ),
        (Tongue::German, None) => format!(
            "Hallo! Ich bin Rusty Fish, ein Übersetzungsbot. Du bist \
             eingeladen: Ab jetzt erscheint hier, was die anderen schreiben, in der Sprache \
             {of_here}. Die Kosten der Übersetzung trägt, wer dich eingeladen hat."
        ),
        (Tongue::English, Some(host)) => format!(
            "Hello! I am Rusty Fish, a translation bot. {host} has invited you: from now on, what \
             the others write appears here in the language {of_here}. The translation is \
             paid for by {host}."
        ),
        (Tongue::English, None) => format!(
            "Hello! I am Rusty Fish, a translation bot. You have been \
             invited: from now on, what the others write appears here in the language \
             {of_here}. The translation is paid for by the person who invited you."
        ),
        (Tongue::Russian, Some(host)) => format!(
            "Привет! Я Rusty Fish, бот-переводчик. {host} приглашает тебя: теперь всё, что пишут \
             остальные, появляется здесь на языке {of_here}. Перевод оплачивает {host}."
        ),
        (Tongue::Russian, None) => format!(
            "Привет! Я Rusty Fish, бот-переводчик. Тебя пригласили: теперь \
             всё, что пишут остальные, появляется здесь на языке {of_here}. Перевод оплачивает \
             тот, кто тебя пригласил."
        ),
    }
}

/// What the fish says at a table when it is switched on or off.
///
/// Nemesus on 23 November 2026 (translated from German): in a Matrix room
/// the fish stayed in the list of members even when it was off; at
/// matrix.org nobody shows who is online. "Yes, the system message is a good
/// thing. Please build it."
///
/// The line on switching off does not promise that anything is handed in
/// later: that depends on how long the fish is away and whether it was off
/// completely. For every other language the English version is shown.
pub fn switched(tongue: Tongue, on: bool) -> &'static str {
    match (tongue, on) {
        (Tongue::English, true) => "Rusty Fish is switched on and translates here.",
        (Tongue::English, false) => {
            "Rusty Fish is switched off. Until it is back, nothing is translated here."
        }
        (Tongue::German, true) => "Rusty Fish ist eingeschaltet und übersetzt hier.",
        (Tongue::German, false) => {
            "Rusty Fish ist ausgeschaltet. Bis er wieder da ist, wird hier nichts übersetzt."
        }
        (Tongue::Russian, true) => "Rusty Fish включён и переводит здесь.",
        (Tongue::Russian, false) => {
            "Rusty Fish выключен. Пока он не вернётся, здесь ничего не переводится."
        }
    }
}

/// The display name as it may stand in an announcement: on one line and not
/// of any length. An empty name is no name.
///
/// A display name is freely chosen. A line break in it would tear the
/// announcement apart, a very long name would push it over Discord's limit.
fn shown_name(name: Option<&str>) -> Option<String> {
    let one_line = name?.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.is_empty() {
        return None;
    }
    Some(one_line.chars().take(80).collect())
}

/// Splits a text into pieces of at most `limit` characters, as long as a
/// door accepts them. Nothing is lost.
pub fn chunks(text: &str, limit: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let rest = chars.len() - start;
        let mut len = rest.min(limit);
        if rest > limit {
            // Rather cut at a line end or a space than in the middle of a word,
            // as long as that does not make the piece tiny.
            let window = &chars[start..start + limit];
            let cut = window
                .iter()
                .rposition(|c| *c == '\n')
                .or_else(|| window.iter().rposition(|c| *c == ' '));
            if let Some(i) = cut {
                if i + 1 >= limit / 2 {
                    len = i + 1;
                }
            }
        }
        parts.push(chars[start..start + len].iter().collect());
        start += len;
    }
    parts
}
