//! Public intent/status surface for normal tactics. Native targets, handles,
//! event IDs and decoder-owned state are never accepted from this surface.
use crate::{
    edits::OperationId,
    normal_instructions::NormalInstruction,
    tactics::{TacticClientRequest, TacticDraft},
    Error, Result,
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum NormalTacticCommand {
    Preview {
        roster_revision: String,
        draft: TacticDraft,
    },
    Commit {
        request: Box<TacticClientRequest>,
    },
    Status {
        operation_id: OperationId,
    },
    Journal {
        roster_revision: String,
    },
}
impl NormalTacticCommand {
    pub fn validate(&self) -> Result<()> {
        let revision = match self {
            Self::Preview {
                roster_revision,
                draft,
            } => {
                draft.validate()?;
                NormalInstruction::from_single_change(&draft.changes)?;
                Some(roster_revision)
            }
            Self::Journal { roster_revision } => Some(roster_revision),
            Self::Commit { request } => {
                request.validate()?;
                if let TacticClientRequest::Apply { proposal, .. } = request.as_ref() {
                    NormalInstruction::from_single_change(&proposal.changes)?;
                }
                None
            }
            Self::Status { .. } => None,
        };
        if revision.is_some_and(|value| {
            value.is_empty() || value.len() > 128 || value.chars().any(char::is_control)
        }) || serde_json::to_vec(self)?.len() > 12 * 1024
        {
            return Err(Error::Invalid(
                "Normal taktik isteğinin kadro sürümü veya boyutu geçerli değil.".into(),
            ));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_tactic_front_door_accepts_intent_not_native_authority() {
        let input = serde_json::json!({"action":"preview","rosterRevision":"1:fixture","draft":{"changes":[{"instruction":{"phase":"inPossession","instructionId":21,"phaseId":4},"optionId":543778113,"optionKey":"MuchHigherTempo"}],"explanation":"Tempoyu yükselt."}});
        serde_json::from_value::<NormalTacticCommand>(input.clone())
            .unwrap()
            .validate()
            .unwrap();
        for field in [
            "eventId",
            "address",
            "nativeOrdinal",
            "dependencyState",
            "runtimeValidated",
        ] {
            let mut bad = input.clone();
            bad[field] = serde_json::json!(1);
            assert!(serde_json::from_value::<NormalTacticCommand>(bad).is_err());
        }
        assert!(serde_json::from_value::<NormalTacticCommand>(
            serde_json::json!({"action":"status","operationId":"not-an-id"})
        )
        .is_err());
    }
    #[test]
    fn finite_width_intent_does_not_allow_other_groups_or_combined_application() {
        let width = serde_json::json!({"action":"preview","rosterRevision":"fixture:width",
            "draft":{"changes":[{"instruction":{"phase":"inPossession","instructionId":4,"phaseId":9},
            "optionId":1244744824,"optionKey":"SetupWiderInPossession"}],"explanation":"Synthetic observed width"}});
        assert!(serde_json::from_value::<NormalTacticCommand>(width.clone())
            .unwrap()
            .validate()
            .is_ok());
        for variant in 0..3 {
            let mut invalid = width.clone();
            match variant {
                0 => {
                    invalid["draft"]["changes"][0]["instruction"]["instructionId"] =
                        serde_json::json!(21)
                }
                1 => {
                    invalid["draft"]["changes"][0]["instruction"]["phase"] =
                        serde_json::json!("outOfPossession")
                }
                _ => {
                    let choice = invalid["draft"]["changes"][0].clone();
                    invalid["draft"]["changes"]
                        .as_array_mut()
                        .unwrap()
                        .push(choice);
                }
            }
            assert!(serde_json::from_value::<NormalTacticCommand>(invalid)
                .unwrap()
                .validate()
                .is_err());
        }
    }

    #[test]
    fn finite_three_option_front_door_keeps_one_exact_group_and_no_native_parameters() {
        for (selector, phase, id, key) in [
            (5, 5, 1_297_429_358, "BeMoreExpressive"),
            (7, 11, 1_733_973_351, "WasteTimeMoreOften"),
            (20, 2, 1_987_666_283, "PassingReceptionIntoSpace"),
            (24, 10, 1_702_379_875, "BypassPress"),
        ] {
            let input = serde_json::json!({"action":"preview","rosterRevision":"fixture:three","draft":{"changes":[{"instruction":{"phase":"inPossession","instructionId":selector,"phaseId":phase},"optionId":id,"optionKey":key}],"explanation":"Synthetic three-option intent"}});
            assert!(serde_json::from_value::<NormalTacticCommand>(input.clone())
                .unwrap()
                .validate()
                .is_ok());
            let mut invalid = input.clone();
            invalid["draft"]["changes"][0]["instruction"]["instructionId"] =
                serde_json::json!(if selector == 5 { 7 } else { 5 });
            assert!(serde_json::from_value::<NormalTacticCommand>(invalid)
                .unwrap()
                .validate()
                .is_err());
            for parameter in [
                "nativeOrdinal",
                "defaultOrdinal",
                "propertyId",
                "phaseFallback",
            ] {
                let mut invalid = input.clone();
                invalid[parameter] = serde_json::json!(0);
                assert!(serde_json::from_value::<NormalTacticCommand>(invalid).is_err());
            }
        }
    }
}
