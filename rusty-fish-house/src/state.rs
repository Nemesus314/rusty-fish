//! What the household must know across restarts: who has consented and up to
//! where each channel is already processed. A small JSON file.
//!
//! No message texts: the fish saves no conversation.

use rusty_fish_room::Tally;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Store {
    #[serde(skip)]
    path: PathBuf,
    #[serde(default)]
    consented: BTreeSet<String>,
    #[serde(default)]
    last_seen: BTreeMap<String, u64>,
    /// The budget of the current day: date, tokens used, questions per guest.
    /// IDs and numbers, no text.
    #[serde(default)]
    day: String,
    #[serde(default)]
    translation_tokens: u64,
    #[serde(default)]
    questions: BTreeMap<String, u32>,
    /// What the host has added today, and whether the host has already been
    /// notified about the current exhaustion.
    #[serde(default)]
    raised_tokens: u64,
    #[serde(default)]
    host_notified: bool,
    /// Whom the fish has already told that they are invited. Only the IDs, so
    /// that the announcement does not come again after a restart.
    ///
    /// When empty the field is not written: as long as nobody has been
    /// invited, the file looks as it did before 20 November 2026, and an older
    /// program that refuses unknown fields still reads it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    invited_told: BTreeSet<String>,
    /// Which AI service someone has consented to, by ID: the name of the
    /// service as the request for consent named it.
    ///
    /// Since 21 November 2026. The request says where the sentences go; if the
    /// host changes the service, the consent does not apply to the new one.
    ///
    /// Whoever is in `consented` but not here consented before the service was
    /// noted (see [`Store::settle_service`]). When empty the field is not
    /// written, for the same reason as `invited_told`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    consented_for: BTreeMap<String, String>,
}

impl Store {
    /// Opens the file. If it is missing, the fish starts empty. If it is
    /// damaged, the fish fails aloud instead of silently forgetting consents.
    pub fn open(path: &Path) -> Result<Store, String> {
        let mut store = if path.exists() {
            let raw = std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            serde_json::from_str::<Store>(&raw)
                .map_err(|e| format!("{} is damaged: {e}", path.display()))?
        } else {
            Store::default()
        };
        store.path = path.to_owned();
        Ok(store)
    }

    /// Has this person consented to this AI service reading their sentences?
    ///
    /// A consent for which no service is noted is valid: it dates from
    /// before 21 November 2026.
    pub fn has_consented(&self, user: &str, service: &str) -> bool {
        self.consented.contains(user)
            && self.consented_for.get(user).is_none_or(|agreed| agreed == service)
    }

    /// This person consents to this AI service. An earlier consent to another
    /// service is replaced by that: one service is noted per person.
    pub fn consent(&mut self, user: &str, service: &str) {
        self.consented.insert(user.to_owned());
        self.consented_for.insert(user.to_owned(), service.to_owned());
    }

    /// Adds to a consent without a noted service the service that is
    /// running now. Whoever has not consented or already carries a service
    /// stays as they are.
    ///
    /// Named limit: which service such a person really consented to back then,
    /// the fish does not know. It takes the first one with which it sees this
    /// person write after 21 November 2026.
    pub fn settle_service(&mut self, user: &str, service: &str) {
        if self.consented.contains(user) && !self.consented_for.contains_key(user) {
            self.consented_for.insert(user.to_owned(), service.to_owned());
        }
    }

    /// Last processed message of this channel.
    pub fn seen(&self, channel: &str) -> Option<u64> {
        self.last_seen.get(channel).copied()
    }

    /// Remembers a processed message. Never goes backwards.
    pub fn saw(&mut self, channel: &str, message: u64) {
        let seen = self.last_seen.entry(channel.to_owned()).or_insert(0);
        *seen = (*seen).max(message);
    }

    /// Who has already been told of the invitation.
    pub fn told(&self) -> &BTreeSet<String> {
        &self.invited_told
    }

    /// Replaces the list of those who were told of the invitation.
    pub fn set_told(&mut self, told: BTreeSet<String>) {
        self.invited_told = told;
    }

    /// The day's counter as it was last saved.
    pub fn tally(&self) -> Tally {
        Tally {
            day: self.day.clone(),
            translation_tokens: self.translation_tokens,
            questions: self.questions.clone(),
            raised_tokens: self.raised_tokens,
            host_notified: self.host_notified,
        }
    }

    /// Takes over the day's counter so that it survives a restart.
    pub fn set_tally(&mut self, tally: &Tally) {
        self.day = tally.day.clone();
        self.translation_tokens = tally.translation_tokens;
        self.questions = tally.questions.clone();
        self.raised_tokens = tally.raised_tokens;
        self.host_notified = tally.host_notified;
    }

    /// Writes the file in such a way that a crash in the middle does not
    /// destroy it: first write next to it, then rename.
    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("cannot write the state: {e}"))?;
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        std::fs::write(&tmp, json)
            .and_then(|()| std::fs::rename(&tmp, &self.path))
            .map_err(|e| format!("cannot write {}: {e}", self.path.display()))
    }
}
