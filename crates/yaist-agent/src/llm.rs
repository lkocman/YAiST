//! Client for an OpenAI-compatible chat endpoint (llama.cpp's llama-server).

use std::time::Duration;

use anyhow::{anyhow, bail, Context as _, Result};
use serde_json::{json, Map, Value};

#[derive(Clone, Debug)]
pub struct LlmConfig {
    pub url: String,
    pub model: String,
}

impl LlmConfig {
    /// `YAIST_LLM_URL` (default `http://127.0.0.1:8080`) and `YAIST_LLM_MODEL`.
    pub fn from_env() -> Self {
        Self {
            url: std::env::var("YAIST_LLM_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into()).trim_end_matches('/').to_owned(),
            model: std::env::var("YAIST_LLM_MODEL").unwrap_or_else(|_| "local".into()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// `Err` holds the raw text when the model produced invalid JSON.
    pub arguments: std::result::Result<Map<String, Value>, String>,
}

pub struct Reply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    /// The assistant message for history, including any fallback tool call IDs.
    pub message: Value,
    /// How fast the model read the prompt and wrote the answer, when the
    /// server says (llama.cpp's `timings`).
    pub speed: Option<Speed>,
}

/// llama.cpp's timings for one reply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speed {
    /// Prompt tokens read (not counting those reused from the cache).
    pub prompt_tokens: u64,
    pub prompt_per_second: f64,
    /// Tokens of the answer.
    pub answer_tokens: u64,
    pub answer_per_second: f64,
}

impl Speed {
    /// From a chat completion's `timings`, if it has them.
    pub fn from_timings(t: &Value) -> Option<Self> {
        Some(Self {
            prompt_tokens: t["prompt_n"].as_u64()?,
            prompt_per_second: t["prompt_per_second"].as_f64().unwrap_or(0.0),
            answer_tokens: t["predicted_n"].as_u64()?,
            answer_per_second: t["predicted_per_second"].as_f64().unwrap_or(0.0),
        })
    }

    /// For people: "prompt 412 tokens at 95 tok/s · answer 38 tokens at 9.1 tok/s".
    pub fn describe(&self) -> String {
        format!(
            "prompt {} tokens at {:.0} tok/s · answer {} tokens at {:.1} tok/s",
            self.prompt_tokens, self.prompt_per_second, self.answer_tokens, self.answer_per_second
        )
    }
}

#[derive(Clone)]
pub struct LlmClient {
    http: reqwest::Client,
    pub config: LlmConfig,
}

impl LlmClient {
    pub fn new(config: LlmConfig) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(180)).build().expect("HTTP client");
        Self { http, config }
    }

    /// The loaded model; doubles as a health check.
    pub async fn model_info(&self) -> Result<ModelInfo> {
        let v: Value =
            self.http.get(format!("{}/v1/models", self.config.url)).timeout(Duration::from_secs(3)).send().await?.error_for_status()?.json().await?;
        Ok(ModelInfo::from_id(v["data"][0]["id"].as_str().unwrap_or("unknown model")))
    }
}

/// What the model server reports about the model.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelInfo {
    pub name: String,
    /// Running on the processor because there is no usable discrete GPU:
    /// the launcher marks the alias with "@cpu" (scripts/llm-server.sh).
    pub cpu: bool,
}

impl ModelInfo {
    fn from_id(id: &str) -> Self {
        let (id, cpu) = match id.strip_suffix("@cpu") {
            Some(rest) => (rest, true),
            None => (id, false),
        };
        // "unsloth/Qwen3-4B-Instruct-2507-GGUF:Q4_K_M" -> "Qwen3-4B-Instruct-2507"
        let name = id.rsplit('/').next().unwrap_or(id);
        let name = name.split(':').next().unwrap_or(name);
        Self { name: name.trim_end_matches(".gguf").trim_end_matches("-GGUF").to_owned(), cpu }
    }
}

impl LlmClient {
    pub async fn chat(&self, messages: &[Value], tools: &[Value]) -> Result<Reply> {
        self.chat_limited(messages, tools, 600).await
    }

    pub async fn chat_limited(&self, messages: &[Value], tools: &[Value], max_tokens: u32) -> Result<Reply> {
        let mut body = json!({
            "model": self.config.model,
            "messages": messages,
            "tools": tools,
            "tool_choice": "auto",
            "temperature": 0.2,
            "max_tokens": max_tokens,
            // llama.cpp: reuse the KV cache for the unchanged prompt prefix
            // (system prompt + tool schemas), the main latency win.
            "cache_prompt": true,
        });
        // Plain text, e.g. a summary: no tools to offer.
        if tools.is_empty() {
            if let Some(b) = body.as_object_mut() {
                b.remove("tools");
                b.remove("tool_choice");
            }
        }
        let resp =
            self.http.post(format!("{}/v1/chat/completions", self.config.url)).json(&body).send().await.context("contacting the local model")?;
        let status = resp.status();
        let v: Value = resp.json().await.context("reading the model's reply")?;
        if !status.is_success() {
            bail!("model server returned {status}: {}", v["error"]["message"].as_str().unwrap_or(""));
        }
        Self::parse_reply(&v)
    }

