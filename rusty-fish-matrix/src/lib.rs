//! Rusty Fish, the Matrix door.
//!
//! The door is thin, like the one to Discord. What a room is and who gets what
//! in which language is in `rusty-fish-room`. The profile, what the fish
//! remembers, its fixed texts and the course of a message are in
//! `rusty-fish-house`. Here is only what is particular to Matrix: the account
//! and its session, handing messages in, posting deliveries with the name of
//! the writer in front, the signs under a message that take the place of the
//! buttons in Matrix, and the mention of the fish.

pub mod door;
pub mod mention;
pub mod render;
pub mod session;
pub mod signs;
