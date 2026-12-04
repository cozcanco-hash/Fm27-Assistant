//! Read-only, lookup-only normal tactic source. This deliberately distinguishes
//! the owned UI projection, normal TACTIC_EDIT_SESSION snapshots, and effective
//! stored Team tactics. It calls no game getter/allocator/session constructor.
//! No private address or session pointer is accepted from serialized input.
use super::{dependencies::native_string, pointer, profile, NumericState, NUMERIC_IMAGE_SIZE};
use crate::{
    engine_queue::{EngineScope, FrameIdentity},
    native_access::{add, NativeAccess},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, marker::PhantomData, rc::Rc};
#[path = "tactic_siblings.rs"]
mod siblings;

const MODE: u64 = 0x56d34e0;
const TEAM_TABLE: u64 = 0x56d2db0;
const PERSON_TABLE: u64 = 0x56d2d80;
const HUMAN_PRIMARY: u64 = 0x55ac480;
const HUMAN_PERSON: u64 = 0x55ad820;
const HUMAN_RTTI: u64 = 0x55b25f8;
const PERSON_TO_HUMAN: u64 = 0x548;
const SESSION_VPTR: u64 = 0x55e63d8;
const SESSION_RTTI: u64 = 0x55e6460;
const TACTIC_SERVICE: u64 = 0x56a8310;
const MAX_ROWS: u64 = 1_000_000;
const MAX_OWNED: usize = 64;
const MAX_TREE: usize = 128;
const SAVE_SYSTEM_SLOT: u64 = 0x56a4bc0;

struct Layout {
    fast: u64,
    fallback: u64,
    row_index: u64,
    row_uid: u64,
    team_kind: u64,
    team_national: u64,
    team_manager: u64,
    current_sessions: u64,
    retained_sessions: u64,
    session_owner: u64,
    session_team: u64,
    session_current: u64,
    session_block_flags: u64,
    session_block_enabled: u64,
    session_queued_mode: u64,
    current_profiles: u64,
    profile_owner: u64,
    profile_team_tree: u64,
    profile_override_tree: u64,
    snapshot_slots: u64,
    snapshot_selector: u64,
    slot_numeric: u64,
    slot_name: u64,
    slot_code: u64,
    slot_flags: u64,
    slot_derived_name: u64,
    slot_derived_flags: u64,
}
const LAYOUT: Layout = Layout {
    fast: 0x68,
    fallback: 0x88,
    row_index: 8,
    row_uid: 0xc,
    team_kind: 0x28,
    team_national: 0x2f,
    team_manager: 0x80,
    current_sessions: 0x218,
    retained_sessions: 0x200,
    session_owner: 8,
    session_team: 0x3590,
    session_current: 0x11e0,
    session_block_flags: 0x35b3,
    session_block_enabled: 0x35b4,
    session_queued_mode: 0x35b5,
    current_profiles: 0x20,
    profile_owner: 0x98,
    profile_team_tree: 8,
    profile_override_tree: 0x68,
    // The owning wrapper starts at ff8; its pointer vector starts at +8.
    // 484a5e8/4849694 load wrapper+8 and wrapper+10. A GAME_TACTIC_INFO
    // projection instead has that wrapper at1000, hence vector1008.
    snapshot_slots: 0x1000,
    snapshot_selector: 0x1018,
    slot_numeric: 0xe0,
    slot_name: 0xf8,
    slot_code: 0x100,
    slot_flags: 0x104,
    slot_derived_name: 0x790,
    slot_derived_flags: 0x7bf,
};

