//! Multi-provider Cloud-First brain router with auto-attached API keys (`env_loader`),
//! strict JSON tool-calling (`tool_schema`), live latency probing, and Ollama fallback.

use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{BrainConfig, BrainStrategy, CloudProvider, UrnavConfig};
use crate::env_loader;
use crate::tool_schema::{ToolCall, parse_tool_call, tools_json_schema};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type RichTurnReply = Result<(String, Vec<ToolCall>, Option<Vec<Value>>), String>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainReply {
    pub provider_label: String,
    pub model: String,
    pub text: String,
    pub is_local: bool,
    pub fallback_used: bool,
    pub latency_ms: u64,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(skip)]
    pub raw_gemini_parts: Option<Vec<Value>>,
}

#[derive(Debug, Clone)]
pub struct HealthStatus {
    pub ok: bool,
    pub label: String,
    pub detail: String,
    pub latency_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum ChatTurn {
    UserText(String),
    UserVision {
        text: String,
        image_jpeg_b64: String,
    },
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
        /// Preserves raw Gemini 3.x model parts (including required `thoughtSignature`) for multi-turn tool calls.
        raw_gemini_parts: Option<Vec<Value>>,
    },
    ToolResult {
        tool_name: String,
        result: String,
    },
}

pub trait BrainProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn model(&self) -> &str;
    fn is_local(&self) -> bool;
    fn complete<'a>(&'a self, system_prompt: &'a str, user_prompt: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>>;
    fn complete_turns<'a>(&'a self, system_prompt: &'a str, turns: &'a [ChatTurn]) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        let fallback_prompt = turns
            .iter()
            .rev()
            .find_map(|t| match t {
                ChatTurn::UserVision { text, .. } | ChatTurn::UserText(text) => Some(text.as_str()),
                ChatTurn::ToolResult { .. } | ChatTurn::Assistant { .. } => None,
            })
            .unwrap_or("")
            .to_string();
        Box::pin(async move { self.complete(system_prompt, &fallback_prompt).await })
    }
    /// Like `complete_turns`, additionally returning raw Gemini `parts` (preserving `thoughtSignature`).
    fn complete_turns_rich<'a>(
        &'a self,
        system_prompt: &'a str,
        turns: &'a [ChatTurn],
    ) -> BoxFuture<'a, RichTurnReply> {
        Box::pin(async move {
            self.complete_turns(system_prompt, turns)
                .await
                .map(|(t, c)| (t, c, None))
        })
    }
    fn health(&self) -> BoxFuture<'_, HealthStatus>;
}

const EXECUTIVE_SYSTEM_PROMPT: &str = "\
You are Urnav Jarvis v2, a calm, crisp executive desktop agent. \
When the user asks you to perform a desktop action (open an app, read the screen, inspect open windows, \
click, type, press keys, or run a safe shell command), call the matching JSON tool. \
Otherwise answer concisely and directly without emojis or filler.";

pub struct OllamaProvider {
    base_url: String,
    model: String,
    client: reqwest::Client,
}

impl OllamaProvider {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>, timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            model: model.into(),
            client,
        }
    }
}

impl BrainProvider for OllamaProvider {
    fn id(&self) -> &'static str { "ollama" }
    fn model(&self) -> &str { &self.model }
    fn is_local(&self) -> bool { true }

