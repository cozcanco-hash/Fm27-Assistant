//! Bounded passive preconditions for the known normal Tempo sibling effects.
//! This is an observation only. Set-piece derived work and scouting workflow
//! remain independent admission gates; nothing here enables a writer.
use super::*;
use crate::engine_queue::FrameIdentity;
use serde::Deserialize;
#[path = "tactic_history.rs"]
mod history;
#[path = "tactic_workflow.rs"]
mod workflow;

const MAX_NEWS: usize = 128;
const PLAYER_VPTR: u64 = 0x5588ee8;
const PLAYER_PERSON_VPTR: u64 = 0x558a780;
const PLAYER_RTTI: u64 = 0x558ee60;
const PLAYER_PERSON: u64 = 0x388;
const SELECTED_NEWS: u32 = 0x292;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeSpan {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const PROFILE: &str = include_str!("tactic_sibling_profile.json");
    if PROFILE.len() > 8 * 1024 {
        return Err("Fixed sibling code profile exceeds its bound".into());
    }
    let rows: Vec<CodeSpan> =
        serde_json::from_str(PROFILE).map_err(|_| "Invalid sibling code profile")?;
    if rows.len() != 33 {
        return Err("Incomplete normal sibling code profile".into());
    }
    let base = scope.base();
    let memory = scope.memory();
    let mut total = 0usize;
    for row in rows {
        total = total
            .checked_add(row.size)
            .filter(|value| *value <= 20 * 1024)
            .ok_or("Native sibling code budget exceeded")?;
        if row.size == 0 || row.size > 4096 {
            return Err("Invalid fixed sibling code span".into());
        }
        memory.tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    Ok(())
}

struct Layout {
    profile_slots: u64,
    model_slots: u64,
    profile_records: u64,
    model_records: u64,
    profile_secondary_named: u64,
    model_secondary_named: u64,
    profile_named: u64,
    model_named: u64,
    profile_integer_tree: u64,
    model_integer: u64,
    manager_data: u64,
    current_slot_sync: u64,
    sync_count: u64,
    sync_selector: u64,
    manager_news: u64,
    team_owner: u64,
    club_data: u64,
    recruitment_flags: u64,
    player_current_team: u64,
}
const EFFECTS: Layout = Layout {
    profile_slots: 0x80,
    model_slots: 0x5160, // Owning wrapper5158 +8.
    profile_records: 0x18,
    model_records: 0x5140,
    profile_secondary_named: 0xb8,
    model_secondary_named: 0x11d8,
    profile_named: 0xa0,
    model_named: 0x11c0,
    profile_integer_tree: 0x50,
    model_integer: 0x5190,
    manager_data: 0x388,
    current_slot_sync: 0xd80,
    sync_count: 0x1e7e,
    sync_selector: 0x1e7f,
    manager_news: 0x350,
    team_owner: 0x30,
    club_data: 0x108,
    recruitment_flags: 0x1c0,
    player_current_team: 0x128,
};

/// Pointer-free logical values plus a callback seal. This deliberately has no
/// Serialize implementation and no conversion to a normal action capability.
#[derive(Clone, Eq, PartialEq)]
pub(in super::super) struct Observation {
    frame: FrameIdentity,
    integer_setting: u32,
    named: [u8; 32],
    retained_player_values: [u8; 32],
    club_id: u32,
    recruitment_flags: u64,
    sync_present: bool,
    slot_count: u8,
    selector: u8,
    workflow: Option<workflow::Observation>,
}
impl Observation {
    pub(in super::super) fn workflow_values(&self) -> (u32, u64) {
        (self.club_id, self.recruitment_flags)
    }
    pub(in super::super) fn authored_values(&self) -> Vec<u8> {
        let mut values = Vec::with_capacity(12);
        values.extend_from_slice(b"FSS1");
        values.extend_from_slice(&self.integer_setting.to_le_bytes());
        values.extend_from_slice(&[
            0,
            u8::from(self.sync_present),
            self.slot_count,
            self.selector,
        ]);
        values
    }
    pub(in super::super) fn gameplay_digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"fm27-tempo-known-siblings-v1\0");
        hash.update(self.integer_setting.to_le_bytes());
        hash.update(self.named);
        hash.update(self.retained_player_values);
        hash.update([u8::from(self.sync_present), self.slot_count, self.selector]);
        hash.update([u8::from(self.workflow.is_some())]);
        if let Some(workflow) = &self.workflow {
            hash.update(workflow.digest());
        }
        // This unclassified workflow flag is retained as observed dependency,
        // not silently discarded or advertised as gameplay/cache-only state.
        hash.update(self.club_id.to_le_bytes());
        hash.update(self.recruitment_flags.to_le_bytes());
        hash.finalize().into()
    }
}

