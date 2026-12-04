//! Public Staff editor intent only. Native ownership, current membership and
//!dispatch authority belong to the trusted host's fresh verification path.
use crate::{
    edits::OperationId, staff::StaffPersonUid, staff_edits::StaffEditRequest,
    staff_fields::StaffScalarField, Error, Result,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum StaffEditorCommand {
    Inspect {
        roster_revision: String,
        person_uid: StaffPersonUid,
        field: StaffScalarField,
    },
    Apply {
        operation_id: OperationId,
        request: Box<StaffEditRequest>,
        guard: String,
    },
    Undo {
        operation_id: OperationId,
        undo_of: OperationId,
        roster_revision: String,
        person_uid: StaffPersonUid,
    },
    Status {
        operation_id: OperationId,
    },
    Journal {
        roster_revision: String,
        person_uid: StaffPersonUid,
    },
}
fn revision(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}
impl StaffEditorCommand {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Inspect {
                roster_revision, ..
            }
            | Self::Journal {
                roster_revision, ..
            } => {
                if !revision(roster_revision) {
                    return Err(Error::Invalid(
                        "Personel ekranının güncel kadro kimliği geçersiz.".into(),
                    ));
                }
            }
            Self::Apply { request, guard, .. } => {
                request.validate()?;
                if guard.len() != 64
                    || !guard
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                {
                    return Err(Error::Invalid(
                        "Personel incelemesinin güncel doğrulaması geçersiz.".into(),
                    ));
                }
            }
            Self::Undo {
                operation_id,
                undo_of,
                roster_revision,
                ..
            } => {
                if operation_id == undo_of || !revision(roster_revision) {
                    return Err(Error::Invalid(
                        "Personel geri alma işlemi ayrı kimlik ve güncel kadro gerektirir.".into(),
                    ));
                }
            }
            Self::Status { .. } => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn intent_has_no_native_path_index_or_property_authority() {
        let valid = json!({"action":"inspect","rosterRevision":"fixture:1","personUid":42,"field":"currentAbility"});
        let request: StaffEditorCommand = serde_json::from_value(valid.clone()).unwrap();
        assert!(request.validate().is_ok());
        for key in ["personIndex", "nativeProperty", "path", "proof"] {
            let mut forged = valid.clone();
            forged[key] = json!(1);
            assert!(serde_json::from_value::<StaffEditorCommand>(forged).is_err());
        }
        let mut field = valid;
        field["field"] = json!("arbitraryField");
        assert!(serde_json::from_value::<StaffEditorCommand>(field).is_err());
    }
    #[test]
    fn status_ids_are_strict_and_undo_cannot_reuse_the_original_id() {
        assert!(serde_json::from_value::<StaffEditorCommand>(
            json!({"action":"status","operationId":"not-an-id"})
        )
        .is_err());
        let undo:StaffEditorCommand=serde_json::from_value(json!({"action":"undo","operationId":"a".repeat(32),"undoOf":"a".repeat(32),"rosterRevision":"fixture:1","personUid":42})).unwrap();
        assert!(undo.validate().is_err());
    }
}