    fn complete<'a>(&'a self, system_prompt: &'a str, user_prompt: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let url = format!("{}/api/generate", self.base_url);
            let body = json!({
                "model": self.model,
                "system": system_prompt,
                "prompt": user_prompt,
                "stream": false,
                "options": { "temperature": 0.4, "num_predict": 480 }
            });
            let resp = self.client.post(&url).json(&body).send().await
                .map_err(|e| format!("Ollama unreachable at {}: {e}", self.base_url))?;
            if !resp.status().is_success() {
                return Err(format!("Ollama HTTP {}", resp.status()));
            }
            let val: Value = resp.json().await.map_err(|e| format!("invalid Ollama JSON: {e}"))?;
            let text = val.get("response").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if text.is_empty() {
                return Err("Ollama returned empty text".into());
            }
            Ok((text, Vec::new()))
        })
    }

    fn complete_turns<'a>(&'a self, system_prompt: &'a str, turns: &'a [ChatTurn]) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let url = format!("{}/api/chat", self.base_url);
            let mut msgs: Vec<Value> = vec![json!({ "role": "system", "content": system_prompt })];
            for turn in turns {
                match turn {
                    ChatTurn::UserText(t) => msgs.push(json!({ "role": "user", "content": t })),
                    ChatTurn::UserVision { text, image_jpeg_b64 } => {
                        msgs.push(json!({ "role": "user", "content": text, "images": [image_jpeg_b64] }));
                    }
                    ChatTurn::Assistant { text, .. } => msgs.push(json!({ "role": "assistant", "content": text })),
                    ChatTurn::ToolResult { tool_name, result } => {
                        msgs.push(json!({ "role": "user", "content": format!("[Tool result for {tool_name}]:\n{result}") }));
                    }
                }
            }
            let body = json!({
                "model": self.model,
                "messages": msgs,
                "stream": false,
                "options": { "temperature": 0.35, "num_predict": 520 }
            });
            let resp = self.client.post(&url).json(&body).send().await
                .map_err(|e| format!("Ollama unreachable at {}: {e}", self.base_url))?;
            if !resp.status().is_success() {
                return Err(format!("Ollama HTTP {}", resp.status()));
            }
            let val: Value = resp.json().await.map_err(|e| format!("invalid Ollama JSON: {e}"))?;
            let text = val.pointer("/message/content").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if text.is_empty() {
                return Err("Ollama returned empty text".into());
            }
            Ok((text, Vec::new()))
        })
    }

    fn health(&self) -> BoxFuture<'_, HealthStatus> {
        Box::pin(async move {
            let start = Instant::now();
            match self.client.get(format!("{}/api/tags", self.base_url)).timeout(Duration::from_secs(2)).send().await {
                Ok(r) if r.status().is_success() => HealthStatus {
                    ok: true,
                    label: "Ollama".into(),
                    detail: format!("Online · {} ({}ms)", self.model, start.elapsed().as_millis()),
                    latency_ms: Some(start.elapsed().as_millis() as u64),
                },
                Ok(r) => HealthStatus {
                    ok: false,
                    label: "Ollama".into(),
                    detail: format!("HTTP {} at {}", r.status(), self.base_url),
                    latency_ms: None,
                },
                Err(_) => HealthStatus {
                    ok: false,
                    label: "Ollama".into(),
                    detail: format!("Offline ({})", self.base_url),
                    latency_ms: None,
                },
            }
        })
    }
}

/// Shared OpenAI-compatible provider powering OpenRouter, OpenAI, and Custom endpoints
/// with strict JSON function tool-calling.
pub struct OpenAiCompatProvider {
    id: &'static str,
    display_name: &'static str,
    endpoint: String,
    model: String,
    api_key: Option<String>,
    extra_title: bool,
    client: reqwest::Client,
}

impl OpenAiCompatProvider {
    pub fn groq(model: String, api_key: Option<String>, timeout_secs: u64) -> Self {
        Self::new("groq", "Groq", "https://api.groq.com/openai/v1/chat/completions", model, api_key, false, timeout_secs)
    }
    pub fn openrouter(model: String, api_key: Option<String>, timeout_secs: u64) -> Self {
        Self::new("openrouter", "OpenRouter", "https://openrouter.ai/api/v1/chat/completions", model, api_key, true, timeout_secs)
    }
    pub fn openai(model: String, api_key: Option<String>, timeout_secs: u64) -> Self {
        Self::new("openai", "OpenAI", "https://api.openai.com/v1/chat/completions", model, api_key, false, timeout_secs)
    }
    pub fn custom(base_url: &str, model: String, api_key: Option<String>, timeout_secs: u64) -> Self {
        let ep = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        Self::new("custom", "Custom", &ep, model, api_key, false, timeout_secs)
    }
    fn new(id: &'static str, display_name: &'static str, endpoint: &str, model: String, api_key: Option<String>, extra_title: bool, timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { id, display_name, endpoint: endpoint.to_string(), model, api_key, extra_title, client }
    }
}

impl BrainProvider for OpenAiCompatProvider {
    fn id(&self) -> &'static str { self.id }
    fn model(&self) -> &str { &self.model }
    fn is_local(&self) -> bool {
        self.endpoint.contains("127.0.0.1") || self.endpoint.contains("localhost")
    }