fn empty_owned_vector(memory: &mut NativeAccess, header: u64, width: u64) -> Result<(), String> {
    let begin = memory.u64(header)?;
    let end = memory.u64(add(header, 8)?)?;
    let capacity = memory.u64(add(header, 16)?)?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Reversed sibling vector capacity")?;
    if begin != end
        || !allocated.is_multiple_of(width)
        || allocated / width > 256
        || (allocated != 0 && (begin == 0 || !begin.is_multiple_of(8)))
    {
        return Err("This Tempo subset requires unchanged empty sibling value collections".into());
    }
    // The zero-used lane still stores its owning end/header during ordinary
    // assignment. Empty is not a claim of read-only or unbounded capacity.
    memory.writable(header, 24)?;
    if allocated != 0 {
        memory.writable(begin, allocated as usize)?;
    }
    Ok(())
}

fn literal_type(code: &[u8]) -> Result<u32, String> {
    if code.len() != 8 {
        return Err("Short native news type getter".into());
    }
    let first = u32::from_le_bytes(code[..4].try_into().expect("Fixed getter"));
    let second = u32::from_le_bytes(code[4..].try_into().expect("Fixed return"));
    if first & 0xffe0_001f != 0x5280_0000 || second != 0xd65f_03c0 {
        return Err("Unknown native news type getter; no event method may be invoked".into());
    }
    Ok((first >> 5) & 0xffff)
}

fn no_induction_news(memory: &mut NativeAccess, base: u64, human: u64) -> Result<(), String> {
    let owner = pointer(memory.u64(add(human, EFFECTS.manager_news)?)?)?;
    for news in vector(memory, owner, MAX_NEWS)? {
        if news == 0 {
            continue;
        }
        pointer(news)?;
        let vptr = pointer(memory.u64(news)?)?;
        let getter = memory.u64(add(vptr, 0x128)?)?;
        if getter == 0 || !getter.is_multiple_of(4) {
            return Err("Native news type getter has an invalid instruction address".into());
        }
        // Every inspected getter must have the exact constant-tag ABI; a
        // dynamic/unknown implementation makes this branch unavailable.
        memory.executable(getter, 8)?;
        let tag = literal_type(&memory.bytes(getter, 8)?)?;
        if getter < base || tag == SELECTED_NEWS {
            return Err(
                "A tactic onboarding workflow is pending or its type identity is unavailable"
                    .into(),
            );
        }
    }
    if memory.u64(add(human, EFFECTS.manager_news)?)? != owner {
        return Err("Native onboarding workflow owner changed during preflight".into());
    }
    Ok(())
}

