//! Public JSON schema shared by the diana-pod node and this service.
//!
//! The dtos deliberately stay minimal so the node can serialize a per-seat
//! projection into them without leaking hidden information. Every field is
//! either public (battlefield, graveyards, exile), self-observable (own hand,
//! own strategy profile), or a count (opponent hand/library sizes).

use serde::{Deserialize, Serialize};

/// Provider selection for the strategist. Mirrors the compose environment
/// variable `DIANA_STRATEGIST_PROVIDER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    /// Bounded deterministic chooser. Always available and used as the
    /// fallback for every other provider.
    Deterministic,
    Openai,
    Anthropic,
    /// Any OpenAI-compatible endpoint (Ollama, local vLLM, LiteLLM, etc.).
    OpenaiCompatible,
}

impl Default for ProviderKind {
    fn default() -> Self {
        Self::Deterministic
    }
}

/// Runtime configuration for the strategist.
#[derive(Debug, Clone)]
pub struct StrategistConfig {
    pub host: String,
    pub port: u16,
    pub provider: ProviderKind,
    pub model: Option<String>,
    pub endpoint: Option<String>,
    pub api_key: Option<String>,
    pub timeout_ms: u64,
    pub max_retries: u32,
}

impl StrategistConfig {
    pub fn from_env() -> Self {
        let host = std::env::var("DIANA_STRATEGIST_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = std::env::var("DIANA_STRATEGIST_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let provider = std::env::var("DIANA_STRATEGIST_PROVIDER")
            .ok()
            .and_then(|v| match v.to_ascii_lowercase().as_str() {
                "deterministic" => Some(ProviderKind::Deterministic),
                "openai" => Some(ProviderKind::Openai),
                "anthropic" => Some(ProviderKind::Anthropic),
                "openai-compatible" | "openai_compatible" => Some(ProviderKind::OpenaiCompatible),
                _ => None,
            })
            .unwrap_or_default();
        let model = std::env::var("DIANA_STRATEGIST_MODEL").ok().filter(|s| !s.is_empty());
        let endpoint = std::env::var("DIANA_STRATEGIST_ENDPOINT").ok().filter(|s| !s.is_empty());
        let api_key = match provider {
            ProviderKind::Openai => std::env::var("OPENAI_API_KEY").ok(),
            ProviderKind::Anthropic => std::env::var("ANTHROPIC_API_KEY").ok(),
            ProviderKind::OpenaiCompatible => std::env::var("DIANA_STRATEGIST_API_KEY").ok(),
            ProviderKind::Deterministic => None,
        };
        let timeout_ms = std::env::var("DIANA_STRATEGIST_TIMEOUT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(2000);
        let max_retries = std::env::var("DIANA_STRATEGIST_MAX_RETRIES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1);
        Self {
            host,
            port,
            provider,
            model,
            endpoint,
            api_key,
            timeout_ms,
            max_retries,
        }
    }
}

/// One legal action offered to the strategist. The node populates the
/// `action_id` with an opaque token it can later resolve back to a Forge
/// SpellAbility; the strategist echoes the chosen `action_id` verbatim.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegalAction {
    pub action_id: String,
    /// Short public label ("Cast Sol Ring", "Pass priority", etc.). Never
    /// contains hidden data — clients see the same label.
    pub label: String,
    /// Coarse role tag ("ramp", "removal", "counter", "wipe", "combo",
    /// "protection", "close", "pass", "acknowledge", …). Optional.
    #[serde(default)]
    pub role: Option<String>,
    /// If the action targets a specific player, this is that player's seat id.
    #[serde(default)]
    pub target_seat_id: Option<String>,
}

/// Meaningful decision request. The node builds one of these whenever Diana's
/// seat is asked to make a non-trivial choice; trivial priority passes are
/// answered deterministically inside the node itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionRequest {
    /// Stable request id — the strategist echoes this back so the node can
    /// correlate the response with its outstanding prompt.
    pub request_id: String,
    /// Diana's seat id. Anything else in `game_state.players` is redacted.
    pub seat_id: String,
    /// Redacted per-seat projection of the current game state.
    pub game_state: serde_json::Value,
    /// The strategy profile the deck-lab produced for this deck. Never mutated.
    pub strategy_profile: serde_json::Value,
    /// List of legal actions the strategist may choose from. Order is stable
    /// per request.
    pub legal_actions: Vec<LegalAction>,
    /// Wall-clock deadline in milliseconds since epoch. If the strategist
    /// cannot answer before this, the node uses the deterministic fallback
    /// answer.
    pub deadline_epoch_ms: u64,
}

/// Structured response the strategist returns. `chosen_action_id` must match
/// one of the `legal_actions`; anything else is treated as malformed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionResponse {
    pub request_id: String,
    pub chosen_action_id: String,
    /// Public one-line summary of the action, safe to broadcast to spectators.
    pub public_announcement: String,
    /// Provider that produced the response (for observability).
    pub source: ProviderKind,
    /// Whether the deterministic fallback was engaged.
    pub used_fallback: bool,
}