    fn complete<'a>(&'a self, system_prompt: &'a str, user_prompt: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let single = [ChatTurn::UserText(user_prompt.to_string())];
            self.complete_turns(system_prompt, &single).await
        })
    }

    fn complete_turns<'a>(&'a self, system_prompt: &'a str, turns: &'a [ChatTurn]) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let key = self.api_key.as_deref().filter(|s| !s.is_empty());
            if key.is_none() && !self.is_local() {
                return Err(format!("missing API key for {}", self.display_name));
            }
            let msgs = build_openai_messages(system_prompt, turns);
            let is_ping = turns.len() == 1 && matches!(&turns[0], ChatTurn::UserText(s) if s == "ping");
            let mut body = json!({
                "model": self.model,
                "messages": msgs,
                "temperature": 0.20,
                "max_tokens": 520
            });
            if !is_ping {
                body["tools"] = tools_json_schema();
                body["tool_choice"] = json!("auto");
            }
            let mut req = self.client.post(&self.endpoint).json(&body);
            if let Some(k) = key {
                req = req.bearer_auth(k);
            }
            if self.extra_title {
                req = req.header("X-Title", "Urnav Jarvis v3.2");
            }
            let resp = req.send().await.map_err(|e| format!("{} request failed: {e}", self.display_name))?;
            let status = resp.status();
            if !status.is_success() {
                let err_body = resp.text().await.unwrap_or_default();
                return Err(format_http_error(self.display_name, status, &err_body));
            }
            let val: Value = resp.json().await.map_err(|e| format!("invalid {} JSON: {e}", self.display_name))?;
            let msg = val.pointer("/choices/0/message").cloned().unwrap_or(json!({}));
            let mut calls = Vec::new();
            if let Some(arr) = msg.get("tool_calls").and_then(|v| v.as_array()) {
                for tc in arr {
                    if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                        let args = tc.pointer("/function/arguments").cloned().unwrap_or(json!({}));
                        if let Ok(parsed) = parse_tool_call(name, &args) {
                            calls.push(parsed);
                        }
                    }
                }
            }
            let text = msg.get("content").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if text.is_empty() && calls.is_empty() {
                return Err(format!("{} returned empty response", self.display_name));
            }
            Ok((text, calls))
        })
    }

    fn health(&self) -> BoxFuture<'_, HealthStatus> {
        Box::pin(async move {
            if self.api_key.as_deref().is_none_or(str::is_empty) && !self.is_local() {
                return HealthStatus {
                    ok: false,
                    label: self.display_name.into(),
                    detail: format!("Missing API key for {}", self.display_name),
                    latency_ms: None,
                };
            }
            let start = Instant::now();
            match self.complete("Reply strictly with: OK", "ping").await {
                Ok(_) => {
                    let ms = start.elapsed().as_millis() as u64;
                    HealthStatus {
                        ok: true,
                        label: self.display_name.into(),
                        detail: format!("OK · {} ({ms}ms)", self.model),
                        latency_ms: Some(ms),
                    }
                }
                Err(e) => HealthStatus {
                    ok: false,
                    label: self.display_name.into(),
                    detail: e,
                    latency_ms: None,
                },
            }
        })
    }
}

pub struct GeminiProvider {
    model: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

impl GeminiProvider {
    pub fn new(model: String, api_key: Option<String>, timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { model, api_key, client }
    }
}

impl BrainProvider for GeminiProvider {
    fn id(&self) -> &'static str { "gemini" }
    fn model(&self) -> &str { &self.model }
    fn is_local(&self) -> bool { false }

