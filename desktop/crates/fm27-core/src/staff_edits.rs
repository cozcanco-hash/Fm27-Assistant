//! Separate, durable finite Staff scalar intent journal. No native function is called
//! here. Only trusted adapter callbacks mint plans/readbacks/inverses; stored
//! rows and UI JSON never recreate those authorities. Normal game audit/job
//! effects are not suppressed. Undo restores the selected admitted scalar;
//! CA/PA anchors are independent of a reputation field's endpoints.
use crate::{
    edits::{EditDirection, EditState, IndeterminateReason, OperationId, ReadbackOutcome},
    observation::{persist_status, ObservationState},
    policy::WorkspacePolicy,
    staff::{StaffContext, StaffPersonUid},
    staff_fields::{StaffEndpointCodec, StaffNativeEndpoints, StaffScalarField, StaffWriteKind},
    Error, Result, Source, Store,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MAX_STAFF_EDIT_ROWS: usize = 10_000;
pub const MAX_STAFF_EDIT_BYTES: usize = 8192;
fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn name_valid(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 256
        && value.chars().count() <= 120
        && !value.chars().any(char::is_control)
}
fn ability(value: u16) -> bool {
    (1..=200).contains(&value)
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
fn direction_name(direction: EditDirection) -> &'static str {
    match direction {
        EditDirection::Apply => "apply",
        EditDirection::Undo => "undo",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffAbilityField {
    CurrentAbility,
    PotentialAbility,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffAbilityPair {
    pub current_ability: u16,
    pub potential_ability: u16,
}
impl StaffAbilityPair {
    pub fn validate(&self) -> Result<()> {
        if !ability(self.current_ability)
            || !ability(self.potential_ability)
            || self.current_ability > self.potential_ability
        {
            return Err(invalid(
                "Personelin doğrulanmış CA/PA çifti 1–200 aralığında ve CA ≤ PA olmalı.",
            ));
        }
        Ok(())
    }
    pub fn value(self, field: StaffAbilityField) -> u16 {
        match field {
            StaffAbilityField::CurrentAbility => self.current_ability,
            StaffAbilityField::PotentialAbility => self.potential_ability,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffUndoScope {
    StaffAbilityFieldsOnly,
    StaffReputationFieldsOnly,
    StaffAttributeFieldsOnly,
}

/// Data only; no caller-supplied context, guard or integer enables dispatch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffEditRequest {
    pub context: StaffContext,
    pub person_uid: StaffPersonUid,
    pub person_name: String,
    pub field: StaffScalarField,
    pub expected_before: u16,
    pub requested_after: u16,
}
impl StaffEditRequest {
    pub fn validate(&self) -> Result<()> {
        self.context.validate()?;
        if !name_valid(&self.person_name)
            || !self.field.contains(self.expected_before)
            || !self.field.contains(self.requested_after)
            || self.expected_before == self.requested_after
        {
            return Err(invalid(
                "Personel düzenlemesinin adı veya alana ait sınırlar içindeki değişikliği geçersiz.",
            ));
        }
        Ok(())
    }
    fn target(&self) -> Result<String> {
        // JSON tuple encoding is collision-free even when labels contain ':'.
        // Field and capture revision are deliberately absent: LIFO is per person.
        let c = &self.context;
        Ok(serde_json::to_string(&(
            &c.host_instance,
            &c.session_id,
            &c.context_fingerprint,
            &c.workspace_scope,
            c.manager_uid,
            c.team_uid,
            c.club_uid,
            self.person_uid,
        ))?)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaffAdapterPlan {
    pub request: StaffEditRequest,
    pub policy: WorkspacePolicy,
    pub guard: String,
    pub before_pair: StaffAbilityPair,
    pub after_pair: StaffAbilityPair,
    pub native_endpoints: Option<StaffNativeEndpoints>,
}
impl StaffAdapterPlan {
    pub fn validate(&self) -> Result<()> {
        self.request.validate()?;
        self.before_pair.validate()?;
        self.after_pair.validate()?;
        let r = &self.request;
        if let Some(endpoints) = self.native_endpoints {
            endpoints.validate(r.field, r.expected_before, r.requested_after)?;
        }
        if !digest(&self.guard)
            || self.policy.scope != r.context.workspace_scope
            || (self.policy.hidden_information && !self.policy.editor_enabled)
            || match r.field.ability_field() {
                Some(field) => {
                    self.before_pair.value(field) != r.expected_before
                        || self.after_pair.value(field) != r.requested_after
                        || match field {
                            StaffAbilityField::CurrentAbility => {
                                self.before_pair.potential_ability
                                    != self.after_pair.potential_ability
                            }
                            StaffAbilityField::PotentialAbility => {
                                self.before_pair.current_ability != self.after_pair.current_ability
                            }
                        }
                }
                None => self.before_pair != self.after_pair,
            }
        {
            return Err(invalid("Personel planı seçilen alan, tam CA/PA çifti, izin veya sabit korumayla eşleşmiyor."));
        }
        Ok(())
    }
    pub fn native_before(&self) -> Result<i16> {
        self.native_endpoints.map_or_else(
            || {
                self.request
                    .field
                    .encode_native(self.request.expected_before)
            },
            |native| Ok(native.before),
        )
    }
    pub fn native_after(&self) -> Result<i16> {
        self.native_endpoints.map_or_else(
            || {
                self.request
                    .field
                    .encode_native(self.request.requested_after)
            },
            |native| Ok(native.after),
        )
    }
    pub fn codec(&self) -> Option<StaffEndpointCodec> {
        self.native_endpoints.map(|native| native.codec)
    }
    pub fn write_kind(&self) -> StaffWriteKind {
        self.native_endpoints
            .map_or(StaffWriteKind::NormalModelSetter, |native| {
                native.write_kind
            })
    }
}
#[derive(Debug)]
pub struct VerifiedStaffPlan(StaffAdapterPlan);
impl VerifiedStaffPlan {
    /// Verify actual authenticated StaffAllList membership, independent Person
    /// UID/name, pure NPC0x228/current FULL contract Team/Club, enabled normal
    /// setter and complete fresh selected scalar plus actual CA/PA anchors. Never pass a UI
    /// assertion, a row deserialization or a numerical match as this callback.
    pub fn from_adapter(
        plan: StaffAdapterPlan,
        verify: impl FnOnce(&StaffAdapterPlan) -> Result<()>,
    ) -> Result<Self> {
        plan.validate()?;
        verify(&plan)?;
        Ok(Self(plan))
    }
    pub fn plan(&self) -> &StaffAdapterPlan {
        &self.0
    }
}
#[derive(Clone, Debug)]
pub struct StaffReadback {
    pub operation_id: OperationId,
    pub context: StaffContext,
    pub person_uid: StaffPersonUid,
    pub person_name: String,
    pub field: StaffScalarField,
    pub guard: String,
    pub before: Option<u16>,
    pub after: Option<u16>,
    pub native_before: Option<i16>,
    pub native_after: Option<i16>,
    pub codec: Option<StaffEndpointCodec>,
    pub write_kind: StaffWriteKind,
    pub before_pair: Option<StaffAbilityPair>,
    pub after_pair: Option<StaffAbilityPair>,
    pub independent_readback: bool,
    pub undo_scope: StaffUndoScope,
    pub outcome: ReadbackOutcome,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordedStaffReadback {
    pub guard: String,
    pub before: Option<u16>,
    pub after: Option<u16>,
    pub native_before: Option<i16>,
    pub native_after: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<StaffEndpointCodec>,
    #[serde(default, skip_serializing_if = "StaffWriteKind::is_normal_ref")]
    pub write_kind: StaffWriteKind,
    pub before_pair: Option<StaffAbilityPair>,
    pub after_pair: Option<StaffAbilityPair>,
    pub independent_readback: bool,
    pub undo_scope: StaffUndoScope,
    pub outcome: ReadbackOutcome,
}
impl RecordedStaffReadback {
    fn validate(&self, field: StaffScalarField) -> Result<()> {
        if !digest(&self.guard)
            || self.undo_scope != field.undo_scope()
            || (self.codec.is_some()
                && field.unit() != crate::staff_fields::StaffScalarUnit::Attribute)
        {
            return Err(invalid("Personel geri okuma koruması geçersiz."));
        }
        for (value, native, pair) in [
            (self.before, self.native_before, self.before_pair),
            (self.after, self.native_after, self.after_pair),
        ] {
            match (value, native, pair) {
                (None, None, None) => {}
                (Some(value), Some(native), Some(pair)) => {
                    pair.validate()?;
                    if !field.contains(value)
                        || field.decode_observed(native, self.codec).ok() != Some(value)
                        || field
                            .ability_field()
                            .is_some_and(|field| pair.value(field) != value)
                    {
                        return Err(invalid(
                            "Personel geri okuma birimleri veya çifti eşleşmiyor.",
                        ));
                    }
                }
                _ => {
                    return Err(invalid(
                        "Personel geri okuması eksik; bilinmeyen değer varsayılmadı.",
                    ))
                }
            }
        }
        if self.write_kind == StaffWriteKind::OriginalAttributeByte
            && self.codec != Some(StaffEndpointCodec::PositiveStoredAttribute)
        {
            return Err(invalid(
                "Hassas personel geri alması özgün özellik birimini gerektirir.",
            ));
        }
        if self.outcome == ReadbackOutcome::Applied {
            let before = self
                .before
                .ok_or_else(|| invalid("Personel başlangıç değeri eksik."))?;
            let after = self
                .after
                .ok_or_else(|| invalid("Personel sonuç değeri eksik."))?;
            if before == after
                || match self.write_kind {
                    StaffWriteKind::NormalModelSetter => {
                        field.encode_native(after).ok() != self.native_after
                    }
                    StaffWriteKind::OriginalAttributeByte => {
                        field.encode_native(before).ok() != self.native_before
                            || self.native_after.is_none_or(|raw| raw % 5 == 0)
                    }
                }
            {
                return Err(invalid(
                    "Personel geri okuması onaylanan yazma yoluyla eşleşmiyor.",
                ));
            }
        }
        if field.ability_field().is_none()
            && self
                .before_pair
                .zip(self.after_pair)
                .is_some_and(|(before, after)| before != after)
        {
            return Err(invalid(
                "Personel alanı geri okumasında gerçek CA/PA dayanakları değişmiş.",
            ));
        }
        if self.outcome != ReadbackOutcome::Unknown
            && (!self.independent_readback
                || self.before_pair.is_none()
                || self.after_pair.is_none())
        {
            return Err(invalid(
                "Kesin personel sonucu bağımsız tam geri okuma gerektirir.",
            ));
        }
        Ok(())
    }
}
impl StaffReadback {
    fn recorded(&self) -> RecordedStaffReadback {
        RecordedStaffReadback {
            guard: self.guard.clone(),
            before: self.before,
            after: self.after,
            native_before: self.native_before,
            native_after: self.native_after,
            codec: self.codec,
            write_kind: self.write_kind,
            before_pair: self.before_pair,
            after_pair: self.after_pair,
            independent_readback: self.independent_readback,
            undo_scope: self.undo_scope,
            outcome: self.outcome,
        }
    }
}
#[derive(Debug)]
pub struct VerifiedStaffReadback(StaffReadback);
impl VerifiedStaffReadback {
    /// Current must be supplied from the trusted actual host/session, not the
    /// historical journal. Host must check native operation ID, entry enums,
    /// rootRemoved and a distinct callback's fresh membership/pair readback.
    /// Unknown/model exceptions never become confirmation by matching values.
    pub fn from_adapter(
        readback: StaffReadback,
        current: &StaffContext,
        verify: impl FnOnce(&StaffReadback) -> Result<()>,
    ) -> Result<Self> {
        current.validate()?;
        readback.context.validate()?;
        if readback.context != *current || !name_valid(&readback.person_name) {
            return Err(invalid(
                "Personel alındısı güncel doğrulanmış oturuma ait değil.",
            ));
        }
        readback.recorded().validate(readback.field)?;
        verify(&readback)?;
        Ok(Self(readback))
    }
}
#[derive(Debug)]
pub struct VerifiedStaffUndo {
    original_id: OperationId,
    plan: StaffAdapterPlan,
}
impl VerifiedStaffUndo {
    pub fn from_adapter(
        original_id: OperationId,
        plan: &VerifiedStaffPlan,
        verify: impl FnOnce(&StaffAdapterPlan) -> Result<()>,
    ) -> Result<Self> {
        plan.0.validate()?;
        verify(&plan.0)?;
        Ok(Self {
            original_id,
            plan: plan.0.clone(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffJournalEntry {
    pub operation_id: OperationId,
    pub request: StaffEditRequest,
    pub policy: WorkspacePolicy,
    pub guard: String,
    pub before_pair: StaffAbilityPair,
    pub after_pair: StaffAbilityPair,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_endpoints: Option<StaffNativeEndpoints>,
    pub direction: EditDirection,
    pub undo_of: Option<OperationId>,
    pub state: EditState,
    pub indeterminate_reason: Option<IndeterminateReason>,
    pub readback: Option<RecordedStaffReadback>,
}
impl StaffJournalEntry {
    pub fn plan(&self) -> StaffAdapterPlan {
        StaffAdapterPlan {
            request: self.request.clone(),
            policy: self.policy.clone(),
            guard: self.guard.clone(),
            before_pair: self.before_pair,
            after_pair: self.after_pair,
            native_endpoints: self.native_endpoints,
        }
    }
    fn validate(&self) -> Result<()> {
        self.plan().validate()?;
        if (self.direction == EditDirection::Apply) != self.undo_of.is_none()
            || self.undo_of.as_ref() == Some(&self.operation_id)
            || (self.state == EditState::Undone && self.direction != EditDirection::Apply)
            || (self.state == EditState::Indeterminate) != self.indeterminate_reason.is_some()
            || (self.plan().write_kind() == StaffWriteKind::OriginalAttributeByte
                && (self.direction != EditDirection::Undo || self.undo_of.is_none()))
        {
            return Err(invalid("Personel günlüğünün yönü veya durumu tutarsız."));
        }
        if let Some(readback) = &self.readback {
            readback.validate(self.request.field)?;
        }
        match self.state {
            EditState::Pending if self.readback.is_none() => {}
            EditState::Confirmed | EditState::Undone
                if self.readback.as_ref().is_some_and(|r| {
                    r.guard == self.guard
                        && r.outcome == ReadbackOutcome::Applied
                        && r.before_pair == Some(self.before_pair)
                        && r.after_pair == Some(self.after_pair)
                        && r.before == Some(self.request.expected_before)
                        && r.after == Some(self.request.requested_after)
                        && r.native_before == self.plan().native_before().ok()
                        && r.native_after == self.plan().native_after().ok()
                        && r.codec == self.plan().codec()
                        && r.write_kind == self.plan().write_kind()
                }) => {}
            EditState::Rejected
                if self.readback.as_ref().is_some_and(|r| {
                    r.guard == self.guard
                        && r.outcome == ReadbackOutcome::RejectedBeforeWrite
                        && r.before_pair == Some(self.before_pair)
                        && r.after_pair == Some(self.before_pair)
                        && r.before == Some(self.request.expected_before)
                        && r.after == Some(self.request.expected_before)
                        && r.native_before == self.plan().native_before().ok()
                        && r.native_after == r.native_before
                        && r.codec == self.plan().codec()
                        && r.write_kind == self.plan().write_kind()
                }) => {}
            EditState::Indeterminate => {}
            _ => {
                return Err(invalid(
                    "Personel günlüğünün tam geri okuma sözleşmesi tutarsız.",
                ))
            }
        }
        Ok(())
    }
}
#[derive(Debug)]
pub struct PendingStaffEdit(StaffJournalEntry);
impl PendingStaffEdit {
    pub fn id(&self) -> &OperationId {
        &self.0.operation_id
    }
    pub fn entry(&self) -> &StaffJournalEntry {
        &self.0
    }
}
#[derive(Debug)]
pub enum StaffAdmission {
    Fresh(Box<PendingStaffEdit>),
    Existing(Box<StaffJournalEntry>),
}

fn body(entry: &StaffJournalEntry) -> Result<String> {
    entry.validate()?;
    let body = serde_json::to_string(entry)?;
    if body.len() > MAX_STAFF_EDIT_BYTES {
        return Err(invalid("Personel işlem kaydı boyut sınırını aşıyor."));
    }
    if entry.state == EditState::Pending {
        // Sizing-only reservation: this temporary value is discarded below.
        // It is never saved, projected or admitted as actual native readback.
        let mut full = entry.clone();
        full.state = EditState::Confirmed;
        full.readback = Some(RecordedStaffReadback {
            guard: entry.guard.clone(),
            before: Some(entry.request.expected_before),
            after: Some(entry.request.requested_after),
            native_before: Some(entry.plan().native_before()?),
            native_after: Some(entry.plan().native_after()?),
            codec: entry.plan().codec(),
            write_kind: entry.plan().write_kind(),
            before_pair: Some(entry.before_pair),
            after_pair: Some(entry.after_pair),
            independent_readback: true,
            undo_scope: entry.request.field.undo_scope(),
            outcome: ReadbackOutcome::Applied,
        });
        if serde_json::to_vec(&full)?.len() > MAX_STAFF_EDIT_BYTES {
            return Err(invalid(
                "Personel niyeti tam geri okuma için yeterli depolama bırakmıyor.",
            ));
        }
    }
    Ok(body)
}
fn load(connection: &Connection, id: &OperationId) -> Result<Option<StaffJournalEntry>> {
    type StoredRow = (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    );
    let row:Option<StoredRow>=connection.query_row(
        "SELECT CASE WHEN length(CAST(body AS BLOB))<=8192 THEN body END,CASE WHEN length(CAST(target_key AS BLOB))<=1024 THEN target_key END,CASE WHEN length(CAST(state AS BLOB))<=16 THEN state END,CASE WHEN length(CAST(direction AS BLOB))<=8 THEN direction END,CASE WHEN length(CAST(undo_of AS BLOB))=32 THEN undo_of END,undo_of IS NULL OR length(CAST(undo_of AS BLOB))=32 FROM staff_edit_journal WHERE operation_id=?",[id.as_str()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?;
    let Some((text, target, state, direction, undo, undo_bounded)) = row else {
        return Ok(None);
    };
    let text = text.ok_or_else(|| invalid("Kayıtlı personel işlemi boyut sınırını aşıyor."))?;
    let entry: StaffJournalEntry = serde_json::from_str(&text)?;
    entry.validate()?;
    if !undo_bounded
        || entry.operation_id != *id
        || target.as_deref() != Some(entry.request.target()?.as_str())
        || state.as_deref() != Some(state_name(entry.state))
        || direction.as_deref() != Some(direction_name(entry.direction))
        || undo.as_deref() != entry.undo_of.as_ref().map(OperationId::as_str)
    {
        return Err(invalid(
            "Personel günlüğünün SQL kimliği ve gövdesi eşleşmiyor.",
        ));
    }
    Ok(Some(entry))
}
fn save(connection: &Connection, entry: &StaffJournalEntry) -> Result<()> {
    if connection.execute(
        "UPDATE staff_edit_journal SET state=?,body=? WHERE operation_id=?",
        params![
            state_name(entry.state),
            body(entry)?,
            entry.operation_id.as_str()
        ],
    )? != 1
    {
        return Err(invalid("Personel işlem kaydı bulunamadı."));
    }
    Ok(())
}
fn count_ids(connection: &Connection) -> Result<usize> {
    let count: i64 = connection.query_row(
        "SELECT (SELECT count(*) FROM staff_edit_journal)+(SELECT count(*) FROM staff_edit_seals)+(SELECT count(*) FROM staff_edit_inverse_credits)",
        [],
        |r| r.get(0),
    )?;
    if count < 0 || count as u64 > MAX_STAFF_EDIT_ROWS as u64 {
        return Err(invalid("Personel işlem günlüğü kayıt sınırını aşıyor."));
    }
    Ok(count as usize)
}
fn require_latest(connection: &Connection, entry: &StaffJournalEntry) -> Result<()> {
    let target = entry.request.target()?;
    let last:Option<String>=connection.query_row("SELECT operation_id FROM staff_edit_journal WHERE target_key=? AND direction='apply' AND state='confirmed' ORDER BY sequence DESC LIMIT 1",[&target],|r|r.get(0)).optional()?;
    let open:bool=connection.query_row("SELECT EXISTS(SELECT 1 FROM staff_edit_journal WHERE target_key=? AND state IN('pending','indeterminate'))",[&target],|r|r.get(0))?;
    if last.as_deref() != Some(entry.operation_id.as_str()) || open {
        return Err(invalid(
            "Bu personelde daha yeni, bekleyen veya belirsiz bir işlem geri almayı engelliyor.",
        ));
    }
    Ok(())
}
fn same_world(a: &StaffContext, b: &StaffContext) -> bool {
    let mut expected = a.clone();
    expected.capture_revision = b.capture_revision.clone();
    expected == *b
}

impl Store {
    pub fn initialize_staff_edit_journal(&mut self) -> Result<usize> {
        self.connection.execute_batch("PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS staff_edit_journal(sequence INTEGER PRIMARY KEY,operation_id TEXT UNIQUE NOT NULL CHECK(length(operation_id)=32),target_key TEXT NOT NULL,state TEXT NOT NULL CHECK(state IN('pending','confirmed','indeterminate','rejected','undone')),direction TEXT NOT NULL CHECK(direction IN('apply','undo')),undo_of TEXT REFERENCES staff_edit_journal(operation_id),body TEXT NOT NULL CHECK(length(CAST(body AS BLOB))<=8192));
            CREATE UNIQUE INDEX IF NOT EXISTS staff_edit_open_target ON staff_edit_journal(target_key) WHERE state IN('pending','indeterminate');
            CREATE UNIQUE INDEX IF NOT EXISTS staff_edit_one_undo ON staff_edit_journal(undo_of) WHERE direction='undo' AND state IN('pending','indeterminate','confirmed');
            CREATE TABLE IF NOT EXISTS staff_edit_seals(operation_id TEXT PRIMARY KEY CHECK(length(operation_id)=32));
            CREATE TABLE IF NOT EXISTS staff_edit_inverse_credits(original_id TEXT PRIMARY KEY REFERENCES staff_edit_journal(operation_id) CHECK(length(original_id)=32));")?;
        count_ids(&self.connection)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ids = {
            let mut statement=tx.prepare("SELECT operation_id FROM staff_edit_journal WHERE state='pending' ORDER BY sequence LIMIT 10001")?;
            let ids = statement
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        if ids.len() > MAX_STAFF_EDIT_ROWS {
            return Err(invalid("Personel günlüğü sınırı aşıldı."));
        }
        for id in &ids {
            let mut entry = load(&tx, &OperationId::parse(id)?)?
                .ok_or_else(|| invalid("Personel niyeti bulunamadı."))?;
            entry.state = EditState::Indeterminate;
            entry.indeterminate_reason = Some(IndeterminateReason::Restart);
            save(&tx, &entry)?;
        }
        tx.commit()?;
        Ok(ids.len())
    }
    /// A current live Staff context is independent of the Player roster IDs.
    pub fn require_staff_ability_editor(&self) -> Result<()> {
        self.require_staff_scalar_editor()
    }
    pub fn require_staff_scalar_editor(&self) -> Result<()> {
        self.require_editor()?;
        if !self.hidden_information_enabled() {
            return Err(invalid(
                "Personel düzenleme alanları için Gizli bilgiler seçeneğini aç.",
            ));
        }
        Ok(())
    }
    fn staff_context_current(&self, current: &StaffContext) -> Result<()> {
        current.validate()?;
        if self.snapshot().source != Source::Live
            || self.roster_revision() != current.capture_revision
            || self.workspace_policy().scope != current.workspace_scope
            || self
                .snapshot()
                .finances
                .as_ref()
                .is_some_and(|f| f.club_id != current.club_uid)
        {
            return Err(invalid(
                "Personel düzenlemesi güncel doğrulanmış canlı oyun bağlamıyla eşleşmiyor.",
            ));
        }
        Ok(())
    }
    fn staff_context_continued(&self, old: &StaffContext, current: &StaffContext) -> bool {
        same_world(old, current)
            && (old.capture_revision == current.capture_revision
                || self.capture_lineage.as_ref().is_some_and(|lineage| {
                    lineage.session_id == old.session_id
                        && lineage.context_id == old.context_fingerprint
                        && lineage.revisions.contains(&old.capture_revision)
                        && lineage.revisions.back() == Some(&current.capture_revision)
                }))
    }
    fn prepare_staff_inner(
        &mut self,
        id: OperationId,
        verified: &VerifiedStaffPlan,
        undo: Option<(&OperationId, &VerifiedStaffUndo)>,
    ) -> Result<StaffAdmission> {
        let plan = &verified.0;
        plan.validate()?;
        let direction = if undo.is_some() {
            EditDirection::Undo
        } else {
            EditDirection::Apply
        };
        if let Some(existing) = load(&self.connection, &id)? {
            if existing.plan() != *plan
                || existing.direction != direction
                || existing.undo_of.as_ref() != undo.map(|(id, _)| id)
            {
                return Err(invalid(
                    "Personel işlem kimliği başka bir isteğe ait; yeniden gönderilmedi.",
                ));
            }
            return Ok(StaffAdmission::Existing(Box::new(existing)));
        }
        self.require_current_observation()?;
        self.staff_context_current(&plan.request.context)?;
        if self.workspace_policy() != plan.policy {
            return Err(invalid(
                "Personel düzenleme izinleri değişti; yeniden incele.",
            ));
        }
        if undo.is_none() {
            self.require_staff_ability_editor()?;
            if !plan.write_kind().is_normal() {
                return Err(invalid(
                    "Özgün personel değeri yalnız doğrulanmış geri almada yazılabilir.",
                ));
            }
        }
        let admitted_undo = undo
            .map(|(original_id, _)| self.staff_undo_candidate(original_id, &plan.request.context))
            .transpose()?;
        let entry = StaffJournalEntry {
            operation_id: id,
            request: plan.request.clone(),
            policy: plan.policy.clone(),
            guard: plan.guard.clone(),
            before_pair: plan.before_pair,
            after_pair: plan.after_pair,
            native_endpoints: plan.native_endpoints,
            direction,
            undo_of: undo.map(|(id, _)| id.clone()),
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM staff_edit_seals WHERE operation_id=?)",
            [entry.operation_id.as_str()],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(invalid(
                "Bu personel isteği kalıcı olarak kapatıldı; geç gelen istek uygulanmayacak.",
            ));
        }
        let has_credit = if let Some((original, _)) = undo {
            tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM staff_edit_inverse_credits WHERE original_id=?)",
                [original.as_str()],
                |r| r.get::<_, bool>(0),
            )?
        } else {
            false
        };
        let additional = if undo.is_none() {
            2
        } else if has_credit {
            0
        } else {
            1
        };
        if count_ids(&tx)?
            .checked_add(additional)
            .is_none_or(|count| count > MAX_STAFF_EDIT_ROWS)
        {
            return Err(invalid("Personel işlem günlüğü dolu."));
        }
        if let Some((original_id, authority)) = undo {
            let original = load(&tx, original_id)?
                .ok_or_else(|| invalid("Personel geri alma kaynağı bulunamadı."))?;
            require_latest(&tx, &original)?;
            if authority.original_id != *original_id
                || authority.plan != *plan
                || original.state != EditState::Confirmed
                || original.direction != EditDirection::Apply
                || admitted_undo.as_ref() != Some(&original)
                || original.request.person_uid != plan.request.person_uid
                || original.request.person_name != plan.request.person_name
                || original.request.field != plan.request.field
                || original.request.expected_before != plan.request.requested_after
                || original.request.requested_after != plan.request.expected_before
                || original.readback.as_ref().is_none_or(|actual| {
                    actual.native_before != plan.native_after().ok()
                        || actual.native_after != plan.native_before().ok()
                })
                || original.before_pair != plan.after_pair
                || original.after_pair != plan.before_pair
            {
                return Err(invalid(
                    "Personel geri alma tam güncel çifti ve son işlemi geri yüklemiyor.",
                ));
            }
        }
        tx.execute("INSERT INTO staff_edit_journal(operation_id,target_key,state,direction,undo_of,body) VALUES(?,?,?,?,?,?)",params![entry.operation_id.as_str(),entry.request.target()?,state_name(entry.state),direction_name(entry.direction),entry.undo_of.as_ref().map(OperationId::as_str),body(&entry)?])?;
        if let Some((original, _)) = undo {
            tx.execute(
                "DELETE FROM staff_edit_inverse_credits WHERE original_id=?",
                [original.as_str()],
            )?;
        } else {
            tx.execute(
                "INSERT INTO staff_edit_inverse_credits(original_id) VALUES(?)",
                [entry.operation_id.as_str()],
            )?;
        }
        persist_status(
            &tx,
            self.snapshot_id,
            ObservationState::RefreshRequired,
            Some(&entry.operation_id),
        )?;
        tx.commit()?;
        self.observation_state = ObservationState::RefreshRequired;
        self.observation_operation = Some(entry.operation_id.clone());
        Ok(StaffAdmission::Fresh(Box::new(PendingStaffEdit(entry))))
    }
    pub fn prepare_staff_edit_once(
        &mut self,
        id: OperationId,
        verified: &VerifiedStaffPlan,
    ) -> Result<StaffAdmission> {
        self.prepare_staff_inner(id, verified, None)
    }
    pub fn prepare_staff_undo_once(
        &mut self,
        id: OperationId,
        undo_of: &OperationId,
        verified: &VerifiedStaffPlan,
        undo: &VerifiedStaffUndo,
    ) -> Result<StaffAdmission> {
        self.prepare_staff_inner(id, verified, Some((undo_of, undo)))
    }
    pub fn staff_undo_candidate(
        &self,
        id: &OperationId,
        current: &StaffContext,
    ) -> Result<StaffJournalEntry> {
        self.require_current_observation()?;
        self.staff_context_current(current)?;
        let original = load(&self.connection, id)?
            .ok_or_else(|| invalid("Personel geri alma kaynağı bulunamadı."))?;
        if original.state != EditState::Confirmed
            || original.direction != EditDirection::Apply
            || !self.staff_context_continued(&original.request.context, current)
        {
            return Err(invalid(
                "Personel geri alma aynı doğrulanmış oturuma ait değil.",
            ));
        }
        require_latest(&self.connection, &original)?;
        Ok(original)
    }
    pub fn record_staff_edit_readback(
        &mut self,
        verified: &VerifiedStaffReadback,
    ) -> Result<StaffJournalEntry> {
        let receipt = &verified.0;
        let current = self.staff_context_current(&receipt.context).is_ok()
            && self.observation_state == ObservationState::RefreshRequired
            && self.observation_operation.as_ref() == Some(&receipt.operation_id);
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut entry = load(&tx, &receipt.operation_id)?
            .ok_or_else(|| invalid("Personel işlem kaydı bulunamadı."))?;
        if !matches!(entry.state, EditState::Pending | EditState::Indeterminate) {
            return Err(invalid("Personel sonucu daha önce kesinleştirildi."));
        }
        if entry.indeterminate_reason == Some(IndeterminateReason::UnknownNativeOutcome) {
            return Err(invalid("Belirsiz yerel personel girişi daha sonra değer benzerliğiyle kesinleştirilemez; eski komut gönderilmedi."));
        }
        let r = receipt.recorded();
        let identity = current
            && receipt.guard == entry.guard
            && receipt.context == entry.request.context
            && receipt.person_uid == entry.request.person_uid
            && receipt.person_name == entry.request.person_name
            && receipt.field == entry.request.field
            && r.codec == entry.plan().codec()
            && r.write_kind == entry.plan().write_kind();
        let applied = r.before_pair == Some(entry.before_pair)
            && r.after_pair == Some(entry.after_pair)
            && r.before == Some(entry.request.expected_before)
            && r.after == Some(entry.request.requested_after)
            && r.native_before == entry.plan().native_before().ok()
            && r.native_after == entry.plan().native_after().ok();
        let rejected = r.before_pair == Some(entry.before_pair)
            && r.after_pair == r.before_pair
            && r.before == Some(entry.request.expected_before)
            && r.after == r.before
            && r.native_before == entry.plan().native_before().ok()
            && r.native_after == r.native_before;
        entry.state = if identity && r.outcome == ReadbackOutcome::Applied && applied {
            EditState::Confirmed
        } else if identity && r.outcome == ReadbackOutcome::RejectedBeforeWrite && rejected {
            EditState::Rejected
        } else {
            EditState::Indeterminate
        };
        entry.indeterminate_reason =
            (entry.state == EditState::Indeterminate).then_some(if !identity {
                IndeterminateReason::IdentityConflict
            } else if r.outcome == ReadbackOutcome::Unknown {
                IndeterminateReason::UnknownNativeOutcome
            } else {
                IndeterminateReason::UnexpectedReadback
            });
        entry.readback = Some(r);
        if entry.state == EditState::Confirmed && entry.direction == EditDirection::Undo {
            let id = entry
                .undo_of
                .as_ref()
                .ok_or_else(|| invalid("Personel geri alma kaynağı eksik."))?;
            let mut original =
                load(&tx, id)?.ok_or_else(|| invalid("Personel geri alma kaynağı bulunamadı."))?;
            if original.state != EditState::Confirmed
                || original.before_pair != entry.after_pair
                || original.after_pair != entry.before_pair
                || original.request.field != entry.request.field
                || original.request.expected_before != entry.request.requested_after
                || original.request.requested_after != entry.request.expected_before
                || original
                    .readback
                    .as_ref()
                    .zip(entry.readback.as_ref())
                    .is_none_or(|(actual, inverse)| {
                        actual.native_before != inverse.native_after
                            || actual.native_after != inverse.native_before
                    })
            {
                return Err(invalid("Personel geri alma kaynağı değişti."));
            }
            original.state = EditState::Undone;
            save(&tx, &original)?;
        }
        save(&tx, &entry)?;
        if entry.state == EditState::Rejected {
            tx.execute(
                "DELETE FROM staff_edit_inverse_credits WHERE original_id=?",
                [entry.operation_id.as_str()],
            )?;
            if let Some(original) = &entry.undo_of {
                if count_ids(&tx)? < MAX_STAFF_EDIT_ROWS {
                    tx.execute(
                        "INSERT OR IGNORE INTO staff_edit_inverse_credits(original_id) VALUES(?)",
                        [original.as_str()],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(entry)
    }
    pub fn mark_staff_edit_indeterminate(
        &mut self,
        id: &OperationId,
        reason: IndeterminateReason,
    ) -> Result<StaffJournalEntry> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut entry =
            load(&tx, id)?.ok_or_else(|| invalid("Personel işlem kaydı bulunamadı."))?;
        if !matches!(entry.state, EditState::Pending | EditState::Indeterminate) {
            return Err(invalid("Kesin personel sonucu belirsizleştirilemez."));
        }
        if entry.indeterminate_reason == Some(IndeterminateReason::UnknownNativeOutcome) {
            tx.commit()?;
            return Ok(entry);
        }
        entry.state = EditState::Indeterminate;
        entry.indeterminate_reason = Some(reason);
        save(&tx, &entry)?;
        tx.commit()?;
        Ok(entry)
    }
    pub fn staff_edit(&self, id: &OperationId) -> Result<Option<StaffJournalEntry>> {
        load(&self.connection, id)
    }
    /// None is a durable absent-ID seal, never a momentary empty lookup.
    pub fn lookup_staff_edit_or_seal(
        &mut self,
        id: &OperationId,
    ) -> Result<Option<StaffJournalEntry>> {
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry = load(&tx, id)?;
        if entry.is_none()
            && !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM staff_edit_seals WHERE operation_id=?)",
                [id.as_str()],
                |r| r.get::<_, bool>(0),
            )?
        {
            if count_ids(&tx)? >= MAX_STAFF_EDIT_ROWS {
                return Err(invalid("Personel işlem kimliği sınırına ulaşıldı."));
            }
            tx.execute(
                "INSERT INTO staff_edit_seals(operation_id) VALUES(?)",
                [id.as_str()],
            )?;
        }
        tx.commit()?;
        Ok(entry)
    }
    pub fn staff_edits(&self, limit: usize) -> Result<Vec<StaffJournalEntry>> {
        if !(1..=100).contains(&limit) {
            return Err(invalid("Personel günlük sınırı 1–100 olmalı."));
        }
        let ids = {
            let mut statement = self.connection.prepare(
                "SELECT operation_id FROM staff_edit_journal ORDER BY sequence DESC LIMIT ?",
            )?;
            let ids = statement
                .query_map([limit as i64], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        ids.iter()
            .map(|id| {
                load(&self.connection, &OperationId::parse(id)?)?
                    .ok_or_else(|| invalid("Personel günlük kaydı bulunamadı."))
            })
            .collect()
    }
    fn staff_projection_context_current_or_continued(&self, context: &StaffContext) -> bool {
        if self.snapshot().source != Source::Live
            || self.observation_state == ObservationState::Unavailable
            || self.workspace_policy().scope != context.workspace_scope
            || self
                .snapshot()
                .finances
                .as_ref()
                .is_some_and(|finance| finance.club_id != context.club_uid)
        {
            return false;
        }
        let current = self.roster_revision();
        match self.capture_lineage.as_ref() {
            Some(lineage) => {
                lineage.session_id == context.session_id
                    && lineage.context_id == context.context_fingerprint
                    && lineage.revisions.back() == Some(&current)
                    && lineage.revisions.contains(&context.capture_revision)
            }
            None => context.capture_revision == current,
        }
    }
    /// Journal disclosure is weaker than live membership or write authority.
    /// Same-capture Dirty status is readable, but a different workspace/session,
    /// unknown disconnected context or unsupported lineage reveals no values.
    pub fn project_staff_edit(&self, entry: &StaffJournalEntry) -> Result<Value> {
        entry.validate()?;
        let mut value = if self.hidden_information_enabled()
            && self.staff_projection_context_current_or_continued(&entry.request.context)
        {
            serde_json::to_value(entry)?
        } else {
            json!({"operationId":entry.operation_id,"state":entry.state,"direction":entry.direction,"undoOf":entry.undo_of,"indeterminateReason":entry.indeterminate_reason,"request":{"context":entry.request.context,"personUid":entry.request.person_uid,"personName":entry.request.person_name,"field":entry.request.field},"redacted":true})
        };
        if let Some(object) = value.as_object_mut() {
            object.remove("nativeEndpoints");
        }
        value["unit"] = json!(entry.request.field.unit());
        value["undoScope"] = json!(entry.request.field.undo_scope());
        value["workflowNote"] = json!(entry.request.field.workflow_note());
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        observation::{CaptureContinuation, VerifiedCaptureContinuation},
        policy::WorkspacePolicyChange,
    };
    fn precise_plan(
        store: &Store,
        context: &StaffContext,
        before: i16,
        after: i16,
        kind: StaffWriteKind,
        guard: char,
    ) -> VerifiedStaffPlan {
        let field = StaffScalarField::Motivating;
        let codec = StaffEndpointCodec::PositiveStoredAttribute;
        let mut plan = attribute_plan(
            store,
            context,
            field,
            field.decode_observed(before, Some(codec)).unwrap(),
            field.decode_observed(after, Some(codec)).unwrap(),
            guard,
        )
        .0;
        plan.native_endpoints = Some(StaffNativeEndpoints {
            codec,
            before,
            after,
            write_kind: kind,
        });
        VerifiedStaffPlan::from_adapter(plan, |_| Ok(())).unwrap()
    }

    #[test]
    fn durable_precision_and_original_byte_inverse_do_not_reconstruct_visible_times_five() {
        let (mut store, context) = fixture();
        let forward = precise_plan(
            &store,
            &context,
            87,
            90,
            StaffWriteKind::NormalModelSetter,
            'b',
        );
        let pending = entry(store.prepare_staff_edit_once(id('a'), &forward).unwrap());
        let persisted = store.staff_edit(&id('a')).unwrap().unwrap();
        assert_eq!(persisted.plan().native_before().unwrap(), 87);
        assert_eq!(persisted.native_endpoints.unwrap().before, 87);
        assert!(store
            .project_staff_edit(&persisted)
            .unwrap()
            .get("nativeEndpoints")
            .is_none());
        store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &context);
        let lossy = precise_plan(
            &store,
            &current,
            90,
            85,
            StaffWriteKind::NormalModelSetter,
            'c',
        );
        let bad = VerifiedStaffUndo::from_adapter(id('a'), &lossy, |_| Ok(())).unwrap();
        assert!(store
            .prepare_staff_undo_once(id('b'), &id('a'), &lossy, &bad)
            .is_err());
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        let inverse = precise_plan(
            &store,
            &current,
            90,
            87,
            StaffWriteKind::OriginalAttributeByte,
            'd',
        );
        let authority = VerifiedStaffUndo::from_adapter(id('a'), &inverse, |_| Ok(())).unwrap();
        let undo = entry(
            store
                .prepare_staff_undo_once(id('c'), &id('a'), &inverse, &authority)
                .unwrap(),
        );
        let confirmed = store
            .record_staff_edit_readback(&readback(&undo, ReadbackOutcome::Applied))
            .unwrap();
        let actual = confirmed.readback.as_ref().unwrap();
        assert_eq!(
            (actual.native_before, actual.native_after),
            (Some(90), Some(87))
        );
        assert_eq!((actual.before, actual.after), (Some(18), Some(17)));
        assert_eq!(actual.write_kind, StaffWriteKind::OriginalAttributeByte);
        assert_eq!(
            store.staff_edit(&id('a')).unwrap().unwrap().state,
            EditState::Undone
        );
        let public = store.project_staff_edit(&confirmed).unwrap();
        assert_eq!(public["redacted"], true);
        assert!(public.get("readback").is_none());
        assert!(public.get("nativeEndpoints").is_none());
    }

    #[test]
    fn rejected_positive_raw_is_read_unchanged_and_raw_restore_cannot_be_forward() {
        let (mut store, context) = fixture();
        let forbidden = precise_plan(
            &store,
            &context,
            90,
            87,
            StaffWriteKind::OriginalAttributeByte,
            'b',
        );
        assert!(store.prepare_staff_edit_once(id('a'), &forbidden).is_err());
        let plan = precise_plan(
            &store,
            &context,
            87,
            90,
            StaffWriteKind::NormalModelSetter,
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('b'), &plan).unwrap());
        let mut unchanged = readback(&pending, ReadbackOutcome::Applied).0;
        unchanged.outcome = ReadbackOutcome::RejectedBeforeWrite;
        unchanged.after = unchanged.before;
        unchanged.native_after = unchanged.native_before;
        unchanged.after_pair = unchanged.before_pair;
        let actual = VerifiedStaffReadback::from_adapter(unchanged, &context, |_| Ok(())).unwrap();
        let rejected = store.record_staff_edit_readback(&actual).unwrap();
        assert_eq!(rejected.state, EditState::Rejected);
        assert_eq!(rejected.readback.unwrap().native_after, Some(87));
    }

    #[test]
    fn inverse_credit_survives_general_absence_seals_at_the_bounded_quota() {
        let (mut store, context) = fixture();
        let forward = precise_plan(
            &store,
            &context,
            87,
            90,
            StaffWriteKind::NormalModelSetter,
            'b',
        );
        let pending = entry(store.prepare_staff_edit_once(id('a'), &forward).unwrap());
        assert_eq!(count_ids(&store.connection).unwrap(), 2);
        store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &context);
        store.connection.execute("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<9998) INSERT INTO staff_edit_seals(operation_id) SELECT printf('%032x',x) FROM n", []).unwrap();
        assert_eq!(count_ids(&store.connection).unwrap(), MAX_STAFF_EDIT_ROWS);
        assert!(store.lookup_staff_edit_or_seal(&id('e')).is_err());
        let inverse = precise_plan(
            &store,
            &current,
            90,
            87,
            StaffWriteKind::OriginalAttributeByte,
            'c',
        );
        let authority = VerifiedStaffUndo::from_adapter(id('a'), &inverse, |_| Ok(())).unwrap();
        let undo = entry(
            store
                .prepare_staff_undo_once(id('b'), &id('a'), &inverse, &authority)
                .unwrap(),
        );
        assert_eq!(count_ids(&store.connection).unwrap(), MAX_STAFF_EDIT_ROWS);
        store
            .record_staff_edit_readback(&readback(&undo, ReadbackOutcome::Applied))
            .unwrap();
        assert_eq!(count_ids(&store.connection).unwrap(), MAX_STAFF_EDIT_ROWS);
    }
    // Deliberately fictional trusted-adapter fixtures. They establish no actual
    // live peer, membership, native sample, enabled setter or runtime outcome.
    fn fixture() -> (Store, StaffContext) {
        let mut store = Store::memory().unwrap();
        let mut snapshot = crate::demo_snapshot();
        snapshot.source = Source::Live;
        snapshot.finances = None;
        store.replace(snapshot).unwrap();
        let p = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: p.scope,
                revision: p.revision,
                editor_enabled: true,
                hidden_information: true,
            })
            .unwrap();
        let context = StaffContext {
            host_instance: "fictional-staff-host".into(),
            session_id: "a".repeat(32),
            context_fingerprint: "b".repeat(64),
            capture_revision: store.roster_revision(),
            workspace_scope: store.workspace_policy().scope,
            manager_uid: 1,
            team_uid: 2,
            club_uid: 3,
        };
        (store, context)
    }
    fn pair(ca: u16, pa: u16) -> StaffAbilityPair {
        StaffAbilityPair {
            current_ability: ca,
            potential_ability: pa,
        }
    }
    fn plan(
        store: &Store,
        context: &StaffContext,
        field: StaffAbilityField,
        before: StaffAbilityPair,
        after: StaffAbilityPair,
        guard: char,
    ) -> VerifiedStaffPlan {
        VerifiedStaffPlan::from_adapter(
            StaffAdapterPlan {
                request: StaffEditRequest {
                    context: context.clone(),
                    person_uid: StaffPersonUid::try_from(9_000_001).unwrap(),
                    person_name: "Fictional observed staff".into(),
                    field: field.into(),
                    expected_before: before.value(field),
                    requested_after: after.value(field),
                },
                policy: store.workspace_policy(),
                guard: guard.to_string().repeat(64),
                before_pair: before,
                after_pair: after,
                native_endpoints: None,
            },
            |_| Ok(()),
        )
        .unwrap()
    }
    fn id(c: char) -> OperationId {
        OperationId::parse(&c.to_string().repeat(32)).unwrap()
    }
    fn entry(admission: StaffAdmission) -> StaffJournalEntry {
        match admission {
            StaffAdmission::Fresh(p) => p.entry().clone(),
            _ => panic!("expected newly committed intent"),
        }
    }
    fn readback(entry: &StaffJournalEntry, outcome: ReadbackOutcome) -> VerifiedStaffReadback {
        let r = StaffReadback {
            operation_id: entry.operation_id.clone(),
            context: entry.request.context.clone(),
            person_uid: entry.request.person_uid,
            person_name: entry.request.person_name.clone(),
            field: entry.request.field,
            guard: entry.guard.clone(),
            before: Some(entry.request.expected_before),
            after: Some(entry.request.requested_after),
            native_before: Some(entry.plan().native_before().unwrap()),
            native_after: Some(entry.plan().native_after().unwrap()),
            codec: entry.plan().codec(),
            write_kind: entry.plan().write_kind(),
            before_pair: Some(entry.before_pair),
            after_pair: Some(entry.after_pair),
            independent_readback: true,
            undo_scope: entry.request.field.undo_scope(),
            outcome,
        };
        VerifiedStaffReadback::from_adapter(r, &entry.request.context, |_| Ok(())).unwrap()
    }
    fn reputation_plan(
        store: &Store,
        context: &StaffContext,
        field: StaffScalarField,
        before: u16,
        after: u16,
        guard: char,
    ) -> VerifiedStaffPlan {
        assert!(field.ability_field().is_none());
        VerifiedStaffPlan::from_adapter(
            StaffAdapterPlan {
                request: StaffEditRequest {
                    context: context.clone(),
                    person_uid: StaffPersonUid::try_from(9_000_001).unwrap(),
                    person_name: "Fictional observed staff".into(),
                    field,
                    expected_before: before,
                    requested_after: after,
                },
                policy: store.workspace_policy(),
                guard: guard.to_string().repeat(64),
                before_pair: pair(100, 150),
                after_pair: pair(100, 150),
                native_endpoints: None,
            },
            |_| Ok(()),
        )
        .unwrap()
    }
    fn attribute_plan(
        store: &Store,
        context: &StaffContext,
        field: StaffScalarField,
        before: u16,
        after: u16,
        guard: char,
    ) -> VerifiedStaffPlan {
        assert_eq!(
            field.unit(),
            crate::staff_fields::StaffScalarUnit::Attribute
        );
        VerifiedStaffPlan::from_adapter(
            StaffAdapterPlan {
                request: StaffEditRequest {
                    context: context.clone(),
                    person_uid: StaffPersonUid::try_from(9_000_001).unwrap(),
                    person_name: "Fictional observed staff".into(),
                    field,
                    expected_before: before,
                    requested_after: after,
                },
                policy: store.workspace_policy(),
                guard: guard.to_string().repeat(64),
                before_pair: pair(100, 150),
                after_pair: pair(100, 150),
                native_endpoints: None,
            },
            |_| Ok(()),
        )
        .unwrap()
    }
    fn recapture(store: &mut Store, context: &StaffContext) -> StaffContext {
        let mut next = store.snapshot().clone();
        next.captured_at = "2026-11-08T12:34:56Z".into();
        let continuation = VerifiedCaptureContinuation::from_adapter(
            CaptureContinuation {
                previous_revision: store.roster_revision(),
                next_captured_at: next.captured_at.clone(),
                session_id: context.session_id.clone(),
                context_id: context.context_fingerprint.clone(),
            },
            |_| Ok(()),
        )
        .unwrap();
        store.replace_continued(next, &continuation).unwrap();
        let mut context = context.clone();
        context.capture_revision = store.roster_revision();
        context
    }
    #[test]
    fn positive_pair_and_fixed_selected_only_plan_validate_before_adapter_callback() {
        let (store, context) = fixture();
        for p in [pair(0, 150), pair(151, 150), pair(100, 201)] {
            assert!(p.validate().is_err());
        }
        let good = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let mut coupled = good.plan().clone();
        coupled.after_pair.potential_ability = 160;
        let mut called = false;
        assert!(VerifiedStaffPlan::from_adapter(coupled, |_| {
            called = true;
            Ok(())
        })
        .is_err());
        assert!(!called);
        let raw = json!({"context":context,"personUid":9_000_001,"personName":"Fictional","field":"currentAbility","expectedBefore":100,"requestedAfter":110,"nativePointer":123});
        assert!(serde_json::from_value::<StaffEditRequest>(raw).is_err());
    }
    #[test]
    fn pending_is_durable_before_dispatch_dirty_once_and_independent_of_player_roster() {
        let (mut store, context) = fixture();
        assert!(!store.snapshot().players.iter().any(|p| p.id == 9_000_001));
        let plan = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &plan).unwrap());
        assert_eq!(pending.state, EditState::Pending);
        assert_eq!(store.staff_edit(&id('1')).unwrap(), Some(pending.clone()));
        assert_eq!(
            store.observation_status().state,
            ObservationState::RefreshRequired
        );
        let persisted: String = store
            .connection
            .query_row(
                "SELECT state FROM observation_status WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(persisted, "refreshRequired");
        assert!(matches!(
            store.prepare_staff_edit_once(id('1'), &plan).unwrap(),
            StaffAdmission::Existing(_)
        ));
        assert_eq!(store.staff_edits(100).unwrap().len(), 1);
        let confirmed = store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        assert_eq!(confirmed.state, EditState::Confirmed);
        assert!(store.require_current_observation().is_err());
    }
    #[test]
    fn absent_status_seals_delayed_start_and_policy_off_denies_new_intent() {
        let (mut store, context) = fixture();
        let plan = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        assert!(store.lookup_staff_edit_or_seal(&id('1')).unwrap().is_none());
        assert!(store.prepare_staff_edit_once(id('1'), &plan).is_err());
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        assert!(store.prepare_staff_edit_once(id('2'), &plan).is_err());
        assert!(store.staff_edits(10).unwrap().is_empty());
    }
    #[test]
    fn restart_retains_unknown_and_no_replayed_pending_is_recreated() {
        let (mut store, context) = fixture();
        let plan = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        entry(store.prepare_staff_edit_once(id('1'), &plan).unwrap());
        assert_eq!(store.initialize_staff_edit_journal().unwrap(), 1);
        assert_eq!(store.initialize_staff_edit_journal().unwrap(), 0);
        let row = store.staff_edit(&id('1')).unwrap().unwrap();
        assert_eq!(row.state, EditState::Indeterminate);
        assert_eq!(row.indeterminate_reason, Some(IndeterminateReason::Restart));
        assert_eq!(store.staff_edits(10).unwrap().len(), 1);
        assert!(store.require_current_observation().is_err());
        assert!(store.lookup_staff_edit_or_seal(&id('1')).unwrap().is_some());
    }
    #[test]
    fn undo_is_person_wide_lifo_and_allowed_off_with_new_guard_and_exact_pair() {
        let (mut store, context) = fixture();
        let ca = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let first = entry(store.prepare_staff_edit_once(id('1'), &ca).unwrap());
        store
            .record_staff_edit_readback(&readback(&first, ReadbackOutcome::Applied))
            .unwrap();
        let context = recapture(&mut store, &context);
        let pa = plan(
            &store,
            &context,
            StaffAbilityField::PotentialAbility,
            pair(110, 150),
            pair(110, 160),
            'd',
        );
        let second = entry(store.prepare_staff_edit_once(id('2'), &pa).unwrap());
        store
            .record_staff_edit_readback(&readback(&second, ReadbackOutcome::Applied))
            .unwrap();
        let mut next = store.snapshot().clone();
        next.captured_at = "2026-11-08T12:35:00Z".into();
        let proof = VerifiedCaptureContinuation::from_adapter(
            CaptureContinuation {
                previous_revision: store.roster_revision(),
                next_captured_at: next.captured_at.clone(),
                session_id: context.session_id.clone(),
                context_id: context.context_fingerprint.clone(),
            },
            |_| Ok(()),
        )
        .unwrap();
        store.replace_continued(next, &proof).unwrap();
        let mut current = context.clone();
        current.capture_revision = store.roster_revision();
        assert!(store.staff_undo_candidate(&id('1'), &current).is_err());
        let p = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: p.scope,
                revision: p.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        assert!(store.staff_undo_candidate(&id('2'), &current).is_ok());
        let conflict = plan(
            &store,
            &current,
            StaffAbilityField::PotentialAbility,
            pair(111, 160),
            pair(111, 150),
            'f',
        );
        let wrong = VerifiedStaffUndo::from_adapter(id('2'), &conflict, |_| Ok(())).unwrap();
        assert!(store
            .prepare_staff_undo_once(id('4'), &id('2'), &conflict, &wrong)
            .is_err());
        assert!(store.require_current_observation().is_ok());
        let inverse = plan(
            &store,
            &current,
            StaffAbilityField::PotentialAbility,
            pair(110, 160),
            pair(110, 150),
            'e',
        );
        assert_ne!(inverse.plan().guard, second.guard);
        let authority = VerifiedStaffUndo::from_adapter(id('2'), &inverse, |_| Ok(())).unwrap();
        let undo = entry(
            store
                .prepare_staff_undo_once(id('3'), &id('2'), &inverse, &authority)
                .unwrap(),
        );
        assert_eq!(
            store
                .record_staff_edit_readback(&readback(&undo, ReadbackOutcome::Applied))
                .unwrap()
                .state,
            EditState::Confirmed
        );
        assert_eq!(
            store.staff_edit(&id('2')).unwrap().unwrap().state,
            EditState::Undone
        );
        let hidden = store.project_staff_edit(&undo).unwrap();
        for key in ["guard", "beforePair", "afterPair", "readback", "policy"] {
            assert!(hidden.get(key).is_none());
        }
        assert!(hidden["request"].get("expectedBefore").is_none());
        assert!(hidden["request"].get("requestedAfter").is_none());
        assert_eq!(hidden["redacted"], true);
    }
    #[test]
    fn native_unknown_cannot_be_relabelled_by_matching_values_or_later_connection_error() {
        let (mut store, context) = fixture();
        let p = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        let unknown = store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Unknown))
            .unwrap();
        assert_eq!(unknown.state, EditState::Indeterminate);
        assert_eq!(
            unknown.indeterminate_reason,
            Some(IndeterminateReason::UnknownNativeOutcome)
        );
        assert!(store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .is_err());
        assert_eq!(
            store
                .mark_staff_edit_indeterminate(&id('1'), IndeterminateReason::Disconnected)
                .unwrap(),
            unknown
        );
    }
    #[test]
    fn host_rotation_companion_conflict_and_guard_substitution_do_not_confirm() {
        let (mut store, context) = fixture();
        let p = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        let mut receipt = readback(&pending, ReadbackOutcome::Applied).0;
        let mut other = context.clone();
        other.host_instance = "replacement-host".into();
        assert!(VerifiedStaffReadback::from_adapter(receipt.clone(), &other, |_| Ok(())).is_err());
        receipt.guard = "d".repeat(64);
        let mismatched =
            VerifiedStaffReadback::from_adapter(receipt, &context, |_| Ok(())).unwrap();
        assert_eq!(
            store.record_staff_edit_readback(&mismatched).unwrap().state,
            EditState::Indeterminate
        );
    }
    #[test]
    fn sql_body_identity_binding_and_row_caps_are_checked_without_restoring_authority() {
        let (mut store, context) = fixture();
        let p = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        store
            .connection
            .execute(
                "UPDATE staff_edit_journal SET target_key='different-person' WHERE operation_id=?",
                [id('1').as_str()],
            )
            .unwrap();
        assert!(store.staff_edit(&id('1')).is_err());
        let (mut store, _) = fixture();
        store.connection.execute("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<10000) INSERT INTO staff_edit_seals(operation_id) SELECT printf('%032x',x) FROM n",[]).unwrap();
        assert!(store.lookup_staff_edit_or_seal(&id('f')).is_err());
        assert_eq!(count_ids(&store.connection).unwrap(), MAX_STAFF_EDIT_ROWS);
    }
    #[test]
    fn hidden_on_never_discloses_another_workspace_and_status_ids_survive() {
        let (mut store, context) = fixture();
        let p = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        assert_eq!(
            store.observation_status().state,
            ObservationState::RefreshRequired
        );
        assert!(store
            .project_staff_edit(&pending)
            .unwrap()
            .get("beforePair")
            .is_some());
        let mut replacement = store.snapshot().clone();
        replacement.career_id = Some("different-fictional-career".into());
        replacement.captured_at = "2026-11-08T13:00:00Z".into();
        store.replace(replacement).unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: true,
            })
            .unwrap();
        assert!(store.hidden_information_enabled());
        let projected = store.project_staff_edit(&pending).unwrap();
        assert_eq!(projected["redacted"], true);
        assert_eq!(projected["operationId"], id('1').as_str());
        assert_eq!(projected["state"], "pending");
        for key in ["guard", "beforePair", "afterPair", "readback", "policy"] {
            assert!(projected.get(key).is_none());
        }
        for key in ["expectedBefore", "requestedAfter"] {
            assert!(projected["request"].get(key).is_none());
        }
        assert!(store.lookup_staff_edit_or_seal(&id('1')).unwrap().is_some());
    }
    #[test]
    fn private_projection_requires_exact_known_lineage_and_unavailable_stays_redacted() {
        let (mut store, context) = fixture();
        let p = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        let confirmed = store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        recapture(&mut store, &context);
        assert!(store
            .project_staff_edit(&confirmed)
            .unwrap()
            .get("beforePair")
            .is_some());
        store.capture_lineage.as_mut().unwrap().session_id = "c".repeat(32);
        assert_eq!(
            store.project_staff_edit(&confirmed).unwrap()["redacted"],
            true
        );
        store.capture_lineage.as_mut().unwrap().session_id = context.session_id.clone();
        store.capture_lineage.as_mut().unwrap().context_id = "d".repeat(64);
        assert_eq!(
            store.project_staff_edit(&confirmed).unwrap()["redacted"],
            true
        );
        store.capture_lineage.as_mut().unwrap().context_id = context.context_fingerprint.clone();
        assert!(store
            .project_staff_edit(&confirmed)
            .unwrap()
            .get("beforePair")
            .is_some());
        store.mark_observation_unavailable().unwrap();
        assert!(store.hidden_information_enabled());
        let projected = store.project_staff_edit(&confirmed).unwrap();
        assert_eq!(projected["redacted"], true);
        assert_eq!(projected["operationId"], id('1').as_str());
        assert!(store.staff_edit(&id('1')).unwrap().is_some());
    }
    #[test]
    fn reputation_scalar_has_independent_endpoints_and_unchanged_actual_ability_anchors() {
        for field in [
            StaffScalarField::CurrentReputation,
            StaffScalarField::HomeReputation,
            StaffScalarField::WorldReputation,
        ] {
            let (mut store, context) = fixture();
            let p = reputation_plan(&store, &context, field, 5_000, 5_100, 'c');
            assert_eq!(p.plan().before_pair, p.plan().after_pair);
            assert_eq!(p.plan().request.expected_before, 5_000);
            for invalid in 0..3 {
                let mut bad = p.plan().clone();
                match invalid {
                    0 => bad.request.requested_after = 10_001,
                    1 => bad.request.expected_before = 0,
                    _ => bad.after_pair.current_ability = 101,
                }
                let mut called = false;
                assert!(VerifiedStaffPlan::from_adapter(bad, |_| {
                    called = true;
                    Ok(())
                })
                .is_err());
                assert!(!called);
            }
            let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
            let mut wrong = readback(&pending, ReadbackOutcome::Applied).0;
            wrong.undo_scope = StaffUndoScope::StaffAbilityFieldsOnly;
            assert!(VerifiedStaffReadback::from_adapter(wrong, &context, |_| Ok(())).is_err());
            let mut wrong = readback(&pending, ReadbackOutcome::Applied).0;
            wrong.after_pair = Some(pair(101, 150));
            assert!(VerifiedStaffReadback::from_adapter(wrong, &context, |_| Ok(())).is_err());
            let confirmed = store
                .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
                .unwrap();
            assert_eq!(confirmed.state, EditState::Confirmed);
            assert_eq!(
                confirmed.readback.as_ref().unwrap().native_after,
                Some(5_100)
            );
            assert_eq!(confirmed.before_pair, pair(100, 150));
            assert_eq!(confirmed.after_pair, pair(100, 150));
            let projected = store.project_staff_edit(&confirmed).unwrap();
            assert_eq!(projected["unit"], "rawReputation");
            assert_eq!(projected["undoScope"], "staffReputationFieldsOnly");
        }
    }
    #[test]
    fn reputation_confirmation_and_undo_bind_the_exact_scalar_not_only_identical_ca_pairs() {
        let (mut store, context) = fixture();
        let p = reputation_plan(
            &store,
            &context,
            StaffScalarField::CurrentReputation,
            5_000,
            5_100,
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        let mut wrong = readback(&pending, ReadbackOutcome::Applied).0;
        wrong.after = Some(5_101);
        wrong.native_after = Some(5_101);
        let wrong = VerifiedStaffReadback::from_adapter(wrong, &context, |_| Ok(())).unwrap();
        assert_eq!(
            store.record_staff_edit_readback(&wrong).unwrap().state,
            EditState::Indeterminate
        );
        assert_eq!(
            store
                .staff_edit(&id('1'))
                .unwrap()
                .unwrap()
                .indeterminate_reason,
            Some(IndeterminateReason::UnexpectedReadback)
        );
        // A separate correctly confirmed row supplies the actual inverse case.
        let (mut store, context) = fixture();
        let p = reputation_plan(
            &store,
            &context,
            StaffScalarField::CurrentReputation,
            5_000,
            5_100,
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &context);
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        let wrong = reputation_plan(
            &store,
            &current,
            StaffScalarField::CurrentReputation,
            5_100,
            5_001,
            'd',
        );
        let authority = VerifiedStaffUndo::from_adapter(id('1'), &wrong, |_| Ok(())).unwrap();
        assert!(store
            .prepare_staff_undo_once(id('2'), &id('1'), &wrong, &authority)
            .is_err());
        let inverse = reputation_plan(
            &store,
            &current,
            StaffScalarField::CurrentReputation,
            5_100,
            5_000,
            'e',
        );
        let authority = VerifiedStaffUndo::from_adapter(id('1'), &inverse, |_| Ok(())).unwrap();
        let undo = entry(
            store
                .prepare_staff_undo_once(id('3'), &id('1'), &inverse, &authority)
                .unwrap(),
        );
        let completed = store
            .record_staff_edit_readback(&readback(&undo, ReadbackOutcome::Applied))
            .unwrap();
        assert_eq!(completed.state, EditState::Confirmed);
        assert_eq!(
            store.staff_edit(&id('1')).unwrap().unwrap().state,
            EditState::Undone
        );
        let hidden = store.project_staff_edit(&completed).unwrap();
        assert_eq!(hidden["unit"], "rawReputation");
        assert_eq!(hidden["redacted"], true);
        assert!(hidden["request"].get("requestedAfter").is_none());
        assert!(hidden.get("beforePair").is_none());
    }
    #[test]
    fn ability_and_reputation_share_person_lifo_seals_and_unknown_barriers() {
        let (mut store, context) = fixture();
        let ca = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let ability = entry(store.prepare_staff_edit_once(id('1'), &ca).unwrap());
        store
            .record_staff_edit_readback(&readback(&ability, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &context);
        let mut rep = reputation_plan(
            &store,
            &current,
            StaffScalarField::HomeReputation,
            6_000,
            6_100,
            'd',
        )
        .plan()
        .clone();
        rep.before_pair = pair(110, 150);
        rep.after_pair = pair(110, 150);
        let rep = VerifiedStaffPlan::from_adapter(rep, |_| Ok(())).unwrap();
        assert!(store.lookup_staff_edit_or_seal(&id('2')).unwrap().is_none());
        assert!(store.prepare_staff_edit_once(id('2'), &rep).is_err());
        let reputation = entry(store.prepare_staff_edit_once(id('3'), &rep).unwrap());
        assert!(store.staff_undo_candidate(&id('1'), &current).is_err());
        store
            .record_staff_edit_readback(&readback(&reputation, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &current);
        assert!(store.require_current_observation().is_ok());
        assert!(store.staff_undo_candidate(&id('1'), &current).is_err());
        assert!(store.staff_undo_candidate(&id('3'), &current).is_ok());
        let mut next = reputation_plan(
            &store,
            &current,
            StaffScalarField::WorldReputation,
            7_000,
            7_100,
            'e',
        )
        .plan()
        .clone();
        next.before_pair = pair(110, 150);
        next.after_pair = pair(110, 150);
        let next = VerifiedStaffPlan::from_adapter(next, |_| Ok(())).unwrap();
        let pending = entry(store.prepare_staff_edit_once(id('4'), &next).unwrap());
        store
            .mark_staff_edit_indeterminate(&id('4'), IndeterminateReason::UnknownNativeOutcome)
            .unwrap();
        assert!(store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .is_err());
    }
    #[test]
    fn historical_ability_json_remains_readable_and_scalar_units_cannot_be_supplied() {
        let (store, context) = fixture();
        let p = plan(
            &store,
            &context,
            StaffAbilityField::CurrentAbility,
            pair(100, 150),
            pair(110, 150),
            'c',
        );
        let old = serde_json::to_value(&p.plan().request).unwrap();
        assert_eq!(old["field"], "currentAbility");
        assert!(old.get("unit").is_none());
        let decoded: StaffEditRequest = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(decoded.field, StaffScalarField::CurrentAbility);
        let mut forged = old;
        forged["unit"] = json!("rawReputation");
        assert!(serde_json::from_value::<StaffEditRequest>(forged).is_err());
        let entry = StaffJournalEntry {
            operation_id: id('1'),
            request: decoded,
            policy: p.plan().policy.clone(),
            guard: p.plan().guard.clone(),
            before_pair: p.plan().before_pair,
            after_pair: p.plan().after_pair,
            native_endpoints: None,
            direction: EditDirection::Apply,
            undo_of: None,
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
        };
        let encoded = serde_json::to_value(&entry).unwrap();
        assert!(encoded.get("unit").is_none());
        let decoded: StaffJournalEntry = serde_json::from_value(encoded).unwrap();
        assert!(decoded.validate().is_ok());
        assert_eq!(
            store.project_staff_edit(&decoded).unwrap()["unit"],
            "ability"
        );
    }
    #[test]
    fn attributes_bind_actual_raw_endpoints_to_exact_visible_values_without_rounding() {
        for field in [
            StaffScalarField::CoachingAttacking,
            StaffScalarField::CoachingDefending,
            StaffScalarField::CoachingFitness,
            StaffScalarField::JudgingPlayerAbility,
            StaffScalarField::JudgingPlayerPotential,
            StaffScalarField::AnalysingData,
            StaffScalarField::CoachingGoalkeeping,
            StaffScalarField::JudgingStaffAbility,
            StaffScalarField::Motivating,
            StaffScalarField::PeopleManagement,
            StaffScalarField::CoachingPossession,
            StaffScalarField::CoachingSetPieces,
            StaffScalarField::CoachingTactical,
            StaffScalarField::CoachingTechnical,
            StaffScalarField::Determination,
        ] {
            let (mut store, context) = fixture();
            let p = attribute_plan(&store, &context, field, 17, 18, 'c');
            let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
            for bad_raw in [17, 87, 100] {
                let mut bad = readback(&pending, ReadbackOutcome::Applied).0;
                bad.native_before = Some(bad_raw);
                assert!(VerifiedStaffReadback::from_adapter(bad, &context, |_| Ok(())).is_err());
            }
            let mut bad = readback(&pending, ReadbackOutcome::Applied).0;
            bad.undo_scope = StaffUndoScope::StaffReputationFieldsOnly;
            assert!(VerifiedStaffReadback::from_adapter(bad, &context, |_| Ok(())).is_err());
            let mut bad = readback(&pending, ReadbackOutcome::Applied).0;
            bad.after_pair = Some(pair(101, 150));
            assert!(VerifiedStaffReadback::from_adapter(bad, &context, |_| Ok(())).is_err());
            let confirmed = store
                .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
                .unwrap();
            let actual = confirmed.readback.as_ref().unwrap();
            assert_eq!(actual.before, Some(17));
            assert_eq!(actual.after, Some(18));
            assert_eq!(actual.native_before, Some(85));
            assert_eq!(actual.native_after, Some(90));
            assert_eq!(confirmed.before_pair, pair(100, 150));
            assert_eq!(confirmed.after_pair, pair(100, 150));
            let view = store.project_staff_edit(&confirmed).unwrap();
            assert_eq!(view["unit"], "attribute");
            assert_eq!(view["undoScope"], "staffAttributeFieldsOnly");
            let encoded = serde_json::to_value(&confirmed).unwrap();
            assert_eq!(encoded["request"]["field"], field.key());
            assert_eq!(encoded["readback"]["nativeBefore"], 85);
            assert_eq!(encoded["readback"]["nativeAfter"], 90);
            let decoded: StaffJournalEntry = serde_json::from_value(encoded).unwrap();
            assert!(decoded.validate().is_ok());
            assert_eq!(decoded.request.field, field);
        }
    }
    #[test]
    fn attribute_undo_restores_the_original_raw_cell_when_private_editor_is_off() {
        let (mut store, context) = fixture();
        let p = attribute_plan(
            &store,
            &context,
            StaffScalarField::JudgingPlayerAbility,
            17,
            18,
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &context);
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        let wrong = attribute_plan(
            &store,
            &current,
            StaffScalarField::JudgingPlayerAbility,
            18,
            16,
            'd',
        );
        let wrong_authority = VerifiedStaffUndo::from_adapter(id('1'), &wrong, |_| Ok(())).unwrap();
        assert!(store
            .prepare_staff_undo_once(id('2'), &id('1'), &wrong, &wrong_authority)
            .is_err());
        let inverse = attribute_plan(
            &store,
            &current,
            StaffScalarField::JudgingPlayerAbility,
            18,
            17,
            'e',
        );
        let authority = VerifiedStaffUndo::from_adapter(id('1'), &inverse, |_| Ok(())).unwrap();
        let undo = entry(
            store
                .prepare_staff_undo_once(id('3'), &id('1'), &inverse, &authority)
                .unwrap(),
        );
        let confirmed = store
            .record_staff_edit_readback(&readback(&undo, ReadbackOutcome::Applied))
            .unwrap();
        let actual = confirmed.readback.as_ref().unwrap();
        assert_eq!(actual.native_before, Some(90));
        assert_eq!(actual.native_after, Some(85));
        assert_eq!(
            store.staff_edit(&id('1')).unwrap().unwrap().state,
            EditState::Undone
        );
        let view = store.project_staff_edit(&confirmed).unwrap();
        assert_eq!(view["unit"], "attribute");
        assert_eq!(view["redacted"], true);
        assert!(view.get("readback").is_none());
        assert!(view["request"].get("expectedBefore").is_none());
    }
    #[test]
    fn historical_reputation_json_keeps_identity_units_after_attribute_codec_addition() {
        let (mut store, context) = fixture();
        let p = reputation_plan(
            &store,
            &context,
            StaffScalarField::WorldReputation,
            5_000,
            5_100,
            'c',
        );
        let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
        let confirmed = store
            .record_staff_edit_readback(&readback(&pending, ReadbackOutcome::Applied))
            .unwrap();
        let legacy = serde_json::to_value(&confirmed).unwrap();
        assert!(legacy.get("unit").is_none());
        assert_eq!(legacy["readback"]["nativeBefore"], 5_000);
        assert_eq!(legacy["readback"]["nativeAfter"], 5_100);
        let decoded: StaffJournalEntry = serde_json::from_value(legacy).unwrap();
        assert!(decoded.validate().is_ok());
        assert_eq!(
            store.project_staff_edit(&decoded).unwrap()["unit"],
            "rawReputation"
        );
        let mut forged = serde_json::to_value(&p.plan().request).unwrap();
        forged["expectedNative"] = json!(5_000);
        assert!(serde_json::from_value::<StaffEditRequest>(forged).is_err());
    }
    #[test]
    fn expanded_attribute_identity_or_guard_drift_never_confirms_a_journal_intent() {
        for field in [
            StaffScalarField::AnalysingData,
            StaffScalarField::CoachingGoalkeeping,
            StaffScalarField::JudgingStaffAbility,
            StaffScalarField::Motivating,
            StaffScalarField::PeopleManagement,
            StaffScalarField::CoachingPossession,
            StaffScalarField::CoachingSetPieces,
            StaffScalarField::CoachingTactical,
            StaffScalarField::CoachingTechnical,
            StaffScalarField::Determination,
        ] {
            for drift in 0..3 {
                let (mut store, context) = fixture();
                let p = attribute_plan(&store, &context, field, 17, 18, 'c');
                let pending = entry(store.prepare_staff_edit_once(id('1'), &p).unwrap());
                let mut wrong = readback(&pending, ReadbackOutcome::Applied).0;
                match drift {
                    0 => wrong.guard = "d".repeat(64),
                    1 => wrong.person_uid = StaffPersonUid::try_from(9_000_002).unwrap(),
                    _ => {
                        wrong.field = if field == StaffScalarField::Determination {
                            StaffScalarField::AnalysingData
                        } else {
                            StaffScalarField::Determination
                        }
                    }
                }
                let wrong =
                    VerifiedStaffReadback::from_adapter(wrong, &context, |_| Ok(())).unwrap();
                let actual = store.record_staff_edit_readback(&wrong).unwrap();
                assert_eq!(actual.state, EditState::Indeterminate);
                assert_eq!(
                    actual.indeterminate_reason,
                    Some(IndeterminateReason::IdentityConflict)
                );
                assert!(store.require_current_observation().is_err());
                assert!(store.staff_undo_candidate(&id('1'), &context).is_err());
                assert_eq!(
                    store.staff_edit(&id('1')).unwrap().unwrap().request.field,
                    field
                );
            }
        }
    }
    #[test]
    fn new_attributes_share_person_lifo_and_exact_raw_inverse_with_private_policy_off() {
        let (mut store, context) = fixture();
        let first = attribute_plan(
            &store,
            &context,
            StaffScalarField::AnalysingData,
            17,
            18,
            'c',
        );
        let first = entry(store.prepare_staff_edit_once(id('1'), &first).unwrap());
        store
            .record_staff_edit_readback(&readback(&first, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &context);
        let second = attribute_plan(
            &store,
            &current,
            StaffScalarField::Determination,
            12,
            13,
            'd',
        );
        let second = entry(store.prepare_staff_edit_once(id('2'), &second).unwrap());
        store
            .record_staff_edit_readback(&readback(&second, ReadbackOutcome::Applied))
            .unwrap();
        let current = recapture(&mut store, &current);
        assert!(store.staff_undo_candidate(&id('1'), &current).is_err());
        assert!(store.staff_undo_candidate(&id('2'), &current).is_ok());
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        let inverse = attribute_plan(
            &store,
            &current,
            StaffScalarField::Determination,
            13,
            12,
            'e',
        );
        let authority = VerifiedStaffUndo::from_adapter(id('2'), &inverse, |_| Ok(())).unwrap();
        let undo = entry(
            store
                .prepare_staff_undo_once(id('3'), &id('2'), &inverse, &authority)
                .unwrap(),
        );
        let confirmed = store
            .record_staff_edit_readback(&readback(&undo, ReadbackOutcome::Applied))
            .unwrap();
        let actual = confirmed.readback.as_ref().unwrap();
        assert_eq!(
            (actual.native_before, actual.native_after),
            (Some(65), Some(60))
        );
        assert_eq!(confirmed.before_pair, pair(100, 150));
        assert_eq!(confirmed.after_pair, pair(100, 150));
        assert_eq!(
            store.staff_edit(&id('1')).unwrap().unwrap().state,
            EditState::Confirmed
        );
        assert_eq!(
            store.staff_edit(&id('2')).unwrap().unwrap().state,
            EditState::Undone
        );
        let public = store.project_staff_edit(&confirmed).unwrap();
        assert_eq!(public["redacted"], true);
        assert_eq!(public["request"]["field"], "determination");
        assert_eq!(public["unit"], "attribute");
        assert_eq!(public["undoScope"], "staffAttributeFieldsOnly");
        assert!(public["request"].get("expectedBefore").is_none());
        assert!(public.get("readback").is_none());
    }
}
