//! The AI services Rusty Fish can talk to: one list, and the way to each of
//! them.
//!
//! Decided by Nemesus on 20 November 2026 (translated from German): "We leave
//! Rusty Fish as planned. The option to switch AIs in the profile should stay,
//! though." Meant are ChatGPT, Grok, Gemini, Claude and a self-hosted model.
//! The first four are the services of the WordPress plugin Pacioli; a
//! self-hosted model Pacioli does not know (Neo on 19 December 2026, for
//! Pacioli 0.10.6).
//!
//! This list is the single source of truth. The settings are checked against
//! it, the credential store names its entries after it, and a user interface
//! only displays it (`rusty-fish providers --json`). Whoever adds a service
//! does it here.

use rusty_fish_anthropic::{ANTHROPIC_BASE_URL, Anthropic};
use rusty_fish_core::{Model, ModelError, Prompt, Reply, Secret};
use rusty_fish_openai::{OPENAI_BASE_URL, OpenAi};
use serde_json::{Value, json};

/// Address of xAI, from its documentation (read on 20 November 2026).
pub const XAI_BASE_URL: &str = "https://api.x.ai/v1";

/// Gemini's address for the OpenAI format, from Google's documentation (read
/// on 20 November 2026). Below it are `/chat/completions` and `/models`.
pub const GOOGLE_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
    Xai,
    Google,
    Anthropic,
    /// A self-hosted model or another service in the OpenAI format. The
    /// address is in the profile; a key is optional.
    Custom,
}

impl Provider {
    pub const ALL: [Provider; 5] =
        [Provider::OpenAi, Provider::Xai, Provider::Google, Provider::Anthropic, Provider::Custom];

    /// The identifier: this is how the service is written in the profile, and
    /// what its entry in the credential store is called.
    pub fn id(self) -> &'static str {
        match self {
            Provider::OpenAi => "openai",
            Provider::Xai => "xai",
            Provider::Google => "google",
            Provider::Anthropic => "anthropic",
            Provider::Custom => "custom",
        }
    }

    /// The name a person recognises.
    pub fn label(self) -> &'static str {
        match self {
            Provider::OpenAi => "ChatGPT (OpenAI)",
            Provider::Xai => "Grok (xAI)",
            Provider::Google => "Gemini (Google)",
            Provider::Anthropic => "Claude (Anthropic)",
            Provider::Custom => "Own model or other service",
        }
    }

    /// The address of the service. `None` for "custom": there the profile names it.
    pub fn base_url(self) -> Option<&'static str> {
        match self {
            Provider::OpenAi => Some(OPENAI_BASE_URL),
            Provider::Xai => Some(XAI_BASE_URL),
            Provider::Google => Some(GOOGLE_BASE_URL),
            Provider::Anthropic => Some(ANTHROPIC_BASE_URL),
            Provider::Custom => None,
        }
    }

    /// Whether the service does not answer at all without a key.
    pub fn needs_key(self) -> bool {
        self != Provider::Custom
    }

    /// Reads an identifier. Anything unknown is refused aloud, naming what exists.
    pub fn parse(id: &str) -> Result<Provider, String> {
        let wanted = id.trim().to_ascii_lowercase();
        Provider::ALL.into_iter().find(|p| p.id() == wanted).ok_or_else(|| {
            let known: Vec<&str> = Provider::ALL.iter().map(|p| p.id()).collect();
            format!("unknown AI service {id:?}; known are {}", known.join(", "))
        })
    }
}

/// The list as `rusty-fish providers --json` prints it.
pub fn catalog() -> Value {
    Provider::ALL
        .iter()
        .map(|p| {
            json!({
                "id": p.id(),
                "label": p.label(),
                "base_url": p.base_url(),
                "needs_key": p.needs_key(),
            })
        })
        .collect()
}

/// The address that is really used: the one from the profile, otherwise the
/// one of the service. For "custom" the profile has to name one.
pub fn address(provider: Provider, base_url: Option<&str>) -> Result<String, String> {
    let own = base_url.map(str::trim).filter(|url| !url.is_empty());
    match own.or(provider.base_url()) {
        Some(url) => Ok(url.to_owned()),
        None => Err(format!(
            "{} needs `base_url`, the address of the service",
            provider.label()
        )),
    }
}

/// A connected service, whichever it is. The door and the core see only
/// [`Model`].
#[derive(Debug, Clone)]
pub enum AnyModel {
    OpenAi(OpenAi),
    Anthropic(Anthropic),
}

/// Sets up the connection for a service. No network: it connects only with
/// the first request.
pub fn connect(
    provider: Provider,
    base_url: Option<&str>,
    model: &str,
    key: Option<Secret>,
) -> Result<AnyModel, String> {
    let address = address(provider, base_url)?;
    let key = match (key, provider.needs_key()) {
        (None, true) => {
            return Err(format!("{} needs an API key", provider.label()));
        }
        (key, _) => key,
    };
    let connected = match provider {
        // xAI names the Responses interface as its main interface.
        Provider::Xai => OpenAi::responses(&address, model, key).map(AnyModel::OpenAi),
        Provider::OpenAi | Provider::Google | Provider::Custom => {
            OpenAi::new(&address, model, key).map(AnyModel::OpenAi)
        }
        Provider::Anthropic => match key {
            Some(key) => Anthropic::new(&address, model, key).map(AnyModel::Anthropic),
            None => return Err(format!("{} needs an API key", provider.label())),
        },
    };
    connected.map_err(|e| e.to_string())
}

impl AnyModel {
    /// Which models this key sees at this service.
    pub async fn models(&self) -> Result<Vec<String>, ModelError> {
        match self {
            AnyModel::OpenAi(service) => service.models().await,
            AnyModel::Anthropic(service) => service.models().await,
        }
    }
}

impl Model for AnyModel {
    async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
        match self {
            AnyModel::OpenAi(service) => service.complete(prompt).await,
            AnyModel::Anthropic(service) => service.complete(prompt).await,
        }
    }
}
