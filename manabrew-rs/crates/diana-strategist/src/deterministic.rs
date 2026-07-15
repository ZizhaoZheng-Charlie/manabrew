//! Deterministic fallback provider. Chooses the "safest playable" action from
//! the legal list using only the role tag and the current plan hint the node
//! forwards. Never contacts any external service.
//!
//! Even when a paid provider is configured, this module is used as a fallback
//! for every provider error, so the game can always progress.

use async_trait::async_trait;

use crate::dto::{DecisionRequest, DecisionResponse, LegalAction, ProviderKind};
use crate::provider::{Provider, ProviderError};

#[derive(Debug, Default, Clone)]
pub struct DeterministicProvider {}

impl DeterministicProvider {
    pub fn new() -> Self { Self {} }

    fn priority_of(role: &str) -> u32 {
        // Higher wins. Deliberately conservative — favours advancing the plan
        // without risky lines.
        match role {
            "close" => 100,
            "combo" => 90,
            "protection" => 80,
            "removal" => 70,
            "counter" => 65,
            "wipe" => 60,
            "commander" => 55,
            "engine" => 50,
            "draw" => 45,
            "ramp" => 40,
            "fixing" => 35,
            "acknowledge" => 20,
            "pass" => 10,
            _ => 25,
        }
    }
}

#[async_trait]
impl Provider for DeterministicProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Deterministic
    }

    async fn decide(&self, req: &DecisionRequest) -> Result<DecisionResponse, ProviderError> {
        if req.legal_actions.is_empty() {
            return Err(ProviderError::IllegalChoice("no legal actions".into()));
        }
        // Prefer the highest-priority role; break ties by legal-action index
        // so decisions are stable across identical requests.
        let mut best: Option<(u32, usize, &LegalAction)> = None;
        for (i, a) in req.legal_actions.iter().enumerate() {
            let role = a.role.as_deref().unwrap_or("");
            let score = Self::priority_of(role);
            let candidate = (score, i, a);
            best = Some(match best {
                Some(prev) if prev.0 >= score => prev,
                _ => candidate,
            });
        }
        let chosen = best.map(|(_, _, a)| a).unwrap_or(&req.legal_actions[0]);
        Ok(DecisionResponse {
            request_id: req.request_id.clone(),
            chosen_action_id: chosen.action_id.clone(),
            public_announcement: format!("Diana: {}", chosen.label),
            source: ProviderKind::Deterministic,
            used_fallback: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(id: &str, role: &str, label: &str) -> LegalAction {
        LegalAction {
            action_id: id.into(),
            label: label.into(),
            role: Some(role.into()),
            target_seat_id: None,
        }
    }

    #[tokio::test]
    async fn prefers_close_over_ramp() {
        let provider = DeterministicProvider::new();
        let request = DecisionRequest {
            request_id: "r".into(),
            seat_id: "diana".into(),
            game_state: serde_json::Value::Null,
            strategy_profile: serde_json::Value::Null,
            legal_actions: vec![
                action("a1", "ramp", "Play Sol Ring"),
                action("a2", "close", "Cast game-winning combo"),
                action("a3", "pass", "Pass priority"),
            ],
            deadline_epoch_ms: u64::MAX,
        };
        let resp = provider.decide(&request).await.expect("decision");
        assert_eq!(resp.chosen_action_id, "a2");
        assert_eq!(resp.source, ProviderKind::Deterministic);
        assert!(!resp.used_fallback);
    }

    #[tokio::test]
    async fn errors_on_empty_actions() {
        let provider = DeterministicProvider::new();
        let request = DecisionRequest {
            request_id: "r".into(),
            seat_id: "diana".into(),
            game_state: serde_json::Value::Null,
            strategy_profile: serde_json::Value::Null,
            legal_actions: vec![],
            deadline_epoch_ms: u64::MAX,
        };
        let err = provider.decide(&request).await.expect_err("must error");
        assert!(matches!(err, ProviderError::IllegalChoice(_)));
    }
}
