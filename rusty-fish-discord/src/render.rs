//! What a delivery looks like in Discord. Pure, without network.
//!
//! The wording of the fixed texts is in `rusty-fish-house`. Here is only what
//! is peculiar to Discord: the grey line, the length of a message and which
//! names a webhook may bear.

use rusty_fish_house::config::Door;
use rusty_fish_house::texts::untranslated_note;

// Every door needs the splitting of a long text; since 22 November 2026 it is
// in the house and stays reachable here under this name.
pub use rusty_fish_house::texts::chunks;
use rusty_fish_room::Delivery;
use rusty_fish_room::tongue::Tongue;

/// Discord takes at most 2000 characters per message. Some margin in case
/// Discord counts differently from us.
pub const MESSAGE_LIMIT: usize = 1900;

/// Text of a delivery together with its honest mark, in English. The door uses
/// [`render_in`] so that the line is in the language of the table; this here is
/// its English version, as it stood at every table until 20 November 2026.
pub fn render(delivery: &Delivery) -> String {
    render_in(delivery, Tongue::English)
}

/// Text of a delivery together with its honest mark, in the language of the
/// table where it appears. `-# ` is a small grey line in Discord.
pub fn render_in(delivery: &Delivery, tongue: Tongue) -> String {
    match untranslated_note(&delivery.mark, tongue) {
        None => delivery.text.clone(),
        Some(note) => format!("{}\n-# {note}", delivery.text),
    }
}

/// Name under which appears what was written at another door: with the door
/// after it, for example "Robin (Matrix)". So one sees in the channel through
/// which door someone writes (decided by Nemesus on 23 November 2026). A long
/// name is shortened, not the addition.
pub fn hook_name_from(name: &str, door: Door) -> String {
    let suffix = format!(" ({})", door.label());
    let room = HOOK_NAME_LIMIT.saturating_sub(suffix.chars().count());
    let short: String = hook_name(name).chars().take(room).collect();
    format!("{}{suffix}", short.trim_end())
}

/// This is how long the name of a webhook may be at Discord.
const HOOK_NAME_LIMIT: usize = 80;

/// Name under which a delivery appears. Discord refuses some names.
pub fn hook_name(name: &str) -> String {
    let mut out: String = name.trim().chars().take(HOOK_NAME_LIMIT).collect();
    // Discord forbids these words in names of webhooks.
    for banned in ["discord", "clyde"] {
        while let Some(at) = out.to_ascii_lowercase().find(banned) {
            // The second letter is replaced; both words are pure ASCII.
            out.replace_range(at + 1..at + 2, "-");
        }
    }
    if out.trim().is_empty() { "Guest".to_owned() } else { out }
}
