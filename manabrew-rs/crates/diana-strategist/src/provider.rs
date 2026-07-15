//! Provider abstraction. Every provider must be able to answer within
//! `StrategistConfig::timeout_ms`; the http layer enforces this with a hard
//! deadline and falls back to the deterministic provider on any error.

use async_trait::async_trait;

use crate::deterministic::DeterministicProvider;
use crate::dto::{DecisionRequest, DecisionResponse, ProviderKind, StrategistConfig};

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("provider timed out after {0} ms")]
    Timeout(u64),
    #[error("provider returned malformed output: {0}")]
    Malformed(String),
    #[error("provider transport error: {0}")]
    Transport(String),
    #[error("provider chose an action not in the legal list: {0}")]
    IllegalChoice(String),
}

/// Runtime provider trait. Kept small and object-safe so a single
/// `Arc<dyn Provider + Send + Sync>` covers every backend.
#[async_trait]
pub trait Provider: Send + Sync + std::fmt::Debug {
    fn kind(&self) -> ProviderKind;

    async fn decide(&self, req: &DecisionRequest) -> Result<DecisionResponse, ProviderError>;
}

/// Build the primary provider based on config, with a `DeterministicProvider`
/// automatically wrapped as fallback.
pub fn build_provider(config: &StrategistConfig) -> Box<dyn Provider> {
    match config.provider {
        ProviderKind::Deterministic => Box::new(DeterministicProvider::new()),
        ProviderKind::Openai => Box::new(openai::OpenAiProvider::new(config.clone())),
        ProviderKind::Anthropic => Box::new(anthropic::AnthropicProvider::new(config.clone())),
        ProviderKind::OpenaiCompatible => {
            Box::new(openai::OpenAiProvider::new_openai_compatible(config.clone()))
        }
    }
}

pub mod openai {
    //! OpenAI provider — supports the chat/completions endpoint. Also used
    //! for OpenAI-compatible providers (Ollama, vLLM, LiteLLM) by pointing
    //! `endpoint` at a compatible host.

    use async_trait::async_trait;
    use super::{Provider, ProviderError};
    use crate::dto::{DecisionRequest, DecisionResponse, ProviderKind, StrategistConfig};

    #[derive(Debug, Clone)]
    pub struct OpenAiProvider {
        config: StrategistConfig,
        compatible: bool,
    }

    impl OpenAiProvider {
        pub fn new(config: StrategistConfig) -> Self {
            Self { config, compatible: false }
        }

        pub fn new_openai_compatible(config: StrategistConfig) -> Self {
            Self { config, compatible: true }
        }

        fn endpoint(&self) -> String {
            match self.config.endpoint.clone() {
                Some(e) if !e.is_empty() => e,
                _ => "https://api.openai.com/v1/chat/completions".to_string(),
            }
        }
    }

    #[async_trait]
    impl Provider for OpenAiProvider {
        fn kind(&self) -> ProviderKind {
            if self.compatible { ProviderKind::OpenaiCompatible } else { ProviderKind::Openai }
        }

        async fn decide(&self, req: &DecisionRequest) -> Result<DecisionResponse, ProviderError> {
            let api_key = self.config.api_key.clone()
                .ok_or_else(|| ProviderError::Transport("API key not configured".into()))?;
            let model = self.config.model.clone()
                .ok_or_else(|| ProviderError::Transport("model not configured".into()))?;
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_millis(self.config.timeout_ms))
                .build()
                .map_err(|e| ProviderError::Transport(e.to_string()))?;
            let prompt = super::prompt::build_prompt(req);
            let body = serde_json::json!({
                "model": model,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": super::prompt::SYSTEM_PROMPT },
                    { "role": "user", "content": prompt }
                ],
                "temperature": 0.2
            });
            let resp = client.post(self.endpoint())
                .bearer_auth(&api_key)
                .json(&body)
                .send()
                .await
                .map_err(|e| ProviderError::Transport(e.to_string()))?;
            let value: serde_json::Value = resp.json().await
                .map_err(|e| ProviderError::Transport(e.to_string()))?;
            let content = value["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| ProviderError::Malformed("no message.content".into()))?
                .to_string();
            super::prompt::parse_response(&content, req, self.kind())
        }
    }
}

pub mod anthropic {
    use async_trait::async_trait;
    use super::{Provider, ProviderError};
    use crate::dto::{DecisionRequest, DecisionResponse, ProviderKind, StrategistConfig};

    #[derive(Debug, Clone)]
    pub struct AnthropicProvider {
        config: StrategistConfig,
    }

    impl AnthropicProvider {
        pub fn new(config: StrategistConfig) -> Self { Self { config } }

