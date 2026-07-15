//! HTTP surface for the strategist. Two endpoints:
//!
//! - `GET /health` — liveness probe used by compose and the node.
//! - `POST /decision` — the diana-pod node posts a `DecisionRequest` and
//!   waits (or times out) for a `DecisionResponse`. Every timeout, malformed
//!   provider response, or transport error is transparently mapped to the
//!   deterministic provider so the game never deadlocks.

use std::sync::Arc;

use axum::{Json, Router, extract::State, routing::{get, post}};
use tracing::warn;

use crate::deterministic::DeterministicProvider;
use crate::dto::{DecisionRequest, DecisionResponse, ProviderKind, StrategistConfig};
use crate::provider::{Provider, ProviderError, build_provider};
use crate::HealthResponse;

#[derive(Debug, Clone)]
pub struct AppState {
    pub config: Arc<StrategistConfig>,
    pub primary: Arc<dyn Provider>,
    pub fallback: Arc<dyn Provider>,
}

pub fn build_router(config: StrategistConfig) -> Router {
    let primary: Arc<dyn Provider> = Arc::from(build_provider(&config));
    let fallback: Arc<dyn Provider> = Arc::new(DeterministicProvider::new());
    let state = AppState {
        config: Arc::new(config),
        primary,
        fallback,
    };
    Router::new()
        .route("/health", get(health))
        .route("/decision", post(decision))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        provider: state.primary.kind(),
        model: state.config.model.clone(),
    })
}

async fn decision(
    State(state): State<AppState>,
    Json(req): Json<DecisionRequest>,
) -> Json<DecisionResponse> {
    let timeout = std::time::Duration::from_millis(state.config.timeout_ms);

    // Primary attempt with timeout.
    let primary = state.primary.clone();
    let primary_result = tokio::time::timeout(timeout, primary.decide(&req)).await;
    match primary_result {
        Ok(Ok(response)) => Json(response),
        Ok(Err(err)) => {
            warn!("Diana primary provider error, falling back: {err}");
            Json(fallback(&state, &req).await)
        }
        Err(_) => {
            warn!(
                "Diana primary provider timed out after {}ms, falling back",
                state.config.timeout_ms
            );
            Json(fallback(&state, &req).await)
        }
    }
}

async fn fallback(state: &AppState, req: &DecisionRequest) -> DecisionResponse {
    match state.fallback.decide(req).await {
        Ok(mut r) => {
            r.used_fallback = true;
            r.source = ProviderKind::Deterministic;
            r
        }
        Err(ProviderError::IllegalChoice(_)) => {
            // Absolutely last-ditch: return the first legal action so the game
            // still progresses. Never leaves the pod without a legal answer.
            let choice = req
                .legal_actions
                .first()
                .cloned()
                .map(|a| DecisionResponse {
                    request_id: req.request_id.clone(),
                    chosen_action_id: a.action_id,
                    public_announcement: format!("Diana: {}", a.label),
                    source: ProviderKind::Deterministic,
                    used_fallback: true,
                });
            choice.unwrap_or_else(|| DecisionResponse {
                request_id: req.request_id.clone(),
                chosen_action_id: String::new(),
                public_announcement: "Diana passes".into(),
                source: ProviderKind::Deterministic,
                used_fallback: true,
            })
        }
        Err(err) => {
            warn!("Deterministic fallback provider errored: {err}");
            DecisionResponse {
                request_id: req.request_id.clone(),
                chosen_action_id: req
                    .legal_actions
                    .first()
                    .map(|a| a.action_id.clone())
                    .unwrap_or_default(),
                public_announcement: "Diana passes".into(),
                source: ProviderKind::Deterministic,
                used_fallback: true,
            }
        }
    }
}
