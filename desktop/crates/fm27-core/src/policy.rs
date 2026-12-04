//! Session-local workspace capabilities. Persistent game data stays intact;
//! every UI/AI projection is filtered by the current explicit policy.
use crate::{edits::EditField, Error, Result, Snapshot, Store};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PolicyState {
    pub revision: u64,
    pub editor_enabled: bool,
    pub hidden_information: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspacePolicy {
    pub scope: String,
    pub revision: u64,
    pub editor_enabled: bool,
    pub hidden_information: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspacePolicyChange {
    pub scope: String,
    pub revision: u64,
    pub editor_enabled: bool,
    pub hidden_information: bool,
}

pub fn hidden_field(field: EditField) -> bool {
    crate::preferred_moves::for_field(field).is_some_and(|entry| entry.requires_hidden_information)
        || matches!(
            field,
            EditField::CurrentAbility
                | EditField::PotentialAbility
                | EditField::Consistency
                | EditField::Dirtiness
                | EditField::ImportantMatches
                | EditField::InjuryProneness
                | EditField::Versatility
                | EditField::Adaptability
                | EditField::Ambition
                | EditField::Loyalty
                | EditField::Pressure
                | EditField::Professionalism
                | EditField::Sportsmanship
                | EditField::Temperament
                | EditField::Controversy
                | EditField::CurrentReputation
                | EditField::HomeReputation
                | EditField::WorldReputation
                | EditField::Fatigue
                | EditField::ClubTrainingFacilities
                | EditField::ClubYouthFacilities
                | EditField::ClubYouthCoaching
                | EditField::ClubYouthRecruitment
                | EditField::ClubYouthImportance
                | EditField::ClubCorporateFacilities
                | EditField::ClubReputation
                | EditField::PlayerWeeklyWage
                | EditField::ContractEndDate
                | EditField::Morale
        )
}

impl Store {
    pub fn project_edit_completion(
        &self,
        completion: &crate::edits::EditCompletion,
    ) -> Result<serde_json::Value> {
        use crate::edits::EditRefreshState;
        let mut refresh = completion.refresh.clone();
        if refresh.message.len() > 1000
            || refresh.message.chars().any(char::is_control)
            || (refresh.state == EditRefreshState::Refreshed
                && (refresh.captured_at.is_none() || refresh.roster_revision.is_none()))
            || (refresh.state == EditRefreshState::Required
                && (refresh.captured_at.is_some()
                    || refresh.roster_revision.is_some()
                    || refresh.same_workspace
                    || completion.undo.is_some()))
        {
            return Err(Error::Invalid("Düzenleme yenileme yanıtı geçersiz.".into()));
        }
        let current = refresh.state == EditRefreshState::Refreshed
            && self.require_current_observation().is_ok()
            && self.snapshot().source == crate::Source::Live
            && refresh.captured_at.as_ref() == Some(&self.snapshot().captured_at)
            && refresh.roster_revision.as_ref() == Some(&self.roster_revision());
        if !current {
            refresh.state = EditRefreshState::Required;
            refresh.same_workspace = false;
            refresh.captured_at = None;
            refresh.roster_revision = None;
            refresh.message =
                "İşlem doğrulandı; güncel kadroyu yeniden oku. Değişikliği tekrar gönderme.".into();
        } else {
            refresh.same_workspace &=
                self.continued_edit_context(&completion.entry.request.context);
        }
        let undo = if current && refresh.same_workspace {
            if let Some(proposed) = &completion.undo {
                // Optional authority cannot erase a verified mutation when a
                // later journal lookup fails. Absence never means retry.
                self.undo_availability(&proposed.operation_id)
                    .ok()
                    .flatten()
                    .filter(|admitted| admitted == proposed)
            } else {
                None
            }
        } else {
            None
        };
        let mut result = self.project_edit_receipt(&completion.entry)?;
        let object = result
            .as_object_mut()
            .ok_or_else(|| Error::Invalid("Düzenleme alındısı geçersiz.".into()))?;
        object.insert("refresh".into(), serde_json::to_value(refresh)?);
        object.insert("undo".into(), serde_json::to_value(undo)?);
        Ok(result)
    }

    /// Public acknowledgement keeps a committed operation successful even if
    /// hidden-data permission was revoked while its native work was in flight.
    /// All raw/visible numerical endpoints stay in the trusted durable journal.
    pub fn project_edit_receipt(
        &self,
        entry: &crate::edits::JournalEntry,
    ) -> Result<serde_json::Value> {
        if hidden_field(entry.request.field) && !self.hidden_information_enabled() {
            return Ok(serde_json::json!({
                "operationId":entry.operation_id,
                "state":entry.state,
                "direction":entry.direction,
                "undoOf":entry.undo_of,
                "request":{
                    "context":{
                        "playerUid":entry.request.context.player_uid,
                        "captureRevision":entry.request.context.capture_revision,
                    },
                    "field":entry.request.field,
                },
                "redacted":true,
            }));
        }
        serde_json::to_value(entry).map_err(Error::from)
    }

    pub fn reset_workspace_policy(&mut self) -> WorkspacePolicy {
        self.capture_lineage = None;
        self.workspace_scope = self.scope();
        self.policy = PolicyState {
            revision: self.policy.revision.saturating_add(1),
            ..Default::default()
        };
        self.workspace_policy()
    }

    pub fn workspace_policy(&self) -> WorkspacePolicy {
        WorkspacePolicy {
            scope: self.workspace_scope.clone(),
            revision: self.policy.revision,
            editor_enabled: self.policy.editor_enabled,
            hidden_information: self.hidden_information_enabled(),
        }
    }

    pub fn set_workspace_policy(
        &mut self,
        change: WorkspacePolicyChange,
    ) -> Result<WorkspacePolicy> {
        if change.scope != self.workspace_scope || change.revision != self.policy.revision {
            return Err(Error::Invalid(
                "Kadro, kariyer veya mod değişti. Güncel Asistan ekranını yeniden aç.".into(),
            ));
        }
        if change.hidden_information && !change.editor_enabled {
            return Err(Error::Invalid(
                "Gizli bilgiler için önce Editör modunu aç.".into(),
            ));
        }
        if change.editor_enabled != self.policy.editor_enabled
            || change.hidden_information != self.policy.hidden_information
        {
            self.policy.revision = self
                .policy
                .revision
                .checked_add(1)
                .ok_or_else(|| Error::Invalid("Mod değişikliği sınırına ulaşıldı.".into()))?;
            self.policy.editor_enabled = change.editor_enabled;
            self.policy.hidden_information = change.hidden_information;
        }
        Ok(self.workspace_policy())
    }

    pub fn require_editor(&self) -> Result<()> {
        if !self.policy.editor_enabled {
            return Err(Error::Invalid(
                "Editör / Hile özellikleri kapalı. Yeni düzenleme yapılamaz.".into(),
            ));
        }
        Ok(())
    }

    pub fn require_editor_for(&self, field: EditField) -> Result<()> {
        self.require_editor()?;
        if hidden_field(field) && !self.hidden_information_enabled() {
            return Err(Error::Invalid(
                "Bu gizli oyuncu alanını düzenlemek için Gizli bilgiler seçeneğini de aç.".into(),
            ));
        }
        Ok(())
    }

    pub fn hidden_information_enabled(&self) -> bool {
        self.policy.editor_enabled && self.policy.hidden_information
    }

    /// This deliberately clones a bounded, validated snapshot. Never mutate
    /// the authoritative observation to implement a display permission.
    pub fn visible_snapshot(&self) -> Snapshot {
        let mut snapshot = self.snapshot().clone();
        if !self.hidden_information_enabled() {
            for player in &mut snapshot.players {
                player.current_ability = None;
                player.potential_ability = None;
                player.hidden_attributes.clear();
                player.preferred_moves.retain(|key, _| {
                    crate::preferred_moves::FIELDS.iter().any(|entry| {
                        entry.field.name() == key && !entry.requires_hidden_information
                    })
                });
            }
        }
        snapshot
    }

    /// Older conversations were created with unrestricted observations. They
    /// are never silently imported into this new public-mode namespace.
    pub fn conversation_scope(&self) -> String {
        format!(
            "{}:workspace-v1:{}:{}",
            self.workspace_scope,
            if self.policy.editor_enabled {
                "editor"
            } else {
                "assistant"
            },
            if self.hidden_information_enabled() {
                "hidden"
            } else {
                "public"
            },
        )
    }
}