    fn complete<'a>(&'a self, system_prompt: &'a str, user_prompt: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let single = [ChatTurn::UserText(user_prompt.to_string())];
            self.complete_turns(system_prompt, &single).await
        })
    }

    fn complete_turns<'a>(&'a self, system_prompt: &'a str, turns: &'a [ChatTurn]) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            self.complete_turns_rich(system_prompt, turns)
                .await
                .map(|(t, c, _)| (t, c))
        })
    }

    fn complete_turns_rich<'a>(
        &'a self,
        system_prompt: &'a str,
        turns: &'a [ChatTurn],
    ) -> BoxFuture<'a, RichTurnReply> {
        Box::pin(async move {
            let key = self.api_key.as_deref().filter(|s| !s.is_empty()).ok_or("missing Gemini API key")?;
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", self.model);
            let is_ping = turns.len() == 1
                && system_prompt.starts_with("Reply OK")
                && matches!(&turns[0], ChatTurn::UserText(s) if s == "ping");
            let contents = build_gemini_contents(turns);
            let mut body = json!({
                "system_instruction": { "parts": [{ "text": system_prompt }] },
                "contents": contents,
                "generationConfig": { "temperature": 0.20, "maxOutputTokens": 480 }
            });
            if !is_ping {
                body["tools"] = gemini_tools_declarations();
            }
            let resp = self.client.post(url).header("x-goog-api-key", key).json(&body).send().await
                .map_err(|e| format!("Gemini request failed: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let err_body = resp.text().await.unwrap_or_default();
                return Err(format_http_error("Gemini", status, &err_body));
            }
            let val: Value = resp.json().await.map_err(|e| format!("invalid Gemini JSON: {e}"))?;
            let mut text_parts = Vec::new();
            let mut calls = Vec::new();
            let raw_parts = val
                .pointer("/candidates/0/content/parts")
                .and_then(|v| v.as_array())
                .cloned();
            if let Some(ref parts) = raw_parts {
                for part in parts {
                    if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                        let s = t.trim();
                        if !s.is_empty() {
                            text_parts.push(s.to_string());
                        }
                    }
                    if let Some(fc) = part.get("functionCall")
                        && let Some(name) = fc.get("name").and_then(|v| v.as_str())
                    {
                        let args = fc.get("args").cloned().unwrap_or(json!({}));
                        if let Ok(parsed) = parse_tool_call(name, &args) {
                            calls.push(parsed);
                        }
                    }
                }
            }
            let text = text_parts.join("\n");
            if text.is_empty() && calls.is_empty() {
                return Err("Gemini returned empty response".into());
            }
            Ok((text, calls, raw_parts))
        })
    }

    fn health(&self) -> BoxFuture<'_, HealthStatus> {
        Box::pin(async move {
            if self.api_key.as_deref().is_none_or(str::is_empty) {
                return HealthStatus { ok: false, label: "Gemini".into(), detail: "Missing Gemini API key".into(), latency_ms: None };
            }
            let start = Instant::now();
            match self.complete("Reply OK", "ping").await {
                Ok(_) => {
                    let ms = start.elapsed().as_millis() as u64;
                    HealthStatus { ok: true, label: "Gemini".into(), detail: format!("OK · {} ({ms}ms)", self.model), latency_ms: Some(ms) }
                }
                Err(e) => HealthStatus { ok: false, label: "Gemini".into(), detail: e, latency_ms: None },
            }
        })
    }
}

pub struct AnthropicProvider {
    model: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

impl AnthropicProvider {
    pub fn new(model: String, api_key: Option<String>, timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { model, api_key, client }
    }
}

impl BrainProvider for AnthropicProvider {
    fn id(&self) -> &'static str { "anthropic" }
    fn model(&self) -> &str { &self.model }
    fn is_local(&self) -> bool { false }

    fn complete<'a>(&'a self, system_prompt: &'a str, user_prompt: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let key = self.api_key.as_deref().filter(|s| !s.is_empty()).ok_or("missing Anthropic API key")?;
            let body = json!({
                "model": self.model,
                "max_tokens": 600,
                "system": system_prompt,
                "messages": [{ "role": "user", "content": user_prompt }]
            });
            let resp = self.client.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body).send().await
                .map_err(|e| format!("Anthropic request failed: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let err_body = resp.text().await.unwrap_or_default();
                return Err(format_http_error("Anthropic", status, &err_body));
            }
            let val: Value = resp.json().await.map_err(|e| format!("invalid Anthropic JSON: {e}"))?;
            let text = val.pointer("/content/0/text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if text.is_empty() {
                return Err("Anthropic returned empty response".into());
            }
            Ok((text, Vec::new()))
        })
    }

    fn complete_turns<'a>(&'a self, system_prompt: &'a str, turns: &'a [ChatTurn]) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
        Box::pin(async move {
            let key = self.api_key.as_deref().filter(|s| !s.is_empty()).ok_or("missing Anthropic API key")?;
            let mut msgs = Vec::new();
            for turn in turns {
                match turn {
                    ChatTurn::UserText(t) => msgs.push(json!({ "role": "user", "content": t })),
                    ChatTurn::UserVision { text, image_jpeg_b64 } => {
                        msgs.push(json!({
                            "role": "user",
                            "content": [
                                { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": image_jpeg_b64 } },
                                { "type": "text", "text": text }
                            ]
                        }));
                    }
                    ChatTurn::Assistant { text, .. } => {
                        if !text.is_empty() {
                            msgs.push(json!({ "role": "assistant", "content": text }));
                        }
                    }
                    ChatTurn::ToolResult { tool_name, result } => {
                        msgs.push(json!({ "role": "user", "content": format!("[Tool result for {tool_name}]:\n{result}") }));
                    }
                }
            }
            let body = json!({
                "model": self.model,
                "max_tokens": 700,
                "system": system_prompt,
                "messages": msgs
            });
            let resp = self.client.post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body).send().await
                .map_err(|e| format!("Anthropic request failed: {e}"))?;
            let status = resp.status();
            if !status.is_success() {
                let err_body = resp.text().await.unwrap_or_default();
                return Err(format_http_error("Anthropic", status, &err_body));
            }
            let val: Value = resp.json().await.map_err(|e| format!("invalid Anthropic JSON: {e}"))?;
            let text = val.pointer("/content/0/text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if text.is_empty() {
                return Err("Anthropic returned empty response".into());
            }
            Ok((text, Vec::new()))
        })
    }

    fn health(&self) -> BoxFuture<'_, HealthStatus> {
        Box::pin(async move {
            if self.api_key.as_deref().is_none_or(str::is_empty) {
                return HealthStatus { ok: false, label: "Anthropic".into(), detail: "Missing Anthropic API key".into(), latency_ms: None };
            }
            let start = Instant::now();
            match self.complete("Reply OK", "ping").await {
                Ok(_) => {
                    let ms = start.elapsed().as_millis() as u64;
                    HealthStatus { ok: true, label: "Anthropic".into(), detail: format!("OK · {} ({ms}ms)", self.model), latency_ms: Some(ms) }
                }
                Err(e) => HealthStatus { ok: false, label: "Anthropic".into(), detail: e, latency_ms: None },
            }
        })
    }
}

