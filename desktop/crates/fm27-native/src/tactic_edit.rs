//! Closed private fourteen-group normal instruction protocol. These DTOs describe actual values;
//! they never accept events, addresses, arbitrary targets or wire certificates.
//! The current first subset is the stored Human Team's single full/IP slot0
//! with no applicable set-piece history. Its fixed runtime route is connected
//! through the guarded coordinator and trusted host journal.
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const MAX_DEPENDENCY_BYTES: usize = 4096;
pub(crate) const MAX_OPERATION_IDS: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Action {
    Inspect {
        requested_option_id: u32,
    },
    Apply {
        operation_id: String,
        guard: String,
        requested_option_id: u32,
    },
    Undo {
        operation_id: String,
        undo_of: String,
        guard: String,
        requested_option_id: u32,
    },
    Status {
        operation_id: String,
    },
}
fn operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
fn hex_guard(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}
impl Action {
    pub(crate) fn validate(&self) -> Result<(), String> {
        let (id, guard, option) = match self {
            Self::Inspect {
                requested_option_id,
            } => (None, None, Some(*requested_option_id)),
            Self::Apply {
                operation_id,
                guard,
                requested_option_id,
            } => (Some(operation_id), Some(guard), Some(*requested_option_id)),
            Self::Undo {
                operation_id: id,
                undo_of,
                guard,
                requested_option_id,
            } => {
                if !operation_id(undo_of) || id == undo_of {
                    return Err(
                        "Normal Tempo Undo requires a distinct existing operation ID".into(),
                    );
                }
                (Some(id), Some(guard), Some(*requested_option_id))
            }
            Self::Status { operation_id } => (Some(operation_id), None, None),
        };
        if id.is_some_and(|value| !operation_id(value))
            || guard.is_some_and(|value| !hex_guard(value))
        {
            return Err("Invalid normal Tempo operation identity or current-state guard".into());
        }
        if let Some(option) = option {
            super::tactic_tempo::TempoChoice::from_option_id(option)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Direction {
    Apply,
    Undo,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SupportedSubset {
    NoApplicableSetPieceHistory,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TargetScope {
    CurrentStoredTeamSlot,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Phase {
    InPossession,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum UndoScope {
    AuthoredTacticSettingsOnly,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WorkflowScope {
    OrdinaryManagementRefresh,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReadbackSource {
    IndependentStoredSource,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Target {
    pub context_fingerprint: String,
    pub team_id: u32,
    pub manager_id: u32,
    pub tactic_id: String,
    pub slot: u8,
    pub instruction_id: i8,
    pub phase: Phase,
    pub phase_id: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Selection {
    pub option_id: u32,
    pub option_key: String,
    pub native_ordinal: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AffectedState {
    pub selection: Selection,
    pub dependency_state: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WorkflowObservation {
    pub club_id: u32,
    pub recruitment_flags: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WorkflowReceipt {
    pub scope: WorkflowScope,
    pub club_id: u32,
    pub before_recruitment_flags: u64,
    pub after_recruitment_flags: u64,
    pub undo_scope: UndoScope,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Inspection {
    pub target: Target,
    pub guard: String,
    pub before: AffectedState,
    pub after: AffectedState,
    pub selectable_options: Vec<Selection>,
    pub workflow_before: WorkflowObservation,
    pub supported_subset: SupportedSubset,
    pub target_scope: TargetScope,
    pub undo_scope: UndoScope,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Receipt {
    pub target: Target,
    pub direction: Direction,
    pub undo_of: Option<String>,
    pub before: AffectedState,
    pub after: AffectedState,
    pub before_guard: String,
    pub after_guard: String,
    pub workflow: WorkflowReceipt,
    pub supported_subset: SupportedSubset,
    pub target_scope: TargetScope,
    pub undo_scope: UndoScope,
    pub readback_source: ReadbackSource,
    pub fresh_engine_frame: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Reply {
    Inspected {
        inspection: Inspection,
    },
    Pending {
        operation_id: String,
    },
    Confirmed {
        operation_id: String,
        receipt: Receipt,
    },
    RejectedBeforeWrite {
        operation_id: String,
        reason: String,
    },
    Unknown {
        operation_id: String,
        reason: String,
    },
    Absent {
        operation_id: String,
        sealed: bool,
    },
}

pub(crate) fn parse(request: &Value) -> Result<Action, String> {
    let mut object = request
        .as_object()
        .cloned()
        .ok_or("Invalid fixed normal Tempo request")?;
    if object.remove("method") != Some(Value::String("tacticEdit".into())) {
        return Err("Invalid fixed normal Tempo method".into());
    }
    object.remove("id");
    object.remove("token");
    let action: Action = serde_json::from_value(Value::Object(object))
        .map_err(|_| "Normal Tempo accepts only its closed fixed action fields")?;
    action.validate()?;
    Ok(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn normal_tempo_wire_never_accepts_addresses_events_or_option_ordinals() {
        let inspect =
            json!({"method":"tacticEdit","action":"inspect","requestedOptionId":1496610426u32});
        assert!(parse(&inspect).is_ok());
        let mut arbitrary = inspect.clone();
        arbitrary["eventId"] = json!(0x48767636u32);
        assert!(parse(&arbitrary).is_err());
        arbitrary = inspect.clone();
        arbitrary["target"] = json!("Team.Tactic");
        assert!(parse(&arbitrary).is_err());
        arbitrary = inspect;
        arbitrary["requestedOptionId"] = json!(2);
        assert!(parse(&arbitrary).is_err());
        assert!(parse(
            &json!({"method":"tacticEdit","action":"status","operationId":"a","guard":"00"})
        )
        .is_err());
    }
}
