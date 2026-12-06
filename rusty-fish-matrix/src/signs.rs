//! The signs under a message that take the place of the buttons in Matrix.
//! Pure, without network.
//!
//! Matrix knows no buttons. It knows reactions: small signs under a message
//! that anyone can set with one tap, and that may be not only an emoji but
//! also a short word. The fish itself sets the sign "OK" under its request;
//! whoever agrees taps it. Under the notice about the used-up budget there are
//! two signs with the same words as the buttons in Discord. That way the
//! wording of the request ("Press OK") is right at both doors.
//!
//! So that the fish can match a reaction even after a restart, its own message
//! carries an extra field that says what it asks. When a reaction comes, it
//! fetches the message the reaction points at and reads the field. In an
//! encrypted room the field is encrypted along with it.

use serde_json::{Value, json};

/// The sign under the request for consent. "OK" instead of a sentence: a
/// sentence like "I agree" has a gender in some languages, and the fish does
/// not know who is pressing.
pub const CONSENT_KEY: &str = "OK";

/// The field in a message of the fish that says what it asks.
pub const FIELD: &str = "rusty_fish";

/// What a message of the fish asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// The request for consent. It stands in a room, and that room belongs to
    /// a profile. It remembers the AI service it named: whoever agrees under
    /// an old request after the host has switched the service has not agreed
    /// to the new one.
    Consent { service: String },
    /// The notice to the host that the budget is used up. It stands in a room
    /// with only the host; therefore it names the profile and the words of its
    /// two answers.
    Budget { profile: Option<String>, raise: String, keep: String },
}

/// What the host can choose at the notice about the used-up budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Budget {
    /// Raise by one day's amount.
    Raise,
    /// Leave it at that.
    Keep,
}

impl Ask {
    /// The field as it stands in the message.
    pub fn to_field(&self) -> Value {
        match self {
            Ask::Consent { service } => json!({ "ask": "consent", "service": service }),
            Ask::Budget { profile, raise, keep } => {
                json!({ "ask": "budget", "profile": profile, "raise": raise, "keep": keep })
            }
        }
    }

    /// Reads the field from the content of a message. `None` if it asks
    /// nothing or the field cannot be read.
    pub fn from_content(content: &Value) -> Option<Ask> {
        let field = content.get(FIELD)?;
        match field.get("ask")?.as_str()? {
            "consent" => {
                Some(Ask::Consent { service: field.get("service")?.as_str()?.to_owned() })
            }
            "budget" => Some(Ask::Budget {
                profile: field.get("profile").and_then(Value::as_str).map(str::to_owned),
                raise: field.get("raise")?.as_str()?.to_owned(),
                keep: field.get("keep")?.as_str()?.to_owned(),
            }),
            _ => None,
        }
    }

    /// The signs the fish itself sets under this message, so that one tap is
    /// enough.
    pub fn keys(&self) -> Vec<&str> {
        match self {
            Ask::Consent { .. } => vec![CONSENT_KEY],
            Ask::Budget { raise, keep, .. } => vec![raise, keep],
        }
    }

    /// Does this sign agree to the request, and to the AI service that
    /// translates now?
    pub fn agrees(&self, key: &str, service_now: &str) -> bool {
        matches!(self, Ask::Consent { service } if service == service_now)
            && key.trim() == CONSENT_KEY
    }

    /// Which of the two answers this sign is at the budget notice.
    pub fn budget_choice(&self, key: &str) -> Option<Budget> {
        let Ask::Budget { raise, keep, .. } = self else { return None };
        let key = key.trim();
        if key == raise {
            Some(Budget::Raise)
        } else if key == keep {
            Some(Budget::Keep)
        } else {
            None
        }
    }
}

/// The content of a message of the fish as it goes out: a notice with plain
/// text and HTML that mentions nobody and, if it asks something, with the
/// field for it.
pub fn notice(body: &str, html: &str, ask: Option<&Ask>) -> Value {
    let mut content = json!({
        "msgtype": "m.notice",
        "body": body,
        "format": "org.matrix.custom.html",
        "formatted_body": html,
        // A mirrored message must not call anyone a second time.
        "m.mentions": {},
    });
    if let Some(ask) = ask {
        content[FIELD] = ask.to_field();
    }
    content
}

/// The content of a reaction: this sign under this message.
pub fn reaction(event_id: &str, key: &str) -> Value {
    json!({
        "m.relates_to": { "rel_type": "m.annotation", "event_id": event_id, "key": key }
    })
}