pub fn build_cloud_provider(provider: CloudProvider, cfg: &UrnavConfig) -> Box<dyn BrainProvider> {
    let key = env_loader::resolve_api_key(provider, cfg).map(|r| r.key);
    let timeout = cfg.brain.request_timeout_secs;
    match provider {
        CloudProvider::Groq => Box::new(OpenAiCompatProvider::groq(cfg.brain.groq_model.clone(), key, timeout)),
        CloudProvider::OpenRouter => Box::new(OpenAiCompatProvider::openrouter(cfg.brain.openrouter_model.clone(), key, timeout)),
        CloudProvider::Gemini => Box::new(GeminiProvider::new(cfg.brain.gemini_model.clone(), key, timeout)),
        CloudProvider::OpenAi => Box::new(OpenAiCompatProvider::openai(cfg.brain.openai_model.clone(), key, timeout)),
        CloudProvider::Anthropic => Box::new(AnthropicProvider::new(cfg.brain.anthropic_model.clone(), key, timeout)),
        CloudProvider::Custom => Box::new(OpenAiCompatProvider::custom(&cfg.brain.custom_base_url, cfg.brain.custom_model.clone(), key, timeout)),
    }
}

pub struct DualBrainRouter {
    strategy: BrainStrategy,
    local: Box<dyn BrainProvider>,
    cloud: Box<dyn BrainProvider>,
}

impl DualBrainRouter {
    /// Constructs a router from `BrainConfig`, auto-attaching whichever API key is found
    /// in `config.toml` > `.env` > OS environment variables.
    pub fn from_config(cfg: &BrainConfig) -> Self {
        let wrapped = UrnavConfig {
            brain: cfg.clone(),
            ..UrnavConfig::default()
        };
        Self::from_urnav_config(&wrapped)
    }

    pub fn from_urnav_config(cfg: &UrnavConfig) -> Self {
        let local: Box<dyn BrainProvider> = Box::new(OllamaProvider::new(
            cfg.brain.ollama_url.clone(),
            cfg.brain.ollama_model.clone(),
            cfg.brain.request_timeout_secs,
        ));
        let chosen = env_loader::auto_detect_provider(cfg)
            .map(|(p, _)| p)
            .unwrap_or(cfg.brain.cloud_provider);
        let cloud = build_cloud_provider(chosen, cfg);
        Self { strategy: cfg.brain.strategy, local, cloud }
    }

    pub fn with_providers(strategy: BrainStrategy, local: Box<dyn BrainProvider>, cloud: Box<dyn BrainProvider>) -> Self {
        Self { strategy, local, cloud }
    }

    pub async fn ask(&self, prompt: &str) -> Result<BrainReply, String> {
        self.ask_with_system(EXECUTIVE_SYSTEM_PROMPT, prompt).await
    }

    pub async fn ask_with_system(&self, system_prompt: &str, prompt: &str) -> Result<BrainReply, String> {
        let turns = [ChatTurn::UserText(prompt.trim().to_string())];
        self.ask_turns(system_prompt, &turns).await
    }

