//! Pure mirror/validation of the closed native normal instruction protocol.
//! No exchange, event, address, capture, retry or source authority is minted by
//! parsing JSON. Root's mandatory live callback attests actual authenticated
//! native EngineScope preparation; it never means deferred QA already passed.
use fm27_core::{
    edits::{EditDirection, OperationId, ReadbackOutcome},
    normal_instructions::NormalInstruction,
    tactic_journal::{
        TacticJournalEntry, TacticReadback, TacticWorkflowReceipt, TacticWorkflowScope,
        TacticWorkflowUndoScope, VerifiedTacticReadback,
    },
    tactics::{
        MappedTacticChoice, TacticAdapterPlan, TacticAffectedState, TacticCatalogView,
        TacticContext, TacticDraft, TacticInstructionKey, TacticObservation, TacticPhase,
        TacticProposal, TacticWriteEvidence, VerifiedTacticObservation, VerifiedTacticPlan,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const MAX_DEPENDENCY_BYTES: usize = 4096;
const MAX_REPLY_BYTES: usize = 64 * 1024;
#[cfg(test)]
const TEMPO_OPTIONS: &[(u32, &str)] = NormalInstruction::Tempo.options();
#[cfg(test)]
const PASSING_DIRECTNESS_OPTIONS: &[(u32, &str)] = NormalInstruction::PassingDirectness.options();
type Result<T> = std::result::Result<T, String>;
/// The caller supplies only the public option identity. A private finite map
/// derives the instruction; no selector, property, address or ordinal input
/// can promote another catalog instruction into this normal adapter.
pub(crate) fn instruction_for_option_id(value: u32) -> Result<i8> {
    NormalInstruction::from_option_id(value)
        .map(NormalInstruction::instruction_id)
        .map_err(|error| error.to_string())
}
fn options_for_instruction(instruction: i8) -> Result<&'static [(u32, &'static str)]> {
    NormalInstruction::from_instruction_id(instruction)
        .map(NormalInstruction::options)
        .map_err(|error| error.to_string())
}
fn instruction_key(instruction: i8) -> Result<&'static str> {
    NormalInstruction::from_instruction_id(instruction)
        .map(NormalInstruction::key)
        .map_err(|error| error.to_string())
}
fn hex(value: &str, count: usize) -> bool {
    value.len() == count
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn uid(value: u32) -> bool {
    value > 0 && value <= i32::MAX as u32
}
fn option(value: u32) -> bool {
    instruction_for_option_id(value).is_ok()
}
fn operation(value: &str) -> Result<()> {
    OperationId::parse(value)
        .map(|_| ())
        .map_err(|_| "Taktik işlem kimliği doğrulanamadı.".into())
}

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
impl Action {
    pub(crate) fn validate(&self) -> Result<()> {
        let (id, guard, requested) = match self {
            Self::Inspect {
                requested_option_id,
            } => (None, None, Some(*requested_option_id)),
            Self::Apply {
                operation_id,
                guard,
                requested_option_id,
            } => (Some(operation_id), Some(guard), Some(*requested_option_id)),
            Self::Undo {
                operation_id,
                undo_of,
                guard,
                requested_option_id,
            } => {
                operation(undo_of)?;
                if operation_id == undo_of {
                    return Err("Geri alma ayrı bir işlem kimliği gerektirir.".into());
                }
                (Some(operation_id), Some(guard), Some(*requested_option_id))
            }
            Self::Status { operation_id } => (Some(operation_id), None, None),
        };
        if let Some(id) = id {
            operation(id)?;
        }
        if guard.is_some_and(|value| !hex(value, 64)) || requested.is_some_and(|id| !option(id)) {
            return Err("Taktik isteğinin tam durum kimliği veya seçeneği desteklenmiyor.".into());
        }
        Ok(())
    }
    pub(crate) fn request(&self) -> Result<Value> {
        self.validate()?;
        let mut value = serde_json::to_value(self).map_err(|_| "Taktik isteği hazırlanamadı.")?;
        value["method"] = json!("tacticEdit");
        Ok(value)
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
impl Target {
    fn key(&self) -> TacticInstructionKey {
        TacticInstructionKey {
            phase: TacticPhase::InPossession,
            instruction_id: self.instruction_id,
            phase_id: self.phase_id,
        }
    }
    fn validate(&self) -> Result<()> {
        if !hex(&self.context_fingerprint, 64)
            || !hex(&self.tactic_id, 64)
            || !uid(self.team_id)
            || !uid(self.manager_id)
            || self.slot != 0
            || options_for_instruction(self.instruction_id).is_err()
        {
            return Err(
                "Taktik hedefi doğrulanmış takımın saklı tam/IP slot0 kapsamına ait değil.".into(),
            );
        }
        self.key().validate().map_err(|error| error.to_string())
    }
    fn matches(&self, context: &TacticContext, manager: u32) -> Result<()> {
        self.validate()?;
        context.validate().map_err(|error| error.to_string())?;
        if !uid(manager)
            || self.manager_id != manager
            || self.context_fingerprint != context.native_context_id
            || self.team_id != context.team_id
            || self.tactic_id != context.tactic_id
            || self.slot != context.slot
        {
            return Err(
                "Taktik hedefi doğrulanan oyun, yönetici, takım veya slotla eşleşmiyor.".into(),
            );
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Selection {
    pub option_id: u32,
    pub option_key: String,
    pub native_ordinal: u8,
}
impl Selection {
    fn validate(&self) -> Result<()> {
        let instruction = instruction_for_option_id(self.option_id)?;
        self.validate_for(instruction)
    }
    fn validate_for(&self, instruction: i8) -> Result<()> {
        if options_for_instruction(instruction)?
            .get(usize::from(self.native_ordinal))
            .is_none_or(|(id, key)| *id != self.option_id || *key != self.option_key)
        {
            return Err(
                "Taktik seçeneğinin gerçek talimatı, kimliği, anahtarı veya yerel sırası uyuşmuyor."
                    .into(),
            );
        }
        Ok(())
    }
    fn mapped(
        &self,
        key: &TacticInstructionKey,
        catalog: &TacticCatalogView,
    ) -> Result<MappedTacticChoice> {
        self.validate_for(key.instruction_id)?;
        let expected_instruction_key = instruction_key(key.instruction_id)?;
        let association = catalog
            .observed
            .as_ref()
            .and_then(|catalog| {
                catalog.associations.iter().find(|a| {
                    a.instruction.native_value == i64::from(key.instruction_id)
                        && a.instruction.key == expected_instruction_key
                        && a.phase.native_value == i64::from(key.phase_id)
                })
            })
            .ok_or("Taktik ilişkisi gerçek yüklü katalogda yok.")?;
        let option = association
            .options
            .iter()
            .find(|option| {
                option.native_value == i64::from(self.option_id) && option.key == self.option_key
            })
            .ok_or("Taktik seçeneği bu gerçek katalog ilişkisinde yok.")?;
        Ok(MappedTacticChoice {
            choice: fm27_core::tactics::TacticChoice {
                instruction: key.clone(),
                option_id: self.option_id,
                option_key: self.option_key.clone(),
            },
            catalog_ordinal: option.ordinal,
            native_ordinal: u16::from(self.native_ordinal),
        })
    }
    fn equals_mapped(&self, value: &MappedTacticChoice, key: &TacticInstructionKey) -> bool {
        value.choice.instruction == *key
            && value.choice.option_id == self.option_id
            && value.choice.option_key == self.option_key
            && value.native_ordinal == u16::from(self.native_ordinal)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AffectedState {
    pub selection: Selection,
    pub dependency_state: Vec<u8>,
}
impl AffectedState {
    fn validate(&self) -> Result<()> {
        self.selection.validate()?;
        if self.dependency_state.is_empty() || self.dependency_state.len() > MAX_DEPENDENCY_BYTES {
            return Err("Tam taktik durumunun anlamsal görüntüsü boş veya sınır dışında.".into());
        }
        Ok(())
    }
    fn validate_for(&self, instruction: i8) -> Result<()> {
        self.validate()?;
        self.selection.validate_for(instruction)
    }
    fn equals_core(&self, value: &TacticAffectedState, key: &TacticInstructionKey) -> bool {
        value.selections.len() == 1
            && self.selection.equals_mapped(&value.selections[0], key)
            && self.dependency_state == value.dependency_state
    }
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
impl Inspection {
    pub(crate) fn validate(&self) -> Result<()> {
        self.target.validate()?;
        self.before.validate_for(self.target.instruction_id)?;
        self.after.validate_for(self.target.instruction_id)?;
        if !hex(&self.guard, 64)
            || !uid(self.workflow_before.club_id)
            || self.before.dependency_state.len() != self.after.dependency_state.len()
            || self.selectable_options.len()
                != options_for_instruction(self.target.instruction_id)?.len()
        {
            return Err(
                "Taktik incelemesinin tam durum, kulüp veya seçenek kapsamı geçersiz.".into(),
            );
        }
        let mut ids = BTreeSet::new();
        let mut ordinals = BTreeSet::new();
        for value in &self.selectable_options {
            value.validate_for(self.target.instruction_id)?;
            if !ids.insert(value.option_id) || !ordinals.insert(value.native_ordinal) {
                return Err("Gerçek taktik seçeneklerinde yinelenen kimlik veya sıra var.".into());
            }
        }
        if !self.selectable_options.contains(&self.before.selection)
            || !self.selectable_options.contains(&self.after.selection)
        {
            return Err(
                "Mevcut veya istenen taktik seçeneği gerçek seçenekler arasında değil.".into(),
            );
        }
        Ok(())
    }
    /// Check the journal's asset ordinals against the ACTUAL loaded order in
    /// this fresh inspection. Valid for either a retained pre-dispatch read or
    /// a recovery post-read; it never compares their different state guards.
    pub(crate) fn validate_entry_mapping(&self, entry: &TacticJournalEntry) -> Result<()> {
        self.validate()?;
        self.target
            .matches(&entry.proposal.context, self.target.manager_id)?;
        if entry.proposal.context.club_id != Some(self.workflow_before.club_id) {
            return Err("Taktik günlüğünün kulübü gerçek seçenek eşlemesiyle uyuşmuyor.".into());
        }
        let key = self.target.key();
        for state in [&entry.before, &entry.after] {
            if state.selections.len() != 1 {
                return Err("Taktik günlüğü tek talimat kapsamını aşıyor.".into());
            }
            let mapped = &state.selections[0];
            let Some((ordinal, value)) =
                self.selectable_options
                    .iter()
                    .enumerate()
                    .find(|(_, value)| {
                        value.option_id == mapped.choice.option_id
                            && value.option_key == mapped.choice.option_key
                    })
            else {
                return Err("Günlük seçeneği gerçek yüklü seçenekler arasında yok.".into());
            };
            if usize::from(mapped.catalog_ordinal) != ordinal || !value.equals_mapped(mapped, &key)
            {
                return Err(
                    "Günlükteki katalog veya yerel sıra gerçek yüklü eşlemeyle uyuşmuyor.".into(),
                );
            }
        }
        Ok(())
    }
    /// `verify_live` must attest Root's actual authenticated live native
    /// preparation/admission and matching world/peer before/after. JSON shape
    /// alone never proves runtime evidence, and this is not a QA-test claim.
    pub(crate) fn build_plan(
        &self,
        context: TacticContext,
        expected_manager_id: u32,
        draft: TacticDraft,
        catalog: TacticCatalogView,
        verify_live: impl FnOnce(&Inspection) -> Result<()>,
    ) -> Result<(VerifiedTacticPlan, VerifiedTacticObservation)> {
        self.validate()?;
        self.target.matches(&context, expected_manager_id)?;
        draft.validate().map_err(|error| error.to_string())?;
        catalog.validate().map_err(|error| error.to_string())?;
        let key = self.target.key();
        if context.club_id != Some(self.workflow_before.club_id)
            || draft.changes.len() != 1
            || draft.changes[0].instruction != key
            || draft.changes[0].option_id != self.after.selection.option_id
            || draft.changes[0].option_key != self.after.selection.option_key
            || self.before.selection == self.after.selection
            || self.before == self.after
        {
            return Err(
                "Bu normal işlem yalnız gerçek fazındaki tek bir desteklenen takım talimatını değiştirir."
                    .into(),
            );
        }
        let observed = catalog
            .observed
            .as_ref()
            .ok_or("Gerçek yüklü taktik kataloğu gerekli.")?;
        let association = observed
            .associations
            .iter()
            .find(|association| {
                association.instruction.native_value == i64::from(self.target.instruction_id)
                    && association.phase.native_value == i64::from(self.target.phase_id)
            })
            .ok_or("Taktik fazı gerçek yüklü katalogla eşleşmiyor.")?;
        if observed.context_fingerprint != self.target.context_fingerprint
            || association.instruction.key != instruction_key(self.target.instruction_id)?
            || association.options.len()
                != options_for_instruction(self.target.instruction_id)?.len()
            || association
                .options
                .iter()
                .zip(&self.selectable_options)
                .any(|(loaded, native)| {
                    loaded.key != native.option_key
                        || loaded.native_value != i64::from(native.option_id)
                })
        {
            return Err(
                "Gerçek taktik seçenekleri yüklenen katalog üyeliği ve sırasıyla eşleşmiyor."
                    .into(),
            );
        }
        let options = self
            .selectable_options
            .iter()
            .map(|value| value.mapped(&key, &catalog))
            .collect::<Result<Vec<_>>>()?;
        let before = TacticAffectedState {
            selections: vec![self.before.selection.mapped(&key, &catalog)?],
            dependency_state: self.before.dependency_state.clone(),
        };
        let after = TacticAffectedState {
            selections: vec![self.after.selection.mapped(&key, &catalog)?],
            dependency_state: self.after.dependency_state.clone(),
        };
        verify_live(self)?;
        // Successful actual native preparation attests this closed runtime
        // subset. Static schema/native-order catalog flags stay unchanged.
        let evidence = TacticWriteEvidence {
            active_owner_and_slot: true,
            both_phases_observed: true,
            normal_payload: true,
            native_option_order: true,
            selectable_now: true,
            complete_affected_state: true,
            explicit_normal_restore: true,
            runtime_validated: true,
        };
        let observation = VerifiedTacticObservation::from_selectable_association_adapter(
            TacticObservation {
                context: context.clone(),
                catalog,
                state: before.clone(),
                evidence: evidence.clone(),
            },
            &key,
            &options,
            |_, _| Ok(()),
        )
        .map_err(|error| error.to_string())?;
        let plan = VerifiedTacticPlan::from_adapter(
            TacticAdapterPlan {
                proposal: TacticProposal {
                    context,
                    changes: draft.changes,
                    explanation: draft.explanation,
                },
                steps: after.selections.clone(),
                inverse_steps: before.selections.clone(),
                before,
                after,
                evidence,
            },
            |_| Ok(()),
        )
        .map_err(|error| error.to_string())?;
        Ok((plan, observation))
    }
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
impl Receipt {
    fn validate(&self) -> Result<()> {
        self.target.validate()?;
        self.before.validate_for(self.target.instruction_id)?;
        self.after.validate_for(self.target.instruction_id)?;
        if !hex(&self.before_guard, 64)
            || !hex(&self.after_guard, 64)
            || !uid(self.workflow.club_id)
            || !self.fresh_engine_frame
            || self.before == self.after
            || self.before.selection == self.after.selection
            || self.before.dependency_state.len() != self.after.dependency_state.len()
        {
            return Err("Taktik alındısının bağımsız tam geri okuması doğrulanamadı.".into());
        }
        match (&self.direction, &self.undo_of) {
            (Direction::Apply, None) => {}
            (Direction::Undo, Some(id)) => operation(id)?,
            _ => return Err("Taktik alındısının yönü veya geri alma kaynağı tutarsız.".into()),
        }
        Ok(())
    }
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
impl Reply {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        if serde_json::to_vec(&value)
            .map_err(|_| "Taktik yanıtı okunamadı.")?
            .len()
            > MAX_REPLY_BYTES
        {
            return Err("Taktik yanıtı boyut sınırını aşıyor.".into());
        }
        let reply: Self = serde_json::from_value(value)
            .map_err(|_| "Taktik yanıtı kapalı normal işlem biçiminde değil.")?;
        reply.validate()?;
        Ok(reply)
    }
    fn validate(&self) -> Result<()> {
        match self {
            Self::Inspected { inspection } => inspection.validate(),
            Self::Pending { operation_id } => operation(operation_id),
            Self::Confirmed {
                operation_id,
                receipt,
            } => {
                operation(operation_id)?;
                receipt.validate()
            }
            Self::RejectedBeforeWrite {
                operation_id,
                reason,
            }
            | Self::Unknown {
                operation_id,
                reason,
            } => {
                operation(operation_id)?;
                if reason.trim().is_empty()
                    || reason.len() > 2048
                    || reason.chars().any(char::is_control)
                {
                    return Err("Taktik işlem durumu açıklaması doğrulanamadı.".into());
                }
                Ok(())
            }
            Self::Absent {
                operation_id,
                sealed,
            } => {
                operation(operation_id)?;
                if !sealed {
                    return Err("Yokluk yanıtı geç gelen işlem isteğini kapatmıyor.".into());
                }
                Ok(())
            }
        }
    }
    pub(crate) fn validate_for(&self, id: &OperationId) -> Result<()> {
        self.validate()?;
        let actual = match self {
            Self::Inspected { .. } => return Err("Bu yanıt işlem durumuna ait değil.".into()),
            Self::Pending { operation_id }
            | Self::Confirmed { operation_id, .. }
            | Self::RejectedBeforeWrite { operation_id, .. }
            | Self::Unknown { operation_id, .. }
            | Self::Absent { operation_id, .. } => operation_id,
        };
        if actual != id.as_str() {
            return Err("Taktik yanıtı başka bir işlem kimliğine ait.".into());
        }
        Ok(())
    }
    /// `pre_dispatch` is the original fresh inspection retained before sending
    /// the write. A recovery postinspection has before=receipt.after, so Root
    /// passes None there only after `post.validate_entry_mapping(entry)` and
    /// exact post.target=receipt.target/post.before=receipt.after, supplying its
    /// independently verified manager UID. A receipt alone has no asset order.
    /// Root additionally owns authenticated exchange/context checks; this pure
    /// converter never confirms Pending/Unknown/Rejected/Absent responses.
    pub(crate) fn checked_readback(
        &self,
        entry: &TacticJournalEntry,
        expected_manager_id: u32,
        pre_dispatch: Option<&Inspection>,
    ) -> Result<VerifiedTacticReadback> {
        self.validate_for(&entry.operation_id)?;
        let Self::Confirmed { receipt, .. } = self else {
            return Err("Taktik işleminin tam bağımsız doğrulama alındısı yok.".into());
        };
        receipt
            .target
            .matches(&entry.proposal.context, expected_manager_id)?;
        let key = receipt.target.key();
        if receipt.direction
            != match entry.direction {
                EditDirection::Apply => Direction::Apply,
                EditDirection::Undo => Direction::Undo,
            }
            || receipt.undo_of.as_deref() != entry.undo_of.as_ref().map(OperationId::as_str)
            || !receipt.before.equals_core(&entry.before, &key)
            || !receipt.after.equals_core(&entry.after, &key)
            || entry.proposal.context.club_id != Some(receipt.workflow.club_id)
            || entry.proposal.changes.len() != 1
            || entry.proposal.changes[0].instruction != key
            || entry.proposal.changes[0].option_id != receipt.after.selection.option_id
            || entry.proposal.changes[0].option_key != receipt.after.selection.option_key
        {
            return Err(
                "Taktik alındısı özgün hedef, yön ve tam günlük durumuyla eşleşmiyor.".into(),
            );
        }
        if let Some(fresh) = pre_dispatch {
            fresh.validate_entry_mapping(entry)?;
            if fresh.target != receipt.target
                || fresh.guard != receipt.before_guard
                || fresh.before != receipt.before
                || fresh.after != receipt.after
                || fresh.workflow_before.club_id != receipt.workflow.club_id
                || fresh.workflow_before.recruitment_flags
                    != receipt.workflow.before_recruitment_flags
            {
                return Err(
                    "Taktik alındısı gönderim öncesindeki gerçek incelemeyle eşleşmiyor.".into(),
                );
            }
        }
        VerifiedTacticReadback::from_adapter(
            TacticReadback {
                operation_id: entry.operation_id.clone(),
                context: entry.proposal.context.clone(),
                before: Some(entry.before.clone()),
                after: Some(entry.after.clone()),
                outcome: ReadbackOutcome::Applied,
                workflow: Some(TacticWorkflowReceipt {
                    scope: TacticWorkflowScope::OrdinaryManagementRefresh,
                    club_id: receipt.workflow.club_id,
                    before_recruitment_flags: receipt.workflow.before_recruitment_flags,
                    after_recruitment_flags: receipt.workflow.after_recruitment_flags,
                    undo_scope: TacticWorkflowUndoScope::AuthoredTacticSettingsOnly,
                }),
            },
            |_| Ok(()),
        )
        .map_err(|error| error.to_string())
    }

    /// Root must first obtain two equal authenticated no-op postinspections of
    /// entry.before's option, with the same admitted peer/world before/after.
    /// A rejected/sealed-absent status is insufficient without that complete
    /// actual unchanged-state read; Unknown/Pending never become rejection.
    pub(crate) fn checked_rejection(
        &self,
        entry: &TacticJournalEntry,
        expected_manager_id: u32,
        post: &Inspection,
    ) -> Result<VerifiedTacticReadback> {
        self.validate_for(&entry.operation_id)?;
        if !matches!(
            self,
            Self::RejectedBeforeWrite { .. } | Self::Absent { sealed: true, .. }
        ) {
            return Err("Bu taktik durumu değişiklik yapılmadığını kanıtlamıyor.".into());
        }
        post.validate_entry_mapping(entry)?;
        post.target
            .matches(&entry.proposal.context, expected_manager_id)?;
        let key = post.target.key();
        if post.before != post.after
            || !post.before.equals_core(&entry.before, &key)
            || entry.proposal.context.club_id != Some(post.workflow_before.club_id)
        {
            return Err(
                "Taktik reddinden sonraki bağımsız tam durum başlangıçla aynı değil.".into(),
            );
        }
        VerifiedTacticReadback::from_adapter(
            TacticReadback {
                operation_id: entry.operation_id.clone(),
                context: entry.proposal.context.clone(),
                before: Some(entry.before.clone()),
                after: Some(entry.before.clone()),
                outcome: ReadbackOutcome::RejectedBeforeWrite,
                workflow: None,
            },
            |_| Ok(()),
        )
        .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    //! Pure synthetic protocol fixtures, authored for the deferred test gate.
    //! No native exchange, process, game, AI or runtime event is invoked.
    use super::*;
    use fm27_core::edits::EditState;
    use std::cell::Cell;

    fn selection(native_ordinal: u8) -> Selection {
        selection_for(21, native_ordinal)
    }
    fn selection_for(instruction: i8, native_ordinal: u8) -> Selection {
        let (option_id, option_key) =
            options_for_instruction(instruction).unwrap()[usize::from(native_ordinal)];
        Selection {
            option_id,
            option_key: option_key.into(),
            native_ordinal,
        }
    }
    fn fixture() -> (Inspection, TacticContext, TacticDraft, TacticCatalogView) {
        fixture_for(21)
    }
    fn fixture_for(instruction: i8) -> (Inspection, TacticContext, TacticDraft, TacticCatalogView) {
        // Deliberately synthetic phases and distinct asset/native order.
        // These phases are fixture data, never defaults for the real game.
        let (phase_id, before_ordinal, after_ordinal, order): (u8, u8, u8, &[u8]) =
            match instruction {
                21 => (4, 2, 3, &[2, 0, 4, 1, 3]),
                1 => (7, 2, 3, &[2, 0, 4, 1, 3]),
                4 => (9, 2, 3, &[2, 0, 4, 1, 3]),
                5 => (5, 1, 2, &[2, 0, 1]),
                7 => (11, 0, 2, &[1, 2, 0]),
                20 => (2, 1, 2, &[0, 2, 1]),
                24 => (10, 1, 2, &[1, 0, 2]),
                6 => (6, 0, 1, &[1, 0]),
                18 => (3, 1, 2, &[2, 0, 1]),
                19 => (8, 1, 2, &[1, 2, 0]),
                26 => (1, 0, 3, &[2, 0, 3, 1]),
                27 => (0, 1, 2, &[0, 2, 1]),
                29 => (12, 1, 2, &[2, 1, 0]),
                32 => (6, 0, 1, &[1, 0]),
                _ => panic!("unsupported fixture group"),
            };
        let instruction_name = instruction_key(instruction).unwrap();
        let options: Vec<_> = order
            .iter()
            .copied()
            .map(|ordinal| selection_for(instruction, ordinal))
            .collect();
        let inspection = Inspection {
            target: Target {
                context_fingerprint: "b".repeat(64),
                team_id: 7,
                manager_id: 8,
                tactic_id: "c".repeat(64),
                slot: 0,
                instruction_id: instruction,
                phase: Phase::InPossession,
                phase_id,
            },
            guard: "d".repeat(64),
            before: AffectedState {
                selection: selection_for(instruction, before_ordinal),
                dependency_state: vec![before_ordinal, 11, 22],
            },
            after: AffectedState {
                selection: selection_for(instruction, after_ordinal),
                dependency_state: vec![after_ordinal, 11, 22],
            },
            selectable_options: options.clone(),
            workflow_before: WorkflowObservation {
                club_id: 9,
                recruitment_flags: 0x20_000,
            },
            supported_subset: SupportedSubset::NoApplicableSetPieceHistory,
            target_scope: TargetScope::CurrentStoredTeamSlot,
            undo_scope: UndoScope::AuthoredTacticSettingsOnly,
        };
        let context = TacticContext {
            career_id: Some("fixture-career".into()),
            session_id: "a".repeat(32),
            native_context_id: inspection.target.context_fingerprint.clone(),
            capture_revision: "fixture-revision".into(),
            club_id: Some(9),
            team_id: 7,
            tactic_id: inspection.target.tactic_id.clone(),
            slot: 0,
        };
        let draft = TacticDraft {
            changes: vec![fm27_core::tactics::TacticChoice {
                instruction: inspection.target.key(),
                option_id: inspection.after.selection.option_id,
                option_key: inspection.after.selection.option_key.clone(),
            }],
            explanation: format!("Sentetik normal {instruction_name} taslağı"),
        };
        let entries: Vec<_> = options_for_instruction(instruction)
            .unwrap()
            .iter()
            .map(|(id, key)| json!({"key":key,"nativeValue":id}))
            .collect();
        let catalog_options: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(ordinal, value)| {
                json!({
            "key":value.option_key,"nativeValue":value.option_id,"ordinal":ordinal,
            "catalogOrdinal":ordinal,"nativeOrdinal":value.native_ordinal})
            })
            .collect();
        let catalog = serde_json::from_value(json!({
            "schema":{"schemaVersion":1,"gameBuild":"27.fixture","metadataSha256":"e".repeat(64),
                "groups":[
                    {"group":"teamInstruction","gameType":"FM.UI.TacticTeamInstructions","underlyingType":"System.Int32","entries":[{"key":instruction_name,"nativeValue":instruction}]},
                    {"group":"instructionPhase","gameType":"FM.UI.TeamInstructionPhaseID","underlyingType":"System.Int32","entries":[{"key":"FixturePhase","nativeValue":phase_id}]},
                    {"group":"teamInstructionOption","gameType":"FM.UI.TacticTeamInstructionOptions","underlyingType":"System.Int32","entries":entries}],
                "runtimeValidated":false,"writeEnabled":false},
            "observed":{"schemaVersion":1,"contextFingerprint":"b".repeat(64),"catalogSource":"FM.UI.StaticData.TacticTeamInstructionData",
                "nativeOrderSource":{"nativeImageSha256":"f".repeat(64),"staticMappingVerified":true,"runtimeValidated":false},
                "associations":[{"instruction":{"key":instruction_name,"nativeValue":instruction},"phase":{"key":"FixturePhase","nativeValue":phase_id},
                    "options":catalog_options,"currentSelectable":null}],
                "sourceObserved":true,"currentSelectabilityVerified":false,"writeEnabled":false},
            "state":"observed","writeEnabled":false
        })).unwrap();
        (inspection, context, draft, catalog)
    }
    fn entry(
        inspection: &Inspection,
        context: TacticContext,
        draft: TacticDraft,
        catalog: TacticCatalogView,
    ) -> TacticJournalEntry {
        let (verified, _) = inspection
            .build_plan(context, 8, draft, catalog, |_| Ok(()))
            .unwrap();
        let plan = verified.plan();
        TacticJournalEntry {
            operation_id: OperationId::parse(&"1".repeat(32)).unwrap(),
            proposal: plan.proposal.clone(),
            before: plan.before.clone(),
            after: plan.after.clone(),
            steps: plan.steps.clone(),
            inverse_steps: plan.inverse_steps.clone(),
            evidence: plan.evidence.clone(),
            direction: EditDirection::Apply,
            undo_of: None,
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
            authored_restore: None,
            client_request: None,
            workspace_scope: None,
            disclosure_scope: None,
        }
    }
    fn confirmed(inspection: &Inspection, entry: &TacticJournalEntry) -> Reply {
        Reply::Confirmed {
            operation_id: entry.operation_id.as_str().into(),
            receipt: Receipt {
                target: inspection.target.clone(),
                direction: Direction::Apply,
                undo_of: None,
                before: inspection.before.clone(),
                after: inspection.after.clone(),
                before_guard: inspection.guard.clone(),
                after_guard: "e".repeat(64),
                workflow: WorkflowReceipt {
                    scope: WorkflowScope::OrdinaryManagementRefresh,
                    club_id: 9,
                    before_recruitment_flags: inspection.workflow_before.recruitment_flags,
                    after_recruitment_flags: 0,
                    undo_scope: UndoScope::AuthoredTacticSettingsOnly,
                },
                supported_subset: SupportedSubset::NoApplicableSetPieceHistory,
                target_scope: TargetScope::CurrentStoredTeamSlot,
                undo_scope: UndoScope::AuthoredTacticSettingsOnly,
                readback_source: ReadbackSource::IndependentStoredSource,
                fresh_engine_frame: true,
            },
        }
    }

    #[test]
    fn exact_live_admission_retains_actual_phase_and_distinct_asset_native_order() {
        let (inspection, context, draft, catalog) = fixture();
        let original = serde_json::to_value(&catalog).unwrap();
        let called = Cell::new(0);
        let (plan, _) = inspection
            .build_plan(context, 8, draft, catalog.clone(), |actual| {
                assert_eq!(actual, &inspection);
                called.set(called.get() + 1);
                Ok(())
            })
            .unwrap();
        assert_eq!(called.get(), 1);
        assert_eq!(plan.plan().after.selections[0].catalog_ordinal, 4);
        assert_eq!(plan.plan().after.selections[0].native_ordinal, 3);
        assert_eq!(plan.plan().proposal.changes[0].instruction.phase_id, 4);
        assert_eq!(serde_json::to_value(catalog).unwrap(), original);
        assert_eq!(original["schema"]["runtimeValidated"], false);
        assert_eq!(original["observed"]["currentSelectabilityVerified"], false);
        assert_eq!(
            original["observed"]["nativeOrderSource"]["runtimeValidated"],
            false
        );
    }

    #[test]
    fn fourteen_finite_instruction_maps_match_the_pinned_source_registry_without_wire_selectors() {
        let source: Value = serde_json::from_str(include_str!(
            "../../crates/fm27-native/src/native_tactic_options.json"
        ))
        .unwrap();
        let mut identities = BTreeSet::new();
        for instruction in NormalInstruction::ALL.map(NormalInstruction::instruction_id) {
            let source_group = source["selectors"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["instructionId"] == instruction)
                .unwrap();
            assert_eq!(source_group["key"], instruction_key(instruction).unwrap());
            assert_eq!(
                source_group["options"].as_array().unwrap().len(),
                options_for_instruction(instruction).unwrap().len()
            );
            for (ordinal, (id, key)) in options_for_instruction(instruction)
                .unwrap()
                .iter()
                .enumerate()
            {
                assert!(identities.insert(*id));
                assert_eq!(instruction_for_option_id(*id).unwrap(), instruction);
                assert_eq!(source_group["options"][ordinal]["optionId"], *id);
                assert_eq!(source_group["options"][ordinal]["key"], *key);
                assert_eq!(source_group["options"][ordinal]["nativeOrdinal"], ordinal);
                assert_eq!(
                    Action::Inspect {
                        requested_option_id: *id
                    }
                    .request()
                    .unwrap(),
                    json!({"method":"tacticEdit","action":"inspect","requestedOptionId":id})
                );
            }
        }
        assert_eq!(identities.len(), 47);
        for unknown in [0, 1, 2, 3, 4, 5, 21, u32::MAX] {
            assert!(instruction_for_option_id(unknown).is_err());
        }
        for untrusted in [
            "instructionId",
            "selector",
            "nativeOrdinal",
            "address",
            "eventId",
        ] {
            let mut action =
                json!({"action":"inspect","requestedOptionId":PASSING_DIRECTNESS_OPTIONS[3].0});
            action[untrusted] = json!(1);
            assert!(serde_json::from_value::<Action>(action).is_err());
        }
    }

    #[test]
    fn all_additional_groups_keep_actual_phase_membership_order_and_mandatory_live_admission() {
        for instruction in NormalInstruction::ALL
            .into_iter()
            .filter(|kind| *kind != NormalInstruction::Tempo)
            .map(NormalInstruction::instruction_id)
        {
            let (inspection, context, draft, catalog) = fixture_for(instruction);
            let original = serde_json::to_value(&catalog).unwrap();
            let called = Cell::new(0);
            let (verified, _) = inspection
                .build_plan(
                    context.clone(),
                    8,
                    draft.clone(),
                    catalog.clone(),
                    |actual| {
                        assert_eq!(actual, &inspection);
                        called.set(called.get() + 1);
                        Ok(())
                    },
                )
                .unwrap();
            assert_eq!(called.get(), 1);
            let plan = verified.plan();
            assert_eq!(
                plan.proposal.changes[0].instruction.instruction_id,
                instruction
            );
            assert_eq!(
                plan.proposal.changes[0].instruction.phase_id,
                inspection.target.phase_id
            );
            let expected_asset = inspection
                .selectable_options
                .iter()
                .position(|option| option == &inspection.after.selection)
                .unwrap();
            assert_eq!(
                usize::from(plan.after.selections[0].catalog_ordinal),
                expected_asset
            );
            assert_eq!(
                plan.after.selections[0].native_ordinal,
                u16::from(inspection.after.selection.native_ordinal)
            );
            assert_eq!(serde_json::to_value(&catalog).unwrap(), original);
            assert_eq!(original["schema"]["runtimeValidated"], false);
            assert_eq!(original["observed"]["currentSelectabilityVerified"], false);
            assert!(inspection
                .build_plan(context, 8, draft, catalog, |_| Err(
                    "No live admission".into()
                ))
                .is_err());
        }
    }

    #[test]
    fn all_additional_groups_reject_cross_group_targets_choices_keys_ordinals_phases_and_membership(
    ) {
        for instruction in NormalInstruction::ALL
            .into_iter()
            .filter(|kind| *kind != NormalInstruction::Tempo)
            .map(NormalInstruction::instruction_id)
        {
            let (inspection, context, draft, catalog) = fixture_for(instruction);
            for index in 0..7 {
                let mut wrong = inspection.clone();
                match index {
                    0 => wrong.target.instruction_id = 21,
                    1 => wrong.before.selection = selection(2),
                    2 => wrong.after.selection = selection(3),
                    3 => wrong.selectable_options[0] = selection(2),
                    4 => wrong.selectable_options[0].option_key = "TempoNone".into(),
                    5 => {
                        let ordinal = &mut wrong.selectable_options[0].native_ordinal;
                        *ordinal = if *ordinal == 0 { 1 } else { 0 };
                    }
                    _ => wrong.target.phase_id = 4,
                }
                assert!(wrong
                    .build_plan(context.clone(), 8, draft.clone(), catalog.clone(), |_| Ok(
                        ()
                    ))
                    .is_err());
            }
            for index in 0..4 {
                let mut wrong = draft.clone();
                match index {
                    0 => wrong.changes[0].instruction.instruction_id = 21,
                    1 => wrong.changes[0].option_id = TEMPO_OPTIONS[3].0,
                    2 => wrong.changes[0].option_key = "HigherTempo".into(),
                    _ => wrong.changes[0].instruction.phase = TacticPhase::OutOfPossession,
                }
                assert!(inspection
                    .build_plan(context.clone(), 8, wrong, catalog.clone(), |_| Ok(()))
                    .is_err());
            }
            for index in 0..4 {
                let mut wrong = catalog.clone();
                let observed = wrong.observed.as_mut().unwrap();
                match index {
                    0 => {
                        let _ = observed.associations[0].options.pop();
                    }
                    1 => observed.associations[0].options.swap(0, 1),
                    2 => observed.associations[0].instruction.key = "Tempo".into(),
                    _ => observed.associations[0].phase.native_value = 4,
                }
                assert!(inspection
                    .build_plan(context.clone(), 8, draft.clone(), wrong, |_| Ok(()))
                    .is_err());
            }
        }
    }

    #[test]
    fn all_additional_groups_full_receipts_and_rejection_recovery_keep_original_group_and_bytes() {
        for instruction in NormalInstruction::ALL
            .into_iter()
            .filter(|kind| *kind != NormalInstruction::Tempo)
            .map(NormalInstruction::instruction_id)
        {
            let (inspection, context, draft, catalog) = fixture_for(instruction);
            let original = entry(&inspection, context, draft, catalog);
            let receipt = confirmed(&inspection, &original);
            assert!(receipt
                .checked_readback(&original, 8, Some(&inspection))
                .is_ok());
            let mut post = inspection.clone();
            post.before = inspection.after.clone();
            post.after = post.before.clone();
            assert!(post.validate_entry_mapping(&original).is_ok());
            let mut inverse = original.clone();
            inverse.operation_id = OperationId::parse(&"2".repeat(32)).unwrap();
            inverse.direction = EditDirection::Undo;
            inverse.undo_of = Some(original.operation_id.clone());
            std::mem::swap(&mut inverse.before, &mut inverse.after);
            std::mem::swap(&mut inverse.steps, &mut inverse.inverse_steps);
            inverse.proposal.changes[0] = inverse.after.selections[0].choice.clone();
            let mut inverse_inspection = inspection.clone();
            std::mem::swap(
                &mut inverse_inspection.before,
                &mut inverse_inspection.after,
            );
            let mut reply = confirmed(&inverse_inspection, &inverse);
            if let Reply::Confirmed { receipt, .. } = &mut reply {
                receipt.direction = Direction::Undo;
                receipt.undo_of = Some(original.operation_id.as_str().into());
            }
            assert!(reply
                .checked_readback(&inverse, 8, Some(&inverse_inspection))
                .is_ok());
            for index in 0..3 {
                let mut wrong = receipt.clone();
                if let Reply::Confirmed { receipt, .. } = &mut wrong {
                    match index {
                        0 => receipt.target.instruction_id = 21,
                        1 => receipt.after.selection = selection(3),
                        _ => receipt.after.dependency_state[1] ^= 1,
                    }
                }
                assert!(wrong
                    .checked_readback(&original, 8, Some(&inspection))
                    .is_err());
            }
            let mut baseline = inspection.clone();
            baseline.after = baseline.before.clone();
            let rejected = Reply::RejectedBeforeWrite {
                operation_id: original.operation_id.as_str().into(),
                reason: "Not dispatched".into(),
            };
            assert!(rejected.checked_rejection(&original, 8, &baseline).is_ok());
            baseline.before.dependency_state[0] ^= 1;
            baseline.after = baseline.before.clone();
            assert!(rejected.checked_rejection(&original, 8, &baseline).is_err());
        }
    }

    #[test]
    fn every_finite_arity_preserves_all_transitions_and_exact_inverse() {
        for kind in NormalInstruction::ALL {
            let instruction = kind.instruction_id();
            let arity = kind.options().len() as u8;
            for before in 0..arity {
                for after in 0..arity {
                    let (mut inspection, context, mut draft, catalog) = fixture_for(instruction);
                    inspection.before.selection = selection_for(instruction, before);
                    inspection.before.dependency_state = vec![before, 11, 22];
                    inspection.after.selection = selection_for(instruction, after);
                    inspection.after.dependency_state = vec![after, 11, 22];
                    draft.changes[0].option_id = inspection.after.selection.option_id;
                    draft.changes[0].option_key = inspection.after.selection.option_key.clone();
                    if before == after {
                        assert!(inspection.validate().is_ok());
                        assert!(inspection
                            .build_plan(context, 8, draft, catalog, |_| Ok(()))
                            .is_err());
                        continue;
                    }
                    let original = entry(&inspection, context, draft, catalog);
                    assert!(confirmed(&inspection, &original)
                        .checked_readback(&original, 8, Some(&inspection))
                        .is_ok());
                    let mut inverse = original.clone();
                    inverse.operation_id = OperationId::parse(&"2".repeat(32)).unwrap();
                    inverse.direction = EditDirection::Undo;
                    inverse.undo_of = Some(original.operation_id.clone());
                    std::mem::swap(&mut inverse.before, &mut inverse.after);
                    std::mem::swap(&mut inverse.steps, &mut inverse.inverse_steps);
                    inverse.proposal.changes[0] = inverse.after.selections[0].choice.clone();
                    std::mem::swap(&mut inspection.before, &mut inspection.after);
                    let mut reply = confirmed(&inspection, &inverse);
                    if let Reply::Confirmed { receipt, .. } = &mut reply {
                        receipt.direction = Direction::Undo;
                        receipt.undo_of = Some(original.operation_id.as_str().into());
                    }
                    assert!(reply
                        .checked_readback(&inverse, 8, Some(&inspection))
                        .is_ok());
                    if let Reply::Confirmed { receipt, .. } = &mut reply {
                        receipt.after.dependency_state[1] ^= 1;
                    }
                    assert!(reply
                        .checked_readback(&inverse, 8, Some(&inspection))
                        .is_err());
                }
            }
            let (inspection, context, draft, catalog) = fixture_for(instruction);
            for ordinal in [arity, u8::MAX] {
                let mut wrong = inspection.clone();
                wrong.after.selection.native_ordinal = ordinal;
                assert!(wrong
                    .build_plan(context.clone(), 8, draft.clone(), catalog.clone(), |_| Ok(
                        ()
                    ))
                    .is_err());
            }
        }
    }

    #[test]
    fn pure_shape_never_grants_failed_live_admission_or_multichoice_default_phase() {
        let (inspection, context, draft, catalog) = fixture();
        assert!(inspection
            .build_plan(context.clone(), 8, draft.clone(), catalog.clone(), |_| Err(
                "native admission failed".into()
            ))
            .is_err());
        assert!(inspection
            .build_plan(context.clone(), 99, draft.clone(), catalog.clone(), |_| Ok(
                ()
            ))
            .is_err());
        let mut wrong = draft.clone();
        wrong.changes[0].instruction.phase_id = 0;
        assert!(inspection
            .build_plan(context.clone(), 8, wrong, catalog.clone(), |_| Ok(()))
            .is_err());
        let mut many = draft.clone();
        many.changes.push(draft.changes[0].clone());
        assert!(inspection
            .build_plan(context.clone(), 8, many, catalog.clone(), |_| Ok(()))
            .is_err());
        let mut no_op = inspection.clone();
        no_op.after = no_op.before.clone();
        let mut same = draft;
        same.changes[0].option_id = no_op.after.selection.option_id;
        same.changes[0].option_key = no_op.after.selection.option_key.clone();
        assert!(no_op.validate().is_ok());
        assert!(no_op
            .build_plan(context, 8, same, catalog, |_| Ok(()))
            .is_err());
    }

    #[test]
    fn actual_option_membership_order_and_pinned_source_cannot_be_synthesized() {
        let (inspection, context, draft, catalog) = fixture();
        let mut missing = inspection.clone();
        missing.selectable_options.pop();
        let mut duplicate = inspection.clone();
        duplicate.selectable_options[0] = duplicate.selectable_options[1].clone();
        let mut hash = inspection.clone();
        hash.selectable_options[0].option_id = 100;
        let mut native = inspection.clone();
        native.selectable_options[0].native_ordinal = 4;
        let mut order = inspection.clone();
        order.selectable_options.swap(0, 1);
        for invalid in [missing, duplicate, hash, native, order] {
            assert!(invalid
                .build_plan(context.clone(), 8, draft.clone(), catalog.clone(), |_| Ok(
                    ()
                ))
                .is_err());
        }
        let mut no_source = catalog;
        no_source.observed.as_mut().unwrap().native_order_source = None;
        assert!(inspection
            .build_plan(context, 8, draft, no_source, |_| Ok(()))
            .is_err());
    }

    #[test]
    fn closed_wire_rejects_untrusted_paths_certificates_scopes_and_oversized_state() {
        let (inspection, _, _, _) = fixture();
        let action = Action::Inspect {
            requested_option_id: TEMPO_OPTIONS[3].0,
        };
        assert_eq!(
            action.request().unwrap(),
            json!({"method":"tacticEdit","action":"inspect","requestedOptionId":TEMPO_OPTIONS[3].0})
        );
        assert!(serde_json::from_value::<Action>(
            json!({"action":"inspect","requestedOptionId":TEMPO_OPTIONS[3].0,"eventId":1})
        )
        .is_err());
        let mut wire = serde_json::to_value(Reply::Inspected {
            inspection: inspection.clone(),
        })
        .unwrap();
        wire["inspection"]["certificate"] = json!(true);
        assert!(Reply::parse(wire).is_err());
        let mut wire = serde_json::to_value(Reply::Inspected {
            inspection: inspection.clone(),
        })
        .unwrap();
        wire["inspection"]["targetScope"] = json!("activeMatchTactic");
        assert!(Reply::parse(wire).is_err());
        let mut too_large = inspection;
        too_large.before.dependency_state = vec![1; MAX_DEPENDENCY_BYTES + 1];
        assert!(Reply::parse(
            serde_json::to_value(Reply::Inspected {
                inspection: too_large
            })
            .unwrap()
        )
        .is_err());
    }

    #[test]
    fn only_exact_confirmed_independent_full_receipt_becomes_readback() {
        let (inspection, context, draft, catalog) = fixture();
        let entry = entry(&inspection, context, draft, catalog);
        let valid = confirmed(&inspection, &entry);
        assert!(valid.checked_readback(&entry, 8, Some(&inspection)).is_ok());
        for uncertain in [
            Reply::Pending {
                operation_id: entry.operation_id.as_str().into(),
            },
            Reply::Unknown {
                operation_id: entry.operation_id.as_str().into(),
                reason: "uncertain".into(),
            },
            Reply::RejectedBeforeWrite {
                operation_id: entry.operation_id.as_str().into(),
                reason: "not dispatched".into(),
            },
            Reply::Absent {
                operation_id: entry.operation_id.as_str().into(),
                sealed: true,
            },
        ] {
            assert!(uncertain
                .checked_readback(&entry, 8, Some(&inspection))
                .is_err());
        }
        assert!(valid
            .checked_readback(&entry, 99, Some(&inspection))
            .is_err());
        let mut mismatches = Vec::new();
        for index in 0..7 {
            let mut bad = valid.clone();
            let Reply::Confirmed {
                operation_id,
                receipt,
            } = &mut bad
            else {
                unreachable!()
            };
            match index {
                0 => *operation_id = "2".repeat(32),
                1 => receipt.after.dependency_state[1] ^= 1,
                2 => receipt.workflow.club_id = 10,
                3 => receipt.fresh_engine_frame = false,
                4 => receipt.before_guard = "f".repeat(64),
                5 => receipt.direction = Direction::Undo,
                _ => receipt.workflow.before_recruitment_flags ^= 1,
            }
            mismatches.push(bad);
        }
        for bad in mismatches {
            assert!(bad.checked_readback(&entry, 8, Some(&inspection)).is_err());
        }
    }

    #[test]
    fn recovery_checks_actual_asset_mapping_without_misusing_post_guard_as_pre_guard() {
        let (inspection, context, draft, catalog) = fixture();
        let entry = entry(&inspection, context, draft, catalog);
        let valid = confirmed(&inspection, &entry);
        let mut post = inspection.clone();
        post.before = inspection.after.clone();
        post.after = post.before.clone();
        post.guard = "e".repeat(64);
        post.workflow_before.recruitment_flags = 0;
        assert!(post.validate_entry_mapping(&entry).is_ok());
        assert!(valid.checked_readback(&entry, 8, None).is_ok());
        assert!(valid.checked_readback(&entry, 8, Some(&post)).is_err());
        let mut wrong = entry.clone();
        wrong.before.selections[0].catalog_ordinal = 1;
        assert!(post.validate_entry_mapping(&wrong).is_err());
        assert!(valid
            .checked_readback(&wrong, 8, Some(&inspection))
            .is_err());
        let mut other = post;
        other.target.tactic_id = "a".repeat(64);
        assert!(other.validate_entry_mapping(&entry).is_err());
    }

    #[test]
    fn rejection_needs_sealed_status_and_complete_unchanged_actual_postinspection() {
        let (inspection, context, draft, catalog) = fixture();
        let entry = entry(&inspection, context, draft, catalog);
        let mut baseline = inspection.clone();
        baseline.after = baseline.before.clone();
        baseline.guard = "f".repeat(64);
        let rejected = Reply::RejectedBeforeWrite {
            operation_id: entry.operation_id.as_str().into(),
            reason: "Not dispatched".into(),
        };
        assert!(rejected.checked_rejection(&entry, 8, &baseline).is_ok());
        let absent = Reply::Absent {
            operation_id: entry.operation_id.as_str().into(),
            sealed: true,
        };
        assert!(absent.checked_rejection(&entry, 8, &baseline).is_ok());
        for status in [
            confirmed(&inspection, &entry),
            Reply::Pending {
                operation_id: entry.operation_id.as_str().into(),
            },
            Reply::Unknown {
                operation_id: entry.operation_id.as_str().into(),
                reason: "Uncertain".into(),
            },
            Reply::Absent {
                operation_id: entry.operation_id.as_str().into(),
                sealed: false,
            },
            Reply::RejectedBeforeWrite {
                operation_id: "2".repeat(32),
                reason: "Another operation".into(),
            },
        ] {
            assert!(status.checked_rejection(&entry, 8, &baseline).is_err());
        }
        assert!(rejected.checked_rejection(&entry, 99, &baseline).is_err());
        assert!(rejected.checked_rejection(&entry, 8, &inspection).is_err());
        for index in 0..5 {
            let mut other = baseline.clone();
            match index {
                0 => other.target.tactic_id = "a".repeat(64),
                1 => other.workflow_before.club_id = 10,
                2 => {
                    other.before.dependency_state[1] ^= 1;
                    other.after = other.before.clone();
                }
                3 => {
                    other.before.selection = selection(1);
                    other.after = other.before.clone();
                }
                _ => other.selectable_options.swap(0, 1),
            }
            assert!(rejected.checked_rejection(&entry, 8, &other).is_err());
        }
    }
}
