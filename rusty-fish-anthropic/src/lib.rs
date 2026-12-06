//! Provider for Claude, over Anthropic's Messages interface.
//!
//! Claude speaks a format of its own, hence a small connection of its own,
//! following the pattern of `rusty-fish-openai`. There is no official library
//! from Anthropic for Rust; the connection speaks to the interface directly.
//!
//! Address, headers, version header, the form of request and answer, and the
//! model list were taken from Anthropic's own documentation on 20 November
//! 2026, none of it from memory:
//! - `POST {base}/messages` with the headers `x-api-key`, `anthropic-version`
//!   and `content-type`; the system part stands on top as `system`, not as a
//!   message; `max_tokens` is mandatory.
//! - The answer carries `content` as a list of blocks; text is in blocks of
//!   type `text`. Next to them there can be thinking blocks, which are skipped.
//! - `GET {base}/models` returns `data`, `has_more` and `last_id`; it goes on
//!   with `after_id`.
//!
//! Decided while building, Nemesus can change it: if Claude declines a request
//! (`stop_reason: "refusal"`), that is a loud error here, and the message
//! goes out untranslated and marked. For some models Anthropic offers to have
//! a refusal caught by another model. That is not switched on, because the
//! model is chosen freely in the profile and the switch does not apply to
//! every model.

use rusty_fish_core::{Model, ModelError, Prompt, Reply, Secret};
use serde_json::{Value, json};
use std::time::Duration;

pub const ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com/v1";

/// The version of the interface this connection is written against.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";

/// Upper limit for an answer. Anthropic's recommendation for calls without
/// streaming; a limit that is too tight cuts the answer off, and a cut-off
/// translation is an error here.
pub const MAX_TOKENS: u32 = 16_000;

/// A connection to Claude.
#[derive(Debug, Clone)]
pub struct Anthropic {
    http: reqwest::Client,
    base_url: String,
    model: String,
    key: Secret,
}

impl Anthropic {
    pub fn new(base_url: &str, model: &str, key: Secret) -> Result<Self, ModelError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| ModelError(format!("cannot set up the connection: {}", e.without_url())))?;
        Ok(Anthropic {
            http,
            base_url: base_url.trim().trim_end_matches('/').to_owned(),
            model: model.trim().to_owned(),
            key,
        })
    }

    fn headers(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request.header("x-api-key", self.key.expose()).header("anthropic-version", ANTHROPIC_VERSION)
    }

    /// Which models this key sees. The list comes page by page.
    pub async fn models(&self) -> Result<Vec<String>, ModelError> {
        let mut ids = Vec::new();
        let mut after: Option<String> = None;
        // Ten pages of a thousand each are far more than there are models. The
        // limit is only there so that a faulty answer does not set off an
        // endless loop.
        for _ in 0..10 {
            let request = self.http.get(models_url(&self.base_url, after.as_deref()));
            let response = self.headers(request).send().await.map_err(network_error)?;
            let status = response.status().as_u16();
            let body = response.text().await.map_err(network_error)?;
            let (page, next) = read_models_page(status, &body)?;
            ids.extend(page);
            match next {
                Some(id) => after = Some(id),
                None => break,
            }
        }
        ids.sort();
        Ok(ids)
    }
}

impl Model for Anthropic {
    async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
        let response = self
            .headers(self.http.post(format!("{}/messages", self.base_url)))
            .json(&request_body(&self.model, prompt))
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(network_error)?;
        read_message(status, &body)
    }
}

fn network_error(e: reqwest::Error) -> ModelError {
    ModelError(format!("cannot reach the provider: {}", e.without_url()))
}

/// The address of one page of the model list: a thousand entries, the most
/// the interface allows, and from the second page on after `after`.
pub fn models_url(base_url: &str, after: Option<&str>) -> String {
    let mut url = format!("{}/models?limit=1000", base_url.trim().trim_end_matches('/'));
    if let Some(id) = after {
        url.push_str("&after_id=");
        // Escaped by hand, because it is one single place: everything except
        // letters, digits and the four harmless characters becomes %XX.
        for byte in id.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    url.push(byte as char);
                }
                other => url.push_str(&format!("%{other:02X}")),
            }
        }
    }
    url
}

/// What goes to Claude. Pure, without network.
///
/// Deliberately without `temperature` and its relatives: this version of the
/// interface refuses them. Also without any setting for thinking: each model
/// handles that the way it is intended for that model.
pub fn request_body(model: &str, prompt: &Prompt) -> Value {
    json!({
        "model": model,
        "max_tokens": MAX_TOKENS,
        "system": prompt.system,
        "messages": [
            { "role": "user", "content": prompt.user },
        ],
    })
}

/// Checks the status and returns the content as JSON.
fn accepted(status: u16, body: &str) -> Result<Value, ModelError> {
    // When the key is rejected, nothing from the service is repeated: its
    // message could quote parts of the key.
    if status == 401 || status == 403 {
        return Err(ModelError(format!("the provider rejected the key (HTTP {status})")));
    }
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    if !(200..300).contains(&status) {
        let reason = parsed
            .as_ref()
            .and_then(|v| v["error"]["message"].as_str())
            .unwrap_or("no reason given");
        let reason: String = reason.chars().take(300).collect();
        return Err(ModelError(format!("HTTP {status}: {reason}")));
    }
    parsed.ok_or_else(|| ModelError("the provider's answer is not JSON".to_owned()))
}

/// Reads the answer to a request. Pure, without network.
pub fn read_message(status: u16, body: &str) -> Result<Reply, ModelError> {
    let v = accepted(status, body)?;
    // Fail closed: an answer counts only if Claude finished of its own accord.
    // Cut off at the length limit, a translation would look like a complete
    // one; all the other reasons are just as little an answer here.
    match v["stop_reason"].as_str() {
        Some("end_turn") | Some("stop_sequence") => {}
        Some("refusal") => {
            return Err(ModelError("the model declined this request".to_owned()));
        }
        Some(other) => {
            return Err(ModelError(format!("the answer is incomplete ({other})")));
        }
        None => return Err(ModelError("the answer does not say how it ended".to_owned())),
    }
    // Text is in blocks of type `text`. Thinking blocks are skipped.
    let mut text = String::new();
    for block in v["content"].as_array().into_iter().flatten() {
        if block["type"] == "text" {
            text.push_str(block["text"].as_str().unwrap_or(""));
        }
    }
    if text.is_empty() {
        return Err(ModelError("the answer contains no text".to_owned()));
    }
    let usage = &v["usage"];
    let tokens = match (usage["input_tokens"].as_u64(), usage["output_tokens"].as_u64()) {
        (Some(input), Some(output)) => Some(input + output),
        _ => None,
    };
    Ok(Reply { text, tokens })
}

/// Reads one page of the model list. Returns the IDs and, if there is a
/// further page, the ID after which it begins. Pure, without network.
pub fn read_models_page(status: u16, body: &str) -> Result<(Vec<String>, Option<String>), ModelError> {
    let v = accepted(status, body)?;
    let Some(data) = v["data"].as_array() else {
        return Err(ModelError("the answer contains no model list".to_owned()));
    };
    let ids = data.iter().filter_map(|m| m["id"].as_str()).map(str::to_owned).collect();
    let next = if v["has_more"].as_bool() == Some(true) {
        match v["last_id"].as_str() {
            Some(id) => Some(id.to_owned()),
            None => {
                return Err(ModelError(
                    "the model list says there is more but not where it continues".to_owned(),
                ));
            }
        }
    } else {
        None
    };
    Ok((ids, next))
}