    pub async fn ask_turns(&self, system_prompt: &str, turns: &[ChatTurn]) -> Result<BrainReply, String> {
        let last_text = turns
            .iter()
            .rev()
            .find_map(|t| match t {
                ChatTurn::UserText(s) | ChatTurn::UserVision { text: s, .. } => Some(s.trim()),
                _ => None,
            })
            .unwrap_or("");
        if is_silence_command(last_text) {
            return Ok(BrainReply {
                provider_label: "local-gate".into(),
                model: "instant".into(),
                text: "Silenced.".into(),
                is_local: true,
                fallback_used: false,
                latency_ms: 0,
                tool_calls: Vec::new(),
                raw_gemini_parts: None,
            });
        }

        let order: Vec<(&dyn BrainProvider, bool)> = match self.strategy {
            BrainStrategy::CloudFirst | BrainStrategy::Hybrid => vec![(self.cloud.as_ref(), false), (self.local.as_ref(), true)],
            BrainStrategy::LocalFirst => vec![(self.local.as_ref(), false), (self.cloud.as_ref(), true)],
            BrainStrategy::CloudOnly => vec![(self.cloud.as_ref(), false)],
            BrainStrategy::LocalOnly => vec![(self.local.as_ref(), false)],
        };

        let mut errors = Vec::new();
        for (provider, is_fallback) in order {
            let start = Instant::now();
            let mut attempt_res = provider.complete_turns_rich(system_prompt, turns).await;
            // Automatic 1-shot retry with short backoff on transient HTTP 429 / 5xx / timeout errors
            if let Err(ref e) = attempt_res
                && is_transient_provider_error(e)
            {
                tokio::time::sleep(Duration::from_millis(600)).await;
                attempt_res = provider.complete_turns_rich(system_prompt, turns).await;
            }
            match attempt_res {
                Ok((text, tool_calls, raw_gemini_parts)) => {
                    return Ok(BrainReply {
                        provider_label: provider.id().to_string(),
                        model: provider.model().to_string(),
                        text,
                        is_local: provider.is_local(),
                        fallback_used: is_fallback,
                        latency_ms: start.elapsed().as_millis() as u64,
                        tool_calls,
                        raw_gemini_parts,
                    });
                }
                Err(e) => errors.push(format!("{}: {e}", provider.id())),
            }
        }

        Err(format!(
            "No brain responded ({}). Drop a key into `.env` or Settings -> API & Brain, or install Ollama (qwen3:4b).",
            errors.join(" | ")
        ))
    }

    pub async fn health_check(&self) -> (HealthStatus, HealthStatus) {
        (self.local.health().await, self.cloud.health().await)
    }
}

/// Fast live connection test for Settings Paste & Live Test button.
pub async fn test_provider_live(provider: CloudProvider, cfg: &UrnavConfig) -> HealthStatus {
    build_cloud_provider(provider, cfg).health().await
}

/// Returns `true` if the `ollama` CLI is available on PATH.
pub fn ollama_cli_available() -> bool {
    #[cfg(target_os = "windows")]
    let cmd = std::process::Command::new("where").arg("ollama").output();
    #[cfg(not(target_os = "windows"))]
    let cmd = std::process::Command::new("which").arg("ollama").output();
    cmd.map(|o| o.status.success()).unwrap_or(false)
}

/// Spawns `ollama pull <model>` and invokes `on_line(line, done, ok)` as progress streams in.
pub fn spawn_ollama_pull<F>(model: String, mut on_line: F)
where
    F: FnMut(String, bool, bool) + Send + 'static,
{
    std::thread::spawn(move || {
        if !ollama_cli_available() {
            on_line(
                "Ollama not installed. Run: curl -fsSL https://ollama.com/install.sh | sh".into(),
                true,
                false,
            );
            return;
        }
        on_line(format!("Pulling {model}..."), false, true);
        let child = std::process::Command::new("ollama")
            .args(["pull", &model])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                on_line(format!("Failed to start ollama pull: {e}"), true, false);
                return;
            }
        };
        use std::io::{BufRead, BufReader};
        let mut last_line = String::new();
        if let Some(stderr) = child.stderr.take() {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let clean = line.trim().to_string();
                if !clean.is_empty() && clean != last_line {
                    let snippet: String = clean.chars().take(90).collect();
                    on_line(snippet, false, true);
                    last_line = clean;
                }
            }
        }
        let status = child.wait();
        match status {
            Ok(s) if s.success() => on_line(format!("Installed local model {model}"), true, true),
            Ok(s) => on_line(format!("ollama pull exited with {s}"), true, false),
            Err(e) => on_line(format!("ollama pull wait error: {e}"), true, false),
        }
    });
}

fn is_silence_command(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "shut up" | "stop talking" | "be quiet" | "silence" | "stop"
    )
}

