//! The real Discord mention as a way of addressing the AI. Pure, without
//! network.
//!
//! Whoever types `@` in Discord and picks the bot from the list writes `<@ID>`
//! in the text of the message (in old versions `<@!ID>`), with the user ID of
//! the bot. That works with every keyboard, a Cyrillic one too, and therefore
//! counts like the call name at the beginning (decided on 19 November 2026).
//!
//! The room logic knows no Discord codes. The door therefore translates the
//! mention into what the room logic understands: the call name at the
//! beginning. So budget, consent and everything else hold unchanged, and
//! neither the AI nor the other seats get to see the code.

/// Does the text begin with the mention of exactly this bot? If so, the rest
/// after it comes back, the question.
///
/// A mention in the middle of a sentence, the mention of another user or of a
/// role (`<@&ID>`) and a mention without text after it do not address the bot.
pub fn mention_question(text: &str, bot_id: u64) -> Option<&str> {
    // As long as the bot does not know its own ID, nothing addresses it.
    if bot_id == 0 {
        return None;
    }
    let rest = text.trim_start().strip_prefix("<@")?;
    let rest = rest.strip_prefix('!').unwrap_or(rest);
    // The ID must match completely, up to the closing bracket: `<@420>` is not
    // `<@42>`, and `<@&42>` is a role.
    let rest = rest.strip_prefix(bot_id.to_string().as_str())?.strip_prefix('>')?;
    // After the code there may be a comma or a colon, as after the call name.
    // It is not needed: the code ends by itself.
    let question =
        rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == ':').trim_end();
    if question.is_empty() { None } else { Some(question) }
}

/// The text as the room logic gets it: "<@ID> wie spät?" becomes "Fish, wie
/// spät?". Without a mention at the beginning nothing comes back, and the text
/// stays as it is.
pub fn mention_as_call(text: &str, bot_id: u64, name: &str) -> Option<String> {
    let question = mention_question(text, bot_id)?;
    Some(format!("{}, {question}", name.trim()))
}
