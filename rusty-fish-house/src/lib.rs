//! Rusty Fish, the household.
//!
//! Between the room logic and a door lies what every fish needs, no matter
//! which door it speaks through: the host's profile, what the fish remembers
//! across restarts, its fixed texts in three languages and the course of a
//! message from its arrival to what has to be delivered.
//!
//! Until 21 November 2026 all of this was in the Discord door. Nemesus on that
//! day (translated from German): "But that is exactly why I think it is
//! important to build the fish so that it is already now a basis for Rusty
//! Fish Server and the later CLU573R$." Otherwise a second door would have had
//! to copy it.
//!
//! This layer knows no network. A door passes in what arrived and delivers
//! what comes out here (see [`household`]).
//!
//! Since 22 November 2026 there are two doors, Discord and Matrix. Since
//! 23 November 2026 a profile can have tables at both; what the doors then
//! share is in [`between`]. Named limits:
//! - The reading mark per channel is a number that grows (see `state`). That
//!   is right for Discord. Matrix does not count messages; its door assigns
//!   the number itself. In a profile at two doors both counts stand side by
//!   side, each at its channel.

pub mod between;
pub mod clock;
pub mod config;
pub mod document;
pub mod household;
pub mod invite;
pub mod place;
pub mod served;
pub mod state;
pub mod texts;
