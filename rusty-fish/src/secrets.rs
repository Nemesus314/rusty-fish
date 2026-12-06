//! Which secrets the fish knows and what they are called.
//!
//! One entry in the store per AI service, named after the ID of the service,
//! plus the token of the Discord bot. The names come from the list of
//! services and are not typed out a second time here.
//!
//! Since 22 November 2026 the access to the fish's Matrix account lies there
//! too. It is not a secret that one pastes: it comes into being at login
//! (`rusty-fish matrix login`) and goes away at logout. That is why it is not
//! among the entries of `key set`, but it is in the report of what is stored.
//!
//! Decided by Nemesus on 20 November 2026 (translated from German): "The
//! option to switch AIs in the profile should stay, though." With only one
//! entry for the AI key, every switch would have replaced the key of the
//! previous service.

use crate::profiles::BOT;
use rusty_fish_providers::Provider;
use serde_json::Value;

/// The entry under which the access to the fish's Matrix account lies.
pub const MATRIX: &str = "matrix";

/// The entries one pastes: first the bot, then the services in the order of
/// the list.
pub fn entries() -> Vec<&'static str> {
    std::iter::once(BOT).chain(Provider::ALL.iter().map(|p| p.id())).collect()
}

/// What an entry is called in messages.
pub fn label(entry: &str) -> String {
    if entry == BOT {
        return "Discord bot token".to_owned();
    }
    if entry == MATRIX {
        return "Matrix account".to_owned();
    }
    match Provider::parse(entry) {
        Ok(provider) => format!("{} API key", provider.label()),
        // Does not happen as long as the command line accepts only known
        // entries; better to show the name than nothing.
        Err(_) => format!("{entry} secret"),
    }
}

/// What `key status --json` prints: for each entry, whether something is
/// stored. `stored` asks the store; a parameter, so the tests do not touch it.
pub fn status(stored: &dyn Fn(&str) -> Result<bool, String>) -> Result<Value, String> {
    let mut status = serde_json::Map::new();
    for entry in entries().into_iter().chain([MATRIX]) {
        status.insert(entry.to_owned(), Value::Bool(stored(entry)?));
    }
    Ok(Value::Object(status))
}

/// The message when the key of a service is missing. It names the command
/// that stores it.
pub fn missing(provider: Provider) -> String {
    format!(
        "{} not stored; run `rusty-fish key set {}` first",
        label(provider.id()),
        provider.id()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_one_entry_for_the_bot_and_one_per_service() {
        assert_eq!(entries(), ["discord", "openai", "xai", "google", "anthropic", "custom"]);
    }

    #[test]
    fn the_old_entry_names_are_unchanged() {
        // Secrets already lie in the store under these two names.
        assert!(entries().contains(&"openai"));
        assert!(entries().contains(&"discord"));
    }

    #[test]
    fn labels_say_what_the_secret_is_for() {
        assert_eq!(label("discord"), "Discord bot token");
        assert_eq!(label("openai"), "ChatGPT (OpenAI) API key");
        assert_eq!(label("anthropic"), "Claude (Anthropic) API key");
        assert_eq!(label("custom"), "Own model or other service API key");
        assert_eq!(label("matrix"), "Matrix account");
    }

    #[test]
    fn the_status_names_every_entry() {
        let status = status(&|entry| Ok(entry == "openai" || entry == "discord")).unwrap();
        let object = status.as_object().unwrap();
        // Six that one pastes, and the access to Matrix.
        assert_eq!(object.len(), 7);
        assert_eq!(status["openai"], true);
        assert_eq!(status["discord"], true);
        for empty in ["xai", "google", "anthropic", "custom", "matrix"] {
            assert_eq!(status[empty], false, "{empty}");
        }
    }

    #[test]
    fn the_matrix_access_is_reported_but_never_pasted() {
        // It comes into being at login; `key set` does not know it.
        assert!(!entries().contains(&MATRIX));
        let status = status(&|entry| Ok(entry == MATRIX)).unwrap();
        assert_eq!(status[MATRIX], true);
    }

    #[test]
    fn a_store_that_cannot_be_read_fails_the_status() {
        assert!(status(&|_| Err("locked".to_owned())).is_err());
    }

    #[test]
    fn a_missing_key_names_the_command_that_stores_it() {
        let message = missing(Provider::Anthropic);
        assert!(message.contains("Claude (Anthropic)"), "got {message}");
        assert!(message.contains("rusty-fish key set anthropic"), "got {message}");
    }
}
