//! Provider for OpenAI and for every service that speaks the same chat format.
//!
//! The format chosen is "chat completions", not OpenAI's newer format of its
//! own, because other providers and self-hosted models rebuild exactly this
//! one. Nemesus on 18 November 2026 (translated from German): "Which AI
//! translates is something I want to choose. [...] I also want to be able to
//! switch it." Address and model are therefore settings, none of it is
//! hard-wired.
//!
//! Since 20 November 2026 there is a second wire format, "responses". The
//! documentation of xAI (Grok) names it as its main interface and showed no
//! path for chat completions on the same day. Both formats share the address,
//! the key header and the error handling, which is why they live in one
//! connection.

use rusty_fish_core::{Model, ModelError, Prompt, Reply};
use serde_json::{Value, json};
use std::time::Duration;

pub use rusty_fish_core::Secret;

pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

/// What request and answer look like on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    /// `POST {base}/chat/completions`: OpenAI, Gemini through its
    /// compatibility address, self-hosted models.
    ChatCompletions,
    /// `POST {base}/responses`: xAI.
    Responses,
}

/// A connection to a service in the OpenAI format.
#[derive(Debug, Clone)]
pub struct OpenAi {
    http: reqwest::Client,
    base_url: String,
    model: String,
    /// Without a key no Authorization header is sent. That is meant for a
    /// self-hosted model that does not ask for one.
    key: Option<Secret>,
    wire: Wire,
}

impl OpenAi {
    /// A connection in the format "chat completions".
    pub fn new(base_url: &str, model: &str, key: Option<Secret>) -> Result<Self, ModelError> {
        Self::build(base_url, model, key, Wire::ChatCompletions)
    }

    /// A connection in the format "responses".
    pub fn responses(base_url: &str, model: &str, key: Option<Secret>) -> Result<Self, ModelError> {
        Self::build(base_url, model, key, Wire::Responses)
    }

    fn build(
        base_url: &str,
        model: &str,
        key: Option<Secret>,
        wire: Wire,
    ) -> Result<Self, ModelError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| ModelError(format!("cannot set up the connection: {}", e.without_url())))?;
        Ok(OpenAi {
            http,
            base_url: base_url.trim().trim_end_matches('/').to_owned(),
            model: model.trim().to_owned(),
            key,
            wire,
        })
    }

    fn authorized(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.key {
            Some(key) => request.bearer_auth(key.expose()),
            None => request,
        }
    }

    /// Which models this key sees. Measured instead of from memory.
    ///
    /// Named limit: for xAI the path `{base}/models` is an assumption. The
    /// page of the xAI documentation read on 20 November 2026 named no model
    /// list, only that the interface can be used with OpenAI's libraries.
    pub async fn models(&self) -> Result<Vec<String>, ModelError> {
        let response = self
            .authorized(self.http.get(format!("{}/models", self.base_url)))
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(network_error)?;
        read_models(status, &body)
    }
}

impl Model for OpenAi {
    async fn complete(&self, prompt: &Prompt) -> Result<Reply, ModelError> {
        let (path, body) = match self.wire {
            Wire::ChatCompletions => ("chat/completions", request_body(&self.model, prompt)),
            Wire::Responses => ("responses", responses_body(&self.model, prompt)),
        };
        let response = self
            .authorized(self.http.post(format!("{}/{path}", self.base_url)))
            .json(&body)
            .send()
            .await
            .map_err(network_error)?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(network_error)?;
        match self.wire {
            Wire::ChatCompletions => read_completion(status, &body),
            Wire::Responses => read_response(status, &body),
        }
    }
}

fn network_error(e: reqwest::Error) -> ModelError {
    ModelError(format!("cannot reach the provider: {}", e.without_url()))
}

/// What goes to the service. Pure, without network.
pub fn request_body(model: &str, prompt: &Prompt) -> Value {
    json!({
        "model": model,
        "messages": [
            { "role": "system", "content": prompt.system },
            { "role": "user", "content": prompt.user },
        ],
    })
}

