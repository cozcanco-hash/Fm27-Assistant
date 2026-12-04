//! Closed standalone-NPC Staff CA/PA/raw-reputation/scaled-attribute adapter. Separate from Player
//! gameEdit and grants no authority from a caller-supplied index or subtype.
//! The host persists its intent first; this process also seals operation IDs.
use super::*;
use serde::{Deserialize, Serialize};
use std::sync::{atomic::AtomicBool, Mutex, OnceLock};

#[path = "staff_inverse.rs"]
mod inverse;
#[path = "staff_model.rs"]
mod model;

const MAX_IDS: usize = 256;
const UNKNOWN_RESTART: &str = "The staff operation is unresolved and will never be replayed. Fully quit and restart FM27 before any further capture or edit; Load Game or restarting only the helper cannot clear this state.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Field {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeCellWidth {
    Byte,
    Halfword,
}
impl NativeCellWidth {
    fn bytes(self) -> usize {
        match self {
            Self::Byte => 1,
            Self::Halfword => 2,
        }
    }
}
#[derive(Clone, Copy)]
struct ScalarSpec {
    offset: usize,
    data_id: u32,
    unit: Unit,
    undo_scope: UndoScope,
}
impl Field {
    pub(super) const ATTRIBUTE_FIELDS: [Self; 15] = [
        Self::CoachingAttacking,
        Self::CoachingDefending,
        Self::CoachingFitness,
        Self::JudgingPlayerAbility,
        Self::JudgingPlayerPotential,
        Self::AnalysingData,
        Self::CoachingGoalkeeping,
        Self::JudgingStaffAbility,
        Self::Motivating,
        Self::PeopleManagement,
        Self::CoachingPossession,
        Self::CoachingSetPieces,
        Self::CoachingTactical,
        Self::CoachingTechnical,
        Self::Determination,
    ];
    /// One finite compiled registry binds field, cell, normal DataID and unit.
    /// No request can supply any of these coordinates independently.
    fn spec(self) -> ScalarSpec {
        match self {
            Self::CurrentAbility => ScalarSpec {
                offset: 0xda,
                data_id: 0x4e637261,
                unit: Unit::Ability,
                undo_scope: UndoScope::Ability,
            },
            Self::PotentialAbility => ScalarSpec {
                offset: 0xdc,
                data_id: 0x4e707461,
                unit: Unit::Ability,
                undo_scope: UndoScope::Ability,
            },
            Self::CurrentReputation => ScalarSpec {
                offset: 0xd6,
                data_id: 0x4e637272,
                unit: Unit::RawReputation,
                undo_scope: UndoScope::Reputation,
            },
            Self::HomeReputation => ScalarSpec {
                offset: 0xd4,
                data_id: 0x4e686d72,
                unit: Unit::RawReputation,
                undo_scope: UndoScope::Reputation,
            },
            Self::WorldReputation => ScalarSpec {
                offset: 0xd8,
                data_id: 0x4e777272,
                unit: Unit::RawReputation,
                undo_scope: UndoScope::Reputation,
            },
            Self::CoachingAttacking => ScalarSpec {
                offset: 0x32,
                data_id: 0x4e636861,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingDefending => ScalarSpec {
                offset: 0x33,
                data_id: 0x4e636864,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingFitness => ScalarSpec {
                offset: 0x34,
                data_id: 0x4e636866,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::JudgingPlayerAbility => ScalarSpec {
                offset: 0x2c,
                data_id: 0x4e706a61,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::JudgingPlayerPotential => ScalarSpec {
                offset: 0x2d,
                data_id: 0x4e706a70,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::AnalysingData => ScalarSpec {
                offset: 0x3c,
                data_id: 0x4e706a64,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingGoalkeeping => ScalarSpec {
                offset: 0x2b,
                data_id: 0x4e706773,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::JudgingStaffAbility => ScalarSpec {
                offset: 0x42,
                data_id: 0x4e706a73,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::Motivating => ScalarSpec {
                offset: 0x2f,
                data_id: 0x4e706d6f,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::PeopleManagement => ScalarSpec {
                offset: 0x2e,
                data_id: 0x4e706d6d,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingPossession => ScalarSpec {
                offset: 0x35,
                data_id: 0x4e63686d,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingSetPieces => ScalarSpec {
                offset: 0x43,
                data_id: 0x4e637370,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingTactical => ScalarSpec {
                offset: 0x37,
                data_id: 0x4e637461,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::CoachingTechnical => ScalarSpec {
                offset: 0x36,
                data_id: 0x4e637465,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
            Self::Determination => ScalarSpec {
                offset: 0x1d,
                data_id: 0x4e706465,
                unit: Unit::Attribute,
                undo_scope: UndoScope::Attribute,
            },
        }
    }
    pub(super) fn offset(self) -> usize {
        self.spec().offset
    }
    pub(super) fn data_id(self) -> u32 {
        self.spec().data_id
    }
    fn unit(self) -> Unit {
        self.spec().unit
    }
    fn undo_scope(self) -> UndoScope {
        self.spec().undo_scope
    }
    fn is_attribute(self) -> bool {
        self.unit() == Unit::Attribute
    }
    fn cell_width(self) -> NativeCellWidth {
        if self.is_attribute() {
            NativeCellWidth::Byte
        } else {
            NativeCellWidth::Halfword
        }
    }
    fn attribute_selector(self) -> Option<u8> {
        match self {
            Self::CoachingAttacking => Some(3),
            Self::CoachingDefending => Some(4),
            Self::CoachingFitness => Some(5),
            Self::JudgingPlayerAbility => Some(13),
            Self::JudgingPlayerPotential => Some(14),
            Self::AnalysingData => Some(18),
            Self::CoachingGoalkeeping => Some(0),
            Self::JudgingStaffAbility => Some(19),
            Self::Motivating => Some(16),
            Self::PeopleManagement => Some(2),
            Self::CoachingPossession => Some(6),
            Self::CoachingSetPieces => Some(9),
            Self::CoachingTactical => Some(8),
            Self::CoachingTechnical => Some(7),
            Self::Determination => Some(12),
            _ => None,
        }
    }
    fn display(self, native: i16) -> i16 {
        if self.is_attribute() {
            ((native + 2) / 5).clamp(1, 20)
        } else {
            native
        }
    }
    /// Requests and proof endpoints are raw. Only this finite field mapping
    /// may derive the ordinary setter's input; raw75 must be submitted as15.
    fn normal_input(self, native: i16) -> Option<i32> {
        self.accepts(native)
            .then(|| i32::from(self.display(native)))
    }
    pub(super) fn accepts(self, value: i16) -> bool {
        match self.unit() {
            Unit::Ability => (1..=200).contains(&value),
            Unit::RawReputation => (1..=10_000).contains(&value),
            Unit::Attribute => (5..=100).contains(&value) && value % 5 == 0,
        }
    }
    /// Actual positive stored bytes have finer precision than normal 1..20
    /// inputs. This observation codec never widens a normal setter request.
    fn accepts_observed(self, value: i16) -> bool {
        if self.is_attribute() {
            (1..=100).contains(&value)
        } else {
            self.accepts(value)
        }
    }
    fn codec(self) -> Option<EndpointCodec> {
        self.is_attribute()
            .then_some(EndpointCodec::PositiveStoredAttribute)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum EndpointCodec {
    PositiveStoredAttribute,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum WriteKind {
    NormalModelSetter,
    OriginalAttributeByte,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Entry {
    NotEntered,
    Entered,
    Unverified,
}

/// Only the retained Main staff reader constructs this pointer-free source
/// proof. It has no serde constructor; public personUid never becomes an index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObservedTarget {
    pub(super) person_uid: u32,
    pub(super) person_name: String,
    pub(super) person_index: u32,
    pub(super) manager_uid: u32,
    pub(super) manager_index: u32,
    pub(super) team_uid: u32,
    pub(super) team_index: u32,
    pub(super) club_uid: u32,
    pub(super) club_index: u32,
    pub(super) context_fingerprint: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Unit {
    Ability,
    RawReputation,
    Attribute,
}
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Source {
    CurrentTeamStaffAllList,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum UndoScope {
    #[serde(rename = "staffAbilityFieldsOnly")]
    Ability,
    #[serde(rename = "staffReputationFieldsOnly")]
    Reputation,
    #[serde(rename = "staffAttributeFieldsOnly")]
    Attribute,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Inspection {
    person_uid: u32,
    person_name: String,
    field: Field,
    context_fingerprint: String,
    manager_uid: u32,
    team_uid: u32,
    club_uid: u32,
    unit: Unit,
    value: i16,
    native_value: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    codec: Option<EndpointCodec>,
    current_ability: i16,
    potential_ability: i16,
    can_edit: bool,
    guard: String,
    source: Source,
}
impl Inspection {
    fn new(target: &ObservedTarget, field: Field, observed: &model::Observation) -> Self {
        let value = observed.selected(field);
        Self {
            person_uid: target.person_uid,
            person_name: target.person_name.clone(),
            field,
            context_fingerprint: target.context_fingerprint.clone(),
            manager_uid: target.manager_uid,
            team_uid: target.team_uid,
            club_uid: target.club_uid,
            unit: field.unit(),
            value: field.display(value),
            native_value: value,
            codec: field.codec(),
            current_ability: observed.current_ability,
            potential_ability: observed.potential_ability,
            can_edit: true,
            guard: observed.guard.clone(),
            source: Source::CurrentTeamStaffAllList,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Receipt {
    person_uid: u32,
    person_name: String,
    field: Field,
    context_fingerprint: String,
    manager_uid: u32,
    team_uid: u32,
    club_uid: u32,
    unit: Unit,
    source: Source,
    before: i16,
    after: i16,
    native_before: i16,
    native_after: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    codec: Option<EndpointCodec>,
    current_ability_before: i16,
    current_ability_after: i16,
    potential_ability_before: i16,
    potential_ability_after: i16,
    guard: String,
    independent_readback: bool,
    undo_scope: UndoScope,
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Reply {
    Inspected {
        inspection: Inspection,
        root_removed: bool,
    },
    Confirmed {
        operation_id: String,
        receipt: Receipt,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        write_kind: WriteKind,
        store_entry: Entry,
        #[serde(skip_serializing_if = "Option::is_none")]
        undo_of: Option<String>,
    },
    RejectedBeforeWrite {
        operation_id: String,
        reason: String,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        write_kind: WriteKind,
        store_entry: Entry,
        #[serde(skip_serializing_if = "Option::is_none")]
        undo_of: Option<String>,
    },
    Unknown {
        operation_id: String,
        reason: String,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        write_kind: WriteKind,
        store_entry: Entry,
        #[serde(skip_serializing_if = "Option::is_none")]
        undo_of: Option<String>,
    },
    Pending {
        operation_id: String,
        reason: String,
        callback_entry: Entry,
        model_entry: Entry,
        root_removed: bool,
        write_kind: WriteKind,
        store_entry: Entry,
        #[serde(skip_serializing_if = "Option::is_none")]
        undo_of: Option<String>,
    },
    Absent {
        operation_id: String,
        sealed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        undo_of: Option<String>,
    },
}
impl Reply {
    fn with_write_context(mut self, kind: WriteKind, original: Option<&str>) -> Self {
        let confirmed = matches!(self, Self::Confirmed { .. });
        let uncertain = matches!(self, Self::Unknown { .. } | Self::Pending { .. });
        match &mut self {
            Self::Confirmed {
                model_entry,
                write_kind,
                store_entry,
                undo_of,
                ..
            }
            | Self::RejectedBeforeWrite {
                model_entry,
                write_kind,
                store_entry,
                undo_of,
                ..
            }
            | Self::Unknown {
                model_entry,
                write_kind,
                store_entry,
                undo_of,
                ..
            }
            | Self::Pending {
                model_entry,
                write_kind,
                store_entry,
                undo_of,
                ..
            } => {
                *write_kind = kind;
                *undo_of = original.map(str::to_owned);
                if kind == WriteKind::OriginalAttributeByte {
                    // This route never calls the model setter. An unavailable
                    // typed result cannot attest whether its byte store entered.
                    *model_entry = Entry::NotEntered;
                    *store_entry = if confirmed || *store_entry == Entry::Entered {
                        Entry::Entered
                    } else if uncertain {
                        Entry::Unverified
                    } else {
                        Entry::NotEntered
                    };
                }
            }
            _ => {}
        }
        self
    }
    fn with_store_entry(mut self, entry: Entry) -> Self {
        if let Self::Unknown { store_entry, .. } = &mut self {
            *store_entry = entry;
        }
        self
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "phase",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Action {
    Inspect {
        person_uid: u32,
        field: Field,
    },
    Apply {
        person_uid: u32,
        field: Field,
        operation_id: String,
        guard: String,
        expected_native: i16,
        requested_native: i16,
        #[serde(default)]
        codec: Option<EndpointCodec>,
        #[serde(default)]
        undo_of: Option<String>,
    },
    RestoreOriginalAttribute {
        operation_id: String,
        undo_of: String,
        guard: String,
    },
    Status {
        operation_id: String,
        #[serde(default)]
        undo_of: Option<String>,
    },
}
impl Action {
    fn mutation_id(&self) -> Option<&str> {
        match self {
            Self::Apply { operation_id, .. }
            | Self::RestoreOriginalAttribute { operation_id, .. }
            | Self::Status { operation_id, .. } => Some(operation_id),
            _ => None,
        }
    }
    fn undo_of(&self) -> Option<&str> {
        match self {
            Self::Apply { undo_of, .. } | Self::Status { undo_of, .. } => undo_of.as_deref(),
            Self::RestoreOriginalAttribute { undo_of, .. } => Some(undo_of),
            _ => None,
        }
    }
    fn write_kind(&self) -> WriteKind {
        if matches!(self, Self::RestoreOriginalAttribute { .. }) {
            WriteKind::OriginalAttributeByte
        } else {
            WriteKind::NormalModelSetter
        }
    }
}
fn hex(value: &str, width: usize) -> bool {
    value.len() == width
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn parse(request: &Value) -> Result<Action, String> {
    let mut object = request
        .as_object()
        .cloned()
        .ok_or("Invalid staff edit request")?;
    if object
        .remove("method")
        .and_then(|v| v.as_str().map(str::to_owned))
        .as_deref()
        != Some("staffEdit")
    {
        return Err("The fixed staff editor method is required".into());
    }
    object.remove("id");
    object.remove("token");
    let action: Action = serde_json::from_value(Value::Object(object))
        .map_err(|_| "Invalid closed Staff scalar request")?;
    match &action {
        Action::Inspect { person_uid, .. } | Action::Apply { person_uid, .. }
            if *person_uid == 0 || *person_uid > i32::MAX as u32 =>
        {
            return Err("A positive public staff Person UID is required".into())
        }
        Action::Apply {
            operation_id,
            guard,
            expected_native,
            requested_native,
            field,
            codec,
            undo_of,
            ..
        } => {
            if !hex(operation_id, 32)
                || !hex(guard, 64)
                || match codec {
                    None => !field.accepts(*expected_native),
                    Some(EndpointCodec::PositiveStoredAttribute) => {
                        !field.is_attribute() || !field.accepts_observed(*expected_native)
                    }
                }
                || !field.accepts(*requested_native)
                || field.display(*expected_native) == field.display(*requested_native)
                || undo_of
                    .as_ref()
                    .is_some_and(|original| !hex(original, 32) || original == operation_id)
            {
                return Err(
                    "Staff edit requires a fresh guard, field-bound scalar range and a real change"
                        .into(),
                );
            }
        }
        Action::RestoreOriginalAttribute {
            operation_id,
            undo_of,
            guard,
        } if !hex(operation_id, 32)
            || !hex(undo_of, 32)
            || operation_id == undo_of
            || !hex(guard, 64) =>
        {
            return Err(
                "Staff exact inverse requires a fresh operation, original reference and guard"
                    .into(),
            );
        }
        Action::Status {
            operation_id,
            undo_of,
        } if !hex(operation_id, 32)
            || undo_of
                .as_ref()
                .is_some_and(|id| !hex(id, 32) || id == operation_id) =>
        {
            return Err("Invalid once-only staff operation ID".into())
        }
        _ => {}
    }
    Ok(action)
}

struct Record {
    request: Option<Action>,
    reply: Reply,
    worker_running: bool,
    sequence: u64,
    sealed: Option<model::SealedTransition>,
    undone_by: Option<String>,
    inverse_credit: bool,
}
#[derive(Default)]
struct Registry {
    records: BTreeMap<String, Record>,
    active: Option<String>,
    next_sequence: u64,
}
static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
fn registry() -> &'static Mutex<Registry> {
    REGISTRY.get_or_init(|| Mutex::new(Registry::default()))
}

/// Main receives only this opaque local authority, never a caller Boolean or
///serialized certificate. Only its exact still-Pending mutation may bypass
///the global capture gate; Unknown and another operation never qualify.
#[derive(Clone, Debug)]
pub(super) struct TargetPermit {
    operation_id: Option<String>,
}
fn target_permitted(state: &Registry, operation: Option<&str>) -> bool {
    match operation {
        None => state.active.is_none(),
        Some(id) => {
            state.active.as_deref() == Some(id)
                && state.records.get(id).is_some_and(|record| {
                    record.worker_running
                        && matches!(record.reply, Reply::Pending { .. })
                        && record
                            .request
                            .as_ref()
                            .is_some_and(|request| request.mutation_id() == Some(id))
                })
        }
    }
}
impl TargetPermit {
    fn inspection() -> Result<Self, String> {
        let permit = Self { operation_id: None };
        permit.check()?;
        Ok(permit)
    }
    fn mutation(id: &str) -> Result<Self, String> {
        let permit = Self {
            operation_id: Some(id.into()),
        };
        permit.check()?;
        Ok(permit)
    }
    pub(super) fn check(&self) -> Result<(), String> {
        let state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
        if target_permitted(&state, self.operation_id.as_deref()) {
            Ok(())
        } else {
            Err("The retained staff target is not admitted for this exact pending operation".into())
        }
    }
}

/// Deliberately process-lifetime after Unknown. A roster capture/revision,
/// date, manager, helper or authenticated-session rotation is not a proof that
/// an uncertain native actor write can be forgotten. No seal is ever evicted.
pub(super) fn capture_allowed() -> Result<(), String> {
    let state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
    if state.active.is_some() {
        Err(UNKNOWN_RESTART.into())
    } else {
        Ok(())
    }
}

fn bounded_reason(value: impl Into<String>) -> String {
    let value: String = value.into();
    let value: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if value.len() <= 1024 {
        return value;
    }
    let end = value
        .char_indices()
        .map(|(at, _)| at)
        .take_while(|at| *at <= 1024)
        .last()
        .unwrap_or(0);
    value[..end].into()
}
fn rejected(
    id: &str,
    reason: impl Into<String>,
    callback_entry: Entry,
    root_removed: bool,
) -> Reply {
    Reply::RejectedBeforeWrite {
        operation_id: id.into(),
        reason: bounded_reason(reason),
        callback_entry,
        model_entry: Entry::NotEntered,
        root_removed,
        write_kind: WriteKind::NormalModelSetter,
        store_entry: Entry::NotEntered,
        undo_of: None,
    }
}
fn unknown(
    id: &str,
    reason: impl Into<String>,
    callback_entry: Entry,
    model_entry: Entry,
    root_removed: bool,
) -> Reply {
    Reply::Unknown {
        operation_id: id.into(),
        reason: bounded_reason(format!("{UNKNOWN_RESTART} {}", reason.into())),
        callback_entry,
        model_entry,
        root_removed,
        write_kind: WriteKind::NormalModelSetter,
        store_entry: Entry::NotEntered,
        undo_of: None,
    }
}
fn unknown_after_entry(
    id: &str,
    reason: impl Into<String>,
    kind: WriteKind,
    root_removed: bool,
) -> Reply {
    let (model, store) = match kind {
        WriteKind::NormalModelSetter => (Entry::Entered, Entry::NotEntered),
        WriteKind::OriginalAttributeByte => (Entry::NotEntered, Entry::Entered),
    };
    unknown(id, reason, Entry::Entered, model, root_removed).with_store_entry(store)
}
fn pending(id: &str) -> Reply {
    Reply::Pending {
        operation_id: id.into(),
        reason: "The once-only staff operation is still pending; query status and never resend it"
            .into(),
        callback_entry: Entry::Unverified,
        model_entry: Entry::Unverified,
        root_removed: false,
        write_kind: WriteKind::NormalModelSetter,
        store_entry: Entry::NotEntered,
        undo_of: None,
    }
}
fn status(state: &mut Registry, id: &str, undo_of: Option<&str>) -> Result<Reply, String> {
    if let Some(record) = state.records.get(id) {
        if undo_of.is_some() && record.request.as_ref().and_then(Action::undo_of) != undo_of {
            return Err("The Staff status original differs from this ID's bound request".into());
        }
        return Ok(record.reply.clone());
    }
    let status_request = Action::Status {
        operation_id: id.into(),
        undo_of: undo_of.map(str::to_owned),
    };
    if undo_of.is_some() {
        if state.active.is_some() {
            return Err(UNKNOWN_RESTART.into());
        }
        inverse::original(state, &status_request)?;
        inverse::reserve_capacity(state, &status_request)?;
    } else if inverse::occupied(state) >= MAX_IDS {
        return Err(
            "The process-lifetime staff operation/seal budget is full; no ID is evicted or reused"
                .into(),
        );
    }
    let reply = Reply::Absent {
        operation_id: id.into(),
        sealed: true,
        undo_of: undo_of.map(str::to_owned),
    };
    let sequence = state
        .next_sequence
        .checked_add(1)
        .ok_or("Staff sequence exhausted")?;
    state.next_sequence = sequence;
    state.records.insert(
        id.into(),
        Record {
            request: undo_of.map(|_| status_request),
            reply: reply.clone(),
            worker_running: false,
            sequence,
            sealed: None,
            undone_by: None,
            inverse_credit: false,
        },
    );
    inverse::finish_bookkeeping(state, id, &reply);
    Ok(reply)
}
fn reserve(state: &mut Registry, action: &Action) -> Result<(Reply, bool), String> {
    if !matches!(
        action,
        Action::Apply { .. } | Action::RestoreOriginalAttribute { .. }
    ) {
        return Err("Not a staff mutation".into());
    }
    let id = action.mutation_id().ok_or("Not a Staff mutation")?;
    if let Some(record) = state.records.get(id) {
        if record
            .request
            .as_ref()
            .is_some_and(|original| original != action)
        {
            return Err("The staff operation ID is already bound to another exact request; no action was repeated".into());
        }
        return Ok((record.reply.clone(), false));
    }
    if state.active.is_some() {
        return Err(UNKNOWN_RESTART.into());
    }
    inverse::original(state, action)?;
    let sequence = state
        .next_sequence
        .checked_add(1)
        .ok_or("Staff sequence exhausted")?;
    inverse::reserve_capacity(state, action)?;
    state.next_sequence = sequence;
    let reply = pending(id).with_write_context(action.write_kind(), action.undo_of());
    state.records.insert(
        id.into(),
        Record {
            request: Some(action.clone()),
            reply: reply.clone(),
            worker_running: true,
            sequence,
            sealed: None,
            undone_by: None,
            inverse_credit: action.undo_of().is_none(),
        },
    );
    state.active = Some(id.into());
    Ok((reply, true))
}
fn finish(id: &str, reply: Reply) {
    let Ok(mut state) = registry().lock() else {
        return;
    };
    let unknown = matches!(reply, Reply::Unknown { .. } | Reply::Pending { .. });
    let Some(record) = state.records.get_mut(id) else {
        return;
    };
    if !record.worker_running {
        return;
    }
    record.worker_running = false;
    record.reply = reply.clone();
    inverse::finish_bookkeeping(&mut state, id, &reply);
    if !unknown && state.active.as_deref() == Some(id) {
        state.active = None;
    }
}

fn inspect(person_uid: u32, field: Field) -> Result<Reply, String> {
    capture_allowed()?;
    let mut owner = super::staff_read::acquire_target(person_uid, TargetPermit::inspection()?)?;
    owner.recheck()?;
    let target = owner.prepared.target.clone();
    let lease = owner.prepared.lease.clone();
    let callback_target = target.clone();
    let image = VerifiedNativeImage::current()?;
    let (sender, receiver) = mpsc::sync_channel(1);
    let outer = crate::engine_queue::call(image, move |scope| {
        let result = scope
            .bind_load_lease(lease)
            .and_then(|()| model::inspect(scope, &callback_target, field));
        let _ = sender.try_send(result);
        Ok(json!({"staffInspectionCallbackCompleted":true}))
    });
    let result = receiver
        .recv_timeout(Duration::from_secs(1))
        .map_err(|_| "The staff inspection returned no typed callback observation".to_owned());
    // Current Main identity is rechecked before closing the exact owned roots.
    let main = owner.recheck();
    let released = owner.release();
    outer?;
    let observed = result??;
    main?;
    released?;
    capture_allowed()?;
    Ok(Reply::Inspected {
        inspection: Inspection::new(&target, field, &observed),
        root_removed: true,
    })
}
struct MutationJob {
    person_uid: u32,
    field: Field,
    id: String,
    guard: String,
    expected_native: i16,
    requested_native: i16,
    codec: Option<EndpointCodec>,
    kind: WriteKind,
    original: Option<model::SealedTransition>,
}
fn mutation_job(action: &Action) -> Result<MutationJob, String> {
    let original = {
        let state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
        inverse::original(&state, action)?
    };
    let kind = action.write_kind();
    match action {
        Action::Apply {
            person_uid,
            field,
            operation_id,
            guard,
            expected_native,
            requested_native,
            codec,
            ..
        } => Ok(MutationJob {
            person_uid: *person_uid,
            field: *field,
            id: operation_id.clone(),
            guard: guard.clone(),
            expected_native: *expected_native,
            requested_native: *requested_native,
            codec: *codec,
            kind,
            original,
        }),
        Action::RestoreOriginalAttribute {
            operation_id,
            guard,
            ..
        } => {
            let facts = original
                .as_ref()
                .ok_or("Staff exact-byte inverse lost its native original")?;
            Ok(MutationJob {
                person_uid: facts.target.person_uid,
                field: facts.field,
                id: operation_id.clone(),
                guard: guard.clone(),
                expected_native: facts.after_value,
                requested_native: facts.before_value,
                codec: Some(EndpointCodec::PositiveStoredAttribute),
                kind,
                original,
            })
        }
        _ => Err("Not a Staff mutation".into()),
    }
}
fn execute_mutation(action: Action) -> Reply {
    let kind = action.write_kind();
    let original = action.undo_of().map(str::to_owned);
    let id = action.mutation_id().unwrap_or_default();
    let reply = match mutation_job(&action) {
        Ok(job) => execute_job(job),
        Err(reason) => rejected(id, reason, Entry::NotEntered, true),
    };
    reply.with_write_context(kind, original.as_deref())
}
fn execute_job(job: MutationJob) -> Reply {
    let MutationJob {
        person_uid,
        field,
        id,
        guard,
        expected_native,
        requested_native,
        codec,
        kind,
        original,
    } = job;
    let permit = match TargetPermit::mutation(&id) {
        Ok(permit) => permit,
        Err(error) => return rejected(&id, error, Entry::NotEntered, true),
    };
    let mut owner = match super::staff_read::acquire_target(person_uid, permit) {
        Ok(owner) => owner,
        Err(error) => return rejected(&id, error, Entry::NotEntered, false),
    };
    if let Err(error) = owner.recheck() {
        let _ = owner.release();
        return rejected(&id, error, Entry::NotEntered, owner.roots_removed());
    }
    let target = owner.prepared.target.clone();
    let callback_target = target.clone();
    let lease = owner.prepared.lease.clone();
    let image = match VerifiedNativeImage::current() {
        Ok(image) => image,
        Err(error) => {
            let _ = owner.release();
            return rejected(&id, error, Entry::NotEntered, owner.roots_removed());
        }
    };
    let (sender, receiver) = mpsc::sync_channel(1);
    let started = Arc::new(AtomicBool::new(false));
    let callback_started = Arc::clone(&started);
    let requested_guard = guard.clone();
    let outer = crate::engine_queue::call(image, move |scope| {
        callback_started.store(true, Ordering::Release);
        let attempt = match scope.bind_load_lease(lease) {
            Ok(()) => match kind {
                WriteKind::NormalModelSetter => model::apply(
                    scope,
                    &callback_target,
                    field,
                    expected_native,
                    requested_native,
                    &requested_guard,
                    original.as_ref(),
                ),
                WriteKind::OriginalAttributeByte => match original.as_ref() {
                    Some(original) => model::restore_original_attribute(
                        scope,
                        &callback_target,
                        original,
                        &requested_guard,
                    ),
                    None => model::Attempt::Rejected(
                        "The Staff inverse lost its native original".into(),
                    ),
                },
            },
            Err(error) => model::Attempt::Rejected(error),
        };
        let _ = sender.try_send(attempt);
        Ok(json!({"staffModelCallbackCompleted":true}))
    });
    // Detached worker only: an outer5s timeout never releases roots or causes
    //another model entry while the actual callback may still be running.
    let typed = receiver.recv_timeout(Duration::from_secs(45));
    let callback_entry = if started.load(Ordering::Acquire) {
        Entry::Entered
    } else {
        Entry::Unverified
    };
    let attempt = match typed {
        Ok(attempt) => attempt,
        Err(mpsc::RecvTimeoutError::Disconnected) if !started.load(Ordering::Acquire) => {
            let _ = owner.release();
            return rejected(
                &id,
                "The typed model callback was dropped before execution; no model setter entered",
                Entry::NotEntered,
                owner.roots_removed(),
            );
        }
        Err(_) => {
            let _ = owner.release();
            return unknown(
                &id,
                "The typed native callback outcome is unavailable",
                callback_entry,
                Entry::Unverified,
                owner.roots_removed(),
            );
        }
    };
    let (before, after, proof) = match attempt {
        model::Attempt::Rejected(error) => {
            let _ = owner.release();
            return rejected(&id, error, Entry::Entered, owner.roots_removed());
        }
        model::Attempt::Unknown {
            reason,
            model_entry,
            store_entry,
        } => {
            let _ = owner.release();
            return unknown(
                &id,
                reason,
                Entry::Entered,
                model_entry,
                owner.roots_removed(),
            )
            .with_store_entry(store_entry);
        }
        model::Attempt::Applied {
            before,
            after,
            proof,
        } => (before, after, proof),
    };
    if let Err(error) = outer {
        let _ = owner.release();
        return unknown_after_entry(&id, error, kind, owner.roots_removed());
    }
    // A normal successful setter is still provisional. Revalidate the actual
    //retained Main member/load/owner before opening a DIFFERENT EngineScope.
    if let Err(error) = owner.recheck() {
        let _ = owner.release();
        return unknown_after_entry(&id, error, kind, owner.roots_removed());
    }
    let read_target = target.clone();
    let sealed = proof.seal(&target);
    let read_lease = owner.prepared.lease.clone();
    let image = match VerifiedNativeImage::current() {
        Ok(image) => image,
        Err(error) => {
            let _ = owner.release();
            return unknown_after_entry(&id, error, kind, owner.roots_removed());
        }
    };
    let (sender, receiver) = mpsc::sync_channel(1);
    let outer = crate::engine_queue::call(image, move |scope| {
        let result = scope
            .bind_load_lease(read_lease)
            .and_then(|()| model::readback(scope, &read_target, &proof));
        let _ = sender.try_send(result);
        Ok(json!({"staffIndependentReadbackCallbackCompleted":true}))
    });
    let readback = receiver
        .recv_timeout(Duration::from_secs(1))
        .map_err(|_| "The independent staff readback returned no typed observation".to_owned());
    let main = owner.recheck();
    let cleanup = owner.release();
    let observed = match (outer, readback, main, cleanup) {
        (Ok(_), Ok(Ok(value)), Ok(()), Ok(())) => value,
        (outer, readback, main, cleanup) => {
            let error = outer
                .err()
                .or_else(|| readback.err())
                .or_else(|| main.err())
                .or_else(|| cleanup.err())
                .unwrap_or_else(|| {
                    "The later whole staff readback or ownership could not be confirmed".into()
                });
            return unknown_after_entry(&id, error, kind, owner.roots_removed());
        }
    };
    if observed != after {
        return unknown_after_entry(
            &id,
            "The later independent staff scalar/body guard differs from the immediate actual readback",
            kind,
            true,
        );
    }
    let (before_value, after_value) = (before.selected(field), observed.selected(field));
    if before_value != expected_native || after_value != requested_native || before.guard != guard {
        return unknown_after_entry(
            &id,
            "The confirmed callback scalar/guard differs from the reserved exact request",
            kind,
            true,
        );
    }
    // Root cleanup and a distinct later actual callback succeeded. Retain only
    // pointer-free original facts; the process registry never accepts JSON as
    // a replacement for this confirmation path.
    if let Err(reason) = inverse::retain_seal(&id, sealed) {
        return unknown_after_entry(&id, reason, kind, true);
    }
    Reply::Confirmed {
        operation_id: id,
        receipt: Receipt {
            person_uid: target.person_uid,
            person_name: target.person_name,
            field,
            context_fingerprint: target.context_fingerprint,
            manager_uid: target.manager_uid,
            team_uid: target.team_uid,
            club_uid: target.club_uid,
            unit: field.unit(),
            source: Source::CurrentTeamStaffAllList,
            before: field.display(before_value),
            after: field.display(after_value),
            native_before: before_value,
            native_after: after_value,
            codec,
            current_ability_before: before.current_ability,
            current_ability_after: observed.current_ability,
            potential_ability_before: before.potential_ability,
            potential_ability_after: observed.potential_ability,
            guard,
            independent_readback: true,
            undo_scope: field.undo_scope(),
        },
        callback_entry: Entry::Entered,
        model_entry: Entry::Entered,
        root_removed: true,
        write_kind: kind,
        store_entry: Entry::NotEntered,
        undo_of: None,
    }
}
fn start(action: Action) -> Result<Reply, String> {
    let id = match &action {
        Action::Apply { operation_id, .. }
        | Action::RestoreOriginalAttribute { operation_id, .. } => operation_id.clone(),
        _ => return Err("Not a staff mutation".into()),
    };
    let (reply, launch) = {
        let mut state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
        reserve(&mut state, &action)?
    };
    if !launch {
        return Ok(reply);
    }
    let worker_id = id.clone();
    let kind = action.write_kind();
    let original = action.undo_of().map(str::to_owned);
    let worker_original = original.clone();
    let spawned = std::thread::Builder::new()
        .name("fm27-staff-once".into())
        .spawn(move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute_mutation(action)))
                    .unwrap_or_else(|_| {
                        unknown(
                            &worker_id,
                            "The once-only worker unwound; no retry is permitted",
                            Entry::Unverified,
                            Entry::Unverified,
                            false,
                        )
                        .with_write_context(kind, worker_original.as_deref())
                    });
            finish(&worker_id, result);
        });
    if spawned.is_err() {
        finish(
            &id,
            rejected(
                &id,
                "The staff worker was not launched; no callback or setter entered",
                Entry::NotEntered,
                true,
            )
            .with_write_context(kind, original.as_deref()),
        );
    }
    let mut state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
    status(&mut state, &id, original.as_deref())
}
pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    let action = parse(request)?;
    let reply = match action {
        Action::Inspect { person_uid, field } => inspect(person_uid, field)?,
        action @ (Action::Apply { .. } | Action::RestoreOriginalAttribute { .. }) => start(action)?,
        Action::Status {
            operation_id,
            undo_of,
        } => {
            let mut state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
            status(&mut state, &operation_id, undo_of.as_deref())?
        }
    };
    serde_json::to_value(reply).map_err(|_| "Cannot encode the fixed staff edit reply".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_positive_observation_does_not_allow_raw_forward_or_addressed_inverse() {
        let base = json!({"method":"staffEdit","phase":"apply","personUid":42,"field":"motivating",
            "operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":87,"requestedNative":90,
            "codec":"positiveStoredAttribute"});
        assert!(parse(&base).is_ok());
        for (key, wrong) in [
            ("requestedNative", json!(85)),
            ("requestedNative", json!(88)),
            ("expectedNative", json!(0)),
            ("field", json!("currentAbility")),
            ("codec", json!("raw")),
        ] {
            let mut bad = base.clone();
            bad[key] = wrong;
            assert!(parse(&bad).is_err());
        }
        let restore = json!({"method":"staffEdit","phase":"restoreOriginalAttribute",
            "operationId":"c".repeat(32),"undoOf":"a".repeat(32),"guard":"b".repeat(64)});
        assert!(parse(&restore).is_ok());
        for key in [
            "field",
            "personUid",
            "nativeValue",
            "requestedNative",
            "expectedNative",
            "codec",
            "offset",
            "width",
            "address",
        ] {
            let mut bad = restore.clone();
            bad[key] = json!(1);
            assert!(parse(&bad).is_err());
        }
        let action = parse(&restore).unwrap();
        assert!(inverse::original(&Registry::default(), &action).is_err());
    }
    #[test]
    fn known_entered_byte_store_is_never_labelled_as_model_entry_or_downgraded() {
        let id = "a".repeat(32);
        let original = "b".repeat(32);
        let known = unknown_after_entry(&id, "fixture", WriteKind::OriginalAttributeByte, true)
            .with_write_context(WriteKind::OriginalAttributeByte, Some(&original));
        assert!(matches!(
            known,
            Reply::Unknown {
                model_entry: Entry::NotEntered,
                store_entry: Entry::Entered,
                ..
            }
        ));
        let missing = unknown(&id, "fixture", Entry::Unverified, Entry::Unverified, false)
            .with_write_context(WriteKind::OriginalAttributeByte, Some(&original));
        assert!(matches!(
            missing,
            Reply::Unknown {
                model_entry: Entry::NotEntered,
                store_entry: Entry::Unverified,
                ..
            }
        ));
    }
    fn apply(id: &str) -> Action {
        Action::Apply {
            person_uid: 42,
            field: Field::CurrentAbility,
            operation_id: id.into(),
            guard: "b".repeat(64),
            expected_native: 100,
            requested_native: 110,
            codec: None,
            undo_of: None,
        }
    }
    #[test]
    fn finite_scalar_registry_binds_units_ranges_and_undo_scopes() {
        for (field, offset, data_id, unit, scope) in [
            (
                Field::CurrentAbility,
                0xda,
                0x4e637261,
                Unit::Ability,
                UndoScope::Ability,
            ),
            (
                Field::PotentialAbility,
                0xdc,
                0x4e707461,
                Unit::Ability,
                UndoScope::Ability,
            ),
            (
                Field::CurrentReputation,
                0xd6,
                0x4e637272,
                Unit::RawReputation,
                UndoScope::Reputation,
            ),
            (
                Field::HomeReputation,
                0xd4,
                0x4e686d72,
                Unit::RawReputation,
                UndoScope::Reputation,
            ),
            (
                Field::WorldReputation,
                0xd8,
                0x4e777272,
                Unit::RawReputation,
                UndoScope::Reputation,
            ),
        ] {
            assert_eq!(field.offset(), offset);
            assert_eq!(field.data_id(), data_id);
            assert_eq!(field.unit(), unit);
            assert_eq!(field.undo_scope(), scope);
            assert!(!field.accepts(0));
            assert!(!field.accepts(-1));
            assert!(field.accepts(1));
            assert!(field.accepts(200));
            assert_eq!(field.accepts(201), unit == Unit::RawReputation);
            assert_eq!(field.accepts(10_000), unit == Unit::RawReputation);
            assert!(!field.accepts(10_001));
        }
        assert_eq!(
            serde_json::to_value(Unit::RawReputation).unwrap(),
            "rawReputation"
        );
        assert_eq!(
            serde_json::to_value(UndoScope::Reputation).unwrap(),
            "staffReputationFieldsOnly"
        );
    }

    #[test]
    fn reputation_request_cannot_coerce_ability_units_or_add_raw_coordinates() {
        let base = json!({"method":"staffEdit","phase":"apply","personUid":42,
            "field":"currentReputation","operationId":"a".repeat(32),"guard":"b".repeat(64),
            "expectedNative":9_999,"requestedNative":10_000});
        assert!(parse(&base).is_ok());
        for field in ["currentReputation", "homeReputation", "worldReputation"] {
            let mut value = base.clone();
            value["field"] = json!(field);
            assert!(parse(&value).is_ok());
        }
        for field in [
            "currentAbility",
            "potentialAbility",
            "attacking",
            "reputation",
            "playerCurrentReputation",
        ] {
            let mut value = base.clone();
            value["field"] = json!(field);
            assert!(parse(&value).is_err());
        }
        for invalid in [json!(0), json!(-1), json!(10_001), json!(true), json!(1.5)] {
            let mut value = base.clone();
            value["expectedNative"] = invalid;
            assert!(parse(&value).is_err());
        }
        for (key, extra) in [
            ("unit", json!("ability")),
            ("dataId", json!(0x4e637272)),
            ("offset", json!(0xd6)),
        ] {
            let mut value = base.clone();
            value[key] = extra;
            assert!(parse(&value).is_err());
        }
    }

    #[test]
    fn fifteen_attribute_fields_bind_raw_cells_to_normal_integer_inputs() {
        for (field, offset, data_id, selector) in [
            (Field::CoachingAttacking, 0x32, 0x4e636861, 3),
            (Field::CoachingDefending, 0x33, 0x4e636864, 4),
            (Field::CoachingFitness, 0x34, 0x4e636866, 5),
            (Field::JudgingPlayerAbility, 0x2c, 0x4e706a61, 13),
            (Field::JudgingPlayerPotential, 0x2d, 0x4e706a70, 14),
            (Field::AnalysingData, 0x3c, 0x4e706a64, 18),
            (Field::CoachingGoalkeeping, 0x2b, 0x4e706773, 0),
            (Field::JudgingStaffAbility, 0x42, 0x4e706a73, 19),
            (Field::Motivating, 0x2f, 0x4e706d6f, 16),
            (Field::PeopleManagement, 0x2e, 0x4e706d6d, 2),
            (Field::CoachingPossession, 0x35, 0x4e63686d, 6),
            (Field::CoachingSetPieces, 0x43, 0x4e637370, 9),
            (Field::CoachingTactical, 0x37, 0x4e637461, 8),
            (Field::CoachingTechnical, 0x36, 0x4e637465, 7),
            (Field::Determination, 0x1d, 0x4e706465, 12),
        ] {
            assert_eq!(field.offset(), offset);
            assert_eq!(field.data_id(), data_id);
            assert_eq!(field.attribute_selector(), Some(selector));
            assert_eq!(field.cell_width(), NativeCellWidth::Byte);
            assert_eq!(field.unit(), Unit::Attribute);
            assert_eq!(field.undo_scope(), UndoScope::Attribute);
            for raw in -128..=127 {
                let accepted = (5..=100).contains(&raw) && raw % 5 == 0;
                assert_eq!(field.accepts(raw), accepted);
                assert_eq!(
                    field.normal_input(raw),
                    accepted.then(|| i32::from(raw / 5))
                );
            }
            assert_eq!(field.display(75), 15);
            assert_eq!(field.normal_input(75), Some(15));
            assert_eq!(field.normal_input(87), None);
            let key = serde_json::to_value(field).unwrap();
            let core: fm27_core::staff_fields::StaffScalarField =
                serde_json::from_value(key).unwrap();
            assert_eq!(core.native_factor(), 5);
            assert_eq!(
                core.encode_native(15).unwrap(),
                field.normal_input(75).unwrap() as i16 * 5
            );
        }
        assert_eq!(Field::CurrentAbility.normal_input(200), Some(200));
        assert_eq!(Field::WorldReputation.normal_input(10_000), Some(10_000));
        assert_eq!(serde_json::to_value(Unit::Attribute).unwrap(), "attribute");
        assert_eq!(
            serde_json::to_value(UndoScope::Attribute).unwrap(),
            "staffAttributeFieldsOnly"
        );
    }

    #[test]
    fn attribute_requests_are_raw_exact_scaled_endpoints_without_caller_coordinates() {
        let base = json!({"method":"staffEdit","phase":"apply","personUid":42,
            "field":"coachingAttacking","operationId":"a".repeat(32),"guard":"b".repeat(64),
            "expectedNative":75,"requestedNative":80});
        for field in Field::ATTRIBUTE_FIELDS {
            let mut value = base.clone();
            value["field"] = serde_json::to_value(field).unwrap();
            assert!(parse(&value).is_ok());
        }
        for unsupported in [
            "authority",
            "workingWithYoungster",
            "workingWithYoungsters",
            "adaptability",
            "tacticalKnowledge",
            "physiotherapy",
            "sportsScience",
            "negotiating",
        ] {
            let mut value = base.clone();
            value["field"] = json!(unsupported);
            assert!(parse(&value).is_err());
        }
        for invalid in [
            json!(0),
            json!(-5),
            json!(17),
            json!(87),
            json!(101),
            json!(true),
            json!(15.5),
        ] {
            for key in ["expectedNative", "requestedNative"] {
                let mut value = base.clone();
                value[key] = invalid.clone();
                assert!(parse(&value).is_err());
            }
        }
        for (key, extra) in [
            ("unit", json!("attribute")),
            ("scaleFlag", json!(true)),
            ("selector", json!(3)),
            ("rawCompensation", json!(87)),
            ("offset", json!(0x32)),
        ] {
            let mut value = base.clone();
            value[key] = extra;
            assert!(parse(&value).is_err());
        }
    }

    #[test]
    fn staff_wire_is_closed_positive_integer_ca_pa_only() {
        let base = json!({"method":"staffEdit","phase":"apply","personUid":42,"field":"currentAbility",
            "operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":100,"requestedNative":110});
        assert!(parse(&base).is_ok());
        for value in [json!(true), json!("110"), json!(0), json!(201), json!(-10)] {
            let mut changed = base.clone();
            changed["requestedNative"] = value;
            assert!(parse(&changed).is_err());
        }
        for (key, value) in [
            ("personIndex", json!(7)),
            ("nativeAddress", json!(123)),
            ("dataId", json!(0x4e637261)),
            ("callbackEntry", json!("entered")),
        ] {
            let mut changed = base.clone();
            changed[key] = value;
            assert!(parse(&changed).is_err());
        }
        let mut changed = base;
        changed["field"] = json!("conditionPercent");
        assert!(parse(&changed).is_err());
    }
    #[test]
    fn status_seals_absence_and_exact_duplicates_never_launch_again() {
        let mut state = Registry::default();
        let id = "a".repeat(32);
        assert!(matches!(
            status(&mut state, &id, None).unwrap(),
            Reply::Absent { sealed: true, .. }
        ));
        assert!(!reserve(&mut state, &apply(&id)).unwrap().1);
        let second = "c".repeat(32);
        assert!(reserve(&mut state, &apply(&second)).unwrap().1);
        assert!(!reserve(&mut state, &apply(&second)).unwrap().1);
        let mut changed = apply(&second);
        if let Action::Apply {
            requested_native, ..
        } = &mut changed
        {
            *requested_native = 120;
        }
        assert!(reserve(&mut state, &changed).is_err());
    }
    #[test]
    fn only_own_pending_target_can_bypass_the_global_staff_gate() {
        let mut state = Registry::default();
        let id = "a".repeat(32);
        assert!(target_permitted(&state, None));
        reserve(&mut state, &apply(&id)).unwrap();
        assert!(target_permitted(&state, Some(&id)));
        assert!(!target_permitted(&state, None));
        assert!(!target_permitted(&state, Some(&"c".repeat(32))));
        state.records.get_mut(&id).unwrap().reply =
            unknown(&id, "fixture", Entry::Entered, Entry::Entered, true);
        assert!(!target_permitted(&state, Some(&id)));
        state.records.get_mut(&id).unwrap().reply = pending(&id);
        state.records.get_mut(&id).unwrap().worker_running = false;
        assert!(!target_permitted(&state, Some(&id)));
    }

    #[test]
    fn unknown_and_capacity_never_reopen_or_evict_an_id() {
        let mut state = Registry::default();
        let id = "a".repeat(32);
        reserve(&mut state, &apply(&id)).unwrap();
        state.records.get_mut(&id).unwrap().reply =
            unknown(&id, "fixture", Entry::Entered, Entry::Entered, true);
        state.records.get_mut(&id).unwrap().worker_running = false;
        assert!(reserve(&mut state, &apply(&"c".repeat(32))).is_err());
        state.active = None;
        for i in 1..(MAX_IDS - 1) {
            status(&mut state, &format!("{i:032x}"), None).unwrap();
        }
        assert!(status(&mut state, &"f".repeat(32), None).is_err());
        assert_eq!(inverse::occupied(&state), MAX_IDS);
        assert_eq!(state.records.len(), MAX_IDS - 1);
        assert!(matches!(
            status(&mut state, &id, None).unwrap(),
            Reply::Unknown { .. }
        ));
    }
}
