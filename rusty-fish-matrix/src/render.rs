//! What a delivery looks like in Matrix. Pure, without network.
//!
//! The wording of the fixed texts is in `rusty-fish-house`. Here is only what
//! is particular to Matrix.
//!
//! - In Matrix the fish cannot write under someone else's name; there is
//!   nothing there like the webhooks of Discord. Every delivery is a message
//!   of the fish, and the name of the writer is in front of it.
//! - A message has two forms: plain text and HTML. The apps show the HTML when
//!   they can.
//! - The fish sends as a "notice" (`m.notice`). Matrix knows no mark for bots
//!   on the account; the rule there is: bots send notices and never answer
//!   one. That is how a second fish in the same room recognises what it has to
//!   pass over.

use rusty_fish_house::texts::{chunks, untranslated_note};
use rusty_fish_room::Delivery;
use rusty_fish_room::tongue::Tongue;

/// This many characters of text per message. Matrix accepts an event of up to
/// 65536 bytes, and the text is in it twice, as plain text and as HTML.
pub const MESSAGE_LIMIT: usize = 4000;

/// A message as it goes out: plain text and the same as HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub body: String,
    pub html: String,
}

/// A delivery as one message or, when it is very long, several. In front of
/// each is the name of the one it comes from; the honest marking of an
/// untranslated delivery is under the last one, in the language of the table
/// where it appears.
pub fn render_in(delivery: &Delivery, tongue: Tongue, name: &str) -> Vec<Rendered> {
    let name = shown_name(name);
    let note = untranslated_note(&delivery.mark, tongue);
    let mut parts = chunks(&delivery.text, MESSAGE_LIMIT);
    // Even an empty text is a delivery, for instance when only the marking
    // says something.
    if parts.is_empty() {
        parts.push(String::new());
    }
    let last = parts.len() - 1;
    parts
        .iter()
        .enumerate()
        .map(|(n, part)| {
            let mut body = format!("{name}: {part}");
            let mut html = format!("<strong>{}</strong>: {}", escape(&name), escape(part));
            if let (true, Some(note)) = (n == last, &note) {
                body.push_str(&format!("\n({note})"));
                html.push_str(&format!("<br><em>{}</em>", escape(note)));
            }
            Rendered { body, html }
        })
        .collect()
}

/// A fixed text of the fish, for instance the request for consent: the same
/// text in both forms.
pub fn plain(text: &str) -> Rendered {
    Rendered { body: text.to_owned(), html: escape(text) }
}

/// The name as it may stand in front of a delivery: on one line and not
/// arbitrarily long. A display name is freely chosen; a line break in it would
/// tear the line apart. An empty one becomes "Guest".
pub fn shown_name(name: &str) -> String {
    let one_line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.is_empty() { "Guest".to_owned() } else { one_line.chars().take(80).collect() }
}

/// Text as HTML: the characters that mean something in HTML are escaped, and a
/// line end becomes a break. That way no text of a person can be read as
/// markup.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("<br>"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// The text of a reply without the quote put in front of it.
///
/// Older apps put the sentence a reply answers in front of it, every line with
/// `> ` before it, then an empty line. That is a sentence of another person
/// and would otherwise be translated as the words of the one replying. Newer
/// apps no longer send the quote; then the text stays as it is. To be called
/// only when the message is a reply: a person can also begin with `> `
/// themselves.
pub fn without_quote(body: &str) -> &str {
    let mut rest = body;
    let mut quoted = false;
    while let Some(line_end) = rest.find('\n') {
        let line = &rest[..line_end];
        if line.starts_with("> ") || line == ">" {
            quoted = true;
            rest = &rest[line_end + 1..];
        } else if quoted && line.trim().is_empty() {
            // The empty line after the quote still belongs to it.
            return &rest[line_end + 1..];
        } else {
            break;
        }
    }
    // A quote without an empty line and text after it was not one: cut nothing
    // off.
    body
}