/// Both identities originate in the same fresh retained managed current-team
/// and manager anchor. Internal row indices remain private adapter evidence.
#[derive(Clone, Copy)]
pub(crate) struct ObservedSource {
    pub(crate) team_uid: u32,
    pub(crate) team_index: u32,
    pub(crate) manager_uid: u32,
    pub(crate) manager_index: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SlotState {
    pub(crate) numeric: NumericState,
    pub(super) name: Option<Vec<u8>>,
    pub(super) code: u32,
    pub(super) flags: u16,
    pub(super) derived_name: Option<Vec<u8>>,
    pub(super) derived_flags: u8,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct StoredState {
    pub(crate) selector: u16,
    pub(crate) slots: Vec<SlotState>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Session {
    address: u64,
    snapshot: StoredState,
    block_flags: u8,
    block_enabled: u8,
    queued_mode: u8,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct OwnerWorkflow {
    session_lists: [Vec<u64>; 2],
    session_headers: [[u64; 3]; 2],
    save_system: u64,
    save_dirty: u8,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SourceSample {
    frame: FrameIdentity,
    base: u64,
    team: u64,
    person: u64,
    human: u64,
    service: u64,
    profile: u64,
    team_node: u64,
    pub(crate) stored: StoredState,
    session: Option<Session>,
    workflow: OwnerWorkflow,
    _local: PhantomData<Rc<()>>,
}

impl SourceSample {
    /// Ordinary session-list/save invalidation is not an authored tactic
    /// value, but the exact current observations still bind the private
    /// pre-dispatch guard. No raw pointer is returned over the protocol.
    pub(super) fn workflow_guard(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"fm27-normal-tactic-owner-workflow-v1\0");
        hash.update(self.workflow.save_system.to_le_bytes());
        hash.update([self.workflow.save_dirty]);
        for list in &self.workflow.session_lists {
            hash.update((list.len() as u32).to_le_bytes());
            for address in list {
                hash.update(address.to_le_bytes());
            }
        }
        for header in self.workflow.session_headers {
            for value in header {
                hash.update(value.to_le_bytes());
            }
        }
        hash.finalize().into()
    }
    pub(super) fn stored_dependencies(
        &self,
        scope: &mut EngineScope,
        slot: u8,
    ) -> Result<super::dependencies::State, String> {
        self.check_frame(scope)?;
        let value = self
            .stored
            .slots
            .get(usize::from(slot))
            .ok_or("Stored tactic dependency slot is absent")?;
        super::dependencies::from_stored(scope.memory(), value, add(self.profile, 0xa0)?)
    }
    pub(super) fn inspect_siblings(
        &self,
        scope: &mut EngineScope,
        projection: &super::VerifiedTacticProjection,
    ) -> Result<siblings::Observation, String> {
        siblings::inspect(scope, self, projection)
    }
    pub(super) fn inspect_current_siblings(
        &self,
        scope: &mut EngineScope,
        projection: &super::VerifiedTacticProjection,
        model: &super::model_shape::ModelCopyShape,
        sources: &super::canonical::SourceObservations,
    ) -> Result<siblings::Observation, String> {
        siblings::inspect_current(scope, self, projection, model, sources)
    }
    pub(super) fn check_frame(&self, scope: &EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("Native tactic source belongs to another callback lifetime".into());
        }
        Ok(())
    }
    pub(super) fn snapshot_address(&self, scope: &EngineScope) -> Result<u64, String> {
        self.check_frame(scope)?;
        add(self.team_node, 0x28)
    }
    pub(super) fn session_snapshot_address(&self, scope: &EngineScope) -> Result<u64, String> {
        self.check_frame(scope)?;
        add(
            self.session
                .as_ref()
                .ok_or("No existing normal tactic session")?
                .address,
            LAYOUT.session_current,
        )
    }
    pub(super) fn projection_links(&self) -> (u64, u64) {
        (self.team, self.person)
    }
    pub(super) fn named_owned_range(
        &self,
        scope: &mut EngineScope,
    ) -> Result<Option<(u64, u64)>, String> {
        self.check_frame(scope)?;
        super::dependencies::named_owner(scope.memory(), add(self.profile, 0xa0)?)
    }
    pub(super) fn domain_human(&self, scope: &EngineScope) -> Result<u64, String> {
        self.check_frame(scope)?;
        Ok(self.human)
    }
    pub(super) fn same_session(&self, other: &Self) -> bool {
        self.frame == other.frame
            && self.session.as_ref().map(|s| s.address) == other.session.as_ref().map(|s| s.address)
    }
    pub(super) fn require_writable_destination(
        &self,
        scope: &mut EngineScope,
    ) -> Result<(), String> {
        self.check_frame(scope)?;
        let stored = super::snapshot_shape::EncoderShape::source(scope, self)?;
        let session = super::snapshot_shape::EncoderShape::session(scope, self)?;
        stored.require_writable(scope)?;
        session.require_writable(scope)?;
        let owner = self
            .session
            .as_ref()
            .ok_or("No actual session write destination")?;
        scope.memory().writable(owner.address, 0x35b8)
    }

    /// Logical slot identity is tied to the real stored owner/node, rather
    /// than its replaceable TacticData allocation or a newly built UI root.
    /// The caller additionally binds its authenticated loaded-world context.
    pub(super) fn identity_digest(&self, context: &str, slot: u8) -> Result<String, String> {
        if context.len() != 64
            || !context
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            || usize::from(slot) >= self.stored.slots.len()
            || u16::from(slot) != self.stored.selector
        {
            return Err("Stored tactic identity has no exact current slot/context".into());
        }
        let mut hash = Sha256::new();
        hash.update(b"fm27-stored-tactic-owner-v1\0");
        hash.update(context.as_bytes());
        for value in [
            self.base,
            self.team,
            self.person,
            self.human,
            self.service,
            self.profile,
            self.team_node,
        ] {
            hash.update(value.to_le_bytes());
        }
        hash.update([slot]);
        Ok(format!("{:x}", hash.finalize()))
    }
}

fn vector(memory: &mut NativeAccess, header: u64, maximum: usize) -> Result<Vec<u64>, String> {
    let begin = memory.u64(header)?;
    let end = memory.u64(add(header, 8)?)?;
    let span = end
        .checked_sub(begin)
        .ok_or("Tactic source array end precedes begin")?;
    if !span.is_multiple_of(8)
        || span / 8 > maximum as u64
        || (span != 0 && (begin == 0 || !begin.is_multiple_of(8)))
    {
        return Err("Tactic source array exceeds its exact bound".into());
    }
    let mut result = Vec::with_capacity((span / 8) as usize);
    if span != 0 {
        let bytes = memory.bytes(begin, span as usize)?;
        for chunk in bytes.as_chunks::<8>().0 {
            result.push(u64::from_le_bytes(*chunk));
        }
    }
    if memory.u64(header)? != begin || memory.u64(add(header, 8)?)? != end {
        return Err("Tactic source array owner changed during copy".into());
    }
    Ok(result)
}

/// Exact, bounded ordered-tree lookup. No lower-bound result is substituted
/// for an absent Team; parents, ordering and cycles are checked as well.
fn tree_find(
    mut read: impl FnMut(u64, usize) -> Result<u64, String>,
    header: u64,
    key_offset: u64,
    key: u32,
) -> Result<Option<u64>, String> {
    let mut node = read(header, 8)?;
    let mut parent = header;
    let (mut lower, mut upper) = (None, None);
    let mut seen = BTreeSet::new();
    let mut candidate = None;
    while node != 0 {
        pointer(node)?;
        if seen.len() >= MAX_TREE || !seen.insert(node) {
            return Err("Tactic source tree is cyclic or exceeds its bound".into());
        }
        if read(add(node, 0x10)?, 8)? != parent {
            return Err("Tactic source tree parent changed".into());
        }
        let actual =
            u32::try_from(read(add(node, key_offset)?, 4)?).map_err(|_| "Invalid Team tree key")?;
        if u64::from(actual) >= MAX_ROWS
            || lower.is_some_and(|bound| actual <= bound)
            || upper.is_some_and(|bound| actual >= bound)
        {
            return Err("Tactic source tree ordering or Team index is invalid".into());
        }
        parent = node;
        if key <= actual {
            // Native2b524a8 is lower_bound: even an equal node follows its
            // left branch to null before the final exact-key comparison.
            // Validate that complete native read path rather than returning
            // early and overlooking a malformed equal-node descendant.
            candidate = Some((node, actual));
            upper = Some(actual);
            node = read(node, 8)?;
        } else {
            lower = Some(actual);
            node = read(add(node, 8)?, 8)?;
        }
    }
    Ok(candidate.and_then(|(node, actual)| (actual == key).then_some(node)))
}

/// Replay the actual2b524a8 first-hit rule for a non-null current Human and
/// Team, without invoking its allocator/fallback. The first profile whose
/// owner matches OR whose Team tree contains the exact index wins, so a
/// preceding foreign-owned Team entry must not be silently skipped.
fn normal_current_profile(
    mut read: impl FnMut(u64, usize) -> Result<u64, String>,
    profiles: &[u64],
    human: u64,
    team_index: u32,
) -> Result<u64, String> {
    if profiles.len() > MAX_OWNED || u64::from(team_index) >= MAX_ROWS {
        return Err("Normal tactic profile selection exceeds its fixed bound".into());
    }
    pointer(human)?;
    let (mut owned, mut winner) = (None, None);
    for &candidate in profiles {
        if candidate == 0 {
            continue;
        }
        pointer(candidate)?;
        if read(add(candidate, LAYOUT.profile_owner)?, 8)? == human {
            if owned.replace(candidate).is_some() {
                return Err("Current human has ambiguous stored tactic profiles".into());
            }
            if winner.is_none() {
                winner = Some(candidate);
            }
        } else if winner.is_none()
            && tree_find(
                &mut read,
                add(candidate, LAYOUT.profile_team_tree)?,
                0x20,
                team_index,
            )?
            .is_some()
        {
            winner = Some(candidate);
        }
    }
    let owned = owned
        .ok_or("Current human has no existing stored tactic profile; no allocation is permitted")?;
    if winner != Some(owned) {
        return Err("Normal tactic lookup selects another profile before the current human".into());
    }
    Ok(owned)
}

fn tree(
    memory: &mut NativeAccess,
    header: u64,
    key_offset: u64,
    key: u32,
) -> Result<Option<u64>, String> {
    tree_find(
        |address, width| match width {
            8 => memory.u64(address),
            4 => memory.u32(address).map(u64::from),
            _ => Err("Unsupported tactic tree width".into()),
        },
        header,
        key_offset,
        key,
    )
}

fn db_row(
    memory: &mut NativeAccess,
    base: u64,
    table: u64,
    vptr: u64,
    rtti: u64,
    index: u32,
) -> Result<u64, String> {
    if u64::from(index) >= MAX_ROWS {
        return Err("Tactic source row index exceeds its bound".into());
    }
    let manager = pointer(memory.u64(add(base, table)?)?)?;
    profile(memory, base, manager, vptr, rtti)?;
    let header = if memory.u8(add(base, MODE)?)? & 1 == 0 {
        add(manager, LAYOUT.fast)?
    } else {
        pointer(memory.u64(add(manager, LAYOUT.fallback)?)?)?
    };
    let begin = pointer(memory.u64(header)?)?;
    let end = pointer(memory.u64(add(header, 8)?)?)?;
    let bytes = end
        .checked_sub(begin)
        .ok_or("Tactic database table end precedes begin")?;
    if !bytes.is_multiple_of(8) || bytes / 8 > MAX_ROWS || u64::from(index) >= bytes / 8 {
        return Err("Tactic source index is outside its selected database vector".into());
    }
    pointer(memory.u64(add(begin, u64::from(index) * 8)?)?)
}

fn snapshot(memory: &mut NativeAccess, address: u64) -> Result<StoredState, String> {
    let pointers = vector(memory, add(address, LAYOUT.snapshot_slots)?, 3)?;
    let selector = memory.i16(add(address, LAYOUT.snapshot_selector)?)? as u16;
    if pointers.is_empty() || usize::from(selector & 0xff) >= pointers.len() || selector & 0xff > 2
    {
        return Err("Stored tactic selector does not identify an actual slot".into());
    }
    let mut slots = Vec::with_capacity(pointers.len());
    for slot in pointers {
        let slot = pointer(slot)?;
        let numeric = NumericState(
            memory
                .bytes(add(slot, LAYOUT.slot_numeric)?, NUMERIC_IMAGE_SIZE)?
                .try_into()
                .map_err(|_| "Short stored tactic numeric image")?,
        );
        // Numeric and derived-name data are observed independently. A malformed
        // Tempo encoding cannot become an admitted current option.
        numeric.choice()?;
        let name_pointer = memory.u64(add(slot, LAYOUT.slot_name)?)?;
        let name = native_string(memory, name_pointer)?;
        let code = memory.u32(add(slot, LAYOUT.slot_code)?)?;
        let flags = memory.i16(add(slot, LAYOUT.slot_flags)?)? as u16;
        let derived_pointer = memory.u64(add(slot, LAYOUT.slot_derived_name)?)?;
        let derived_name = native_string(memory, derived_pointer)?;
        let derived_flags = memory.u8(add(slot, LAYOUT.slot_derived_flags)?)?;
        slots.push(SlotState {
            numeric,
            name,
            code,
            flags,
            derived_name,
            derived_flags,
        });
    }
    Ok(StoredState { selector, slots })
}

fn session_in(
    memory: &mut NativeAccess,
    base: u64,
    human: u64,
    team: u64,
    values: &[u64],
) -> Result<Option<Session>, String> {
    let mut found = None;
    let mut seen = BTreeSet::new();
    for &value in values {
        if value == 0 {
            continue;
        }
        pointer(value)?;
        if !seen.insert(value) {
            return Err("Owned tactic session array contains duplicate objects".into());
        }
        let vptr = pointer(memory.u64(value)?)?;
        //2ecd258 queries every existing session's type before matching a
        // tactic session. Admit only an exact passive constant getter here;
        // arbitrary virtual work in another session kind stays unavailable.
        let getter = pointer(memory.u64(add(vptr, 0x10)?)?)?;
        memory.executable(getter, 8)?;
        let code = memory.bytes(getter, 8)?;
        let instruction = u32::from_le_bytes(
            code[..4]
                .try_into()
                .map_err(|_| "Short session kind getter")?,
        );
        if u32::from_le_bytes(
            code[4..]
                .try_into()
                .map_err(|_| "Short session kind return")?,
        ) != 0xd65f03c0
            || instruction & 0xffe0001f != 0x52800000
        {
            return Err("An owned session has an unsupported type-query callback".into());
        }
        let kind = (instruction >> 5) & 0xffff;
        if kind != 3 {
            continue;
        }
        if vptr != add(base, SESSION_VPTR)?
            || getter != add(base, 0x22ced60)?
            || memory.u64(add(vptr, 0x18)?)? != add(base, 0x22ce250)?
            || memory.u64(add(vptr, 0x28)?)? != add(base, 0x22ce460)?
            || memory.u64(add(vptr, 0x30)?)? != add(base, 0x22ce238)?
        {
            return Err("The normal tactic session's exact query/commit callbacks changed".into());
        }
        profile(memory, base, value, SESSION_VPTR, SESSION_RTTI)?;
        if memory.u64(add(value, LAYOUT.session_owner)?)? != human {
            return Err("Owned tactic session has a different manager".into());
        }
        let candidate_team = pointer(memory.u64(add(value, LAYOUT.session_team)?)?)?;
        profile(
            memory,
            base,
            candidate_team,
            super::TEAM_VPTR,
            super::TEAM_RTTI,
        )?;
        let candidate_index = memory.u32(add(candidate_team, LAYOUT.row_index)?)?;
        let candidate_row = db_row(
            memory,
            base,
            TEAM_TABLE,
            0x55a1c88,
            0x55a30e8,
            candidate_index,
        )?;
        if candidate_row != candidate_team {
            return Err(
                "A reached tactic session does not reference its actual current database Team"
                    .into(),
            );
        }
        if candidate_index == memory.u32(add(team, LAYOUT.row_index)?)? && candidate_team != team {
            return Err(
                "Native index-based session selection would choose a different Team owner".into(),
            );
        }
        if candidate_team != team {
            continue;
        }
        if found.is_some() {
            return Err("Current Team has ambiguous normal tactic sessions".into());
        }
        found = Some(Session {
            address: value,
            snapshot: snapshot(memory, add(value, LAYOUT.session_current)?)?,
            block_flags: memory.u8(add(value, LAYOUT.session_block_flags)?)?,
            block_enabled: memory.u8(add(value, LAYOUT.session_block_enabled)?)?,
            queued_mode: memory.u8(add(value, LAYOUT.session_queued_mode)?)?,
        });
    }
    Ok(found)
}

fn owner_workflow(
    memory: &mut NativeAccess,
    base: u64,
    human: u64,
) -> Result<OwnerWorkflow, String> {
    let mut lists = [Vec::new(), Vec::new()];
    let mut headers = [[0; 3]; 2];
    let mut seen = BTreeSet::new();
    for (index, offset) in [LAYOUT.current_sessions, LAYOUT.retained_sessions]
        .into_iter()
        .enumerate()
    {
        let header = add(human, offset)?;
        let values = vector(memory, header, MAX_OWNED)?;
        let begin = memory.u64(header)?;
        let end = memory.u64(add(header, 8)?)?;
        let capacity = memory.u64(add(header, 16)?)?;
        let allocated = capacity
            .checked_sub(begin)
            .ok_or("Reversed normal session capacity")?;
        if end > capacity
            || !allocated.is_multiple_of(8)
            || allocated / 8 > MAX_OWNED as u64
            || (allocated != 0 && (begin == 0 || !begin.is_multiple_of(8)))
        {
            return Err("Normal session storage exceeds its bounded ownership contract".into());
        }
        memory.writable(header, 24)?;
        if allocated != 0 {
            memory.writable(begin, allocated as usize)?;
        }
        for &value in &values {
            if value != 0 && !seen.insert(value) {
                return Err("A normal session is aliased across manager ownership lists".into());
            }
        }
        lists[index] = values;
        headers[index] = [begin, end, capacity];
    }
    //2cbdc returns this initialized SAVE_SYSTEM immediately. Its lazy
    //constructor and all of that constructor's domain callbacks are excluded.
    let save_system = pointer(memory.u64(add(base, SAVE_SYSTEM_SLOT)?)?)?;
    profile(memory, base, save_system, 0x55f4ac8, 0x55f4b30)?;
    memory.writable(add(save_system, 0x9c)?, 1)?;
    let save_dirty = memory.u8(add(save_system, 0x9c)?)?;
    Ok(OwnerWorkflow {
        session_lists: lists,
        session_headers: headers,
        save_system,
        save_dirty,
    })
}

fn sample(scope: &mut EngineScope, observed: ObservedSource) -> Result<SourceSample, String> {
    if observed.team_uid == 0
        || observed.manager_uid == 0
        || observed.team_uid > i32::MAX as u32
        || observed.manager_uid > i32::MAX as u32
    {
        return Err("Invalid current Team/manager identity".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let frame = scope.frame_identity();
    let memory = scope.memory();
    check_code(memory, base)?;
    let team = db_row(
        memory,
        base,
        TEAM_TABLE,
        0x55a1c88,
        0x55a30e8,
        observed.team_index,
    )?;
    profile(memory, base, team, 0x55c2e40, 0x55c3088)?;
    if memory.u32(add(team, LAYOUT.row_uid)?)? != observed.team_uid
        || memory.u32(add(team, LAYOUT.row_index)?)? != observed.team_index
    {
        return Err("The real DB Team differs from the owned managed Team".into());
    }
    // Restrict this initial sampler to the direct current-club owner route.
    // National/reserve/delegated manager fallback logic is not inferred here.
    if memory.u8(add(team, LAYOUT.team_kind)?)? != 0
        || memory.u8(add(team, LAYOUT.team_national)?)? != 0
    {
        return Err("This source sampler requires the direct current club Team owner".into());
    }
    let person = db_row(
        memory,
        base,
        PERSON_TABLE,
        0x55a19b8,
        0x55a3058,
        observed.manager_index,
    )?;
    if memory.u64(person)? != add(base, HUMAN_PERSON)?
        || memory.u64(add(base, HUMAN_PERSON - 16)?)? as i64 != -(PERSON_TO_HUMAN as i64)
        || memory.u64(add(base, HUMAN_PERSON - 8)?)? != add(base, HUMAN_RTTI)?
        || memory.u64(add(base, HUMAN_PERSON - 0x700)?)? as i64 != -(PERSON_TO_HUMAN as i64)
    {
        return Err("Current manager's concrete HUMAN_NON_PLAYER/PERSON profile changed".into());
    }
    if memory.u32(add(person, LAYOUT.row_uid)?)? != observed.manager_uid
        || memory.u32(add(person, LAYOUT.row_index)?)? != observed.manager_index
    {
        return Err("The real current manager differs from its owned managed reference".into());
    }
    let human = person
        .checked_sub(PERSON_TO_HUMAN)
        .ok_or("Invalid Human manager conversion")?;
    profile(memory, base, human, HUMAN_PRIMARY, HUMAN_RTTI)?;
    //22ce250 ->2b5709c resolves this direct domestic Team manager through
    //primary[-20] ->PERSON.v678,175e508, then PERSON.v6f0. Pin both concrete
    //conversions and their virtual slots; no fallback manager is admitted.
    if memory.u64(add(base, HUMAN_PRIMARY - 0x20)?)? != PERSON_TO_HUMAN
        || memory.u64(add(base, HUMAN_PERSON - 0x688)?)? as i64 != -(PERSON_TO_HUMAN as i64)
        || memory.u64(add(base, HUMAN_PERSON + 0x678)?)? != add(base, 0x1300060)?
        || memory.u64(add(base, HUMAN_PERSON + 0x6f0)?)? != add(base, 0x1300074)?
    {
        return Err("Normal tactic commit's concrete Human manager conversion changed".into());
    }
    if memory.u64(add(team, LAYOUT.team_manager)?)? != human {
        return Err("The Team's direct native manager is not the current human".into());
    }
    let workflow = owner_workflow(memory, base, human)?;
    let current_session = session_in(memory, base, human, team, &workflow.session_lists[0])?;
    let retained_session = session_in(memory, base, human, team, &workflow.session_lists[1])?;
    if current_session.is_some() && retained_session.is_some() {
        return Err("Current Team has conflicting current and retained tactic sessions".into());
    }
    if current_session.is_none()
        && retained_session.is_some()
        && (workflow.session_lists[0].len() >= MAX_OWNED
            || workflow.session_headers[0][1] == workflow.session_headers[0][2])
    {
        return Err(
            "Moving the retained tactic session requires existing bounded spare ownership capacity"
                .into(),
        );
    }
    let session = current_session.or(retained_session);
    let service = pointer(memory.u64(add(base, TACTIC_SERVICE)?)?)?;
    let profiles = vector(memory, add(service, LAYOUT.current_profiles)?, MAX_OWNED)?;
    let profile = normal_current_profile(
        |address, width| match width {
            8 => memory.u64(address),
            4 => memory.u32(address).map(u64::from),
            _ => Err("Unsupported tactic profile lookup width".into()),
        },
        &profiles,
        human,
        observed.team_index,
    )?;
    // A pending override chooses another profile through normal2b524a8.
    // Reject it instead of silently presenting the default profile as current.
    if let Some(node) = tree(
        memory,
        add(profile, LAYOUT.profile_override_tree)?,
        0x1c,
        observed.team_index,
    )? {
        if memory.u8(add(node, 0x20)?)? != 0 {
            return Err("Current Team has an unadmitted pending tactic-profile override".into());
        }
    }
    let team_node = tree(
        memory,
        add(profile, LAYOUT.profile_team_tree)?,
        0x20,
        observed.team_index,
    )?
    .ok_or("Current Team has no existing exact stored tactic entry")?;
    let stored = snapshot(memory, add(team_node, 0x28)?)?;
    Ok(SourceSample {
        frame,
        base,
        team,
        person,
        human,
        service,
        profile,
        team_node,
        stored,
        session,
        workflow,
        _local: PhantomData,
    })
}

/// Real stored-state observation, separate from any owned UI projection. No
/// missing session/profile is created, no virtual helper or normal event runs.
pub(crate) fn inspect(
    scope: &mut EngineScope,
    observed: ObservedSource,
) -> Result<SourceSample, String> {
    let first = sample(scope, observed)?;
    let after = sample(scope, observed)?;
    if first != after {
        return Err("Normal tactic source/session/profile changed within its native frame".into());
    }
    scope.check_idle()?;
    Ok(after)
}

fn check_code(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    super::check_layout(memory, base)?;
    for (relative, size, sha) in CODE_PROFILE {
        memory.tactic_code(base, *relative, *size, sha)?;
    }
    Ok(())
}

const CODE_PROFILE: &[(u64, usize, &str)] = &[
    (
        0x12cfd18,
        444,
        "ae04391ec90346598e469e45764b07ed89aa5260ce93a11667bc2590abf17773",
    ),
    (
        0x2cbdc,
        160,
        "027bcca5d5a722e9e6c5df834a78bc2be8dfe9ef225d6508d5bad9f5c03e1bf1",
    ),
    (
        0x1300058,
        8,
        "5103ba3de080c52a046485f800433848701faa49ab8f60241a80987ca249d7ac",
    ),
    (
        0x1300060,
        20,
        "c62b747862d1cf16fb01c5408524041f7d9c9e27edb97fc458d3338ac9ee7b8d",
    ),
    (
        0x1300074,
        20,
        "3f6f9d5a8b337d573adebd2a1339b59a12468aba23fb837448a097c1ff86c9fa",
    ),
    (
        0x2ecd258,
        664,
        "4a9220acacd7411f35488c730591fe533f729ae3dd4ef62f2a6ad03d9b2f9e7a",
    ),
    (
        0x22ced60,
        8,
        "008816324250c06e66ca174f257c933b0d3a7d05ae19334ddb101a72517eaadd",
    ),
    (
        0x22ce460,
        52,
        "123f0995b208899709a813193083ad935f84311fdcc178f56f5f0ee56ea0d2cd",
    ),
    (
        0x22ce238,
        24,
        "d14d7dee0cf48fb2a7c0581f3a02ed12d2704971fba5a4020a349f60c6951633",
    ),
    (
        0x483bdc0,
        284,
        "fb76353ec3eff9fc41fb1f1176b4c2681335ad218a6ffb382a9d096a23ddfbbd",
    ),
    (
        0x175e508,
        540,
        "0d8dde257ac7dcdac3e2370540d9030e533b9b8780c388cfdfd066745e5a849e",
    ),
    (
        0x2b5709c,
        556,
        "377b0c5111a0e249305c2f03940054b06921f45f76172cea06b7386172c99361",
    ),
    (
        0x2b524a8,
        432,
        "312bc8a11b203c6ee293e71b7213e2d1c4510b3e1564afe1e7ccb71802ba7f67",
    ),
    (
        0x22ce250,
        528,
        "605ac5ff7e0f7feb07907f9d0fc3eae7bf58ff4ea1d304df0481c55065e6d295",
    ),
    (
        0x2ecd4f0,
        952,
        "ecf7b414e664a0ebce9059108f64a8fbf8f7772fd2c7595d80dac9d84b730639",
    ),
    (
        0x266b448,
        512,
        "8b8b14b5b2094fba4045a8773e552e3009e7614cd843315f64e8c0c7273e0247",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    fn fixture() -> BTreeMap<(u64, usize), u64> {
        BTreeMap::from([
            ((0x1000, 8), 0x2000),
            ((0x2010, 8), 0x1000),
            ((0x2020, 4), 10),
            ((0x2000, 8), 0x3000),
            ((0x2008, 8), 0x4000),
            ((0x3010, 8), 0x2000),
            ((0x3020, 4), 5),
            ((0x3000, 8), 0),
            ((0x3008, 8), 0),
            ((0x4010, 8), 0x2000),
            ((0x4020, 4), 15),
            ((0x4000, 8), 0),
            ((0x4008, 8), 0),
        ])
    }
    fn find(
        fixture: &BTreeMap<(u64, usize), u64>,
        key_offset: u64,
        key: u32,
    ) -> Result<Option<u64>, String> {
        tree_find(
            |address, width| {
                fixture
                    .get(&(address, width))
                    .copied()
                    .ok_or("Missing bounded fixture word".into())
            },
            0x1000,
            key_offset,
            key,
        )
    }
    #[test]
    fn stored_team_lookup_requires_exact_key_and_rejects_shifted_key_layout() {
        let fixture = fixture();
        assert_eq!(find(&fixture, 0x20, 5).unwrap(), Some(0x3000));
        assert_eq!(find(&fixture, 0x20, 6).unwrap(), None);
        assert!(find(&fixture, 0x1c, 5).is_err());
    }
    #[test]
    fn stored_team_lookup_rejects_parent_cycle_and_invalid_order() {
        let mut data = fixture();
        data.insert((0x3010, 8), 0x4000);
        assert!(find(&data, 0x20, 5).is_err());
        let mut data = fixture();
        data.insert((0x3000, 8), 0x2000);
        assert!(find(&data, 0x20, 1).is_err());
        let mut data = fixture();
        data.insert((0x3020, 4), 11);
        assert!(find(&data, 0x20, 5).is_err());
    }

    #[test]
    fn normal_profile_selection_rejects_an_earlier_foreign_team_hit() {
        let mut words = BTreeMap::from([
            ((0x5098, 8), 0xa000),
            ((0x6098, 8), 0x9000),
            ((0x5008, 8), 0x7000),
            ((0x7010, 8), 0x5008),
            ((0x7020, 4), 10),
            ((0x7000, 8), 0),
            ((0x7008, 8), 0),
        ]);
        let select = |words: &BTreeMap<(u64, usize), u64>, profiles: &[u64], team| {
            normal_current_profile(
                |address, width| {
                    words
                        .get(&(address, width))
                        .copied()
                        .ok_or("Missing profile fixture word".into())
                },
                profiles,
                0x9000,
                team,
            )
        };
        // A unique current-Human profile is insufficient: native2b524a8
        // chooses the earlier foreign-owned exact Team hit.
        assert!(select(&words, &[0x5000, 0x6000], 10).is_err());
        // An absent key is not a lower-bound match. Null vector entries are
        // skipped, and an owner hit before the foreign row wins immediately.
        assert_eq!(select(&words, &[0, 0x5000, 0x6000], 9).unwrap(), 0x6000);
        assert_eq!(select(&words, &[0x6000, 0x5000], 10).unwrap(), 0x6000);
        assert!(select(&words, &[0x6000, 0x6000], 10).is_err());
        assert!(select(&words, &[0x5000], 9).is_err());
        assert!(select(&words, &[0; MAX_OWNED + 1], 10).is_err());
        // Rebinding a prior foreign owner to Human also makes ownership
        // ambiguous even if native's first-hit pointer would stay unchanged.
        words.insert((0x5098, 8), 0x9000);
        assert!(select(&words, &[0x6000, 0x5000], 10).is_err());
    }

    #[test]
    fn native_lower_bound_checks_equal_nodes_remaining_left_path() {
        let mut words = fixture();
        assert_eq!(find(&words, 0x20, 10).unwrap(), Some(0x2000));
        // Native does not stop at the equal root. Its remaining left descent
        // must be valid, even though an early exact-match helper would pass.
        words.insert((0x3010, 8), 0x4000);
        assert!(find(&words, 0x20, 10).is_err());
        let mut words = fixture();
        words.insert((0x3020, 4), 10);
        assert!(find(&words, 0x20, 10).is_err());
        let mut words = fixture();
        // At key 5, lookup for 10 follows the right child.
        words.insert((0x3008, 8), 0x2000);
        assert!(find(&words, 0x20, 10).is_err());
    }

    #[test]
    fn normal_profile_lookup_rejects_unreadable_or_shifted_earlier_team_tree() {
        let mut words = BTreeMap::from([
            ((0x5098, 8), 0xa000),
            ((0x6098, 8), 0x9000),
            ((0x5008, 8), 0x7000),
            ((0x7010, 8), 0x5008),
            // Offset1c belongs to the override tree, never this Team tree.
            ((0x701c, 4), 10),
            ((0x7000, 8), 0),
            ((0x7008, 8), 0),
        ]);
        let select = |words: &BTreeMap<(u64, usize), u64>| {
            normal_current_profile(
                |address, width| {
                    words
                        .get(&(address, width))
                        .copied()
                        .ok_or("Missing profile fixture word".into())
                },
                &[0x5000, 0x6000],
                0x9000,
                10,
            )
        };
        assert!(select(&words).is_err());
        words.insert((0x7020, 4), 11);
        assert_eq!(select(&words).unwrap(), 0x6000);
        words.insert((0x7010, 8), 0x6008);
        assert!(select(&words).is_err());
    }

    #[test]
    fn persistent_slot_vector_is_inside_wrapper_and_differs_from_projection() {
        // 4849694: owner wrapper+8/+10; 483bdc0 maps projection wrapper1000
        // into stored wrapperff8. Confusing wrapper and vector sees a vptr.
        let fixture = BTreeMap::from([(0xff8, 0x55fa890u64), (0x1000, 0x2000), (0x1008, 0x2008)]);
        let decode = |offset: u64| -> Result<usize, String> {
            let begin = *fixture.get(&offset).ok_or("Missing begin")?;
            let end = *fixture.get(&(offset + 8)).ok_or("Missing end")?;
            let size = end.checked_sub(begin).ok_or("Reversed slot span")?;
            if !size.is_multiple_of(8) || size > 24 {
                return Err("Invalid slot span".into());
            }
            Ok((size / 8) as usize)
        };
        assert_eq!(decode(LAYOUT.snapshot_slots).unwrap(), 1);
        assert!(decode(LAYOUT.snapshot_slots - 8).is_err());
        assert!(decode(LAYOUT.snapshot_slots + 8).is_err());
    }
}
