//! Who should get an announcement about their invitation. Pure, no network.
//!
//! Nemesus on 20 November 2026 (translated from German): "There should also
//! be the function 'Invite'. And then a tick for who is invited. That could
//! then be announced by system message."

use crate::config::Config;
use std::collections::BTreeSet;

/// An announcement that is due: to whom, and at which table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub person: String,
    pub channel: String,
}

/// Whom the fish should tell now that they are invited, and who still counts
/// as notified after that.
///
/// `told` are those who have already been told. What comes back is
/// - the announcements that are due, one per invited person, at their first
///   table in the order of the settings;
/// - who of `told` still counts as notified. Whoever is no longer invited or
///   no longer has a table drops out: if the tick is set again later, the
///   announcement is due again.
///
/// To whom a due announcement was really delivered is added by the door
/// itself. That way a failed delivery is repeated at the next start instead
/// of counting as done.
///
/// The host gets none: the host does not invite themselves. An invited
/// person without a table of their own gets none either: there is no place
/// where anything changes for them.
///
/// Named limit: the fish sees the settings only at start. If the tick is
/// removed and set again without the fish having run once in between, it has
/// seen nothing of the removal and announces nothing again.
pub fn due(config: &Config, told: &BTreeSet<String>) -> (Vec<Due>, BTreeSet<String>) {
    let mut now: Vec<Due> = Vec::new();
    let mut kept = BTreeSet::new();
    for seat in config.rooms.iter().flat_map(|room| room.seats.iter()) {
        let Some(owner) = config.owner_of(&seat.channel) else { continue };
        let invited = config.people.get(owner).is_some_and(|person| person.invited);
        if !invited || owner == config.host {
            continue;
        }
        // What is remembered is the person's key: their ID, otherwise their
        // name. Whoever was notified under their name and only afterwards got
        // an ID still counts as notified.
        let told_by_name = config.name_of(owner).is_some_and(|name| told.contains(name));
        if told.contains(owner) || told_by_name {
            kept.insert(owner.to_owned());
        } else if !now.iter().any(|due| due.person == owner) {
            now.push(Due { person: owner.to_owned(), channel: seat.channel.clone() });
        }
    }
    (now, kept)
}