/// What goes to the service in the format "responses". Pure, without network.
///
/// The fields come from the documentation of xAI (read on 20 November 2026):
/// there `instructions` is the way for the system part, `input` the text.
/// `store: false`, because otherwise the service keeps requests and answers
/// for thirty days for later retrieval. The fish never retrieves anything
/// again, and what people write to each other should lie nowhere longer than
/// necessary.
pub fn responses_body(model: &str, prompt: &Prompt) -> Value {
    json!({
        "model": model,
        "instructions": prompt.system,
        "input": prompt.user,
        "store": false,
    })
}

/// Checks the status and returns the content as JSON. Shared by all answers.
fn accepted(status: u16, body: &str) -> Result<Value, ModelError> {
    // When the key is rejected, nothing from the service is repeated: some
    // services quote parts of the key in their message.
    if status == 401 || status == 403 {
        return Err(ModelError(format!("the provider rejected the key (HTTP {status})")));
    }
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    if !(200..300).contains(&status) {
        // Depending on the service, the reason is in `error.message` or
        // directly as text in `error`.
        // Measured on 20 November 2026 with Gemini: there HTTP 503 produced
        // only "no reason given". Google wraps the error in a list; the first
        // element is therefore read like an ordinary error.
        let root = parsed.as_ref().map(|v| if v.is_array() { &v[0] } else { v });
        let reason = root
            .and_then(|v| v["error"]["message"].as_str().or_else(|| v["error"].as_str()))
            .unwrap_or("no reason given");
        let reason: String = reason.chars().take(300).collect();
        return Err(ModelError(format!("HTTP {status}: {reason}")));
    }
    parsed.ok_or_else(|| ModelError("the provider's answer is not JSON".to_owned()))
}

/// Reads the answer to a translation request. Pure, without network.
pub fn read_completion(status: u16, body: &str) -> Result<Reply, ModelError> {
    let v = accepted(status, body)?;
    let choice = &v["choices"][0];
    // Fail closed: a cut-off translation would look like a complete one.
    if let Some(reason) = choice["finish_reason"].as_str() {
        if reason != "stop" {
            return Err(ModelError(format!("the answer is incomplete ({reason})")));
        }
    }
    let Some(text) = choice["message"]["content"].as_str() else {
        return Err(ModelError("the answer contains no text".to_owned()));
    };
    Ok(Reply { text: text.to_owned(), tokens: v["usage"]["total_tokens"].as_u64() })
}

/// Reads an answer in the format "responses". Pure, without network.
///
/// The form comes from the documentation of xAI (read on 20 November 2026):
/// the text is in `output[]` in entries of type `message`, inside them in
/// `content[]` in pieces of type `output_text`. Entries of type `reasoning`
/// are the model's thinking and are not part of the answer.
pub fn read_response(status: u16, body: &str) -> Result<Reply, ModelError> {
    let v = accepted(status, body)?;
    // Fail closed: only "completed" is a finished answer. Besides it the
    // documentation names "in_progress" and "incomplete".
    if let Some(state) = v["status"].as_str() {
        if state != "completed" {
            return Err(ModelError(format!("the answer is incomplete ({state})")));
        }
    }
    let mut text = String::new();
    for item in v["output"].as_array().into_iter().flatten() {
        if item["type"] != "message" {
            continue;
        }
        for piece in item["content"].as_array().into_iter().flatten() {
            if piece["type"] == "output_text" {
                text.push_str(piece["text"].as_str().unwrap_or(""));
            }
        }
    }
    if text.is_empty() {
        return Err(ModelError("the answer contains no text".to_owned()));
    }
    // The documentation shows the usage under two pairs of names.
    let usage = &v["usage"];
    let sum = |a: &str, b: &str| Some(usage[a].as_u64()? + usage[b].as_u64()?);
    let tokens = usage["total_tokens"]
        .as_u64()
        .or_else(|| sum("input_tokens", "output_tokens"))
        .or_else(|| sum("prompt_tokens", "completion_tokens"));
    Ok(Reply { text, tokens })
}

/// Reads the list of models. Pure, without network.
pub fn read_models(status: u16, body: &str) -> Result<Vec<String>, ModelError> {
    let v = accepted(status, body)?;
    let Some(data) = v["data"].as_array() else {
        return Err(ModelError("the answer contains no model list".to_owned()));
    };
    let mut ids: Vec<String> =
        data.iter().filter_map(|m| m["id"].as_str()).map(str::to_owned).collect();
    ids.sort();
    Ok(ids)
}
