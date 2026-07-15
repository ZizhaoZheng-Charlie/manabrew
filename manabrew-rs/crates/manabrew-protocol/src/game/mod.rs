use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::prompts::common::TargetRef;

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "game/index.ts")]
pub struct GameViewDto {
    pub game_id: String,
    pub turn: u32,
    pub step: String,
    pub combat_assignments: Vec<CombatAssignmentDto>,
    pub active_player_id: String,
    pub priority_player_id: String,
    pub players: Vec<PlayerDto>,
    pub battlefield: Vec<CardDto>,
    pub stack: Vec<StackObjectDto>,
    pub game_over: bool,
    pub winner_id: Option<String>,
    pub monarch_id: Option<String>,
    pub initiative_holder_id: Option<String>,
}

impl GameViewDto {
    pub fn empty(game_id: String) -> Self {
        Self {
            game_id,
            step: "main1".into(),
            ..Default::default()
        }
    }

    pub fn player(&self, id: &str) -> Option<&PlayerDto> {
        self.players.iter().find(|p| p.id == id)
    }

    pub fn all_zone_cards(&self) -> impl Iterator<Item = &CardDto> {
        self.battlefield
            .iter()
            .chain(self.players.iter().flat_map(|p| {
                p.hand
                    .iter()
                    .chain(p.graveyard.iter())
                    .chain(p.exile.iter())
                    .chain(p.command_zone.iter())
            }))
    }

    /// Returns a per-seat projection of this game view. Opponents' hidden zones
    /// (hand, hidden exile) have their card identities scrubbed while their
    /// counts remain authoritative. Public zones (battlefield, graveyard,
    /// command, revealed exile) are preserved.
    ///
    /// The `viewer_id` seat's own hidden zones are preserved unchanged. If the
    /// `viewer_id` is empty or does not match any seat, every hand is redacted
    /// (safe default for spectator broadcasts).
    ///
    /// This is the one visibility contract the relay, harness, snapshot
    /// extractor, and AI strategist services all share; every callsite that
    /// prepares a payload for a specific seat must run it through this
    /// projection before publishing.
    pub fn project_for_seat(mut self, viewer_id: &str) -> Self {
        for p in self.players.iter_mut() {
            // Ensure hand_count is authoritative even before projection.
            if p.hand_count == 0 && !p.hand.is_empty() {
                p.hand_count = p.hand.len();
            }
            if p.id != viewer_id {
                p.hand = Vec::new();
                // Face-down or hidden exile cards belong to their owner; strip
                // only face-down entries by clearing identity while retaining
                // the presence via hidden_exile_count.
                let mut visible_exile = Vec::with_capacity(p.exile.len());
                let mut hidden = 0usize;
                for card in p.exile.drain(..) {
                    if card.is_face_down {
                        hidden += 1;
                    } else {
                        visible_exile.push(card);
                    }
                }
                p.hidden_exile_count = p.hidden_exile_count.saturating_add(hidden);
                p.exile = visible_exile;
            }
        }
        // Face-down stack objects are only readable to their controller (in v1
        // we conservatively strip them for every other viewer).
        self.stack.retain(|obj| {
            !obj.identity.name.is_empty() || obj.controller_id == viewer_id
        });
        self
    }

    /// Returns a spectator-safe projection: every seat's hidden zones are
    /// redacted. Suitable for spectator broadcasts and general log analytics.
    pub fn project_for_spectator(self) -> Self {
        self.project_for_seat("")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "game/index.ts")]
pub struct CombatAssignmentDto {
    pub blocker_id: String,
    pub attacker_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "game/index.ts")]
pub enum PlayerStatus {
    #[default]
    Playing,
    Lost,
    Conceded,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "game/index.ts")]
pub struct PlayerDto {
    pub id: String,
    pub name: String,
    pub status: PlayerStatus,
    pub is_human: bool,
    pub life: i32,
    pub poison: i32,
    pub hand: Vec<CardDto>,
    pub graveyard: Vec<CardDto>,
    pub exile: Vec<CardDto>,
    pub command_zone: Vec<CardDto>,
    /// Authoritative hidden-zone count for the seat's library. Clients and AIs
    /// use this even when they cannot see the identities of library cards.
    pub library_count: usize,
    /// Authoritative hidden-zone count for the seat's hand. Redacted views
    /// (see [`GameViewDto::project_for_seat`]) rely on this count remaining
    /// truthful even when the `hand` vec is scrubbed.
    #[serde(default)]
    pub hand_count: usize,
    /// Face-down or otherwise hidden exile cards known to be owned by this
    /// seat but whose identities are not (yet) public. Counts only, no names.
    #[serde(default)]
    pub hidden_exile_count: usize,
    #[ts(type = "Record<string, number>")]
    pub mana_pool: HashMap<String, i32>,
    #[ts(type = "Record<string, number>")]
    pub commander_damage: HashMap<String, i32>,
    pub energy_counters: i32,
    pub radiation_counters: i32,
    pub has_city_blessing: bool,
    pub ring_level: i32,
    pub speed: i32,
    pub experience_counters: i32,
    pub ticket_counters: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "game/index.ts")]
pub struct CardIdentity {
    pub name: String,
    pub set_code: String,
    pub card_number: String,
    pub is_token: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "game/index.ts")]