fn is_transient_provider_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    ["429", "500", "502", "503", "504", "timeout", "timed out", "temporarily", "overloaded"]
        .iter()
        .any(|pat| low.contains(pat))
}

/// Formats an HTTP error with exact status code and concise JSON error body excerpt.
fn format_http_error(provider: &str, status: reqwest::StatusCode, raw_body: &str) -> String {
    let detail = if let Ok(v) = serde_json::from_str::<Value>(raw_body) {
        v.pointer("/error/message")
            .or_else(|| v.get("message"))
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| raw_body.trim().to_string())
    } else {
        raw_body.trim().to_string()
    };
    let clean = detail.replace('\n', " ");
    let snippet: String = clean.chars().take(180).collect();
    if snippet.is_empty() {
        format!("{provider} HTTP {status}")
    } else {
        format!("{provider} HTTP {status}: {snippet}")
    }
}

fn gemini_tools_declarations() -> Value {
    let decls: Vec<Value> = tools_json_schema()
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            let f = item.get("function")?;
            let mut params = f.get("parameters").cloned().unwrap_or(json!({ "type": "object" }));
            if let Some(obj) = params.as_object_mut() {
                obj.remove("additionalProperties");
            }
            Some(json!({
                "name": f.get("name")?.clone(),
                "description": f.get("description").cloned().unwrap_or(json!("")),
                "parameters": params
            }))
        })
        .collect();
    json!([{ "function_declarations": decls }])
}

fn tool_call_args_json(call: &ToolCall) -> Value {
    let mut v = serde_json::to_value(call).unwrap_or_else(|_| json!({}));
    if let Some(obj) = v.as_object_mut() {
        obj.remove("tool");
    }
    v
}

/// Converts multi-turn [`ChatTurn`] slices into Gemini `contents` (real inline JPEG vision
/// + structured `functionCall` / `functionResponse` turns).
pub fn build_gemini_contents(turns: &[ChatTurn]) -> Vec<Value> {
    let mut out = Vec::with_capacity(turns.len());
    for turn in turns {
        match turn {
            ChatTurn::UserText(text) => {
                out.push(json!({ "role": "user", "parts": [{ "text": text }] }));
            }
            ChatTurn::UserVision { text, image_jpeg_b64 } => {
                out.push(json!({
                    "role": "user",
                    "parts": [
                        { "text": text },
                        { "inline_data": { "mime_type": "image/jpeg", "data": image_jpeg_b64 } }
                    ]
                }));
            }
            ChatTurn::Assistant { text, tool_calls, raw_gemini_parts } => {
                if let Some(raw) = raw_gemini_parts
                    && !raw.is_empty()
                {
                    out.push(json!({ "role": "model", "parts": raw }));
                    continue;
                }
                let mut parts = Vec::new();
                if !text.trim().is_empty() {
                    parts.push(json!({ "text": text }));
                }
                for tc in tool_calls {
                    parts.push(json!({
                        "functionCall": { "name": tc.name(), "args": tool_call_args_json(tc) }
                    }));
                }
                if !parts.is_empty() {
                    out.push(json!({ "role": "model", "parts": parts }));
                }
            }
            ChatTurn::ToolResult { tool_name, result } => {
                out.push(json!({
                    "role": "user",
                    "parts": [{
                        "functionResponse": {
                            "name": tool_name,
                            "response": { "output": result }
                        }
                    }]
                }));
            }
        }
    }
    out
}