fn pruning_prelude(
    memory: &mut NativeAccess,
    base: u64,
    team: u64,
    hash: &mut Sha256,
) -> Result<bool, String> {
    let data = pointer(memory.u64(add(team, 0xa0)?)?)?;
    let block = memory.u64(add(data, 0xb0)?)?;
    hash.update(data.to_le_bytes());
    hash.update(block.to_le_bytes());
    if block == 0 {
        return Ok(false);
    }
    pointer(block)?;
    let rules = pointer(memory.u64(add(base, 0x56d57d0)?)?)?;
    profile(memory, base, rules, 0x5690ae0, 0x5691330)?;
    if memory.u64(add(base, 0x5690b10)?)? != add(base, 0x1bdbc08)? {
        return Err(
            "The real rules manager no longer has its admitted passive pruning policy".into(),
        );
    }
    memory.tactic_code(
        base,
        0x1bdbc08,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    )?;
    hash.update(rules.to_le_bytes());
    let index = memory.i32(add(block, 0x50)?)?;
    hash.update(index.to_le_bytes());
    if index < 0 {
        return Ok(false);
    }
    if memory.u8(add(base, MODE)?)? != 0 {
        return Err("Pruning source requires the same actual ordinary database mode".into());
    }
    let table = pointer(memory.u64(add(base, PERSON_TABLE)?)?)?;
    profile(memory, base, table, 0x55a19b8, 0x55a3058)?;
    let mut header = add(table, LAYOUT.fast)?;
    for route in 0..2 {
        let raw = memory.bytes(header, 16)?;
        let begin = u64::from_le_bytes(
            raw[..8]
                .try_into()
                .map_err(|_| "Short Person database header")?,
        );
        let end = u64::from_le_bytes(
            raw[8..]
                .try_into()
                .map_err(|_| "Short Person database header")?,
        );
        let length = end
            .checked_sub(begin)
            .filter(|bytes| bytes.is_multiple_of(8) && bytes / 8 <= MAX_ROWS)
            .ok_or("Invalid actual pruning Person database extent")?;
        if length != 0 {
            pointer(begin)?;
        }
        hash.update(header.to_le_bytes());
        hash.update(&raw);
        if (index as u64) < length / 8 {
            let row = memory.u64(add(begin, index as u64 * 8)?)?;
            if row != 0 {
                pointer(row)?;
            }
            hash.update(row.to_le_bytes());
            if memory.bytes(header, 16)? != raw {
                return Err("The actual pruning database route changed while observed".into());
            }
            //2b569a8 only null-tests this reference; it calls no actor method.
            return Ok(row != 0);
        }
        if route == 0 {
            header = pointer(memory.u64(add(table, LAYOUT.fallback)?)?)?;
        }
    }
    Ok(false)
}

fn no_pruning(
    memory: &mut NativeAccess,
    base: u64,
    team: u64,
    snapshot: u64,
) -> Result<[u8; 32], String> {
    let owner = pointer(memory.u64(add(team, EFFECTS.team_owner)?)?)?;
    let header = add(snapshot, 0x1c8)?;
    let begin = memory.u64(header)?;
    let end = memory.u64(add(header, 8)?)?;
    let extent = end
        .checked_sub(begin)
        .ok_or("Reversed retained-player list")?;
    if !extent.is_multiple_of(4)
        || extent / 4 > 128
        || (extent != 0 && (begin == 0 || !begin.is_multiple_of(4)))
    {
        return Err("Retained-player list exceeds its fixed bound".into());
    }
    let values = if extent == 0 {
        Vec::new()
    } else {
        memory.bytes(begin, extent as usize)?
    };
    let mut hash = Sha256::new();
    hash.update(b"fm27-tempo-no-foreign-pruning-v1\0");
    let active = pruning_prelude(memory, base, team, &mut hash)?;
    for value in values.as_chunks::<4>().0 {
        let index = i32::from_le_bytes(*value);
        hash.update(index.to_le_bytes());
        // The normal helper deliberately skips negative/absent/non-player
        // rows. Conservatively require ordinary concrete PLAYER references
        // rather than following arbitrary native virtual getters.
        if index < 0 || !active {
            continue;
        }
        let person = db_row(
            memory,
            base,
            PERSON_TABLE,
            0x55a19b8,
            0x55a3058,
            index as u32,
        )?;
        if memory.u32(add(person, LAYOUT.row_index)?)? != index as u32
            || memory.u32(add(person, LAYOUT.row_uid)?)? == 0
        {
            return Err(
                "Retained-player row identity differs from its selected native index".into(),
            );
        }
        if memory.u64(person)? != add(base, PLAYER_PERSON_VPTR)?
            || memory.u64(add(base, PLAYER_PERSON_VPTR - 0x660)?)? as i64 != -(PLAYER_PERSON as i64)
            || memory.u64(add(base, PLAYER_PERSON_VPTR + 0x650)?)? != add(base, 0xd5c3ec)?
            || memory.u64(add(base, PLAYER_PERSON_VPTR + 0x230)?)? != add(base, 0xd5c578)?
            || memory.u64(add(base, PLAYER_PERSON_VPTR - 0x240)?)? as i64 != -(PLAYER_PERSON as i64)
        {
            return Err("Retained player has an unsupported concrete team getter profile".into());
        }
        let player = person
            .checked_sub(PLAYER_PERSON)
            .ok_or("Invalid retained PLAYER base")?;
        profile(memory, base, player, PLAYER_VPTR, PLAYER_RTTI)?;
        if memory.u64(add(base, PLAYER_VPTR - 0x18)?)? != PLAYER_PERSON {
            return Err("Retained PLAYER/PERSON virtual-base relationship changed".into());
        }
        let current = pointer(memory.u64(add(player, EFFECTS.player_current_team)?)?)?;
        profile(
            memory,
            base,
            current,
            super::super::TEAM_VPTR,
            super::super::TEAM_RTTI,
        )?;
        if memory.u8(add(current, LAYOUT.team_national)?)? != 0
            || memory.u64(add(current, EFFECTS.team_owner)?)? != owner
        {
            return Err("Normal Tempo persistence would prune foreign-owner player values".into());
        }
        hash.update(memory.u32(add(person, LAYOUT.row_uid)?)?.to_le_bytes());
    }
    if memory.u64(header)? != begin || memory.u64(add(header, 8)?)? != end {
        return Err("Retained-player source changed during preflight".into());
    }
    Ok(hash.finalize().into())
}