    fn parse_reply(v: &Value) -> Result<Reply> {
        let mut message = v["choices"][0]["message"].clone();
        if message.is_null() {
            return Err(anyhow!("model server returned no message"));
        }
        let content = message["content"].as_str().unwrap_or("").trim().to_owned();
        let mut tool_calls = Vec::new();
        if let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) {
            // A result refers to its call by ID on the next turn. Reserve even
            // the IDs later in this reply before filling gaps in the history.
            let reserved: std::collections::HashSet<_> = calls.iter().filter_map(|c| c["id"].as_str().map(str::to_owned)).collect();
            let mut next = 0;
            for call in calls {
                if !call.is_object() {
                    bail!("model server returned a malformed tool call");
                }
                let id = match call["id"].as_str() {
                    Some(id) if !id.is_empty() => id.to_owned(),
                    _ => loop {
                        let id = format!("call_{next}");
                        next += 1;
                        if !reserved.contains(&id) {
                            call["id"] = json!(id);
                            break id;
                        }
                    },
                };
                let raw = call["function"]["arguments"].as_str().unwrap_or("{}");
                let arguments = match serde_json::from_str::<Value>(raw) {
                    Ok(Value::Object(m)) => Ok(m),
                    _ => Err(raw.to_owned()),
                };
                tool_calls.push(ToolCall { id, name: call["function"]["name"].as_str().unwrap_or("").to_owned(), arguments });
            }
        }
        Ok(Reply { content, tool_calls, message, speed: Speed::from_timings(&v["timings"]) })
    }
}

#[cfg(test)]
mod tests {
    use super::{ModelInfo, Speed};

    #[test]
    fn fallback_ids_match_history_and_do_not_shadow_server_ids() {
        let calls = serde_json::json!([
            {"function": {"name": "graphics__status", "arguments": "{}"}},
            {"id": "call_0", "function": {"name": "upgrade__latest", "arguments": "{}"}},
            {"id": null, "function": {"name": "packages__search", "arguments": "{\"query\":\"vim\"}"}}
        ]);
        let reply =
            super::LlmClient::parse_reply(&serde_json::json!({"choices": [{"message": {"role": "assistant", "tool_calls": calls}}]})).unwrap();
        assert_eq!(reply.tool_calls.len(), 3);
        assert_eq!(reply.tool_calls[1].id, "call_0");
        let mut ids = std::collections::HashSet::new();
        for (i, call) in reply.tool_calls.iter().enumerate() {
            assert_eq!(reply.message["tool_calls"][i]["id"], call.id);
            assert!(ids.insert(&call.id));
        }
    }

    #[test]
    fn malformed_call_returns_an_error() {
        let response = serde_json::json!({"choices": [{"message": {"tool_calls": [42]}}]});
        assert!(super::LlmClient::parse_reply(&response).is_err());
    }

    #[test]
    fn plain_reply_keeps_its_original_message() {
        let message = serde_json::json!({"role": "assistant", "content": "Hello"});
        let reply = super::LlmClient::parse_reply(&serde_json::json!({"choices": [{"message": message}]})).unwrap();
        assert!(reply.tool_calls.is_empty());
        assert_eq!(reply.message, message);
    }

    #[test]
    fn llama_cpp_timings() {
        let t = serde_json::json!({"prompt_n": 412, "prompt_ms": 4336.8, "prompt_per_second": 95.0, "predicted_n": 38, "predicted_per_second": 9.14});
        let s = Speed::from_timings(&t).unwrap();
        assert_eq!(s.describe(), "prompt 412 tokens at 95 tok/s · answer 38 tokens at 9.1 tok/s");
        assert_eq!(Speed::from_timings(&serde_json::Value::Null), None);
    }

    #[test]
    fn model_names() {
        assert_eq!(ModelInfo::from_id("unsloth/Qwen3-4B-Instruct-2507-GGUF:Q4_K_M"), ModelInfo { name: "Qwen3-4B-Instruct-2507".into(), cpu: false });
        assert_eq!(
            ModelInfo::from_id("unsloth/Qwen3-4B-Instruct-2507-GGUF:Q4_K_M@cpu"),
            ModelInfo { name: "Qwen3-4B-Instruct-2507".into(), cpu: true }
        );
        assert_eq!(ModelInfo::from_id("qwen3-4b-instruct-2507@cpu"), ModelInfo { name: "qwen3-4b-instruct-2507".into(), cpu: true });
        assert_eq!(ModelInfo::from_id("/m/Qwen3-0.6B-Q8_0.gguf"), ModelInfo { name: "Qwen3-0.6B-Q8_0".into(), cpu: false });
    }
}