pub struct CardDto {
    pub id: String,
    pub identity: CardIdentity,
    pub color: String,
    pub mana_cost: String,
    pub cmc: i32,
    pub types: Vec<String>,
    pub subtypes: Vec<String>,
    pub supertypes: Vec<String>,
    pub power: Option<String>,
    pub toughness: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub base_power: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub base_toughness: Option<i32>,
    pub text: String,
    pub controller_id: String,
    pub owner_id: String,
    pub zone_id: String,
    pub tapped: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_crewed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_attacking: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attacking_player_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attack_target_id: Option<String>,
    pub keywords: Vec<String>,
    #[ts(type = "Record<string, number>")]
    pub counters: HashMap<String, i32>,
    pub damage: i32,
    pub summoning_sick: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_copy: bool,
    pub is_double_faced: bool,
    pub is_transformed: bool,
    pub is_face_down: bool,
    pub is_bestowed: bool,
    pub phased_out: bool,
    pub exerted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_ring_bearer: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attached_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub flashback_cost: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kicker_cost: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effective_mana_cost: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub madness_cost: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_madness_exiled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_plotted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_warp_exiled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub foil: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub would_die_in_combat: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = "game/index.ts")]
pub struct StackObjectDto {
    pub id: String,
    pub source_id: String,
    pub controller_id: String,
    pub identity: CardIdentity,
    pub text: String,
    pub is_permanent_spell: bool,
    pub is_casting: bool,
    pub targets: Vec<TargetRef>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS, strum_macros::Display,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "game/index.ts")]
pub enum TargetingIntent {
    #[default]
    Damage,
    Destroy,
    Sacrifice,
    Exile,
    Bounce,
    Mill,
    Discard,
    Counter,
    Tap,
    Untap,
    Copy,
    Buff,
    Debuff,
    Heal,
    LoseLife,
    Reveal,
    Draw,
    GainControl,
    Fight,
    Attach,
    Attack,
    Block,
    Hostile,
    Friendly,
}

impl TargetingIntent {
    pub fn prefers_arrow(self) -> bool {
        matches!(self, TargetingIntent::Attack | TargetingIntent::Block)
    }

    pub fn is_hostile(self) -> bool {
        matches!(
            self,
            TargetingIntent::Damage
                | TargetingIntent::Destroy
                | TargetingIntent::Sacrifice
                | TargetingIntent::Exile
                | TargetingIntent::Bounce
                | TargetingIntent::Mill
                | TargetingIntent::Discard
                | TargetingIntent::Counter
                | TargetingIntent::Tap
                | TargetingIntent::Debuff
                | TargetingIntent::LoseLife
                | TargetingIntent::GainControl
                | TargetingIntent::Fight
                | TargetingIntent::Hostile
        )
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "game/index.ts")]
pub struct PlaymatSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub texture: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub border_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub border_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub offset_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub offset_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub zoom: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blur: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub brightness: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub color: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(id: &str) -> PlayerDto {
        PlayerDto {
            id: id.into(),
            name: id.into(),
            status: PlayerStatus::Playing,
            is_human: true,
            life: 40,
            poison: 0,
            hand: vec![CardDto {
                id: format!("{id}-h1"),
                identity: CardIdentity {
                    name: "SecretCard".into(),
                    ..Default::default()
                },
                ..Default::default()
            }],
            graveyard: Vec::new(),
            exile: vec![CardDto {
                id: format!("{id}-e1"),
                identity: CardIdentity {
                    name: "FaceDownExile".into(),
                    ..Default::default()
                },
                is_face_down: true,
                ..Default::default()
            }],
            command_zone: Vec::new(),
            library_count: 99,
            hand_count: 1,
            hidden_exile_count: 0,
            mana_pool: Default::default(),
            commander_damage: Default::default(),
            energy_counters: 0,
            radiation_counters: 0,
            has_city_blessing: false,
            ring_level: 0,
            speed: 0,
            experience_counters: 0,
            ticket_counters: 0,
        }
    }

    #[test]
    fn projection_scrubs_opponent_hands_and_face_down_exile() {
        let view = GameViewDto {
            game_id: "g".into(),
            turn: 1,
            step: "main1".into(),
            active_player_id: "a".into(),
            priority_player_id: "a".into(),
            players: vec![seat("a"), seat("b")],
            ..Default::default()
        };

        let for_a = view.clone().project_for_seat("a");
        assert_eq!(for_a.player("a").unwrap().hand.len(), 1, "own hand preserved");
        assert_eq!(for_a.player("a").unwrap().hand_count, 1);
        assert!(for_a.player("b").unwrap().hand.is_empty(), "opponent hand scrubbed");
        assert_eq!(
            for_a.player("b").unwrap().hand_count,
            1,
            "opponent hand count preserved"
        );
        assert!(
            for_a.player("b").unwrap().exile.is_empty(),
            "opponent face-down exile stripped"
        );
        assert_eq!(
            for_a.player("b").unwrap().hidden_exile_count,
            1,
            "opponent face-down exile counted"
        );

        // Spectator projection redacts every seat.
        let spectator = view.project_for_spectator();
        assert!(spectator.player("a").unwrap().hand.is_empty());
        assert!(spectator.player("b").unwrap().hand.is_empty());
        assert_eq!(spectator.player("a").unwrap().hand_count, 1);
        assert_eq!(spectator.player("b").unwrap().hand_count, 1);
    }
}
