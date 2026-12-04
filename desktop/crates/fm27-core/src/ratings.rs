//! User-owned local analysis weights. Only observed normal attributes enter
//! scoring; these preferences grant no game editing or hidden-data authority.
use crate::{analysis::ROLES, model::ATTRIBUTES, Error, Result, Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_BODY: usize = 64 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RatingPreferences {
    pub revision: u64,
    pub role_weights: BTreeMap<String, BTreeMap<String, u8>>,
    /// Percentage coefficient:30 preserves the original0.3 per fitness point.
    pub condition_penalty: u8,
}
impl Default for RatingPreferences {
    fn default() -> Self {
        Self {
            revision: 0,
            role_weights: BTreeMap::new(),
            condition_penalty: 30,
        }
    }
}
impl RatingPreferences {
    pub fn validate(&self) -> Result<()> {
        if self.condition_penalty > 100 || self.role_weights.len() > ROLES.len() {
            return Err(invalid("Analiz ağırlıkları izin verilen sınırları aşıyor."));
        }
        for (id, weights) in &self.role_weights {
            if !ROLES.iter().any(|role| role.id == id)
                || weights.is_empty()
                || weights.len() > ATTRIBUTES.len()
                || weights.iter().any(|(key, weight)| {
                    !ATTRIBUTES.contains(&key.as_str()) || *weight == 0 || *weight > 100
                })
            {
                return Err(invalid("Rol ağırlıkları yalnız bilinen normal özellikler ve1–100 ağırlıkları içermeli."));
            }
        }
        Ok(())
    }
    pub(crate) fn weights_for<'a>(&'a self, id: &str) -> Option<Vec<(&'a str, u8)>> {
        self.role_weights.get(id).map(|weights| {
            weights
                .iter()
                .map(|(key, value)| (key.as_str(), *value))
                .collect()
        })
    }
}
fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}
pub(crate) fn load(connection: &Connection) -> Result<RatingPreferences> {
    let body:Option<Option<String>>=connection.query_row("SELECT CASE WHEN length(CAST(value AS BLOB))<=? THEN value ELSE NULL END FROM settings WHERE key='rating_preferences_v1'",[MAX_BODY],|r|r.get(0)).optional()?;
    let Some(body) = body else {
        return Ok(RatingPreferences::default());
    };
    let prefs: RatingPreferences = serde_json::from_str(
        &body.ok_or_else(|| invalid("Kayıtlı analiz ağırlıkları çok büyük."))?,
    )?;
    prefs.validate()?;
    Ok(prefs)
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WeightInput {
    pub attribute: String,
    pub weight: u8,
}
#[derive(Debug, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RatingCommand {
    Role {
        revision: u64,
        role_id: String,
        weights: Vec<WeightInput>,
    },
    ResetRole {
        revision: u64,
        role_id: String,
    },
    Criteria {
        revision: u64,
        condition_penalty: u8,
    },
    Reset {
        revision: u64,
    },
}
impl Store {
    pub fn rating_preferences(&self) -> &RatingPreferences {
        &self.rating_preferences
    }
    pub fn rating_settings(&self) -> serde_json::Value {
        serde_json::json!({"revision":self.rating_preferences.revision,"conditionPenalty":self.rating_preferences.condition_penalty,
            "minimumCoverage":70,"attributes":ATTRIBUTES,
            "roles":ROLES.iter().map(|role|{
                let custom=self.rating_preferences.weights_for(role.id);
                let weights=custom.as_deref().unwrap_or(role.weights);
                serde_json::json!({"id":role.id,"name":role.name,"position":role.position,"custom":custom.is_some(),"weights":weights.iter().map(|(key,value)|serde_json::json!({"attribute":key,"weight":value})).collect::<Vec<_>>()})
            }).collect::<Vec<_>>()})
    }
    pub fn change_rating_settings(&mut self, command: RatingCommand) -> Result<serde_json::Value> {
        let expected = match &command {
            RatingCommand::Role { revision, .. }
            | RatingCommand::ResetRole { revision, .. }
            | RatingCommand::Criteria { revision, .. }
            | RatingCommand::Reset { revision } => *revision,
        };
        if expected != self.rating_preferences.revision {
            return Err(invalid(
                "Analiz tercihleri değişti. Güncel ayarları yeniden oku.",
            ));
        }
        let mut next = self.rating_preferences.clone();
        match command {
            RatingCommand::Role {
                role_id, weights, ..
            } => {
                if !ROLES.iter().any(|role| role.id == role_id)
                    || weights.is_empty()
                    || weights.len() > ATTRIBUTES.len()
                {
                    return Err(invalid("Geçerli bir rol ve en fazla49 farklı özellik seç."));
                }
                let mut seen = BTreeSet::new();
                let mut kept = BTreeMap::new();
                for weight in weights {
                    if !ATTRIBUTES.contains(&weight.attribute.as_str())
                        || weight.weight > 100
                        || !seen.insert(weight.attribute.clone())
                    {
                        return Err(invalid("Özellik veya ağırlık geçersiz/yineleniyor."));
                    }
                    if weight.weight > 0 {
                        kept.insert(weight.attribute, weight.weight);
                    }
                }
                if kept.is_empty() {
                    return Err(invalid(
                        "En az bir özelliğin ağırlığı sıfırdan büyük olmalı.",
                    ));
                }
                next.role_weights.insert(role_id, kept);
            }
            RatingCommand::ResetRole { role_id, .. } => {
                if !ROLES.iter().any(|role| role.id == role_id) {
                    return Err(invalid("Rol bulunamadı."));
                }
                next.role_weights.remove(&role_id);
            }
            RatingCommand::Criteria {
                condition_penalty, ..
            } => next.condition_penalty = condition_penalty,
            RatingCommand::Reset { .. } => {
                next.role_weights.clear();
                next.condition_penalty = 30;
            }
        }
        next.revision = expected
            .checked_add(1)
            .ok_or_else(|| invalid("Analiz tercihleri sürüm sınırına ulaştı."))?;
        next.validate()?;
        let body = serde_json::to_string(&next)?;
        if body.len() > MAX_BODY {
            return Err(invalid("Analiz tercihleri çok büyük."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&transaction)?.revision != expected {
            return Err(invalid(
                "Analiz tercihleri başka bir işlemde değişti. Yeniden oku.",
            ));
        }
        transaction.execute("INSERT INTO settings(key,value) VALUES ('rating_preferences_v1',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![body])?;
        transaction.commit()?;
        self.rating_preferences = next;
        Ok(self.rating_settings())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        analysis::{analyze_with_preferences, role_fit_with_preferences},
        model::demo_snapshot,
        Formation,
    };
    fn role_change(revision: u64, key: &str) -> RatingCommand {
        RatingCommand::Role {
            revision,
            role_id: "keeper".into(),
            weights: vec![WeightInput {
                attribute: key.into(),
                weight: 100,
            }],
        }
    }
    #[test]
    fn observer_preferences_persist_and_the_same_role_scores_reach_profile_search_and_ai() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("assistant.sqlite");
        let mut store = Store::open(&path).unwrap();
        assert!(!store.workspace_policy().editor_enabled);
        store
            .change_rating_settings(role_change(0, "pace"))
            .unwrap();
        let player = store
            .snapshot()
            .players
            .iter()
            .find(|p| p.positions.contains(&ROLES[0].position))
            .unwrap();
        let expected = f64::from(player.attributes["pace"]) * 5.0;
        let score = role_fit_with_preferences(player, &ROLES[0], store.rating_preferences());
        assert_eq!(score.score, Some(expected));
        let page = store
            .players(crate::scouting::PlayerQuery {
                role_id: Some("keeper".into()),
                ..Default::default()
            })
            .unwrap();
        let row = page.players.iter().find(|row| row.id == player.id).unwrap();
        assert_eq!(row.role.as_ref().unwrap().score, Some(expected));
        let detail =
            crate::analysis::player_detail_with_preferences(player, store.rating_preferences());
        assert_eq!(
            detail
                .roles
                .iter()
                .find(|role| role.role_id == "keeper")
                .unwrap()
                .score,
            Some(expected)
        );
        let context = crate::analysis::prompt_context_with_preferences(
            &store.visible_snapshot(),
            store.formation(),
            store.rating_preferences(),
        );
        assert!(
            context.contains("Yerel analiz tercihleri sürümü:1")
                || context.contains("Yerel analiz tercihleri sürümü: 1")
        );
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.rating_preferences.revision, 1);
        assert_eq!(
            reopened.rating_preferences.role_weights["keeper"]["pace"],
            100
        );
    }
    #[test]
    fn private_unknown_duplicate_and_all_zero_weights_never_enter_saved_model() {
        let mut store = Store::memory().unwrap();
        for key in ["professionalism", "currentAbility", "arbitrary.path"] {
            assert!(store.change_rating_settings(role_change(0, key)).is_err());
        }
        let duplicate = RatingCommand::Role {
            revision: 0,
            role_id: "keeper".into(),
            weights: vec![
                WeightInput {
                    attribute: "pace".into(),
                    weight: 10,
                },
                WeightInput {
                    attribute: "pace".into(),
                    weight: 20,
                },
            ],
        };
        assert!(store.change_rating_settings(duplicate).is_err());
        assert!(store
            .change_rating_settings(RatingCommand::Role {
                revision: 0,
                role_id: "keeper".into(),
                weights: vec![WeightInput {
                    attribute: "pace".into(),
                    weight: 0
                }]
            })
            .is_err());
        assert_eq!(store.rating_preferences.revision, 0);
    }
    #[test]
    fn preferences_publish_after_commit_and_stale_cas_does_not_overwrite() {
        let mut store = Store::memory().unwrap();
        store.connection.execute_batch("CREATE TRIGGER reject_rating BEFORE INSERT ON settings WHEN NEW.key='rating_preferences_v1' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(store
            .change_rating_settings(role_change(0, "pace"))
            .is_err());
        assert_eq!(store.rating_preferences.revision, 0);
        store
            .connection
            .execute_batch("DROP TRIGGER reject_rating;")
            .unwrap();
        store
            .change_rating_settings(role_change(0, "pace"))
            .unwrap();
        assert!(store
            .change_rating_settings(role_change(0, "passing"))
            .is_err());
        assert_eq!(store.rating_preferences.role_weights["keeper"]["pace"], 100);
        store
            .change_rating_settings(RatingCommand::Reset { revision: 1 })
            .unwrap();
        assert!(store.rating_preferences.role_weights.is_empty());
        assert_eq!(store.rating_preferences.condition_penalty, 30);
    }
    #[test]
    fn unknown_attributes_remain_missing_and_max_fitness_penalty_does_not_create_artificial_gaps() {
        let mut snapshot = demo_snapshot();
        for player in &mut snapshot.players {
            player.injured = Some(false);
            player.condition = Some(1);
            for value in player.attributes.values_mut() {
                *value = 1;
            }
        }
        let prefs = RatingPreferences {
            condition_penalty: 100,
            ..Default::default()
        };
        let result = analyze_with_preferences(&snapshot, Formation::FourThreeThree, &prefs);
        assert_eq!(result.filled, 11);
        let mut player = snapshot
            .players
            .iter()
            .find(|p| p.positions.contains(&ROLES[0].position))
            .unwrap()
            .clone();
        player.attributes.clear();
        let fit = role_fit_with_preferences(&player, &ROLES[0], &prefs);
        assert!(fit.score.is_none());
        assert_eq!(fit.coverage, 0.0);
    }
    #[test]
    fn persisted_oversized_or_private_weight_payload_is_refused_in_bounded_restore() {
        let store = Store::memory().unwrap();
        store
            .connection
            .execute(
                "INSERT INTO settings(key,value) VALUES ('rating_preferences_v1',zeroblob(?))",
                [MAX_BODY + 1],
            )
            .unwrap();
        assert!(load(&store.connection).is_err());
        let invalid=serde_json::json!({"revision":1,"conditionPenalty":30,"roleWeights":{"keeper":{"professionalism":100}}}).to_string();
        store
            .connection
            .execute(
                "UPDATE settings SET value=? WHERE key='rating_preferences_v1'",
                [invalid],
            )
            .unwrap();
        assert!(load(&store.connection).is_err());
    }
}