        fn endpoint(&self) -> String {
            self.config.endpoint.clone()
                .unwrap_or_else(|| "https://api.anthropic.com/v1/messages".to_string())
        }
    }

    #[async_trait]
    impl Provider for AnthropicProvider {
        fn kind(&self) -> ProviderKind { ProviderKind::Anthropic }

        async fn decide(&self, req: &DecisionRequest) -> Result<DecisionResponse, ProviderError> {
            let api_key = self.config.api_key.clone()
                .ok_or_else(|| ProviderError::Transport("API key not configured".into()))?;
            let model = self.config.model.clone()
                .unwrap_or_else(|| "claude-3-5-sonnet-latest".to_string());
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_millis(self.config.timeout_ms))
                .build()
                .map_err(|e| ProviderError::Transport(e.to_string()))?;
            let prompt = super::prompt::build_prompt(req);
            let body = serde_json::json!({
                "model": model,
                "system": super::prompt::SYSTEM_PROMPT,
                "max_tokens": 512,
                "temperature": 0.2,
                "messages": [
                    { "role": "user", "content": prompt }
                ]
            });
            let resp = client.post(self.endpoint())
                .header("x-api-key", api_key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
                .send()
                .await
                .map_err(|e| ProviderError::Transport(e.to_string()))?;
            let value: serde_json::Value = resp.json().await
                .map_err(|e| ProviderError::Transport(e.to_string()))?;
            let content = value["content"][0]["text"]
                .as_str()
                .ok_or_else(|| ProviderError::Malformed("no content[0].text".into()))?
                .to_string();
            super::prompt::parse_response(&content, req, self.kind())
        }
    }
}

pub mod prompt {
    use super::ProviderError;
    use crate::dto::{DecisionRequest, DecisionResponse, ProviderKind};

    pub const SYSTEM_PROMPT: &str =
        "You are Diana, a Magic: the Gathering Commander pilot. You will be given a \
        redacted per-seat game snapshot, your own deck strategy profile, and a list of \
        Forge-legal actions. Pick exactly one action_id from the list and return JSON \
        of the shape {\"chosen_action_id\": string, \"public_announcement\": string}. \
        Never invent action ids and never reference cards you cannot see. \
        Keep announcements short (<= 140 characters) and safe to broadcast — they must \
        contain no hidden information.";

    pub fn build_prompt(req: &DecisionRequest) -> String {
        // Deliberately compact — the underlying models are asked to reason,
        // not to be shown every card image.
        let mut lines = Vec::new();
        lines.push(format!("seat_id: {}", req.seat_id));
        lines.push(format!("request_id: {}", req.request_id));
        lines.push(String::new());
        lines.push("strategy_profile:".to_string());
        lines.push(serde_json::to_string_pretty(&req.strategy_profile).unwrap_or_default());
        lines.push(String::new());
        lines.push("game_state:".to_string());
        lines.push(serde_json::to_string_pretty(&req.game_state).unwrap_or_default());
        lines.push(String::new());
        lines.push("legal_actions:".to_string());
        for (i, a) in req.legal_actions.iter().enumerate() {
            lines.push(format!(
                "  [{}] id={} role={} label={}",
                i,
                a.action_id,
                a.role.as_deref().unwrap_or(""),
                a.label
            ));
        }
        lines.push(String::new());
        lines.push("Respond with JSON only.".to_string());
        lines.join("\n")
    }

    pub fn parse_response(
        raw: &str,
        req: &DecisionRequest,
        source: ProviderKind,
    ) -> Result<DecisionResponse, ProviderError> {
        let value: serde_json::Value = serde_json::from_str(raw.trim())
            .map_err(|e| ProviderError::Malformed(e.to_string()))?;
        let chosen = value["chosen_action_id"]
            .as_str()
            .ok_or_else(|| ProviderError::Malformed("missing chosen_action_id".into()))?
            .to_string();
        if !req.legal_actions.iter().any(|a| a.action_id == chosen) {
            return Err(ProviderError::IllegalChoice(chosen));
        }
        let announcement = value["public_announcement"]
            .as_str()
            .unwrap_or_else(|| default_announcement(&chosen, req))
            .chars()
            .take(140)
            .collect::<String>();
        Ok(DecisionResponse {
            request_id: req.request_id.clone(),
            chosen_action_id: chosen,
            public_announcement: announcement,
            source,
            used_fallback: false,
        })
    }

    fn default_announcement<'a>(chosen: &'a str, req: &'a DecisionRequest) -> &'a str {
        req.legal_actions
            .iter()
            .find(|a| a.action_id == chosen)
            .map(|a| a.label.as_str())
            .unwrap_or("Diana takes an action")
    }
}