fn sample(
    scope: &mut EngineScope,
    source: &SourceSample,
    projection: &super::super::VerifiedTacticProjection,
) -> Result<Observation, String> {
    source.check_frame(scope)?;
    if projection.frame != scope.frame_identity() || projection.db_team != source.team {
        return Err("Native sibling projection belongs to another callback/Team".into());
    }
    scope.check_idle()?;
    let memory = scope.memory();
    let base = source.base;
    let model = projection.model;
    let session = source
        .session
        .as_ref()
        .ok_or("Tempo requires an existing normal tactic session")?;
    if session.queued_mode != 0
        || (session.block_enabled == 1 && session.block_flags & 1 != 0)
        || session.snapshot != source.stored
    {
        return Err("Normal tactic session has queued, blocked or different gameplay state".into());
    }
    // Pin the actual existing-human resolver branch used by all sibling
    // setters. No missing profile can be created by this admitted subset.
    if memory.u64(add(source.team, LAYOUT.team_manager)?)? != source.human
        || memory.u64(add(base, HUMAN_PRIMARY - 0x20)?)? != PERSON_TO_HUMAN
        || memory.u64(add(base, HUMAN_PERSON + 0x1b0)?)? != add(base, 0x1300058)?
        || memory.u64(add(base, HUMAN_PERSON + 0x6f0)?)? != add(base, 0x1300074)?
        || memory.u64(add(source.profile, LAYOUT.profile_owner)?)? != source.human
    {
        return Err(
            "Normal sibling setters do not resolve the existing current human profile".into(),
        );
    }
    for (stored, current, width) in [
        (EFFECTS.profile_slots, EFFECTS.model_slots, 8),
        (EFFECTS.profile_records, EFFECTS.model_records, 8),
        (
            EFFECTS.profile_secondary_named,
            EFFECTS.model_secondary_named,
            0x98,
        ),
    ] {
        empty_owned_vector(memory, add(source.profile, stored)?, width)?;
        empty_owned_vector(memory, add(model, current)?, width)?;
    }
    //2ecd4f0 copies these actual session extensions before its normal commit.
    // A plain-session match alone cannot certify that no unrelated own rows
    // would be destroyed/overwritten. Keep the first genuinely empty lane.
    empty_owned_vector(memory, add(session.address, 0x3558)?, 8)?;
    empty_owned_vector(memory, add(session.address, 0x3570)?, 8)?;
    let team_index = memory.u32(add(source.team, LAYOUT.row_index)?)?;
    let integer = tree(
        memory,
        add(source.profile, EFFECTS.profile_integer_tree)?,
        0x1c,
        team_index,
    )?
    .ok_or("Normal tactic integer setting must pre-exist")?;
    let override_node = tree(
        memory,
        add(source.profile, LAYOUT.profile_override_tree)?,
        0x1c,
        team_index,
    )?
    .ok_or("Normal tactic Boolean setting must pre-exist")?;
    let integer_setting = memory.u32(add(integer, 0x20)?)?;
    memory.writable(add(integer, 0x20)?, 4)?;
    memory.writable(add(override_node, 0x20)?, 1)?;
    if integer_setting != memory.u32(add(model, EFFECTS.model_integer)?)?
        || integer_setting != memory.u32(add(session.address, 0x35ac)?)?
        || memory.u8(add(override_node, 0x20)?)? != 0
    {
        return Err("Normal Tempo action would overwrite an unrelated persistent setting".into());
    }
    let named =
        super::super::dependencies::read_named_digest(memory, add(model, EFFECTS.model_named)?)?;
    super::super::dependencies::named_owner(memory, add(model, EFFECTS.model_named)?)?;
    super::super::dependencies::named_owner(memory, add(source.profile, EFFECTS.profile_named)?)?;
    if named
        != super::super::dependencies::read_named_digest(
            memory,
            add(source.profile, EFFECTS.profile_named)?,
        )?
    {
        return Err(
            "Projected named tactics differ from the current persistent named values".into(),
        );
    }
    let slot_count =
        u8::try_from(source.stored.slots.len()).map_err(|_| "Invalid stored tactic count")?;
    let selector =
        u8::try_from(source.stored.selector).map_err(|_| "Invalid stored tactic selector")?;
    let data = pointer(memory.u64(add(source.human, EFFECTS.manager_data)?)?)?;
    let sync = memory.u64(add(data, EFFECTS.current_slot_sync)?)?;
    if sync != 0 {
        pointer(sync)?;
        memory.writable(add(sync, EFFECTS.sync_count)?, 2)?;
        if memory.u8(add(sync, EFFECTS.sync_count)?)? != slot_count
            || memory.u8(add(sync, EFFECTS.sync_selector)?)? != selector
        {
            return Err(
                "Normal slot synchronization would change an unrelated current selection".into(),
            );
        }
    }
    no_induction_news(memory, base, source.human)?;
    let retained_player_values =
        no_pruning(memory, base, source.team, add(source.team_node, 0x28)?)?;
    let club = pointer(memory.u64(add(source.team, EFFECTS.team_owner)?)?)?;
    let club_id = memory.u32(add(club, LAYOUT.row_uid)?)?;
    if club_id == 0 || club_id == u32::MAX {
        return Err("Normal recruitment refresh has no real current Club UID".into());
    }
    // Normal2ecd870..888 unconditionally dereferences this owner for the
    //admitted FullContract Team. Missing ClubData is an unavailable branch,
    //not an absent optional effect.
    let club_data = pointer(memory.u64(add(club, EFFECTS.club_data)?)?)?;
    let recruitment_flags = memory.u64(add(club_data, EFFECTS.recruitment_flags)?)?;
    memory.writable(add(club_data, EFFECTS.recruitment_flags)?, 8)?;
    // The first dispatch subset separately proves2cabfb8 returns no applicable
    //history, so2cf61e4 returns BEFORE aggregate/actor/conversation callbacks.
    // Do not pretend that an unobserved workflow graph was empty. Its observer
    //remains available for a later explicitly admitted present-history path.
    let workflow = None;
    scope.check_idle()?;
    Ok(Observation {
        frame: scope.frame_identity(),
        integer_setting,
        named,
        retained_player_values,
        club_id,
        recruitment_flags,
        sync_present: sync != 0,
        slot_count,
        selector,
        workflow,
    })
}

