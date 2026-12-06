//! The three languages in which the fish itself speaks.
//!
//! What people write to each other, the AI translates into every language. What
//! the fish itself says (a refusal, a grey line under an untranslated message,
//! the request for consent) is, by contrast, fixed in the program, in German,
//! English and Russian. A fixed text needs no AI and therefore also arrives
//! when the AI fails or the budget is empty.
//!
//! Decided by Nemesus on 20 November 2026 (translated from German): "From that
//! it would then follow that we set the thing up in three languages. (With
//! Bismarck those were German and English, with Rusty Fish they would be
//! German, English (default) and Russian."
//!
//! Named limit: no native speaker has checked the Russian yet.

/// One of the three languages of the fixed texts. English is the fallback for
/// any other language of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tongue {
    German,
    English,
    Russian,
}

/// Maps the language of a table to one of the three languages.
///
/// In the profile the language is free text, the way a person types it:
/// "German", "Deutsch", "de", "Русский". The usual spellings are recognised;
/// everything else gets English.
pub fn tongue_of(lang: &str) -> Tongue {
    known_tongue(lang).unwrap_or(Tongue::English)
}

/// Like [`tongue_of`], but without the fallback: `None` if the language is none
/// of the three. Used where another language should not simply get English but
/// a translation by the AI.
pub fn known_tongue(lang: &str) -> Option<Tongue> {
    let word = lang.trim().to_lowercase();
    // A region suffix such as "de-AT" or "ru_RU" does not change the language.
    let head = word.split(['-', '_']).next().unwrap_or("");
    match head {
        "german" | "deutsch" | "de" | "deu" | "ger" | "немецкий" => Some(Tongue::German),
        "english" | "englisch" | "en" | "eng" | "английский" => Some(Tongue::English),
        "russian" | "russisch" | "ru" | "rus" | "русский" => Some(Tongue::Russian),
        _ => None,
    }
}

/// The refusal when a guest has no questions left for today.
pub fn no_questions_left(tongue: Tongue) -> &'static str {
    match tongue {
        Tongue::German => {
            "Ich kann gerade nicht antworten: Deine Fragen an mich sind für heute aufgebraucht."
        }
        Tongue::English => crate::NO_QUESTIONS_LEFT,
        Tongue::Russian => {
            "Сейчас я не могу ответить: твои вопросы ко мне на сегодня закончились."
        }
    }
}

/// The beginning of the notice when the AI could not answer. After it follow a
/// colon and the reason as the service reports it.
pub fn no_answer(tongue: Tongue) -> &'static str {
    match tongue {
        Tongue::German => "Ich konnte nicht antworten",
        Tongue::English => crate::NO_ANSWER,
        Tongue::Russian => "Мне не удалось ответить",
    }
}
