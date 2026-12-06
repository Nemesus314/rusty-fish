//! The mention of the fish as a way of addressing it. Pure, without network.
//!
//! Whoever types `@` in a Matrix app and picks the fish from the list writes
//! its display name into the text of the message (in some apps its ID) and,
//! into a separate field of the message, whom they mean. That works with every
//! keyboard and therefore counts like the call name at the start, like the
//! mention in Discord (decided on 19 November 2026).
//!
//! The room logic knows no mentions. The door translates them into what the
//! room logic understands: the call name at the start.

/// Does the text start with a mention of the fish? If so, the rest after it
/// comes back, the question.
///
/// - `mentioned`: the message names the fish in its field for mentions.
/// - `own`: the names under which the fish can stand in the text: its display
///   name in this room, the front part of its ID and the whole ID
///   (`@name:server`).
///
/// The whole ID at the start counts even without the field: it can mean nobody
/// else, and older apps do not set the field. A bare name counts only with the
/// field; otherwise every sentence that happens to start with the fish's
/// display name would address it.
///
/// A mention in the middle of a sentence and one with no text after it do not
/// address the fish.
pub fn mention_question<'a>(text: &'a str, mentioned: bool, own: &[&str]) -> Option<&'a str> {
    let start = text.trim_start();
    // The longest name first: "Rusty Fish" before "Rusty".
    let mut names: Vec<&str> = own.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    for name in names {
        let is_id = name.starts_with('@') && name.contains(':');
        if !mentioned && !is_id {
            continue;
        }
        // A bare name may have an `@` in front of it, the way one types it.
        let candidates = [Some(start), start.strip_prefix('@').filter(|_| !is_id)];
        for candidate in candidates.into_iter().flatten() {
            let Some(rest) = strip_prefix_ignoring_case(candidate, name) else { continue };
            // The name must have ended: "Fishing" is not "Fish".
            if !rest.is_empty() && !rest.starts_with(|c: char| c.is_whitespace() || c == ',' || c == ':')
            {
                continue;
            }
            let question = rest
                .trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == ':')
                .trim_end();
            if !question.is_empty() {
                return Some(question);
            }
        }
    }
    None
}

/// The text as the room logic gets it: "Rusty Fish: wie spät?" becomes "Fish,
/// wie spät?". Without a mention at the start nothing comes back, and the text
/// stays as it is.
pub fn mention_as_call(text: &str, mentioned: bool, own: &[&str], name: &str) -> Option<String> {
    let question = mention_question(text, mentioned, own)?;
    Some(format!("{}, {question}", name.trim()))
}

/// Like `str::strip_prefix`, but ignoring upper and lower case.
fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut rest = text.char_indices();
    for wanted in prefix.chars() {
        let (_, got) = rest.next()?;
        if !got.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
    }
    Some(match rest.next() {
        Some((at, _)) => &text[at..],
        None => "",
    })
}
