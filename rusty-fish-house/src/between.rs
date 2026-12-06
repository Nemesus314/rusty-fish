//! What doors share when a profile stands at more than one: the mixed room.
//! No network.
//!
//! Since 23 November 2026. A conversation can have tables at different doors,
//! for example a Discord channel and a Matrix room. That takes two things:
//!
//! - One household for both doors. It holds the rules, the state file and
//!   the conversation context; its lock lets the profile's messages through
//!   one at a time, whichever door they come through.
//! - A line from door to door ([`Lines`]). The door where something was
//!   written asks the household and delivers what appears at its own tables.
//!   What appears at a table of the other door it hands to that door and
//!   waits until it is delivered: only after that is anything saved.
//!
//! Beyond that the doors do not know each other. They know this line and the
//! door a table stands at (`Config::door_of`).
//!
//! Named limits:
//! - While one door waits for the other, it holds the household's lock. If
//!   the other one hangs on its service, the whole profile waits, not just
//!   one table.
//! - Catching up is done per door. What was written at both doors during a
//!   pause arrives, per door, in the order in which it was written; across
//!   the doors not necessarily.

use crate::config::Door;
use crate::household::{HostNotice, Household};
use rusty_fish_room::Delivery;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Mutex, oneshot};

/// The writer as the door where they wrote knows them. Another door turns
/// that into what it can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    /// The door where they wrote.
    pub door: Door,
    /// The name under which they appear where they wrote.
    pub name: String,
    /// The address of their picture, if there is one that anyone can fetch.
    pub face: Option<String>,
    /// What was attached to their message, as text below it: one line per
    /// attachment with its address, each with a line break before it. Empty if
    /// nothing was attached.
    pub attachments: String,
}

/// What one door hands to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Errand {
    /// Deliveries for tables of the other door.
    Deliver { deliveries: Vec<Delivery>, writer: Writer },
    /// The notice to the host that the budget is empty: the host reads at the
    /// other door.
    TellHost(HostNotice),
}

/// An errand on its way to a door.
pub struct Handed {
    /// The name of the profile it belongs to.
    pub profile: Option<String>,
    pub errand: Errand,
    /// Here the door says whether everything arrived, and if not, why.
    pub done: oneshot::Sender<Result<(), String>>,
}

/// A profile that one door has refused or lost while another one serves it.
/// The program then stops it everywhere: half a room, in which one side
/// writes and the other reads nothing, would be worse than none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub door: Door,
    pub profile: String,
    pub why: String,
}

/// The lines between the doors of a running fish. The program creates them;
/// a door gets its end when it opens.
#[derive(Default)]
pub struct Lines {
    to: RwLock<HashMap<Door, UnboundedSender<Handed>>>,
    refused: RwLock<Option<UnboundedSender<Refused>>>,
}

impl Lines {
    pub fn new() -> Arc<Lines> {
        Arc::new(Lines::default())
    }

    /// The door opens: from now on, what is handed to it arrives at it. An
    /// earlier line to it is closed by that.
    pub fn open(&self, door: Door) -> UnboundedReceiver<Handed> {
        let (to, handed) = unbounded_channel();
        self.to.write().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(door, to);
        handed
    }

    /// The door is closed. Whatever is still handed to it fails and says so.
    pub fn close(&self, door: Door) {
        self.to.write().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&door);
    }

    /// Hands an errand to a door and waits until the door has done it.
    pub async fn hand(
        &self,
        door: Door,
        profile: Option<&str>,
        errand: Errand,
    ) -> Result<(), String> {
        let closed = || format!("the {} door is not open", door.label());
        let (done, answer) = oneshot::channel();
        let handed = Handed { profile: profile.map(str::to_owned), errand, done };
        {
            let to = self.to.read().unwrap_or_else(|poisoned| poisoned.into_inner());
            to.get(&door).ok_or_else(closed)?.send(handed).map_err(|_| closed())?;
        }
        // If the door closes before it answers, the errand is lost.
        answer.await.unwrap_or_else(|_| Err(closed()))
    }

    /// The program wants to hear when a door refuses a shared profile.
    pub fn listen_for_refusals(&self) -> UnboundedReceiver<Refused> {
        let (to, refused) = unbounded_channel();
        *self.refused.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(to);
        refused
    }

    /// A door says that it cannot serve a shared profile.
    pub fn refuse(&self, door: Door, profile: &str, why: &str) {
        let refused = self.refused.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(to) = refused.as_ref() {
            let _ = to.send(Refused { door, profile: profile.to_owned(), why: why.to_owned() });
        }
    }
}

/// A line with nobody at its other end: for a door that runs alone. Nothing
/// ever comes over it.
pub fn no_line() -> UnboundedReceiver<Handed> {
    unbounded_channel().1
}

/// What a profile carries with it at each of its doors when it stands at
/// more than one: the same household and the same lines.
#[derive(Clone)]
pub struct Shared {
    pub house: Arc<Mutex<Household>>,
    pub lines: Arc<Lines>,
}

/// Splits deliveries by the door of their table: first those for `here`,
/// then for each other door its own, in the order in which they came. A
/// channel the profile does not know stays with `here`; there it fails aloud.
pub fn by_door(
    config: &crate::config::Config,
    here: Door,
    deliveries: &[Delivery],
) -> (Vec<Delivery>, Vec<(Door, Vec<Delivery>)>) {
    let mut mine = Vec::new();
    let mut others: Vec<(Door, Vec<Delivery>)> = Vec::new();
    for delivery in deliveries {
        match config.door_of(&delivery.channel) {
            Some(door) if door != here => match others.iter_mut().find(|(d, _)| *d == door) {
                Some((_, list)) => list.push(delivery.clone()),
                None => others.push((door, vec![delivery.clone()])),
            },
            _ => mine.push(delivery.clone()),
        }
    }
    (mine, others)
}
