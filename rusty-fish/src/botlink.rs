//! The link that brings one's own bot onto a Discord server. Pure, without
//! network.
//!
//! Measured on 22 November 2026 in the first run with two fish: if everyone
//! brings their own fish, the bot of the one has to get onto the server of
//! the other. For that one sends a link to the owner of the server. Fischlein
//! put it together by hand for Nemesus; a friend without developer knowledge
//! would have nobody to do that. Nemesus on this (translated from German):
//! "so then my friends would have to send me this link".
//!
//! The link contains only the ID of the bot, no secret. The ID is in the
//! first part of the token, readable for anyone who has the token; the token
//! itself does not leave the program in the process.
//!
//! Named limit: for very old bots (created before 2016) the ID of the bot is
//! not the ID of the application, and the link is wrong. Then only the
//! "Application ID" from the developer portal helps.

/// The four permissions the fish needs, as the number Discord expects in the
/// link: view channels, send messages, read message history, manage
/// webhooks.
pub const PERMISSIONS: u64 = (1 << 10) | (1 << 11) | (1 << 16) | (1 << 29);

/// The ID of the bot, read from its token. `None` if the text does not look
/// like a token from Discord.
pub fn bot_id(token: &str) -> Option<String> {
    let first = token.trim().split('.').next()?;
    let id = String::from_utf8(base64(first)?).ok()?;
    // An ID from Discord: digits, not zero, at most 20 digits long.
    let sound = !id.is_empty()
        && id.len() <= 20
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.bytes().any(|b| b != b'0');
    sound.then_some(id)
}

/// The link for the bot with this ID. Whoever opens it chooses the server
/// and sees the permissions before agreeing.
pub fn link(bot_id: &str) -> String {
    format!(
        "https://discord.com/oauth2/authorize?client_id={bot_id}&scope=bot&permissions={PERMISSIONS}"
    )
}

/// Reads Base64, in the ordinary spelling and in the one for addresses, with
/// or without padding characters at the end. By hand, because it is a few
/// lines and no further library should come into the program for it.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0u32);
    for c in text.trim_end_matches('=').bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // An invented ID and an invented token in the shape Discord gives them.
    // Not a real one.
    const ID: &str = "123456789012345678";
    const TOKEN: &str = "MTIzNDU2Nzg5MDEyMzQ1Njc4.GAbcde.not-a-real-secret_0123456789";

    #[test]
    fn the_id_of_the_bot_is_read_from_the_first_part_of_its_token() {
        assert_eq!(bot_id(TOKEN).as_deref(), Some(ID));
        assert_eq!(bot_id(&format!("  {TOKEN}\n")).as_deref(), Some(ID));
        // With padding characters, as some tools write it.
        assert_eq!(bot_id("MTIzNDU2Nzg5MDEyMzQ1Njc4OQ==.x.y").as_deref(), Some("1234567890123456789"));
    }

    #[test]
    fn what_is_no_token_gives_no_id_instead_of_a_wrong_link() {
        assert_eq!(bot_id(""), None);
        assert_eq!(bot_id("not a token"), None);
        // Base64, but no number behind it.
        assert_eq!(bot_id("aGVsbG8.x.y"), None);
        // Only zeros would not be an ID.
        assert_eq!(bot_id("MDAwMA.x.y"), None);
        assert_eq!(bot_id("!!!.x.y"), None);
    }

    #[test]
    fn the_link_asks_for_exactly_the_four_rights_the_fish_needs() {
        // View channels 1024, send messages 2048, read history 65536, manage
        // webhooks 536870912.
        assert_eq!(PERMISSIONS, 1024 + 2048 + 65_536 + 536_870_912);
        assert_eq!(
            link(ID),
            "https://discord.com/oauth2/authorize?client_id=123456789012345678&scope=bot&permissions=536939520"
        );
    }

    #[test]
    fn the_link_carries_nothing_of_the_secret() {
        let link = link(&bot_id(TOKEN).unwrap());
        assert!(!link.contains("GAbcde") && !link.contains("not-a-real-secret"));
    }
}
