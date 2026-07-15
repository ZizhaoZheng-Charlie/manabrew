//! Diana's LLM strategist service.
//!
//! Runs beside the diana-pod node and receives per-seat projections from the
//! Rust relay whenever Diana's seat gets priority for a meaningful decision.
//! Returns a structured `DecisionResponse` the node forwards to Forge as an
//! action index into the legal-action list.
//!
//! ## Contract
//!
//! * The service is given only the seat's own hand, own strategy profile, public
//!   zones, and the legal action list. Never inspects opponent hidden zones.
//! * Provider timeouts fall back to a deterministic `deterministic` provider
//!   built into this crate; that provider is also the default when no external
//!   API keys are configured.
//! * The response is validated before being returned to the caller; malformed
//!   provider output is treated the same as a provider error.
//! * Announcements are public action summaries — they never contain private
//!   chain-of-thought or hidden state.

pub mod deterministic;
pub mod dto;
pub mod http;
pub mod provider;

pub use dto::{DecisionRequest, DecisionResponse, LegalAction, ProviderKind, StrategistConfig};
pub use provider::{Provider, ProviderError};

/// Health-check response emitted at `GET /health`.
#[derive(Debug, serde::Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub provider: ProviderKind,
    pub model: Option<String>,
}