pub(super) fn inspect(
    scope: &mut EngineScope,
    source: &SourceSample,
    projection: &super::super::VerifiedTacticProjection,
) -> Result<Observation, String> {
    code(scope)?;
    let history = history::NoApplicableHistory::inspect(scope, source)?;
    let normal_inputs =
        super::super::snapshot_shape::NormalConstructorInputs::source(scope, source)?;
    let named_ranges = {
        let memory = scope.memory();
        let stored = super::super::dependencies::named_owner(
            memory,
            add(source.profile, EFFECTS.profile_named)?,
        )?;
        let projected = super::super::dependencies::named_owner(
            memory,
            add(projection.model, EFFECTS.model_named)?,
        )?;
        if let (Some(a), Some(b)) = (stored, projected) {
            if a.0 < b.1 && b.0 < a.1 {
                return Err(
                    "Stored and projected named tactics share a mutable record allocation".into(),
                );
            }
        }
        [stored, projected]
    };
    for shape in [
        super::super::snapshot_shape::EncoderShape::source(scope, source)?,
        super::super::snapshot_shape::EncoderShape::session(scope, source)?,
        super::super::snapshot_shape::EncoderShape::projection(scope, projection)?,
    ] {
        for range in named_ranges.into_iter().flatten() {
            shape.excludes(range)?;
        }
    }
    let before = sample(scope, source, projection)?;
    let after = sample(scope, source, projection)?;
    normal_inputs.recheck(scope)?;
    history.recheck(scope, source)?;
    if before != after {
        return Err("Known normal tactic sibling values changed during preflight".into());
    }
    Ok(after)
}

