//! Rusty Fish, the Discord door.
//!
//! The door is thin. What a room is and who gets what in which language is in
//! `rusty-fish-room`. The profile, what the fish remembers, its fixed texts and
//! the course of a message are in `rusty-fish-house`. Here is only what is
//! peculiar to Discord: the connection, handing messages in, posting deliveries
//! under the writer's name, buttons, the mention of the bot, catching up on
//! what was missed.

pub mod buttons;
pub mod door;
pub mod mention;
pub mod render;
