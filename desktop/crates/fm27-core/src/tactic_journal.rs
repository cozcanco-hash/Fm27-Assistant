//! Durable normal tactical actions. This is independent of the cheat Editor
//! capability. No event dispatcher, pointer mutation, automatic retry or
//! opposite-increment Undo exists here. Adapter witnesses are not wire values.
use crate::{
    edits::{EditDirection, EditState, IndeterminateReason, OperationId, ReadbackOutcome},
    observation::{persist_status, ObservationState},
    tactics::{
        invalid, TacticAdapterPlan, TacticAffectedState, TacticClientRequest, TacticContext,
        VerifiedTacticPlan,
    },
    Error, Result, Source, Store,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_TACTIC_JOURNAL_BYTES: usize = 128 * 1024;
pub const MAX_TACTIC_JOURNAL_ROWS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TacticWorkflowScope {
    OrdinaryManagementRefresh,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TacticWorkflowUndoScope {
    AuthoredTacticSettingsOnly,
}
/// Exact observed ordinary workflow values remain private journal evidence.
/// They are included in the native current guard, never predicted async state
/// or an instruction to replay/rewind management jobs, dates or dirty flags.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TacticWorkflowReceipt {
    pub scope: TacticWorkflowScope,
    pub club_id: u32,
    pub before_recruitment_flags: u64,
    pub after_recruitment_flags: u64,
    pub undo_scope: TacticWorkflowUndoScope,
}
impl TacticWorkflowReceipt {
    fn validate(&self, context: &TacticContext) -> Result<()> {
        if self.club_id == 0
            || self.club_id > i32::MAX as u32
            || context.club_id != Some(self.club_id)
        {
            return Err(invalid(
                "Normal taktik iş akışı alındısı doğrulanmış kulüple eşleşmiyor.",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordedTacticReadback {
    pub before: Option<TacticAffectedState>,
    pub after: Option<TacticAffectedState>,
    pub outcome: ReadbackOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<TacticWorkflowReceipt>,
}

/// Historical authority record only. Deserializing this journal metadata can
/// never mint the opaque adapter witness required for a new normal inverse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordedAuthoredTacticRestore {
    scope: AuthoredTacticRestoreScope,
    authority: AuthoredTacticRestoreAuthority,
    original_operation_id: OperationId,
    original_before_sha256: String,
    original_after_sha256: String,
    current_before_sha256: String,
    predicted_after_sha256: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum AuthoredTacticRestoreScope {
    AuthoredTacticSettings,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum AuthoredTacticRestoreAuthority {
    NativeExactAuthoredComparison,
}
fn state_sha256(state: &TacticAffectedState) -> Result<String> {
    state.validate()?;
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(state)?)))
}
fn authored_structure_matches(original: &TacticJournalEntry, plan: &TacticAdapterPlan) -> bool {
    original.direction == EditDirection::Apply
        && original.state == EditState::Confirmed
        && original.proposal.context.same_world(&plan.proposal.context)
        && plan.before.same_selections(&original.after)
        && plan.after.same_selections(&original.before)
        && plan.steps == original.inverse_steps
        && plan.inverse_steps == original.steps
}
impl RecordedAuthoredTacticRestore {
    fn new(original: &TacticJournalEntry, plan: &TacticAdapterPlan) -> Result<Self> {
        Ok(Self {
            scope: AuthoredTacticRestoreScope::AuthoredTacticSettings,
            authority: AuthoredTacticRestoreAuthority::NativeExactAuthoredComparison,
            original_operation_id: original.operation_id.clone(),
            original_before_sha256: state_sha256(&original.before)?,
            original_after_sha256: state_sha256(&original.after)?,
            current_before_sha256: state_sha256(&plan.before)?,
            predicted_after_sha256: state_sha256(&plan.after)?,
        })
    }
    fn validate_entry(&self, entry: &TacticJournalEntry) -> Result<()> {
        if entry.direction != EditDirection::Undo
            || entry.undo_of.as_ref() != Some(&self.original_operation_id)
            || [
                &self.original_before_sha256,
                &self.original_after_sha256,
                &self.current_before_sha256,
                &self.predicted_after_sha256,
            ]
            .into_iter()
            .any(|value| !crate::tactics::hex(value, 64))
            || self.current_before_sha256 != state_sha256(&entry.before)?
            || self.predicted_after_sha256 != state_sha256(&entry.after)?
        {
            return Err(invalid(
                "Kayıtlı taktik yazar durumu geri alma yetkisi tutarsız.",
            ));
        }
        Ok(())
    }
    fn matches_original(
        &self,
        original: &TacticJournalEntry,
        plan: &TacticAdapterPlan,
    ) -> Result<bool> {
        Ok(self.original_operation_id == original.operation_id
            && self.original_before_sha256 == state_sha256(&original.before)?
            && self.original_after_sha256 == state_sha256(&original.after)?
            && self.current_before_sha256 == state_sha256(&plan.before)?
            && self.predicted_after_sha256 == state_sha256(&plan.after)?
            && authored_structure_matches(original, plan))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TacticJournalEntry {
    pub operation_id: OperationId,
    pub proposal: crate::tactics::TacticProposal,
    pub before: TacticAffectedState,
    pub after: TacticAffectedState,
    pub steps: Vec<crate::tactics::MappedTacticChoice>,
    pub inverse_steps: Vec<crate::tactics::MappedTacticChoice>,
    pub evidence: crate::tactics::TacticWriteEvidence,
    pub direction: EditDirection,
    pub undo_of: Option<OperationId>,
    pub state: EditState,
    pub indeterminate_reason: Option<IndeterminateReason>,
    pub readback: Option<RecordedTacticReadback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_restore: Option<RecordedAuthoredTacticRestore>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_request: Option<TacticClientRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disclosure_scope: Option<String>,
}
impl TacticJournalEntry {
    fn plan(&self) -> TacticAdapterPlan {
        TacticAdapterPlan {
            proposal: self.proposal.clone(),
            before: self.before.clone(),
            after: self.after.clone(),
            steps: self.steps.clone(),
            inverse_steps: self.inverse_steps.clone(),
            evidence: self.evidence.clone(),
        }
    }
    fn validate(&self) -> Result<()> {
        self.plan().validate()?;
        if let Some(authority) = &self.authored_restore {
            authority.validate_entry(self)?;
        }
        for scope in [&self.workspace_scope, &self.disclosure_scope]
            .into_iter()
            .flatten()
        {
            if !crate::tactics::label(scope, 4096) {
                return Err(invalid("Taktik işleminin çalışma alanı geçersiz."));
            }
        }
        if let Some(request) = &self.client_request {
            request.validate()?;
            let matches = match request {
                TacticClientRequest::Apply { proposal, .. } => {
                    self.direction == EditDirection::Apply && self.proposal == *proposal
                }
                TacticClientRequest::Undo {
                    undo_of,
                    capture_revision,
                    ..
                } => {
                    self.direction == EditDirection::Undo
                        && self.undo_of.as_ref() == Some(undo_of)
                        && self.proposal.context.capture_revision == *capture_revision
                }
            };
            if request.id() != &self.operation_id || !matches {
                return Err(invalid("Taktik istemci isteği günlükle eşleşmiyor."));
            }
        }
        if self.direction == EditDirection::Apply && self.undo_of.is_some()
            || self.direction == EditDirection::Undo && self.undo_of.is_none()
            || matches!(self.state, EditState::Confirmed | EditState::Undone)
                && self.readback.as_ref().is_none_or(|receipt| {
                    receipt.outcome != ReadbackOutcome::Applied
                        || receipt.before.as_ref() != Some(&self.before)
                        || receipt.after.as_ref() != Some(&self.after)
                })
            || self.state == EditState::Indeterminate && self.indeterminate_reason.is_none()
            || self.state != EditState::Indeterminate && self.indeterminate_reason.is_some()
            || self.state == EditState::Undone && self.direction != EditDirection::Apply
            || self.state == EditState::Pending && self.readback.is_some()
            || self.state == EditState::Rejected
                && self.readback.as_ref().is_none_or(|receipt| {
                    receipt.outcome != ReadbackOutcome::RejectedBeforeWrite
                        || receipt.before.as_ref() != Some(&self.before)
                        || receipt.after != receipt.before
                })
        {
            return Err(invalid("Kayıtlı normal taktik işlemi tutarsız."));
        }
        if let Some(receipt) = &self.readback {
            if let Some(workflow) = &receipt.workflow {
                workflow.validate(&self.proposal.context)?;
            }
            for state in [&receipt.before, &receipt.after].into_iter().flatten() {
                state.validate()?;
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct PendingTacticAction(TacticJournalEntry);
impl PendingTacticAction {
    pub fn id(&self) -> &OperationId {
        &self.0.operation_id
    }
    pub fn entry(&self) -> &TacticJournalEntry {
        &self.0
    }
}

#[derive(Debug)]
pub enum TacticAdmission {
    Fresh(PendingTacticAction),
    Existing(TacticJournalEntry),
}

#[derive(Clone, Debug)]
pub struct TacticReadback {
    pub operation_id: OperationId,
    pub context: TacticContext,
    pub before: Option<TacticAffectedState>,
    pub after: Option<TacticAffectedState>,
    pub outcome: ReadbackOutcome,
    pub workflow: Option<TacticWorkflowReceipt>,
}
#[derive(Debug)]
pub struct VerifiedTacticReadback(TacticReadback);
impl VerifiedTacticReadback {
    /// The adapter must perform an independent complete affected-state read,
    /// with the same authenticated peer, world, team, reference and slot both
    /// before dispatch and after readback. A send acknowledgment is inadequate.
    /// Optional workflow values require the actual same Club observations and
    /// full native predispatch guard proof; their enum shape alone is no proof.
    pub fn from_adapter(
        readback: TacticReadback,
        verify: impl FnOnce(&TacticReadback) -> Result<()>,
    ) -> Result<Self> {
        readback.context.validate()?;
        if let Some(workflow) = &readback.workflow {
            workflow.validate(&readback.context)?;
        }
        for state in [&readback.before, &readback.after].into_iter().flatten() {
            state.validate()?;
        }
        verify(&readback)?;
        Ok(Self(readback))
    }
}

/// A fresh host proof of an explicit inverse, never a token reconstructed from
/// a previous UI receipt. Only the capture revision may differ from the row.
#[derive(Debug)]
pub struct VerifiedTacticUndo {
    operation_id: OperationId,
    plan: TacticAdapterPlan,
}
impl VerifiedTacticUndo {
    pub fn from_adapter(
        operation_id: OperationId,
        plan: &VerifiedTacticPlan,
        verify: impl FnOnce(&TacticAdapterPlan) -> Result<()>,
    ) -> Result<Self> {
        verify(plan.plan())?;
        Ok(Self {
            operation_id,
            plan: plan.plan().clone(),
        })
    }
}

/// Fresh exact authored-equality proof from the closed native adapter, never a
/// wire certificate. Full current tactic-derived values stay in the inverse
/// plan. Deferred management values remain actual typed receipt evidence and
/// part of the native current guard, never predicted or raw-rewound.
#[derive(Debug)]
pub struct VerifiedAuthoredTacticUndo {
    original: TacticJournalEntry,
    plan: TacticAdapterPlan,
    record: RecordedAuthoredTacticRestore,
}
impl VerifiedAuthoredTacticUndo {
    pub fn from_adapter(
        original: &TacticJournalEntry,
        verified: &VerifiedTacticPlan,
        verify_exact_authored: impl FnOnce(&TacticJournalEntry, &TacticAdapterPlan) -> Result<()>,
    ) -> Result<Self> {
        original.validate()?;
        let plan = verified.plan();
        plan.validate()?;
        if !authored_structure_matches(original, plan) {
            return Err(invalid(
                "Taktik yazar durumu ters planı özgün işlemle eşleşmiyor.",
            ));
        }
        // Only the actual decoder can establish equality of the complete
        // authored portion of these otherwise opaque full dependency images.
        verify_exact_authored(original, plan)?;
        Ok(Self {
            original: original.clone(),
            plan: plan.clone(),
            record: RecordedAuthoredTacticRestore::new(original, plan)?,
        })
    }
    fn check_binding(&self, original: &TacticJournalEntry, plan: &TacticAdapterPlan) -> Result<()> {
        if self.original != *original
            || self.plan != *plan
            || !self.record.matches_original(original, plan)?
        {
            return Err(invalid(
                "Taktik yazar durumu yetkisi başka bir işleme veya güncel plana ait.",
            ));
        }
        Ok(())
    }
}

fn state_name(state: EditState) -> &'static str {
    match state {
        EditState::Pending => "pending",
        EditState::Confirmed => "confirmed",
        EditState::Indeterminate => "indeterminate",
        EditState::Rejected => "rejected",
        EditState::Undone => "undone",
    }
}
fn body(entry: &TacticJournalEntry) -> Result<String> {
    entry.validate()?;
    let body = serde_json::to_string(entry)?;
    if body.len() > MAX_TACTIC_JOURNAL_BYTES {
        return Err(invalid("Normal taktik işlemi depolama sınırını aşıyor."));
    }
    if entry.state == EditState::Pending {
        // Reserve storage for both definitive outcomes before dispatch. A
        // pending token must not fit while its expected full readback cannot.
        let mut projected = entry.clone();
        projected.state = EditState::Confirmed;
        for after in [&entry.before, &entry.after] {
            projected.readback = Some(RecordedTacticReadback {
                before: Some(entry.before.clone()),
                after: Some(after.clone()),
                outcome: ReadbackOutcome::Applied,
                // Async flags cannot be predicted. Reserve their bounded
                // optional receipt before dispatch using the longest values.
                workflow: entry
                    .proposal
                    .context
                    .club_id
                    .map(|club_id| TacticWorkflowReceipt {
                        scope: TacticWorkflowScope::OrdinaryManagementRefresh,
                        club_id,
                        before_recruitment_flags: u64::MAX,
                        after_recruitment_flags: u64::MAX,
                        undo_scope: TacticWorkflowUndoScope::AuthoredTacticSettingsOnly,
                    }),
            });
            if serde_json::to_vec(&projected)?.len() > MAX_TACTIC_JOURNAL_BYTES {
                return Err(invalid(
                    "Taktik niyeti tam geri okuma alındısı için yeterli depolama bırakmıyor.",
                ));
            }
        }
    }
    Ok(body)
}
fn load(connection: &Connection, id: &OperationId) -> Result<Option<TacticJournalEntry>> {
    let stored: Option<(Option<String>, Option<String>)> = connection.query_row(
        "SELECT CASE WHEN length(CAST(body AS BLOB))<=? THEN body ELSE NULL END,CASE WHEN length(CAST(state AS BLOB))<=16 THEN state ELSE NULL END FROM tactic_action_journal WHERE operation_id=?",
        params![MAX_TACTIC_JOURNAL_BYTES as i64,id.as_str()],
        |row| Ok((row.get(0)?,row.get(1)?))).optional()?;
    let Some((body, state)) = stored else {
        return Ok(None);
    };
    let body = body.ok_or_else(|| invalid("Kayıtlı taktik işlemi boyut sınırını aşıyor."))?;
    let state = state.ok_or_else(|| invalid("Kayıtlı taktik işlem durumu geçersiz."))?;
    let entry: TacticJournalEntry = serde_json::from_str(&body)?;
    entry.validate()?;
    if entry.operation_id != *id || state_name(entry.state) != state {
        return Err(invalid("Taktik günlüğü kimliği veya durumu tutarsız."));
    }
    Ok(Some(entry))
}
fn save(connection: &Connection, entry: &TacticJournalEntry) -> Result<()> {
    if connection.execute(
        "UPDATE tactic_action_journal SET state=?,body=? WHERE operation_id=?",
        params![
            state_name(entry.state),
            body(entry)?,
            entry.operation_id.as_str()
        ],
    )? != 1
    {
        return Err(invalid("Normal taktik işlemi bulunamadı."));
    }
    Ok(())
}
fn insert(connection: &Connection, entry: &TacticJournalEntry) -> Result<()> {
    // This executes inside the same IMMEDIATE transaction as intent. Reserve
    // one inverse attempt before admitting a forward write; status seals and
    // subsequent Apply rows cannot consume it. A failed inverse retains its
    // own once-only row, so no ID is evicted/reused for unlimited attempts.
    let consumes_inverse = if entry.direction == EditDirection::Undo {
        match entry.undo_of.as_ref() {
            Some(original) => inverse_credit(connection, original)?,
            None => false,
        }
    } else {
        false
    };
    let additional = match (entry.direction, consumes_inverse) {
        (EditDirection::Apply, _) => 2,
        (EditDirection::Undo, true) => 0,
        (EditDirection::Undo, false) => 1,
    };
    require_capacity(connection, additional)?;
    connection.execute(
        "INSERT INTO tactic_action_journal(operation_id,target_key,state,direction,undo_of,body) VALUES(?,?,?,?,?,?)",
        params![entry.operation_id.as_str(),entry.proposal.context.target(),state_name(entry.state),
            if entry.direction == EditDirection::Apply {"apply"} else {"undo"},
            entry.undo_of.as_ref().map(OperationId::as_str),body(entry)?],
    )?;
    Ok(())
}

fn inverse_credit(connection: &Connection, original: &OperationId) -> Result<bool> {
    let count: usize = connection.query_row(
        "SELECT COUNT(*) FROM tactic_action_journal AS original
         WHERE original.direction='apply' AND original.state IN('pending','confirmed','indeterminate')
         AND original.operation_id=?1
         AND NOT EXISTS(SELECT 1 FROM tactic_action_journal AS inverse
             WHERE inverse.direction='undo' AND inverse.undo_of=original.operation_id)",
        [original.as_str()], |row| row.get(0))?;
    Ok(count != 0)
}

fn require_capacity(connection: &Connection, additional: usize) -> Result<()> {
    let (rows, seals, credits): (usize, usize, usize) = connection.query_row(
        "SELECT (SELECT COUNT(*) FROM tactic_action_journal),
            (SELECT COUNT(*) FROM tactic_request_seals),
            (SELECT COUNT(*) FROM tactic_action_journal AS original
             WHERE original.direction='apply' AND original.state IN('pending','confirmed','indeterminate')
             AND NOT EXISTS(SELECT 1 FROM tactic_action_journal AS inverse
                 WHERE inverse.direction='undo' AND inverse.undo_of=original.operation_id))",
        [], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)))?;
    if rows
        .checked_add(seals)
        .and_then(|n| n.checked_add(credits))
        .and_then(|n| n.checked_add(additional))
        .is_none_or(|n| n > MAX_TACTIC_JOURNAL_ROWS)
    {
        return Err(invalid(
            "Taktik geçmişinde bu işlem ve geri alma denemesi için ayrılmamış yer kalmadı.",
        ));
    }
    Ok(())
}

fn require_latest(connection: &Connection, id: &OperationId, target: &str) -> Result<()> {
    let last: Option<Option<String>> = connection.query_row(
        "SELECT CASE WHEN length(CAST(operation_id AS BLOB))=32 AND operation_id NOT GLOB '*[^0-9a-f]*' THEN operation_id ELSE NULL END FROM tactic_action_journal WHERE target_key=? AND direction='apply' AND state='confirmed' ORDER BY sequence DESC LIMIT 1",
        [target], |row| row.get(0)).optional()?;
    let open: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM tactic_action_journal WHERE target_key=? AND state IN('pending','indeterminate'))",
        [target], |row| row.get(0))?;
    if last.flatten().as_deref() != Some(id.as_str()) || open {
        return Err(invalid(
            "Daha yeni, bekleyen veya belirsiz bir taktik işlemi geri almayı engelliyor.",
        ));
    }
    Ok(())
}

impl Store {
    pub fn initialize_tactic_journal(&mut self) -> Result<usize> {
        self.connection.execute_batch("PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS tactic_action_journal(
                sequence INTEGER PRIMARY KEY,operation_id TEXT UNIQUE NOT NULL CHECK(length(operation_id)=32),
                target_key TEXT NOT NULL,state TEXT NOT NULL CHECK(state IN('pending','confirmed','indeterminate','rejected','undone')),
                direction TEXT NOT NULL CHECK(direction IN('apply','undo')),undo_of TEXT REFERENCES tactic_action_journal(operation_id),
                body TEXT NOT NULL CHECK(length(CAST(body AS BLOB))<=131072));
            CREATE UNIQUE INDEX IF NOT EXISTS tactic_action_open_target ON tactic_action_journal(target_key) WHERE state IN('pending','indeterminate');
            CREATE UNIQUE INDEX IF NOT EXISTS tactic_action_one_undo ON tactic_action_journal(undo_of) WHERE direction='undo' AND state IN('pending','indeterminate','confirmed');
            CREATE TABLE IF NOT EXISTS tactic_request_seals(operation_id TEXT PRIMARY KEY CHECK(length(operation_id)=32));")?;
        let seal_count: usize =
            self.connection
                .query_row("SELECT count(*) FROM tactic_request_seals", [], |r| {
                    r.get(0)
                })?;
        if seal_count > MAX_TACTIC_JOURNAL_ROWS {
            return Err(invalid("Taktik istek geçmişi sınırı aşıyor."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ids = {
            let mut statement = transaction.prepare("SELECT CASE WHEN length(CAST(operation_id AS BLOB))=32 AND operation_id NOT GLOB '*[^0-9a-f]*' THEN operation_id ELSE NULL END FROM tactic_action_journal WHERE state='pending' ORDER BY sequence LIMIT 4097")?;
            let ids = statement
                .query_map([], |row| row.get::<_, Option<String>>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        if ids.len() > MAX_TACTIC_JOURNAL_ROWS {
            return Err(invalid("Normal taktik günlüğü kayıt sınırını aşıyor."));
        }
        for id in &ids {
            let id = id
                .as_ref()
                .ok_or_else(|| invalid("Kayıtlı taktik işlem kimliği geçersiz."))?;
            let mut entry = load(&transaction, &OperationId::parse(id)?)?
                .ok_or_else(|| invalid("Taktik işlemi kayboldu."))?;
            entry.state = EditState::Indeterminate;
            entry.indeterminate_reason = Some(IndeterminateReason::Restart);
            save(&transaction, &entry)?;
        }
        transaction.commit()?;
        Ok(ids.len())
    }

    /// This method intentionally has no require_editor call: normal tactical
    /// actions are available in Assistant mode only with native action proof.
    pub fn prepare_tactic_action(
        &mut self,
        verified: &VerifiedTacticPlan,
    ) -> Result<PendingTacticAction> {
        let plan = verified.plan();
        self.check_tactic_context(&plan.proposal.context)?;
        plan.validate()?;
        self.persist_tactic_intent(plan, EditDirection::Apply, None, None, None)
    }

    pub fn prepare_tactic_action_once(
        &mut self,
        request: TacticClientRequest,
        verified: &VerifiedTacticPlan,
    ) -> Result<TacticAdmission> {
        request.validate()?;
        if let Some(entry) = self.existing_tactic_request(&request)? {
            return Ok(TacticAdmission::Existing(entry));
        }
        let TacticClientRequest::Apply {
            proposal,
            policy_revision,
            ..
        } = &request
        else {
            return Err(invalid("Taktik uygulama isteği bekleniyor."));
        };
        if *policy_revision != self.workspace_policy().revision {
            return Err(invalid(
                "Taktik önizlemesinden sonra bilgi tercihleri değişti. Yeni önizleme gerekli.",
            ));
        }
        if proposal != &verified.plan().proposal {
            return Err(invalid("Taktik planı kullanıcı isteğiyle eşleşmiyor."));
        }
        self.check_tactic_context(&proposal.context)?;
        verified.plan().validate()?;
        self.persist_tactic_intent(
            verified.plan(),
            EditDirection::Apply,
            None,
            Some(request),
            None,
        )
        .map(TacticAdmission::Fresh)
    }

    fn persist_tactic_intent(
        &mut self,
        plan: &TacticAdapterPlan,
        direction: EditDirection,
        undo_of: Option<OperationId>,
        client_request: Option<TacticClientRequest>,
        authored: Option<&VerifiedAuthoredTacticUndo>,
    ) -> Result<PendingTacticAction> {
        // Only a keyed Apply carries an authenticated preview's expected
        // disclosure revision. Legacy/internal plans and inverses have no
        // attested explanation origin and project a generic explanation.
        let disclosure_scope = match &client_request {
            Some(TacticClientRequest::Apply {
                policy_revision, ..
            }) if *policy_revision == self.workspace_policy().revision => {
                Some(self.conversation_scope())
            }
            Some(TacticClientRequest::Apply { .. }) => {
                return Err(invalid("Taktik açıklamasının bilgi tercihleri değişti."))
            }
            _ => None,
        };
        let entry = TacticJournalEntry {
            operation_id: match &client_request {
                Some(request) => request.id().clone(),
                None => OperationId::new()?,
            },
            proposal: plan.proposal.clone(),
            before: plan.before.clone(),
            after: plan.after.clone(),
            steps: plan.steps.clone(),
            inverse_steps: plan.inverse_steps.clone(),
            evidence: plan.evidence.clone(),
            direction,
            undo_of,
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
            authored_restore: authored.map(|authority| authority.record.clone()),
            client_request,
            workspace_scope: Some(self.workspace_scope.clone()),
            disclosure_scope,
        };
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sealed: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM tactic_request_seals WHERE operation_id=?)",
            [entry.operation_id.as_str()],
            |r| r.get(0),
        )?;
        if sealed {
            return Err(invalid(
                "Bu taktik isteği kapatıldı; geç gelen istek uygulanmayacak.",
            ));
        }
        if let Some(id) = entry.undo_of.as_ref() {
            let original = load(&transaction, id)?
                .ok_or_else(|| invalid("Taktik geri alma kaynağı bulunamadı."))?;
            require_latest(&transaction, id, &original.proposal.context.target())?;
            if let Some(authority) = authored {
                // Repeat the exact original/current-plan binding while the
                // write transaction owns the journal. History deserialization
                // alone never enters this branch or grants native authority.
                authority.check_binding(&original, plan)?;
            } else {
                if original.state != EditState::Confirmed
                    || original.direction != EditDirection::Apply
                    || !original
                        .proposal
                        .context
                        .same_world(&entry.proposal.context)
                    || entry.before != original.after
                    || entry.after != original.before
                    || entry.steps != original.inverse_steps
                    || entry.inverse_steps != original.steps
                {
                    return Err(invalid(
                        "Taktik geri alma kaynağı niyet kaydedilirken değişti.",
                    ));
                }
            }
        } else if authored.is_some() {
            return Err(invalid(
                "Yazar durumu yetkisi yalnız açık taktik geri almaya aittir.",
            ));
        }
        insert(&transaction, &entry)?;
        persist_status(
            &transaction,
            self.snapshot_id,
            ObservationState::RefreshRequired,
            Some(&entry.operation_id),
        )?;
        transaction.commit()?;
        self.observation_state = ObservationState::RefreshRequired;
        self.observation_operation = Some(entry.operation_id.clone());
        Ok(PendingTacticAction(entry))
    }

    fn tactic_readback_context_current(&self, context: &TacticContext) -> bool {
        let snapshot = self.snapshot();
        snapshot.source == Source::Live
            && context.capture_revision == self.roster_revision()
            && snapshot
                .career_id
                .as_ref()
                .is_none_or(|career| Some(career) == context.career_id.as_ref())
            && snapshot
                .finances
                .as_ref()
                .is_none_or(|finance| Some(finance.club_id) == context.club_id)
            && self.capture_lineage.as_ref().is_none_or(|lineage| {
                lineage.session_id == context.session_id
                    && lineage.context_id == context.native_context_id
            })
    }

    pub fn record_tactic_readback(
        &mut self,
        verified: &VerifiedTacticReadback,
    ) -> Result<TacticJournalEntry> {
        let receipt = &verified.0;
        let current = self.tactic_readback_context_current(&receipt.context)
            && self.observation_state == ObservationState::RefreshRequired
            && self.observation_operation.as_ref() == Some(&receipt.operation_id);
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut entry = load(&transaction, &receipt.operation_id)?
            .ok_or_else(|| invalid("Normal taktik işlemi bulunamadı."))?;
        if !matches!(entry.state, EditState::Pending | EditState::Indeterminate) {
            return Err(invalid("Normal taktik sonucu daha önce kesinleştirildi."));
        }
        let authored_binding = if let Some(authority) = &entry.authored_restore {
            match entry.undo_of.as_ref() {
                Some(id) => load(&transaction, id)?.as_ref().is_some_and(|original| {
                    authority
                        .matches_original(original, &entry.plan())
                        .unwrap_or(false)
                }),
                None => false,
            }
        } else {
            true
        };
        let identity = current && entry.proposal.context == receipt.context && authored_binding;
        let applied = receipt.before.as_ref() == Some(&entry.before)
            && receipt.after.as_ref() == Some(&entry.after);
        let rejected =
            receipt.before.as_ref() == Some(&entry.before) && receipt.after == receipt.before;
        entry.readback = Some(RecordedTacticReadback {
            before: receipt.before.clone(),
            after: receipt.after.clone(),
            outcome: receipt.outcome,
            workflow: receipt.workflow.clone(),
        });
        entry.state = if identity && receipt.outcome == ReadbackOutcome::Applied && applied {
            EditState::Confirmed
        } else if identity && receipt.outcome == ReadbackOutcome::RejectedBeforeWrite && rejected {
            EditState::Rejected
        } else {
            EditState::Indeterminate
        };
        entry.indeterminate_reason =
            (entry.state == EditState::Indeterminate).then_some(if !identity {
                IndeterminateReason::IdentityConflict
            } else if receipt.outcome == ReadbackOutcome::Unknown {
                IndeterminateReason::UnknownNativeOutcome
            } else {
                IndeterminateReason::UnexpectedReadback
            });
        if entry.state == EditState::Confirmed && entry.direction == EditDirection::Undo {
            let id = entry
                .undo_of
                .as_ref()
                .ok_or_else(|| invalid("Taktik geri alma kaynağı eksik."))?;
            let mut original = load(&transaction, id)?
                .ok_or_else(|| invalid("Taktik geri alma kaynağı bulunamadı."))?;
            if original.state != EditState::Confirmed {
                return Err(invalid("Taktik geri alma kaynağı değişti."));
            }
            original.state = EditState::Undone;
            save(&transaction, &original)?;
        }
        save(&transaction, &entry)?;
        transaction.commit()?;
        // A confirmed dispatch does not publish the old roster/AI snapshot as
        // current. Only an authenticated full capture can clear this dirty bit.
        Ok(entry)
    }

    pub fn mark_tactic_indeterminate(
        &mut self,
        id: &OperationId,
        reason: IndeterminateReason,
    ) -> Result<TacticJournalEntry> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut entry =
            load(&transaction, id)?.ok_or_else(|| invalid("Normal taktik işlemi bulunamadı."))?;
        if !matches!(entry.state, EditState::Pending | EditState::Indeterminate) {
            return Err(invalid(
                "Kesinleşmiş taktik işlemi belirsiz olarak değiştirilemez.",
            ));
        }
        entry.state = EditState::Indeterminate;
        entry.indeterminate_reason = Some(reason);
        save(&transaction, &entry)?;
        transaction.commit()?;
        Ok(entry)
    }

    fn tactic_context_current_or_continued(&self, context: &TacticContext) -> bool {
        let mut current = context.clone();
        current.capture_revision = self.roster_revision();
        self.check_tactic_context(&current).is_ok()
            && (context.capture_revision == current.capture_revision
                || self.capture_lineage.as_ref().is_some_and(|lineage| {
                    lineage.session_id == context.session_id
                        && lineage.context_id == context.native_context_id
                        && lineage.revisions.back() == Some(&current.capture_revision)
                        && lineage.revisions.contains(&context.capture_revision)
                }))
    }

    pub fn tactic_undo_candidate(&self, id: &OperationId) -> Result<TacticJournalEntry> {
        self.require_current_observation()?;
        let entry = self
            .tactic_action(id)?
            .ok_or_else(|| invalid("Geri alınacak normal taktik işlemi bulunamadı."))?;
        if entry.direction != EditDirection::Apply
            || entry.state != EditState::Confirmed
            || !self.tactic_context_current_or_continued(&entry.proposal.context)
        {
            return Err(invalid(
                "Taktik geri alma güncel doğrulanmış oyuna ait değil.",
            ));
        }
        let target = entry.proposal.context.target();
        require_latest(&self.connection, id, &target)?;
        Ok(entry)
    }

    pub fn prepare_tactic_undo(
        &mut self,
        id: &OperationId,
        verified: &VerifiedTacticPlan,
        undo: &VerifiedTacticUndo,
    ) -> Result<PendingTacticAction> {
        let original = self.tactic_undo_candidate(id)?;
        let plan = verified.plan();
        self.check_tactic_context(&plan.proposal.context)?;
        plan.validate()?;
        if undo.operation_id != *id
            || undo.plan != *plan
            || !original.proposal.context.same_world(&plan.proposal.context)
            || plan.before != original.after
            || plan.after != original.before
            || plan.steps != original.inverse_steps
            || plan.inverse_steps != original.steps
        {
            return Err(invalid(
                "Taktik geri alma aynı slotun tam eski durumunu normal işlemle geri yüklemeli.",
            ));
        }
        self.persist_tactic_intent(plan, EditDirection::Undo, Some(id.clone()), None, None)
    }

    pub fn prepare_tactic_undo_once(
        &mut self,
        request: TacticClientRequest,
        verified: &VerifiedTacticPlan,
        undo: &VerifiedTacticUndo,
    ) -> Result<TacticAdmission> {
        request.validate()?;
        if let Some(entry) = self.existing_tactic_request(&request)? {
            return Ok(TacticAdmission::Existing(entry));
        }
        let TacticClientRequest::Undo {
            undo_of,
            capture_revision,
            ..
        } = &request
        else {
            return Err(invalid("Taktik geri alma isteği bekleniyor."));
        };
        let original = self.tactic_undo_candidate(undo_of)?;
        let plan = verified.plan();
        self.check_tactic_context(&plan.proposal.context)?;
        plan.validate()?;
        if capture_revision != &self.roster_revision()
            || undo.operation_id != *undo_of
            || undo.plan != *plan
            || !original.proposal.context.same_world(&plan.proposal.context)
            || plan.before != original.after
            || plan.after != original.before
            || plan.steps != original.inverse_steps
            || plan.inverse_steps != original.steps
        {
            return Err(invalid(
                "Taktik geri alma güncel ve tam eski durumu hedeflemeli.",
            ));
        }
        self.persist_tactic_intent(
            plan,
            EditDirection::Undo,
            Some(undo_of.clone()),
            Some(request),
            None,
        )
        .map(TacticAdmission::Fresh)
    }

    /// Explicit authored-setting restore. Ordinary native workflow values are
    /// represented in this fresh full plan rather than rewound to old bytes.
    pub fn prepare_tactic_authored_undo(
        &mut self,
        id: &OperationId,
        verified: &VerifiedTacticPlan,
        undo: &VerifiedAuthoredTacticUndo,
    ) -> Result<PendingTacticAction> {
        let original = self.tactic_undo_candidate(id)?;
        let plan = verified.plan();
        self.check_tactic_context(&plan.proposal.context)?;
        plan.validate()?;
        undo.check_binding(&original, plan)?;
        self.persist_tactic_intent(
            plan,
            EditDirection::Undo,
            Some(id.clone()),
            None,
            Some(undo),
        )
    }

    pub fn prepare_tactic_authored_undo_once(
        &mut self,
        request: TacticClientRequest,
        verified: &VerifiedTacticPlan,
        undo: &VerifiedAuthoredTacticUndo,
    ) -> Result<TacticAdmission> {
        request.validate()?;
        if let Some(entry) = self.existing_tactic_request(&request)? {
            return Ok(TacticAdmission::Existing(entry));
        }
        let TacticClientRequest::Undo {
            undo_of,
            capture_revision,
            ..
        } = &request
        else {
            return Err(invalid("Taktik geri alma isteği bekleniyor."));
        };
        let original = self.tactic_undo_candidate(undo_of)?;
        let plan = verified.plan();
        self.check_tactic_context(&plan.proposal.context)?;
        plan.validate()?;
        if capture_revision != &self.roster_revision() {
            return Err(invalid("Yazar durumu geri alma güncel gözleme ait olmalı."));
        }
        undo.check_binding(&original, plan)?;
        self.persist_tactic_intent(
            plan,
            EditDirection::Undo,
            Some(undo_of.clone()),
            Some(request),
            Some(undo),
        )
        .map(TacticAdmission::Fresh)
    }

    /// Read-only duplicate lookup. A caller must return this result and never
    /// redispatch an admitted request, even when it is pending/indeterminate.
    pub fn existing_tactic_request(
        &self,
        request: &TacticClientRequest,
    ) -> Result<Option<TacticJournalEntry>> {
        request.validate()?;
        if let Some(entry) = load(&self.connection, request.id())? {
            if entry.client_request.as_ref() != Some(request) {
                return Err(invalid("Taktik işlem kimliği başka bir isteğe ait."));
            }
            return Ok(Some(entry));
        }
        let sealed: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM tactic_request_seals WHERE operation_id=?)",
            [request.id().as_str()],
            |r| r.get(0),
        )?;
        if sealed {
            return Err(invalid(
                "Bu taktik isteği kapatıldı; tekrar uygulanmayacak.",
            ));
        }
        Ok(None)
    }

    pub fn tactic_request_status(&mut self, id: &OperationId) -> Result<serde_json::Value> {
        // Serialize absence sealing with actual intent insertion. A delayed
        // native inspection may finish, but cannot subsequently create intent.
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry = load(&transaction, id)?;
        if entry.is_none() {
            let sealed: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM tactic_request_seals WHERE operation_id=?)",
                [id.as_str()],
                |r| r.get(0),
            )?;
            if !sealed {
                require_capacity(&transaction, 1)?;
                transaction.execute(
                    "INSERT INTO tactic_request_seals(operation_id) VALUES (?)",
                    [id.as_str()],
                )?;
            }
        }
        transaction.commit()?;
        let Some(entry) = entry else {
            return Ok(serde_json::json!({"operationId":id,"state":"absent","sealed":true}));
        };
        let belongs = entry.workspace_scope.as_ref() == Some(&self.workspace_scope)
            && (self.tactic_readback_context_current(&entry.proposal.context)
                || self.tactic_context_current_or_continued(&entry.proposal.context));
        if !belongs {
            return Ok(serde_json::json!({"operationId":id,"state":"retired","sealed":true}));
        }
        Ok(
            serde_json::json!({"operationId":id,"state":entry.state,"sealed":true,"entry":self.project_tactic_action(&entry)?,"observation":self.observation_status()}),
        )
    }

    pub fn tactic_action(&self, id: &OperationId) -> Result<Option<TacticJournalEntry>> {
        load(&self.connection, id)
    }
    pub fn tactic_actions(&self, limit: usize) -> Result<Vec<TacticJournalEntry>> {
        if !(1..=100).contains(&limit) {
            return Err(invalid("Taktik günlüğü liste sınırı 1..100 olmalıdır."));
        }
        let mut statement = self.connection.prepare(
            "SELECT CASE WHEN length(CAST(operation_id AS BLOB))=32 AND operation_id NOT GLOB '*[^0-9a-f]*' THEN operation_id ELSE NULL END FROM tactic_action_journal ORDER BY sequence DESC LIMIT ?",
        )?;
        let ids = statement
            .query_map([limit as i64], |row| row.get::<_, Option<String>>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.into_iter()
            .map(|id| {
                let id = id.ok_or_else(|| invalid("Kayıtlı taktik işlem kimliği geçersiz."))?;
                load(&self.connection, &OperationId::parse(&id)?)?
                    .ok_or_else(|| invalid("Normal taktik işlemi kayboldu."))
            })
            .collect()
    }

    pub fn current_tactic_actions(&self, limit: usize) -> Result<Vec<TacticJournalEntry>> {
        self.require_current_observation()?;
        Ok(self
            .tactic_actions(limit)?
            .into_iter()
            .filter(|entry| self.tactic_context_current_or_continued(&entry.proposal.context))
            .collect())
    }

    /// Public journal projections omit decoder-owned dependency bytes and
    /// ordinals; they describe outcomes, never a reusable native capability.
    pub fn project_tactic_action(&self, entry: &TacticJournalEntry) -> Result<serde_json::Value> {
        entry.validate()?;
        let undo = match self.tactic_undo_candidate(&entry.operation_id) {
            Ok(_) => Some(
                serde_json::json!({"operationId":entry.operation_id,"captureRevision":self.roster_revision()}),
            ),
            Err(Error::Invalid(_)) => None,
            Err(_) => None,
        };
        let mut proposal = entry.proposal.clone();
        if entry.disclosure_scope.as_deref() != Some(self.conversation_scope().as_str()) {
            proposal.explanation = "Normal taktik değişikliği.".into();
        }
        let workflow = entry
            .readback
            .as_ref()
            .and_then(|receipt| receipt.workflow.as_ref());
        Ok(
            serde_json::json!({"operationId":entry.operation_id,"proposal":proposal,"direction":entry.direction,
            "undoOf":entry.undo_of,"state":entry.state,"indeterminateReason":entry.indeterminate_reason,"undo":undo,
            "workflowScope":workflow.map(|receipt|receipt.scope),"undoScope":workflow.map(|receipt|receipt.undo_scope),
            "workflowNote":workflow.map(|_|"Geri alma taktik ayarlarını geri yükler; oyunun olağan yönetim yenilemeleri ve bildirimleri geri sarılmaz.")}),
        )
    }
}

#[cfg(test)]
mod capacity_tests {
    use super::*;

    fn database() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE tactic_action_journal(operation_id TEXT PRIMARY KEY, direction TEXT,
                state TEXT, undo_of TEXT);
             CREATE TABLE tactic_request_seals(operation_id TEXT PRIMARY KEY);",
            )
            .unwrap();
        connection
    }
    #[test]
    fn status_flood_and_restart_preserve_one_original_bound_inverse_attempt() {
        let connection = database();
        let original = OperationId::parse("11111111111111111111111111111111").unwrap();
        connection
            .execute(
                "INSERT INTO tactic_action_journal VALUES (?,'apply','pending',NULL)",
                [original.as_str()],
            )
            .unwrap();
        for index in 0..MAX_TACTIC_JOURNAL_ROWS - 2 {
            connection
                .execute(
                    "INSERT INTO tactic_request_seals VALUES (?)",
                    [format!("{index:032x}")],
                )
                .unwrap();
        }
        assert!(inverse_credit(&connection, &original).unwrap());
        assert!(require_capacity(&connection, 1).is_err());
        assert!(require_capacity(&connection, 2).is_err());
        connection
            .execute("UPDATE tactic_action_journal SET state='indeterminate'", [])
            .unwrap();
        assert!(inverse_credit(&connection, &original).unwrap());
        assert!(require_capacity(&connection, 1).is_err());
        // A real adapter still has to establish current full inverse/LIFO
        // authority. This tests the durable resource reservation only.
        assert!(require_capacity(&connection, 0).is_ok());
        connection
            .execute(
                "INSERT INTO tactic_action_journal VALUES (?,'undo','pending',?)",
                params!["22222222222222222222222222222222", original.as_str()],
            )
            .unwrap();
        assert!(!inverse_credit(&connection, &original).unwrap());
        assert!(require_capacity(&connection, 0).is_ok());
        assert!(require_capacity(&connection, 1).is_err());
        // A failed attempt stays sealed; finite history never evicts it or
        // pretends unlimited new inverse attempts were reserved.
        connection
            .execute(
                "UPDATE tactic_action_journal SET state='rejected' WHERE direction='undo'",
                [],
            )
            .unwrap();
        assert!(!inverse_credit(&connection, &original).unwrap());
        assert!(require_capacity(&connection, 1).is_err());
    }
    #[test]
    fn definite_before_write_rejection_releases_only_the_unused_inverse_credit() {
        let connection = database();
        connection
            .execute(
                "INSERT INTO tactic_action_journal VALUES (?,'apply','pending',NULL)",
                ["11111111111111111111111111111111"],
            )
            .unwrap();
        for index in 0..MAX_TACTIC_JOURNAL_ROWS - 2 {
            connection
                .execute(
                    "INSERT INTO tactic_request_seals VALUES (?)",
                    [format!("{index:032x}")],
                )
                .unwrap();
        }
        assert!(require_capacity(&connection, 1).is_err());
        connection
            .execute("UPDATE tactic_action_journal SET state='rejected'", [])
            .unwrap();
        assert!(require_capacity(&connection, 1).is_ok());
        assert!(require_capacity(&connection, 2).is_err());
    }
}