/// Converts multi-turn [`ChatTurn`] slices into OpenAI/OpenRouter/Groq `messages` (real
/// base64 `image_url` data URLs + `tool_calls` / `tool` feedback turns).
pub fn build_openai_messages(system_prompt: &str, turns: &[ChatTurn]) -> Vec<Value> {
    let mut msgs = vec![json!({ "role": "system", "content": system_prompt })];
    let mut call_counter = 0usize;
    let mut pending_ids: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    for turn in turns {
        match turn {
            ChatTurn::UserText(text) => msgs.push(json!({ "role": "user", "content": text })),
            ChatTurn::UserVision { text, image_jpeg_b64 } => {
                msgs.push(json!({
                    "role": "user",
                    "content": [
                        { "type": "text", "text": text },
                        { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{image_jpeg_b64}") } }
                    ]
                }));
            }
            ChatTurn::Assistant { text, tool_calls, .. } => {
                if tool_calls.is_empty() {
                    msgs.push(json!({ "role": "assistant", "content": text }));
                } else {
                    let tcs: Vec<Value> = tool_calls
                        .iter()
                        .map(|tc| {
                            call_counter += 1;
                            let id = format!("call_{call_counter}");
                            pending_ids.push_back(id.clone());
                            json!({
                                "id": id,
                                "type": "function",
                                "function": {
                                    "name": tc.name(),
                                    "arguments": tool_call_args_json(tc).to_string()
                                }
                            })
                        })
                        .collect();
                    msgs.push(json!({
                        "role": "assistant",
                        "content": if text.is_empty() { Value::Null } else { Value::String(text.clone()) },
                        "tool_calls": tcs
                    }));
                }
            }
            ChatTurn::ToolResult { tool_name, result } => {
                let id = pending_ids.pop_front().unwrap_or_else(|| format!("call_x_{tool_name}"));
                msgs.push(json!({
                    "role": "tool",
                    "tool_call_id": id,
                    "name": tool_name,
                    "content": result
                }));
            }
        }
    }
    msgs
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockProvider {
        id: &'static str,
        model: &'static str,
        local: bool,
        outcome: Result<&'static str, &'static str>,
    }

    impl BrainProvider for MockProvider {
        fn id(&self) -> &'static str { self.id }
        fn model(&self) -> &str { self.model }
        fn is_local(&self) -> bool { self.local }
        fn complete<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
            let res = self.outcome.map(|s| (s.to_string(), Vec::new())).map_err(|e| e.to_string());
            Box::pin(async move { res })
        }
        fn health(&self) -> BoxFuture<'_, HealthStatus> {
            Box::pin(async move {
                HealthStatus { ok: self.outcome.is_ok(), label: self.id.into(), detail: self.model.into(), latency_ms: Some(1) }
            })
        }
    }

    #[tokio::test]
    async fn cloud_first_fails_over_to_local() {
        let router = DualBrainRouter::with_providers(
            BrainStrategy::CloudFirst,
            Box::new(MockProvider { id: "ollama", model: "qwen2.5:1.5b", local: true, outcome: Ok("local ok") }),
            Box::new(MockProvider { id: "openrouter", model: "gemini-2.5-flash", local: false, outcome: Err("no key") }),
        );
        let reply = router.ask("status report").await.unwrap();
        assert_eq!(reply.provider_label, "ollama");
        assert!(reply.fallback_used);
        assert_eq!(reply.text, "local ok");
    }

    #[tokio::test]
    async fn silence_command_short_circuits() {
        let router = DualBrainRouter::with_providers(
            BrainStrategy::LocalOnly,
            Box::new(MockProvider { id: "ollama", model: "qwen2.5:1.5b", local: true, outcome: Err("offline") }),
            Box::new(MockProvider { id: "gemini", model: "gemini-2.5-flash", local: false, outcome: Err("no key") }),
        );
        let reply = router.ask("silence").await.unwrap();
        assert_eq!(reply.text, "Silenced.");
    }

    #[test]
    fn builds_multimodal_vision_and_tool_turns_for_gemini_and_openai() {
        let turns = vec![
            ChatTurn::UserVision { text: "What is on my screen?".into(), image_jpeg_b64: "AAAA".into() },
            ChatTurn::Assistant {
                text: "".into(),
                tool_calls: vec![ToolCall::SearchFiles { query: "wallpaper".into(), folder_hint: None }],
                raw_gemini_parts: Some(vec![json!({
                    "functionCall": { "name": "search_files", "args": { "query": "wallpaper" } },
                    "thoughtSignature": "sig_test_123"
                })]),
            },
            ChatTurn::ToolResult { tool_name: "search_files".into(), result: "/tmp/wall.jpg".into() },
        ];
        let g = build_gemini_contents(&turns);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].pointer("/parts/1/inline_data/mime_type").and_then(|v| v.as_str()), Some("image/jpeg"));
        assert_eq!(g[1].pointer("/parts/0/functionCall/name").and_then(|v| v.as_str()), Some("search_files"));
        assert_eq!(g[1].pointer("/parts/0/thoughtSignature").and_then(|v| v.as_str()), Some("sig_test_123"));
        assert_eq!(g[2].pointer("/parts/0/functionResponse/name").and_then(|v| v.as_str()), Some("search_files"));

        let o = build_openai_messages("sys", &turns);
        assert_eq!(o.len(), 4);
        assert!(o[1].pointer("/content/1/image_url/url").and_then(|v| v.as_str()).unwrap().starts_with("data:image/jpeg;base64,"));
        assert_eq!(o[2].pointer("/tool_calls/0/function/name").and_then(|v| v.as_str()), Some("search_files"));
        assert_eq!(o[3].get("role").and_then(|v| v.as_str()), Some("tool"));
    }
}
