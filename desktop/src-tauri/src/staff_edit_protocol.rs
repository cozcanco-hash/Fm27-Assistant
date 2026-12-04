//! Closed Native Staff scalar wire mirror. Parsing these data never supplies
//!live provenance, current membership or permission to change a game value.
use fm27_core::{
    edits::OperationId,
    staff_fields::{StaffEndpointCodec, StaffScalarField, StaffScalarUnit, StaffWriteKind},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAX_REPLY_BYTES: usize = 64 * 1024;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Field {
    CurrentAbility,
    PotentialAbility,
    CurrentReputation,
    HomeReputation,
    WorldReputation,
    CoachingAttacking,
    CoachingDefending,
    CoachingFitness,
    JudgingPlayerAbility,
    JudgingPlayerPotential,
    AnalysingData,
    CoachingGoalkeeping,
    JudgingStaffAbility,
    Motivating,
    PeopleManagement,
    CoachingPossession,
    CoachingSetPieces,
    CoachingTactical,
    CoachingTechnical,
    Determination,
}
impl Field {
    pub(crate) fn core(self) -> StaffScalarField {
        match self {
            Self::CurrentAbility => StaffScalarField::CurrentAbility,
            Self::PotentialAbility => StaffScalarField::PotentialAbility,
            Self::CurrentReputation => StaffScalarField::CurrentReputation,
            Self::HomeReputation => StaffScalarField::HomeReputation,
            Self::WorldReputation => StaffScalarField::WorldReputation,
            Self::CoachingAttacking => StaffScalarField::CoachingAttacking,
            Self::CoachingDefending => StaffScalarField::CoachingDefending,
            Self::CoachingFitness => StaffScalarField::CoachingFitness,
            Self::JudgingPlayerAbility => StaffScalarField::JudgingPlayerAbility,
            Self::JudgingPlayerPotential => StaffScalarField::JudgingPlayerPotential,
            Self::AnalysingData => StaffScalarField::AnalysingData,
            Self::CoachingGoalkeeping => StaffScalarField::CoachingGoalkeeping,
            Self::JudgingStaffAbility => StaffScalarField::JudgingStaffAbility,
            Self::Motivating => StaffScalarField::Motivating,
            Self::PeopleManagement => StaffScalarField::PeopleManagement,
            Self::CoachingPossession => StaffScalarField::CoachingPossession,
            Self::CoachingSetPieces => StaffScalarField::CoachingSetPieces,
            Self::CoachingTactical => StaffScalarField::CoachingTactical,
            Self::CoachingTechnical => StaffScalarField::CoachingTechnical,
            Self::Determination => StaffScalarField::Determination,
        }
    }
    pub(crate) fn key(self) -> &'static str {
        self.core().key()
    }
    fn selected(self, current: i16, potential: i16) -> Option<i16> {
        match self {
            Self::CurrentAbility => Some(current),
            Self::PotentialAbility => Some(potential),
            Self::CurrentReputation
            | Self::HomeReputation
            | Self::WorldReputation
            | Self::CoachingAttacking
            | Self::CoachingDefending
            | Self::CoachingFitness
            | Self::JudgingPlayerAbility
            | Self::JudgingPlayerPotential
            | Self::AnalysingData
            | Self::CoachingGoalkeeping
            | Self::JudgingStaffAbility
            | Self::Motivating
            | Self::PeopleManagement
            | Self::CoachingPossession
            | Self::CoachingSetPieces
            | Self::CoachingTactical
            | Self::CoachingTechnical
            | Self::Determination => None,
        }
    }
    fn contains(self, value: i16) -> bool {
        u16::try_from(value).is_ok_and(|value| self.core().contains(value))
    }
    fn contains_native(self, value: i16) -> bool {
        self.core().decode_native(value).is_ok()
    }
    fn encoded(self, value: i16) -> Option<i16> {
        u16::try_from(value)
            .ok()
            .and_then(|value| self.core().encode_native(value).ok())
    }
    fn observed(self, value: i16, codec: Option<StaffEndpointCodec>) -> Option<i16> {
        self.core()
            .decode_observed(value, codec)
            .ok()
            .and_then(|value| i16::try_from(value).ok())
    }
    fn unit(self) -> Unit {
        match self.core().unit() {
            StaffScalarUnit::Ability => Unit::Ability,
            StaffScalarUnit::RawReputation => Unit::RawReputation,
            StaffScalarUnit::Attribute => Unit::Attribute,
        }
    }
    fn undo_scope(self) -> UndoScope {
        match self.core().unit() {
            StaffScalarUnit::Ability => UndoScope::Ability,
            StaffScalarUnit::RawReputation => UndoScope::Reputation,
            StaffScalarUnit::Attribute => UndoScope::Attribute,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Entry {
    #[default]
    NotEntered,
    Entered,
    Unverified,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Unit {
    Ability,
    RawReputation,
    Attribute,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Source {
    CurrentTeamStaffAllList,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum UndoScope {
    #[serde(rename = "staffAbilityFieldsOnly")]
    Ability,
    #[serde(rename = "staffReputationFieldsOnly")]
    Reputation,
    #[serde(rename = "staffAttributeFieldsOnly")]
    Attribute,
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn uid(value: u32) -> bool {
    (1..=i32::MAX as u32).contains(&value)
}
fn ability(value: i16) -> bool {
    (1..=200).contains(&value)
}
fn pair(current: i16, potential: i16) -> bool {
    ability(current) && ability(potential) && current <= potential
}
fn reason(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 1000 && !value.chars().any(char::is_control)
}
fn person_name(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 256
        && value.chars().count() <= 120
        && !value.chars().any(char::is_control)
}
fn target(person: u32, manager: u32, team: u32, club: u32, context: &str, guard: &str) -> bool {
    [person, manager, team, club].into_iter().all(uid) && hex(context, 64) && hex(guard, 64)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Inspect {
        person_uid: u32,
        field: Field,
    },
    Apply {
        operation_id: OperationId,
        person_uid: u32,
        field: Field,
        guard: String,
        expected_native: i16,
        requested_native: i16,
        codec: Option<StaffEndpointCodec>,
        undo_of: Option<OperationId>,
    },
    RestoreOriginalAttribute {
        operation_id: OperationId,
        undo_of: OperationId,
        guard: String,
    },
    Status {
        operation_id: OperationId,
        undo_of: Option<OperationId>,
    },
}
impl Action {
    pub(crate) fn request(&self) -> Result<Value> {
        match self {
            Self::Inspect { person_uid, field } => {
                if !uid(*person_uid) {
                    return Err("Personel kimliği geçersiz.".into());
                }
                Ok(
                    json!({"method":"staffEdit","phase":"inspect","personUid":person_uid,"field":field.key()}),
                )
            }
            Self::Apply {
                operation_id,
                person_uid,
                field,
                guard,
                expected_native,
                requested_native,
                codec,
                undo_of,
            } => {
                if !uid(*person_uid)
                    || !hex(guard, 64)
                    || field.observed(*expected_native, *codec).is_none()
                    || !field.contains_native(*requested_native)
                    || field.observed(*expected_native, *codec)
                        == field.observed(*requested_native, *codec)
                    || undo_of.as_ref() == Some(operation_id)
                {
                    return Err(
                        "Personel değişikliğinin kimliği, değeri veya güncel doğrulaması geçersiz."
                            .into(),
                    );
                }
                let mut request = json!({"method":"staffEdit","phase":"apply","operationId":operation_id,"personUid":person_uid,"field":field.key(),"guard":guard,"expectedNative":expected_native,"requestedNative":requested_native});
                if let Some(codec) = codec {
                    request["codec"] = json!(codec);
                }
                if let Some(original) = undo_of {
                    request["undoOf"] = json!(original);
                }
                Ok(request)
            }
            Self::RestoreOriginalAttribute {
                operation_id,
                undo_of,
                guard,
            } => {
                if operation_id == undo_of || !hex(guard, 64) {
                    return Err("Personel geri alma kaynağı veya doğrulaması geçersiz.".into());
                }
                Ok(
                    json!({"method":"staffEdit","phase":"restoreOriginalAttribute","operationId":operation_id,"undoOf":undo_of,"guard":guard}),
                )
            }
            Self::Status {
                operation_id,
                undo_of,
            } => {
                if undo_of.as_ref() == Some(operation_id) {
                    return Err("Personel durumunun özgün işlem kimliği geçersiz.".into());
                }
                let mut request =
                    json!({"method":"staffEdit","phase":"status","operationId":operation_id});
                if let Some(original) = undo_of {
                    request["undoOf"] = json!(original);
                }
                Ok(request)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Inspection {
    pub person_uid: u32,
    pub person_name: String,
    pub field: Field,
    pub context_fingerprint: String,
    pub manager_uid: u32,
    pub team_uid: u32,
    pub club_uid: u32,
    unit: Unit,
    pub value: i16,
    pub native_value: i16,
    #[serde(default)]
    pub codec: Option<StaffEndpointCodec>,
    pub current_ability: i16,
    pub potential_ability: i16,
    pub can_edit: bool,
    pub guard: String,
    source: Source,
}
impl Inspection {
    pub(crate) fn validate(&self) -> Result<()> {
        if !target(
            self.person_uid,
            self.manager_uid,
            self.team_uid,
            self.club_uid,
            &self.context_fingerprint,
            &self.guard,
        ) || !person_name(&self.person_name)
            || !pair(self.current_ability, self.potential_ability)
            || self.unit != self.field.unit()
            || !self.field.contains(self.value)
            || self.field.observed(self.native_value, self.codec) != Some(self.value)
            || self
                .field
                .selected(self.current_ability, self.potential_ability)
                .is_some_and(|value| self.value != value)
        {
            return Err("Personel alanı, birimi ve güncel kimliği eşleşmiyor.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Receipt {
    pub person_uid: u32,
    pub person_name: String,
    pub field: Field,
    pub context_fingerprint: String,
    pub manager_uid: u32,
    pub team_uid: u32,
    pub club_uid: u32,
    unit: Unit,
    source: Source,
    pub before: i16,
    pub after: i16,
    pub native_before: i16,
    pub native_after: i16,
    #[serde(default)]
    pub codec: Option<StaffEndpointCodec>,
    pub current_ability_before: i16,
    pub current_ability_after: i16,
    pub potential_ability_before: i16,
    pub potential_ability_after: i16,
    /// The exact inspected BEFORE guard. A post-write guard cannot replace it.
    pub guard: String,
    independent_readback: bool,
    undo_scope: UndoScope,
}
impl Receipt {
    pub(crate) fn validate(&self) -> Result<()> {
        if !target(
            self.person_uid,
            self.manager_uid,
            self.team_uid,
            self.club_uid,
            &self.context_fingerprint,
            &self.guard,
        ) || !person_name(&self.person_name)
            || !self.independent_readback
            || self.unit != self.field.unit()
            || self.undo_scope != self.field.undo_scope()
            || !self.field.contains(self.before)
            || !self.field.contains(self.after)
            || !pair(self.current_ability_before, self.potential_ability_before)
            || !pair(self.current_ability_after, self.potential_ability_after)
            || self.field.observed(self.native_before, self.codec) != Some(self.before)
            || self.field.observed(self.native_after, self.codec) != Some(self.after)
            || self.before == self.after
            || self
                .field
                .selected(self.current_ability_before, self.potential_ability_before)
                .is_some_and(|value| self.before != value)
            || self
                .field
                .selected(self.current_ability_after, self.potential_ability_after)
                .is_some_and(|value| self.after != value)
            || match self.field {
                Field::CurrentAbility => {
                    self.potential_ability_before != self.potential_ability_after
                }
                Field::PotentialAbility => {
                    self.current_ability_before != self.current_ability_after
                }
                Field::CurrentReputation
                | Field::HomeReputation
                | Field::WorldReputation
                | Field::CoachingAttacking
                | Field::CoachingDefending
                | Field::CoachingFitness
                | Field::JudgingPlayerAbility
                | Field::JudgingPlayerPotential
                | Field::AnalysingData
                | Field::CoachingGoalkeeping
                | Field::JudgingStaffAbility
                | Field::Motivating
                | Field::PeopleManagement
                | Field::CoachingPossession
                | Field::CoachingSetPieces
                | Field::CoachingTactical
                | Field::CoachingTechnical
                | Field::Determination => {
                    self.current_ability_before != self.current_ability_after
                        || self.potential_ability_before != self.potential_ability_after
                }
            }
        {
            return Err(
                "Personel değişikliği için bağımsız alan ve komşu değer okuması doğrulanamadı."
                    .into(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Reply {
    Inspected {
        inspection: Box<Inspection>,
        root_removed: bool,
    },
    Confirmed {
        operation_id: OperationId,
        receipt: Box<Receipt>,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        #[serde(default)]
        write_kind: StaffWriteKind,
        #[serde(default)]
        store_entry: Entry,
        #[serde(default)]
        undo_of: Option<OperationId>,
    },
    RejectedBeforeWrite {
        operation_id: OperationId,
        reason: String,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        #[serde(default)]
        write_kind: StaffWriteKind,
        #[serde(default)]
        store_entry: Entry,
        #[serde(default)]
        undo_of: Option<OperationId>,
    },
    Pending {
        operation_id: OperationId,
        reason: String,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        #[serde(default)]
        write_kind: StaffWriteKind,
        #[serde(default)]
        store_entry: Entry,
        #[serde(default)]
        undo_of: Option<OperationId>,
    },
    Unknown {
        operation_id: OperationId,
        reason: String,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        #[serde(default)]
        write_kind: StaffWriteKind,
        #[serde(default)]
        store_entry: Entry,
        #[serde(default)]
        undo_of: Option<OperationId>,
    },
    Absent {
        operation_id: OperationId,
        sealed: bool,
        #[serde(default)]
        undo_of: Option<OperationId>,
    },
}
impl Reply {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() || bytes.len() > MAX_REPLY_BYTES {
            return Err("Personel düzenleme yanıtı boyut sınırını aşıyor.".into());
        }
        let reply: Self = serde_json::from_slice(bytes)
            .map_err(|_| "Personel düzenleme yanıtı kapalı protokolle eşleşmiyor.")?;
        if reply
            .operation_id()
            .is_some_and(|id| reply.undo_of() == Some(id))
        {
            return Err("Personel işlemi kendi geri alma kaynağı olamaz.".into());
        }
        match &reply {
            Self::Inspected {
                inspection,
                root_removed,
            } => {
                inspection.validate()?;
                if !root_removed {
                    return Err("Personel incelemesinin temizliği doğrulanamadı.".into());
                }
            }
            Self::Confirmed {
                receipt,
                callback_entry,
                model_entry,
                root_removed,
                write_kind,
                store_entry,
                undo_of,
                ..
            } => {
                receipt.validate()?;
                if !root_removed
                    || *callback_entry != Entry::Entered
                    || match write_kind {
                        StaffWriteKind::NormalModelSetter => {
                            *model_entry != Entry::Entered
                                || *store_entry != Entry::NotEntered
                                || receipt.field.encoded(receipt.after)
                                    != Some(receipt.native_after)
                        }
                        StaffWriteKind::OriginalAttributeByte => {
                            *model_entry != Entry::NotEntered
                                || *store_entry != Entry::Entered
                                || undo_of.is_none()
                                || receipt.codec
                                    != Some(StaffEndpointCodec::PositiveStoredAttribute)
                                || receipt.field.encoded(receipt.before)
                                    != Some(receipt.native_before)
                                || receipt.native_after % 5 == 0
                        }
                    }
                {
                    return Err(
                        "Personel uygulamasının giriş ve temizlik onayı doğrulanamadı.".into(),
                    );
                }
            }
            Self::RejectedBeforeWrite {
                reason: value,
                callback_entry,
                model_entry,
                store_entry,
                write_kind,
                undo_of,
                ..
            } => {
                if !reason(value)
                    || *model_entry != Entry::NotEntered
                    || *store_entry != Entry::NotEntered
                    || (*write_kind == StaffWriteKind::OriginalAttributeByte && undo_of.is_none())
                    || *callback_entry == Entry::Unverified
                {
                    return Err(
                        "Personel işleminin giriş öncesinde reddedildiği doğrulanamadı.".into(),
                    );
                }
            }
            Self::Pending {
                reason: value,
                callback_entry,
                model_entry,
                write_kind,
                store_entry,
                undo_of,
                ..
            }
            | Self::Unknown {
                reason: value,
                callback_entry,
                model_entry,
                write_kind,
                store_entry,
                undo_of,
                ..
            } => {
                if !reason(value)
                    || (*model_entry == Entry::Entered && *callback_entry != Entry::Entered)
                    || match write_kind {
                        StaffWriteKind::NormalModelSetter => *store_entry != Entry::NotEntered,
                        StaffWriteKind::OriginalAttributeByte => {
                            *model_entry != Entry::NotEntered
                                || undo_of.is_none()
                                || (*store_entry == Entry::Entered
                                    && *callback_entry != Entry::Entered)
                        }
                    }
                {
                    return Err("Personel işlem durumu geçersiz.".into());
                }
            }
            Self::Absent { sealed, .. } => {
                if !sealed {
                    return Err("Personel işlem kimliği kapatılmadan yok sayılamaz.".into());
                }
            }
        }
        Ok(reply)
    }
    pub(crate) fn undo_of(&self) -> Option<&OperationId> {
        match self {
            Self::Inspected { .. } => None,
            Self::Confirmed { undo_of, .. }
            | Self::RejectedBeforeWrite { undo_of, .. }
            | Self::Pending { undo_of, .. }
            | Self::Unknown { undo_of, .. }
            | Self::Absent { undo_of, .. } => undo_of.as_ref(),
        }
    }
    pub(crate) fn write_kind(&self) -> Option<StaffWriteKind> {
        match self {
            Self::Inspected { .. } | Self::Absent { .. } => None,
            Self::Confirmed { write_kind, .. }
            | Self::RejectedBeforeWrite { write_kind, .. }
            | Self::Pending { write_kind, .. }
            | Self::Unknown { write_kind, .. } => Some(*write_kind),
        }
    }
    pub(crate) fn operation_id(&self) -> Option<&OperationId> {
        match self {
            Self::Inspected { .. } => None,
            Self::Confirmed { operation_id, .. }
            | Self::RejectedBeforeWrite { operation_id, .. }
            | Self::Pending { operation_id, .. }
            | Self::Unknown { operation_id, .. }
            | Self::Absent { operation_id, .. } => Some(operation_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positive_codec_and_truthful_original_byte_confirmation_are_distinct_from_model_entry() {
        let value = json!({"state":"confirmed","operationId":"d".repeat(32),"undoOf":"c".repeat(32),
            "callbackEntry":"entered","modelEntry":"notEntered","storeEntry":"entered",
            "writeKind":"originalAttributeByte","rootRemoved":true,
            "receipt":{"personUid":42,"personName":"Fixture Coach","field":"motivating",
                "contextFingerprint":"a".repeat(64),"managerUid":7,"teamUid":8,"clubUid":9,
                "unit":"attribute","source":"currentTeamStaffAllList","codec":"positiveStoredAttribute",
                "before":18,"after":17,"nativeBefore":90,"nativeAfter":87,
                "currentAbilityBefore":120,"currentAbilityAfter":120,"potentialAbilityBefore":150,"potentialAbilityAfter":150,
                "guard":"b".repeat(64),"independentReadback":true,"undoScope":"staffAttributeFieldsOnly"}});
        assert!(parse(value.clone()).is_ok());
        for (key, wrong) in [
            ("modelEntry", json!("entered")),
            ("storeEntry", json!("notEntered")),
            ("callbackEntry", json!("notEntered")),
            ("undoOf", Value::Null),
            ("undoOf", json!("d".repeat(32))),
        ] {
            let mut bad = value.clone();
            bad[key] = wrong;
            assert!(parse(bad).is_err());
        }
        for (key, wrong) in [
            ("nativeAfter", json!(85)),
            ("codec", Value::Null),
            ("field", json!("currentAbility")),
        ] {
            let mut bad = value.clone();
            bad["receipt"][key] = wrong;
            assert!(parse(bad).is_err());
        }
        let mut forward = value.clone();
        forward["writeKind"] = json!("normalModelSetter");
        forward["modelEntry"] = json!("entered");
        forward["storeEntry"] = json!("notEntered");
        forward.as_object_mut().unwrap().remove("undoOf");
        forward["receipt"]["before"] = json!(17);
        forward["receipt"]["after"] = json!(18);
        forward["receipt"]["nativeBefore"] = json!(87);
        forward["receipt"]["nativeAfter"] = json!(90);
        assert!(parse(forward.clone()).is_ok());
        forward["receipt"].as_object_mut().unwrap().remove("codec");
        assert!(parse(forward).is_err());
        let restore = Action::RestoreOriginalAttribute {
            operation_id: OperationId::parse(&"d".repeat(32)).unwrap(),
            undo_of: OperationId::parse(&"c".repeat(32)).unwrap(),
            guard: "b".repeat(64),
        }
        .request()
        .unwrap();
        assert_eq!(restore.as_object().unwrap().len(), 5);
        for key in [
            "personUid",
            "field",
            "expectedNative",
            "requestedNative",
            "codec",
            "address",
        ] {
            assert!(restore.get(key).is_none());
        }
    }

    fn inspected() -> Value {
        json!({"state":"inspected","rootRemoved":true,"inspection":{
            "personUid":42,"personName":"Fixture Coach","field":"currentAbility",
            "contextFingerprint":"a".repeat(64),"managerUid":7,"teamUid":8,"clubUid":9,
            "unit":"ability","value":120,"nativeValue":120,"currentAbility":120,
            "potentialAbility":150,"canEdit":true,"guard":"b".repeat(64),
            "source":"currentTeamStaffAllList"}})
    }
    fn parse(value: Value) -> Result<Reply> {
        Reply::parse(&serde_json::to_vec(&value).unwrap())
    }
    #[test]
    fn actual_inspection_requires_closed_shape_pair_and_cleanup() {
        assert!(parse(inspected()).is_ok());
        for key in ["personIndex", "offset", "nativeProperty", "proof"] {
            let mut value = inspected();
            value["inspection"][key] = json!(1);
            assert!(parse(value).is_err());
        }
        let mut value = inspected();
        value["rootRemoved"] = json!(false);
        assert!(parse(value).is_err());
        let mut value = inspected();
        value["inspection"]["value"] = json!(119);
        assert!(parse(value).is_err());
        let mut value = inspected();
        value["inspection"]["potentialAbility"] = json!(119);
        assert!(parse(value).is_err());
        let mut value = inspected();
        value["inspection"]["personUid"] = json!(0);
        assert!(parse(value).is_err());
    }
    #[test]
    fn native_boolean_string_and_wrong_source_are_never_coerced() {
        for bad in [json!(true), json!("120"), json!(120.5)] {
            let mut value = inspected();
            value["inspection"]["nativeValue"] = bad;
            assert!(parse(value).is_err());
        }
        let mut value = inspected();
        value["inspection"]["source"] = json!("playerRoster");
        assert!(parse(value).is_err());
        let mut value = inspected();
        value["inspection"]["field"] = json!("arbitraryField");
        assert!(parse(value).is_err());
    }
    #[test]
    fn confirmed_requires_model_entry_exact_pairs_and_independent_readback() {
        let receipt = json!({"personUid":42,"personName":"Fixture Coach","field":"currentAbility",
            "contextFingerprint":"a".repeat(64),"managerUid":7,"teamUid":8,"clubUid":9,
            "unit":"ability","source":"currentTeamStaffAllList","before":120,"after":121,
            "nativeBefore":120,"nativeAfter":121,"currentAbilityBefore":120,"currentAbilityAfter":121,
            "potentialAbilityBefore":150,"potentialAbilityAfter":150,"guard":"b".repeat(64),
            "independentReadback":true,"undoScope":"staffAbilityFieldsOnly"});
        let confirmed = json!({"state":"confirmed","operationId":"c".repeat(32),"receipt":receipt,
            "callbackEntry":"entered","modelEntry":"entered","rootRemoved":true});
        assert!(parse(confirmed.clone()).is_ok());
        for (key, bad) in [
            ("modelEntry", json!("notEntered")),
            ("callbackEntry", json!("unverified")),
            ("rootRemoved", json!(false)),
        ] {
            let mut value = confirmed.clone();
            value[key] = bad;
            assert!(parse(value).is_err());
        }
        for (key, bad) in [
            ("independentReadback", json!(false)),
            ("potentialAbilityAfter", json!(151)),
            ("nativeAfter", json!(122)),
        ] {
            let mut value = confirmed.clone();
            value["receipt"][key] = bad;
            assert!(parse(value).is_err());
        }
    }
    #[test]
    fn absence_is_permanently_sealed_and_pending_is_not_confirmation() {
        let absent = json!({"state":"absent","operationId":"c".repeat(32),"sealed":true});
        assert!(parse(absent.clone()).is_ok());
        let mut unsealed = absent;
        unsealed["sealed"] = json!(false);
        assert!(parse(unsealed).is_err());
        let pending = json!({"state":"pending","operationId":"c".repeat(32),"reason":"Waiting for native callback",
            "callbackEntry":"notEntered","modelEntry":"notEntered","rootRemoved":false});
        assert!(matches!(
            parse(pending.clone()).unwrap(),
            Reply::Pending { .. }
        ));
        let mut impossible = pending;
        impossible["modelEntry"] = json!("entered");
        assert!(parse(impossible).is_err());
    }
    #[test]
    fn apply_authority_is_finite_and_no_native_address_can_be_supplied() {
        let id = OperationId::parse(&"c".repeat(32)).unwrap();
        let valid = Action::Apply {
            operation_id: id.clone(),
            person_uid: 42,
            field: Field::CurrentAbility,
            guard: "b".repeat(64),
            expected_native: 120,
            requested_native: 121,
            codec: None,
            undo_of: None,
        }
        .request()
        .unwrap();
        assert_eq!(valid.as_object().unwrap().len(), 8);
        assert_eq!(valid["method"], "staffEdit");
        assert!(valid.get("address").is_none());
        assert!(Action::Apply {
            operation_id: id,
            person_uid: 42,
            field: Field::CurrentAbility,
            guard: "b".repeat(64),
            expected_native: 120,
            requested_native: 120,
            codec: None,
            undo_of: None,
        }
        .request()
        .is_err());
        assert!(Action::Inspect {
            person_uid: 0,
            field: Field::CurrentAbility
        }
        .request()
        .is_err());
    }
    #[test]
    fn reputation_inspection_keeps_its_own_raw_units_and_real_ca_anchors() {
        for (key, field) in [
            ("currentReputation", Field::CurrentReputation),
            ("homeReputation", Field::HomeReputation),
            ("worldReputation", Field::WorldReputation),
        ] {
            let mut value = inspected();
            value["inspection"]["field"] = json!(key);
            value["inspection"]["unit"] = json!("rawReputation");
            value["inspection"]["value"] = json!(5_000);
            value["inspection"]["nativeValue"] = json!(5_000);
            let Reply::Inspected { inspection, .. } = parse(value.clone()).unwrap() else {
                panic!()
            };
            assert_eq!(inspection.field, field);
            assert_eq!(inspection.current_ability, 120);
            assert_eq!(inspection.potential_ability, 150);
            assert_eq!(inspection.value, 5_000);
            for invalid in 0..4 {
                let mut bad = value.clone();
                match invalid {
                    0 => bad["inspection"]["unit"] = json!("ability"),
                    1 => {
                        bad["inspection"]["value"] = json!(10_001);
                        bad["inspection"]["nativeValue"] = json!(10_001);
                    }
                    2 => {
                        bad["inspection"]["value"] = json!(0);
                        bad["inspection"]["nativeValue"] = json!(0);
                    }
                    _ => bad["inspection"]["potentialAbility"] = json!(5_000),
                }
                assert!(parse(bad).is_err());
            }
            let id = OperationId::parse(&"c".repeat(32)).unwrap();
            assert!(Action::Apply {
                operation_id: id.clone(),
                person_uid: 42,
                field,
                guard: "b".repeat(64),
                expected_native: 5_000,
                requested_native: 10_000,
                codec: None,
                undo_of: None,
            }
            .request()
            .is_ok());
            assert!(Action::Apply {
                operation_id: id,
                person_uid: 42,
                field,
                guard: "b".repeat(64),
                expected_native: 5_000,
                requested_native: 10_001,
                codec: None,
                undo_of: None,
            }
            .request()
            .is_err());
        }
    }
    #[test]
    fn reputation_receipt_rejects_wrong_scope_changed_anchors_and_native_scalars() {
        let receipt = json!({"personUid":42,"personName":"Fixture Coach","field":"worldReputation",
            "contextFingerprint":"a".repeat(64),"managerUid":7,"teamUid":8,"clubUid":9,
            "unit":"rawReputation","source":"currentTeamStaffAllList","before":5_000,"after":5_100,
            "nativeBefore":5_000,"nativeAfter":5_100,"currentAbilityBefore":120,"currentAbilityAfter":120,
            "potentialAbilityBefore":150,"potentialAbilityAfter":150,"guard":"b".repeat(64),
            "independentReadback":true,"undoScope":"staffReputationFieldsOnly"});
        let confirmed = json!({"state":"confirmed","operationId":"c".repeat(32),"receipt":receipt,
            "callbackEntry":"entered","modelEntry":"entered","rootRemoved":true});
        assert!(parse(confirmed.clone()).is_ok());
        for (key, bad) in [
            ("unit", json!("ability")),
            ("undoScope", json!("staffAbilityFieldsOnly")),
            ("currentAbilityAfter", json!(121)),
            ("potentialAbilityAfter", json!(151)),
            ("nativeAfter", json!(5_101)),
            ("after", json!(10_001)),
        ] {
            let mut value = confirmed.clone();
            value["receipt"][key] = bad;
            assert!(parse(value).is_err());
        }
        for field in [
            "coachingGoalkeepingShotStopping",
            "coachingTechnique",
            "arbitraryField",
        ] {
            let mut value = confirmed.clone();
            value["receipt"]["field"] = json!(field);
            assert!(parse(value).is_err());
        }
    }
    #[test]
    fn attributes_require_exact_scaled_native_read_and_fixed_raw_apply_endpoints() {
        for (key, field) in [
            ("coachingAttacking", Field::CoachingAttacking),
            ("coachingDefending", Field::CoachingDefending),
            ("coachingFitness", Field::CoachingFitness),
            ("judgingPlayerAbility", Field::JudgingPlayerAbility),
            ("judgingPlayerPotential", Field::JudgingPlayerPotential),
            ("analysingData", Field::AnalysingData),
            ("coachingGoalkeeping", Field::CoachingGoalkeeping),
            ("judgingStaffAbility", Field::JudgingStaffAbility),
            ("motivating", Field::Motivating),
            ("peopleManagement", Field::PeopleManagement),
            ("coachingPossession", Field::CoachingPossession),
            ("coachingSetPieces", Field::CoachingSetPieces),
            ("coachingTactical", Field::CoachingTactical),
            ("coachingTechnical", Field::CoachingTechnical),
            ("determination", Field::Determination),
        ] {
            let mut value = inspected();
            value["inspection"]["field"] = json!(key);
            value["inspection"]["unit"] = json!("attribute");
            value["inspection"]["value"] = json!(17);
            value["inspection"]["nativeValue"] = json!(85);
            let Reply::Inspected { inspection, .. } = parse(value.clone()).unwrap() else {
                panic!()
            };
            assert_eq!(inspection.field, field);
            assert_eq!(inspection.field.core().key(), key);
            assert_eq!(inspection.value, 17);
            assert_eq!(inspection.native_value, 85);
            assert_eq!(inspection.current_ability, 120);
            assert_eq!(inspection.potential_ability, 150);
            for raw in [17, 87, 100] {
                let mut bad = value.clone();
                bad["inspection"]["nativeValue"] = json!(raw);
                assert!(parse(bad).is_err());
            }
            for visible in [0, 21] {
                let mut bad = value.clone();
                bad["inspection"]["value"] = json!(visible);
                assert!(parse(bad).is_err());
            }
            let mut bad = value.clone();
            bad["inspection"]["unit"] = json!("ability");
            assert!(parse(bad).is_err());
            let mut bad = value;
            bad["inspection"]["scaleMode"] = json!(true);
            assert!(parse(bad).is_err());
            let id = OperationId::parse(&"c".repeat(32)).unwrap();
            let action = Action::Apply {
                operation_id: id.clone(),
                person_uid: 42,
                field,
                guard: "b".repeat(64),
                expected_native: 85,
                requested_native: 90,
                codec: None,
                undo_of: None,
            }
            .request()
            .unwrap();
            assert_eq!(action["expectedNative"], 85);
            assert_eq!(action["requestedNative"], 90);
            assert_eq!(action["field"], key);
            assert!(action.get("unit").is_none());
            for raw in [0, 18, 87, 105] {
                assert!(Action::Apply {
                    operation_id: id.clone(),
                    person_uid: 42,
                    field,
                    guard: "b".repeat(64),
                    expected_native: 85,
                    requested_native: raw,
                    codec: None,
                    undo_of: None,
                }
                .request()
                .is_err());
            }
        }
    }
    #[test]
    fn attribute_receipt_keeps_display_raw_scope_and_ca_anchors_separate() {
        let receipt = json!({"personUid":42,"personName":"Fixture Coach","field":"judgingPlayerAbility",
            "contextFingerprint":"a".repeat(64),"managerUid":7,"teamUid":8,"clubUid":9,
            "unit":"attribute","source":"currentTeamStaffAllList","before":17,"after":18,
            "nativeBefore":85,"nativeAfter":90,"currentAbilityBefore":120,"currentAbilityAfter":120,
            "potentialAbilityBefore":150,"potentialAbilityAfter":150,"guard":"b".repeat(64),
            "independentReadback":true,"undoScope":"staffAttributeFieldsOnly"});
        let confirmed = json!({"state":"confirmed","operationId":"c".repeat(32),"receipt":receipt,
            "callbackEntry":"entered","modelEntry":"entered","rootRemoved":true});
        assert!(parse(confirmed.clone()).is_ok());
        for (key, bad) in [
            ("nativeBefore", json!(17)),
            ("nativeBefore", json!(87)),
            ("nativeAfter", json!(18)),
            ("unit", json!("rawReputation")),
            ("undoScope", json!("staffReputationFieldsOnly")),
            ("currentAbilityAfter", json!(121)),
            ("potentialAbilityAfter", json!(151)),
            ("after", json!(21)),
        ] {
            let mut bad_value = confirmed.clone();
            bad_value["receipt"][key] = bad;
            assert!(parse(bad_value).is_err());
        }
    }
    #[test]
    fn new_staff_attribute_receipts_preserve_raw_values_and_reject_scope_or_owner_drift() {
        for key in [
            "analysingData",
            "coachingGoalkeeping",
            "judgingStaffAbility",
            "motivating",
            "peopleManagement",
            "coachingPossession",
            "coachingSetPieces",
            "coachingTactical",
            "coachingTechnical",
            "determination",
        ] {
            let value = json!({"state":"confirmed","operationId":"c".repeat(32),
                "callbackEntry":"entered","modelEntry":"entered","rootRemoved":true,
                "receipt":{"personUid":42,"personName":"Fixture Coach","field":key,
                    "contextFingerprint":"a".repeat(64),"managerUid":7,"teamUid":8,"clubUid":9,
                    "unit":"attribute","source":"currentTeamStaffAllList","before":1,"after":20,
                    "nativeBefore":5,"nativeAfter":100,"currentAbilityBefore":120,"currentAbilityAfter":120,
                    "potentialAbilityBefore":150,"potentialAbilityAfter":150,"guard":"b".repeat(64),
                    "independentReadback":true,"undoScope":"staffAttributeFieldsOnly"}});
            let Reply::Confirmed { receipt, .. } = parse(value.clone()).unwrap() else {
                panic!()
            };
            assert_eq!(receipt.field.key(), key);
            assert_eq!((receipt.before, receipt.after), (1, 20));
            assert_eq!((receipt.native_before, receipt.native_after), (5, 100));
            for (field, replacement) in [
                ("nativeBefore", json!(1)),
                ("nativeAfter", json!(20)),
                ("nativeAfter", json!(99)),
                ("unit", json!("ability")),
                ("undoScope", json!("staffAbilityFieldsOnly")),
                ("currentAbilityAfter", json!(121)),
                ("potentialAbilityAfter", json!(151)),
                ("source", json!("playerRoster")),
                ("guard", json!("")),
                ("teamUid", json!(0)),
            ] {
                let mut bad = value.clone();
                bad["receipt"][field] = replacement;
                assert!(parse(bad).is_err());
            }
        }
        for unsupported in [
            "goalkeepingCoaching",
            "possession",
            "setPieces",
            "tactical",
            "technical",
            "authority",
            "workingWithYoungsters",
            "adaptability",
            "tacticalKnowledge",
            "physiotherapy",
            "sportsScience",
            "negotiating",
        ] {
            assert!(serde_json::from_value::<Field>(json!(unsupported)).is_err());
        }
    }
}