/// New direct lane: the caller already holds a fresh complete H observation.
/// Reuse its same-frame ownership proof, never rerun the default constructor
/// input graph as part of every sibling read. The actual source/session and
/// mutable global/history/workflow observations below remain fresh. Genuine
/// constructor inputs are separately owned/rechecked by CopyInputs.
pub(super) fn inspect_current(
    scope: &mut EngineScope,
    source: &SourceSample,
    projection: &super::super::VerifiedTacticProjection,
    model: &super::super::model_shape::ModelCopyShape,
    sources: &super::super::canonical::SourceObservations,
) -> Result<Observation, String> {
    model.check_root(scope, projection.model)?;
    sources.check(scope, source)?;
    code(scope)?;
    let history = history::NoApplicableHistory::inspect(scope, source)?;
    let ranges = {
        let memory = scope.memory();
        let stored = super::super::dependencies::named_owner(
            memory,
            add(source.profile, EFFECTS.profile_named)?,
        )?;
        let projected = super::super::dependencies::named_owner(
            memory,
            add(projection.model, EFFECTS.model_named)?,
        )?;
        if let (Some(a), Some(b)) = (stored, projected) {
            if a.0 < b.1 && b.0 < a.1 {
                return Err("Actual Stored and H named owners overlap".into());
            }
        }
        [stored, projected]
    };
    if let Some(stored_named) = ranges[0] {
        model.excludes_foreign_range(scope, stored_named)?;
    }
    for shape in sources.shapes() {
        model.independent_of_snapshot(scope, shape)?;
        for range in ranges.into_iter().flatten() {
            shape.excludes(range)?;
        }
        shape.require_writable(scope)?;
    }
    let actual_session = source
        .session
        .as_ref()
        .ok_or("Missing actual synchronous tactic session")?;
    scope.memory().writable(actual_session.address, 0x35b8)?;
    let before = sample(scope, source, projection)?;
    let after = sample(scope, source, projection)?;
    history.recheck(scope, source)?;
    if before != after {
        return Err("Actual synchronous sibling values changed during observation".into());
    }
    Ok(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn onboarding_type_is_read_from_fixed_constant_code_and_never_invoked() {
        let mut getter = [0u8; 8];
        getter[..4].copy_from_slice(&(0x52800000u32 | (SELECTED_NEWS << 5)).to_le_bytes());
        getter[4..].copy_from_slice(&0xd65f03c0u32.to_le_bytes());
        assert_eq!(literal_type(&getter).unwrap(), SELECTED_NEWS);
        getter[0] |= 1;
        assert!(literal_type(&getter).is_err());
        assert!(literal_type(&getter[1..]).is_err());
    }
}
