//! The IDs of the buttons the fish sets in Discord. Pure, without network.
//!
//! A click comes back as the ID of the button. Since one fish serves several
//! profiles, a button must be able to say which one it belongs to.
//!
//! - The button under the request for consent does not need that: it is in a
//!   channel, and a channel belongs to exactly one profile.
//! - The buttons on the notice about the empty budget are in a direct message
//!   to the host. There is no channel of a room there, so the ID carries the
//!   name of the profile.

/// The button under the request for consent.
pub const CONSENT: &str = "rusty-fish-consent";

const RAISE: &str = "rusty-fish-raise";
const KEEP: &str = "rusty-fish-keep";

/// What the host can choose on the notice about the empty budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Budget {
    /// Raise by one daily amount.
    Raise,
    /// Leave it at that.
    Keep,
}

/// The ID of a button on the notice about the empty budget. With the name of
/// the profile, if it has one: `rusty-fish-raise:tea-time`.
pub fn budget_id(choice: Budget, profile: Option<&str>) -> String {
    let base = match choice {
        Budget::Raise => RAISE,
        Budget::Keep => KEEP,
    };
    match profile {
        Some(name) => format!("{base}:{name}"),
        None => base.to_owned(),
    }
}

/// Reads the ID of a clicked button: which choice, and for which profile.
/// `None` if it is neither of the two buttons.
///
/// Without a name the button comes from a fish that ran with a single settings
/// file, or from a notice from the time before 21 November 2026.
pub fn budget_of(custom_id: &str) -> Option<(Budget, Option<&str>)> {
    let (base, profile) = match custom_id.split_once(':') {
        Some((base, name)) if !name.is_empty() => (base, Some(name)),
        Some(_) => return None,
        None => (custom_id, None),
    };
    let choice = match base {
        RAISE => Budget::Raise,
        KEEP => Budget::Keep,
        _ => return None,
    };
    Some((choice, profile))
}
