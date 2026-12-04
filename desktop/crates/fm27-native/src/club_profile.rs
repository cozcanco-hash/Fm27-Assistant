//! Closed native Club profile scalars, using the existing finance ownership
//! witness and the normal game's Club model setter. No getter, allocator,
//! address, event, property or collection path is accepted from wire input.
//! Static authority: work/fm27-club-profile-write-20261108/.
use crate::{
    engine_queue::EngineScope,
    finance_edits::{self, ProfileOwner},
    native_access::NativeAccess,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const CLUB_SETTER: u64 = 0xe374e8;
const CLUB_SETTER_BYTES: usize = 56056;
const CLUB_SETTER_SHA: &str = "86401a59a79545e565a6ef78ee5be614190d7e5aa3fec642c4695f7a69a02cea";
const CLUB_GETTER: u64 = 0xe476c4;
const CLUB_GETTER_BYTES: usize = 61740;
const CLUB_GETTER_SHA: &str = "2f699c5ea61196a0574f8bb68a8b1eaff89bc6c2b0a50df84b03418081c2c5b1";
const FACILITY_SETTER: u64 = 0xdeaec8;
const FACILITY_SETTER_BYTES: usize = 22908;
const FACILITY_SETTER_SHA: &str =
    "8df7ae0ab0695c0851a40087c8c863b2a7479eacc030def199db5a87c2e1ec66";
const MODULE_SLOT: u64 = 0x56d2ce8;
const MODULE_VPTR: u64 = 0x55df850;
const MODULE_RTTI: u64 = 0x55dfa30;
const MODULE_GATE: u64 = 0x1fc7914;
const MODULE_PREHOOK: u64 = 0x1fae260;
const MODULE_PREHOOK_BYTES: usize = 4728;
const MODULE_PREHOOK_SHA: &str = "7a27dc8415592130e0d624964430061a6cbe1a2ace74db855fc7aee978a38d67";
const FINANCE_VPTR: u64 = 0x559df18;
const FINANCE_ACTIVE: u64 = 0xeb8174;
const TEAM_VPTR: u64 = 0x55c2e40;
const TEAM_RTTI: u64 = 0x55c3088;
const TEAM_TABLE: u64 = 0x56d2db0;
const TEAM_TABLE_VPTR: u64 = 0x55a1c88;
const TEAM_TABLE_RTTI: u64 = 0x55a30e8;
const REPUTATION_NORMALIZER: u64 = 0x175cfc8;
const REPUTATION_NORMALIZER_BYTES: usize = 516;
const REPUTATION_NORMALIZER_SHA: &str =
    "6ebdd212201c6d8b5353d5ee5e0db9542e1926aac25a2db990b0d245f7641864";
const GAME_MODE: u64 = 0x56d4987;
const GAME_TYPE: u64 = 0x56d4951;
const TABLE_MODE: u64 = 0x56d34e0;
const DATA_START: u64 = 0x118;
const FINANCE_START: u64 = 0x898;
const REPUTATION_START: u64 = 0xa0;
const BLOCK_BYTES: usize = 32;
const MAX_ROWS: u64 = 1_000_000;
const MAX_TEAMS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Reputation,
    Training,
    YouthFacilities,
    YouthCoaching,
    YouthRecruitment,
    YouthImportance,
    Corporate,
}
impl Field {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "clubReputation" => Ok(Self::Reputation),
            "clubTrainingFacilities" => Ok(Self::Training),
            "clubYouthFacilities" => Ok(Self::YouthFacilities),
            "clubYouthCoaching" => Ok(Self::YouthCoaching),
            "clubYouthRecruitment" => Ok(Self::YouthRecruitment),
            "clubYouthImportance" => Ok(Self::YouthImportance),
            "clubCorporateFacilities" => Ok(Self::Corporate),
            _ => Err("Unsupported fixed native Club profile field".into()),
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Reputation => "clubReputation",
            Self::Training => "clubTrainingFacilities",
            Self::YouthFacilities => "clubYouthFacilities",
            Self::YouthCoaching => "clubYouthCoaching",
            Self::YouthRecruitment => "clubYouthRecruitment",
            Self::YouthImportance => "clubYouthImportance",
            Self::Corporate => "clubCorporateFacilities",
        }
    }
    pub(crate) fn is_reputation(self) -> bool {
        self == Self::Reputation
    }
    pub(crate) fn accepts_observed(self, value: i32) -> bool {
        match self {
            Self::Reputation => (0..=10000).contains(&value),
            Self::Training | Self::Corporate => (0..=20).contains(&value),
            _ => (-1..=20).contains(&value),
        }
    }
    pub(crate) fn accepts_requested(self, value: i32) -> bool {
        (1..=if self.is_reputation() { 10000 } else { 20 }).contains(&value)
    }
    fn property(self) -> u32 {
        match self {
            Self::Reputation => 0x43726570,
            Self::Training => 0x43746c76,
            Self::YouthFacilities => 0x43796662,
            Self::YouthCoaching => 0x43797476,
            Self::YouthRecruitment => 0x43726362,
            Self::YouthImportance => 0x4379696d,
            Self::Corporate => 0x43636661,
        }
    }
    fn getter_leaf(self) -> u64 {
        match self {
            Self::Reputation => 0xe4c2d8,
            Self::Training => 0xe4b70c,
            Self::YouthFacilities => 0xe507ac,
            Self::YouthCoaching => 0xe4f4bc,
            Self::YouthRecruitment => 0xe50618,
            Self::YouthImportance => 0xe4ff34,
            Self::Corporate => 0xe48e94,
        }
    }
    fn setter_leaf(self) -> u64 {
        match self {
            Self::Reputation => 0xe3b7f4,
            Self::Corporate => 0xe3b514,
            _ => 0xe39ef8,
        }
    }
    fn data(self) -> Option<(u64, u64)> {
        match self {
            Self::Training => Some((0x120, 0xdec820)),
            Self::YouthFacilities => Some((0x12b, 0xdec8a4)),
            Self::YouthCoaching => Some((0x12c, 0xdeb598)),
            Self::YouthRecruitment => Some((0x12d, 0xdeb0bc)),
            Self::YouthImportance => Some((0x126, 0xdec880)),
            _ => None,
        }
    }
    fn finance(self) -> Option<u64> {
        match self {
            Self::YouthCoaching => Some(0x8a6),
            Self::YouthRecruitment => Some(0x8a7),
            Self::Corporate => Some(0x8a9),
            _ => None,
        }
    }
}

fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Native Club profile address overflow".into())
}
fn pointer(address: u64) -> Result<u64, String> {
    if address == 0 || !address.is_multiple_of(8) {
        Err("Invalid native Club profile pointer".into())
    } else {
        Ok(address)
    }
}
fn profile(
    memory: &mut NativeAccess,
    base: u64,
    object: u64,
    vptr: u64,
    rtti: u64,
) -> Result<(), String> {
    let actual = memory.u64(object)?;
    if actual != add(base, vptr)?
        || memory.u64(
            actual
                .checked_sub(16)
                .ok_or("Club profile header underflow")?,
        )? != 0
        || memory.u64(actual.checked_sub(8).ok_or("Club profile RTTI underflow")?)?
            != add(base, rtti)?
    {
        return Err("Concrete native Club profile dependency changed".into());
    }
    Ok(())
}
fn code(
    memory: &mut NativeAccess,
    base: u64,
    rva: u64,
    size: usize,
    sha: &str,
) -> Result<Vec<u8>, String> {
    if size == 0 || size > 65536 {
        return Err("Native Club profile code bound is invalid".into());
    }
    let mut bytes = Vec::with_capacity(size);
    for offset in (0..size).step_by(16 * 1024) {
        let count = (size - offset).min(16 * 1024);
        let address = add(add(base, rva)?, offset as u64)?;
        memory.executable(address, count)?;
        bytes.extend(memory.bytes(address, count)?);
    }
    if format!("{:x}", Sha256::digest(&bytes)) != sha {
        return Err("Pinned native Club profile model bytes changed".into());
    }
    Ok(bytes)
}

/// Comparison-prefix interpretation only, stopped before any game data load,
/// carrier extraction or native call. This never executes target instructions.
fn selector_leaf(
    bytes: &[u8],
    base: u64,
    start: u64,
    property_register: u32,
    property: u32,
) -> Result<u64, String> {
    let mut registers = [0u32; 32];
    registers[property_register as usize] = property;
    let mut comparison = None;
    let mut pc = usize::try_from(start - base).map_err(|_| "Club selector underflow")?;
    for _ in 0..400 {
        let word = u32::from_le_bytes(
            bytes
                .get(pc..pc + 4)
                .and_then(|v| v.try_into().ok())
                .ok_or("Club selector left bounded code")?,
        );
        let op = word & 0xff800000;
        if matches!(op, 0x52800000 | 0x72800000 | 0x12800000) {
            let register = (word & 31) as usize;
            if register != 8 {
                return Ok(base + pc as u64);
            }
            let shift = ((word >> 21) & 3) * 16;
            if shift > 16 {
                return Err("Club selector move width changed".into());
            }
            let value = ((word >> 5) & 65535) << shift;
            registers[register] = match op {
                0x52800000 => value,
                0x72800000 => (registers[register] & !(65535 << shift)) | value,
                _ => !value,
            };
            pc += 4;
        } else if word & 0xffe0fc1f == 0x6b00001f {
            if (word >> 5) & 31 != property_register || (word >> 16) & 31 != 8 {
                return Err("Club selector comparison changed".into());
            }
            comparison = Some((property as i32).cmp(&(registers[8] as i32)));
            pc += 4;
        } else if word & 0xff000010 == 0x54000000 {
            use std::cmp::Ordering;
            let current = comparison.ok_or("Club selector has no comparison")?;
            let take = match word & 15 {
                0 => current == Ordering::Equal,
                1 => current != Ordering::Equal,
                12 => current == Ordering::Greater,
                13 => current != Ordering::Greater,
                _ => return Err("Unsupported Club selector condition".into()),
            };
            let displacement = ((((word >> 5) & 0x7ffff) as i32) << 13) >> 11;
            pc = if take {
                usize::try_from(pc as i64 + i64::from(displacement))
                    .map_err(|_| "Club selector branch underflow")?
            } else {
                pc + 4
            };
        } else if word & 0xfc000000 == 0x14000000 {
            let displacement = (((word & 0x3ffffff) as i32) << 6) >> 4;
            pc = usize::try_from(pc as i64 + i64::from(displacement))
                .map_err(|_| "Club selector branch underflow")?;
        } else {
            return Ok(base + pc as u64);
        }
    }
    Err("Club selector exceeded its bounded tree".into())
}

fn proofs(scope: &mut EngineScope, field: Field, write: bool) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    memory.executable(add(base, MODULE_GATE)?, 8)?;
    memory.executable(add(base, FINANCE_ACTIVE)?, 8)?;
    let hook = code(
        memory,
        base,
        MODULE_PREHOOK,
        MODULE_PREHOOK_BYTES,
        MODULE_PREHOOK_SHA,
    )?;
    if selector_leaf(
        &hook,
        MODULE_PREHOOK,
        MODULE_PREHOOK + 0x24,
        2,
        field.property(),
    )? != 0x1fae95c
        || memory.u32(add(base, MODULE_GATE)?)? != 0x52800000
        || memory.u32(add(base, MODULE_GATE + 4)?)? != 0xd65f03c0
        || memory.u32(add(base, FINANCE_ACTIVE)?)? != 0x52800020
        || memory.u32(add(base, FINANCE_ACTIVE + 4)?)? != 0xd65f03c0
    {
        return Err("Native Club module or active-finance pure gate changed".into());
    }
    if write {
        let bytes = code(
            memory,
            base,
            CLUB_SETTER,
            CLUB_SETTER_BYTES,
            CLUB_SETTER_SHA,
        )?;
        if selector_leaf(&bytes, CLUB_SETTER, 0xe37554, 22, field.property())?
            != field.setter_leaf()
        {
            return Err("Club model property selects another native route".into());
        }
    } else {
        let bytes = code(
            memory,
            base,
            CLUB_GETTER,
            CLUB_GETTER_BYTES,
            CLUB_GETTER_SHA,
        )?;
        if selector_leaf(&bytes, CLUB_GETTER, 0xe476f8, 1, field.property())? != field.getter_leaf()
        {
            return Err("Club getter property selects another native field".into());
        }
    }
    if let Some((offset, leaf)) = field.data() {
        let bytes = code(
            memory,
            base,
            FACILITY_SETTER,
            FACILITY_SETTER_BYTES,
            FACILITY_SETTER_SHA,
        )?;
        if selector_leaf(&bytes, FACILITY_SETTER, 0xdeaef4, 2, field.property())? != leaf {
            return Err("Facility property selects another native byte".into());
        }
        let getter = field.getter_leaf();
        if memory.u32(add(base, getter)?)? != 0xf9408288
            || memory.u32(add(base, getter + 4)?)? != (0x39c00113 | ((offset as u32) << 10))
        {
            return Err("Native facility direct read offset changed".into());
        }
    }
    if field.is_reputation() {
        code(
            memory,
            base,
            REPUTATION_NORMALIZER,
            REPUTATION_NORMALIZER_BYTES,
            REPUTATION_NORMALIZER_SHA,
        )?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DataBlock {
    pointer: u64,
    bytes: [u8; BLOCK_BYTES],
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReputationState {
    teams_header: u64,
    teams_begin: u64,
    teams_end: u64,
    teams: Vec<u64>,
    team: u64,
    table: u64,
    table_header: u64,
    table_begin: u64,
    table_end: u64,
    table_slot: u64,
    table_mode: u8,
    uid: u32,
    index: u32,
    kind: u8,
    national: u8,
    club: u64,
    adjustment_flags: u8,
    game_type: u8,
    bytes: [u8; BLOCK_BYTES],
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    owner: ProfileOwner,
    module: u64,
    mode: u8,
    data: Option<DataBlock>,
    finance: [u8; BLOCK_BYTES],
    reputation: Option<ReputationState>,
}
impl Sample {
    fn raw(&self, field: Field) -> Result<i32, String> {
        if field.is_reputation() {
            let state = self
                .reputation
                .as_ref()
                .ok_or("Club primary Team reputation is unavailable")?;
            let at = (0xa8 - REPUTATION_START) as usize;
            return Ok(i32::from(i16::from_le_bytes([
                state.bytes[at],
                state.bytes[at + 1],
            ])));
        }
        if let Some((offset, _)) = field.data() {
            let data = self
                .data
                .as_ref()
                .ok_or("Native Club facilities record is unavailable")?;
            return Ok(i32::from(data.bytes[(offset - DATA_START) as usize] as i8));
        }
        let offset = field
            .finance()
            .ok_or("Unsupported native Club profile value")?;
        Ok(i32::from(self.finance[(offset - FINANCE_START) as usize]))
    }
    fn can_edit(&self, field: Field) -> bool {
        let Ok(value) = self.raw(field) else {
            return false;
        };
        if self.mode != 1 || !field.accepts_requested(value) {
            return false;
        }
        if let Some(state) = self.reputation.as_ref() {
            if state.game_type == 2
                || state.adjustment_flags & 4 != 0
                || state.kind != 0
                || state.national != 0
                || state.club != self.owner.club()
                || state.teams.first() != Some(&state.team)
            {
                return false;
            }
        }
        if field.data().is_some() {
            if let Some(offset) = field.finance() {
                return i32::from(self.finance[(offset - FINANCE_START) as usize] as i8) == value;
            }
        }
        true
    }
    fn guard(&self, field: Field) -> Result<String, String> {
        let mut hash = Sha256::new();
        hash.update(b"fm27-closed-club-profile/v1");
        hash.update(self.owner.guard()?.as_bytes());
        hash.update(field.name().as_bytes());
        for value in [
            self.module,
            u64::from(self.mode),
            self.data.as_ref().map_or(0, |data| data.pointer),
        ] {
            hash.update(value.to_le_bytes());
        }
        if let Some(r) = &self.reputation {
            for value in [
                r.teams_header,
                r.teams_begin,
                r.teams_end,
                r.team,
                r.table,
                r.table_header,
                r.table_begin,
                r.table_end,
                r.table_slot,
                u64::from(r.table_mode),
                u64::from(r.uid),
                u64::from(r.index),
                u64::from(r.kind),
                u64::from(r.national),
                r.club,
                u64::from(r.adjustment_flags),
                u64::from(r.game_type),
            ] {
                hash.update(value.to_le_bytes());
            }
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}

fn read_reputation(
    memory: &mut NativeAccess,
    owner: &ProfileOwner,
) -> Result<ReputationState, String> {
    let base = owner.base();
    let club = owner.club();
    let teams_header = add(club, 0x18)?;
    let teams_begin = pointer(memory.u64(teams_header)?)?;
    let teams_end = pointer(memory.u64(add(teams_header, 8)?)?)?;
    let size = teams_end
        .checked_sub(teams_begin)
        .ok_or("Club Team vector is reversed")?;
    if size == 0 || !size.is_multiple_of(8) || size / 8 > MAX_TEAMS as u64 {
        return Err("Club primary Team vector is outside its closed bounds".into());
    }
    let mut teams = Vec::with_capacity((size / 8) as usize);
    for index in 0..size / 8 {
        teams.push(memory.u64(add(teams_begin, index * 8)?)?);
    }
    let team = pointer(teams[0])?;
    profile(memory, base, team, TEAM_VPTR, TEAM_RTTI)?;
    if memory.u64(add(team, 0x30)?)? != club {
        return Err(
            "Club primary Team belongs to another Club; normalizer inverse unavailable".into(),
        );
    }
    let table = pointer(memory.u64(add(base, TEAM_TABLE)?)?)?;
    profile(memory, base, table, TEAM_TABLE_VPTR, TEAM_TABLE_RTTI)?;
    let table_mode = memory.u8(add(base, TABLE_MODE)?)?;
    let table_header = if table_mode & 1 == 0 {
        add(table, 0x68)?
    } else {
        pointer(memory.u64(add(table, 0x88)?)?)?
    };
    let table_begin = pointer(memory.u64(table_header)?)?;
    let table_end = pointer(memory.u64(add(table_header, 8)?)?)?;
    let count = table_end
        .checked_sub(table_begin)
        .filter(|n| n.is_multiple_of(8))
        .ok_or("Native Team table is reversed")?
        / 8;
    let index = memory.u32(add(team, 8)?)?;
    let uid = memory.u32(add(team, 0xc)?)?;
    if count == 0
        || count > MAX_ROWS
        || u64::from(index) >= count
        || uid == 0
        || uid > i32::MAX as u32
    {
        return Err("Club primary Team UID/index has no bounded native owner".into());
    }
    let table_slot = add(table_begin, u64::from(index) * 8)?;
    if memory.u64(table_slot)? != team {
        return Err("Club primary Team differs from its native database row".into());
    }
    Ok(ReputationState {
        teams_header,
        teams_begin,
        teams_end,
        teams,
        team,
        table,
        table_header,
        table_begin,
        table_end,
        table_slot,
        table_mode,
        uid,
        index,
        kind: memory.u8(add(team, 0x28)?)?,
        national: memory.u8(add(team, 0x2f)?)?,
        club,
        adjustment_flags: memory.u8(add(table, 0x62)?)?,
        game_type: memory.u8(add(base, GAME_TYPE)?)?,
        bytes: memory
            .bytes(add(team, REPUTATION_START)?, BLOCK_BYTES)?
            .try_into()
            .map_err(|_| "Short native Team reputation neighbourhood")?,
    })
}
fn sample(scope: &mut EngineScope, uid: u32, index: u32, field: Field) -> Result<Sample, String> {
    scope.check_idle()?;
    let owner = finance_edits::profile_owner(scope, uid, index)?;
    let base = owner.base();
    let memory = scope.memory();
    let module = pointer(memory.u64(add(base, MODULE_SLOT)?)?)?;
    profile(memory, base, module, MODULE_VPTR, MODULE_RTTI)?;
    if memory.u64(add(add(base, MODULE_VPTR)?, 0x38)?)? != add(base, MODULE_GATE)?
        || memory.u64(add(add(base, MODULE_VPTR)?, 0xb8)?)? != add(base, MODULE_PREHOOK)?
        || memory.u64(add(add(base, FINANCE_VPTR)?, 0x40)?)? != add(base, FINANCE_ACTIVE)?
    {
        return Err("Native Club model module slots changed".into());
    }
    let data = memory.u64(add(owner.club(), 0x100)?)?;
    let data = if data == 0 {
        None
    } else {
        pointer(data)?;
        Some(DataBlock {
            pointer: data,
            bytes: memory
                .bytes(add(data, DATA_START)?, BLOCK_BYTES)?
                .try_into()
                .map_err(|_| "Short native facilities neighbourhood")?,
        })
    };
    let reputation = if field.is_reputation() {
        Some(read_reputation(memory, &owner)?)
    } else {
        None
    };
    let result = Sample {
        module,
        mode: memory.u8(add(base, GAME_MODE)?)?,
        data,
        finance: memory
            .bytes(add(owner.finance(), FINANCE_START)?, BLOCK_BYTES)?
            .try_into()
            .map_err(|_| "Short native live-facilities neighbourhood")?,
        owner,
        reputation,
    };
    scope.check_idle()?;
    Ok(result)
}
fn stable(scope: &mut EngineScope, uid: u32, index: u32, field: Field) -> Result<Sample, String> {
    let a = sample(scope, uid, index, field)?;
    let b = sample(scope, uid, index, field)?;
    if a != b {
        return Err("Native Club profile changed during independent inspection".into());
    }
    Ok(b)
}

pub(crate) fn inspect(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
    field: Field,
) -> Result<Value, String> {
    proofs(scope, field, false)?;
    let observed = stable(scope, uid, index, field)?;
    let value = observed.raw(field)?;
    if !field.accepts_observed(value) {
        return Err("Native Club profile value is outside its exact unit domain".into());
    }
    let mut result = json!({"phase":"ready","field":field.name(),"clubId":uid,"clubIndex":index,"value":value,"nativeValue":value,"guard":observed.guard(field)?,"canEdit":observed.can_edit(field)});
    result[if field.is_reputation() {
        "directReputationUnits"
    } else {
        "directFacilityUnits"
    }] = json!(true);
    if field.is_reputation() {
        result["forbiddenNativeValue"] = json!(0);
    }
    Ok(result)
}

#[repr(C, align(8))]
struct IntValue {
    handler: u64,
    value: i32,
    padding: u32,
}
unsafe extern "C" {
    fn fm27_model_set_u8_noexcept(
        entry: usize,
        owner: *mut std::ffi::c_void,
        data_id: u32,
        carrier: *const std::ffi::c_void,
        attempted: *mut u32,
        handled: *mut u32,
    ) -> u32;
}
fn dispatch(
    scope: &mut EngineScope,
    before: &Sample,
    uid: u32,
    index: u32,
    field: Field,
    requested: i32,
) -> Result<(), String> {
    let base = before.owner.base();
    let memory = scope.memory();
    code(
        memory,
        base,
        0x4403ec0,
        52,
        "ea20969dfa47a597da99f1a795dc53936e24c8ffcdbac1573b8f15b9c6570c0a",
    )?;
    if let Some((offset, _)) = field.data() {
        memory.writable(
            add(
                before
                    .data
                    .as_ref()
                    .ok_or("Missing native facilities owner")?
                    .pointer,
                offset,
            )?,
            1,
        )?;
    }
    if let Some(offset) = field.finance() {
        memory.writable(add(before.owner.finance(), offset)?, 1)?;
    }
    if let Some(rep) = &before.reputation {
        memory.writable(add(rep.team, 0xa8)?, 2)?;
    }
    let singleton = pointer(memory.u64(add(base, 0x573bba0)?)?)?;
    let handler = add(singleton, 0x28)?;
    if memory.u64(handler)? != add(base, 0x569cc88)?
        || memory.u8(add(handler, 8)?)? != 1
        || memory.u64(add(base, 0x569cc88 + 0x48)?)? != add(base, 0x4406ef8)?
    {
        return Err("Initialized native Club Int32 carrier changed".into());
    }
    let mut input = IntValue {
        handler: 0,
        value: 0,
        padding: 0,
    };
    let create: unsafe extern "C" fn(*mut IntValue, i32) -> *mut IntValue =
        unsafe { std::mem::transmute(add(base, 0x4403ec0)? as usize) };
    let value = unsafe { create(&mut input, requested) };
    if !std::ptr::eq(value, &input) || input.handler != handler || input.value != requested {
        return Err("Native Club Int32 carrier did not preserve its exact value".into());
    }
    scope.check_idle()?;
    if sample(scope, uid, index, field)? != *before {
        return Err("Native Club profile changed immediately before model dispatch".into());
    }
    // Normal fixed model route, never a direct field store or cache assignment.
    scope.check_before_scalar_write()?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u8_noexcept(
            add(base, CLUB_SETTER)? as usize,
            before.owner.club() as *mut std::ffi::c_void,
            field.property(),
            (&input as *const IntValue).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    // The existing byte return remains deliberately ignored. Completed means
    // only that a separate exact state/neighbor readback can now be attempted.
    if !crate::player_edits::model_dispatch_completed(status, attempted) {
        return Err("Club profile model call did not establish a completed result; outcome is unknown; do not retry".into());
    }
    Ok(())
}
fn preserved(before: &Sample, after: &Sample, field: Field) -> bool {
    if before.owner != after.owner || before.module != after.module || before.mode != after.mode {
        return false;
    }
    let data_offset = field
        .data()
        .map(|(offset, _)| (offset - DATA_START) as usize);
    let data = match (&before.data, &after.data) {
        (Some(a), Some(b)) => {
            a.pointer == b.pointer
                && a.bytes
                    .iter()
                    .zip(&b.bytes)
                    .enumerate()
                    .all(|(index, (a, b))| Some(index) == data_offset || a == b)
        }
        (None, None) => data_offset.is_none(),
        _ => false,
    };
    let finance_offset = field
        .finance()
        .map(|offset| (offset - FINANCE_START) as usize);
    let finance = before
        .finance
        .iter()
        .zip(&after.finance)
        .enumerate()
        .all(|(index, (a, b))| Some(index) == finance_offset || a == b);
    let reputation = match (&before.reputation, &after.reputation) {
        (Some(a), Some(b)) if field.is_reputation() => {
            let mut b = b.clone();
            b.bytes = a.bytes;
            a == &b
                && a.bytes
                    .iter()
                    .zip(&after.reputation.as_ref().expect("present").bytes)
                    .enumerate()
                    .all(|(index, (a, b))| [8, 9].contains(&index) || a == b)
        }
        (None, None) => !field.is_reputation(),
        _ => false,
    };
    data && finance && reputation
}
pub(crate) fn apply(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
    field: Field,
    expected: i32,
    requested: i32,
    guard: &str,
) -> Result<Value, String> {
    if expected == requested
        || !field.accepts_requested(expected)
        || !field.accepts_requested(requested)
    {
        return Err(
            "Club profile scalar and inverse require exact supported positive values".into(),
        );
    }
    proofs(scope, field, true)?;
    let before = stable(scope, uid, index, field)?;
    if !before.can_edit(field) || before.raw(field)? != expected || before.guard(field)? != guard {
        return Err("Club profile source, units or guarded current value changed".into());
    }
    dispatch(scope, &before, uid, index, field, requested)?;
    let after = stable(scope, uid, index, field).map_err(|_| {
        "Club profile was dispatched; independent readback is unknown; do not retry"
    })?;
    if after
        .raw(field)
        .map_err(|_| "Club profile was dispatched; native target is unavailable; do not retry")?
        != requested
        || !after.can_edit(field)
        || !preserved(&before, &after, field)
    {
        return Err("Club profile was dispatched; scalar, duplicate copy or neighbour readback disagrees; do not retry".into());
    }
    Ok(
        json!({"phase":"verified","field":field.name(),"clubId":uid,"clubIndex":index,"guard":guard,"before":expected,"after":requested,"nativeBefore":expected,"nativeAfter":requested,"nativeOwnerThread":true,"nativeReadbackVerified":true,"neighbouringFieldsPreserved":true,"accountingCountersUnchanged":true,"normalClubModelUpdate":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIELDS: [Field; 7] = [
        Field::Reputation,
        Field::Training,
        Field::YouthFacilities,
        Field::YouthCoaching,
        Field::YouthRecruitment,
        Field::YouthImportance,
        Field::Corporate,
    ];
    fn observed(field: Field) -> Sample {
        let owner = finance_edits::profile_owner_fixture();
        let mut rep = [0x55; BLOCK_BYTES];
        rep[8..10].copy_from_slice(&5000i16.to_le_bytes());
        let reputation = field.is_reputation().then(|| ReputationState {
            teams_header: owner.club() + 0x18,
            teams_begin: 0x7000_0000,
            teams_end: 0x7000_0008,
            teams: vec![0x7100_0000],
            team: 0x7100_0000,
            table: 0x7200_0000,
            table_header: 0x7200_0068,
            table_begin: 0x7300_0000,
            table_end: 0x7300_0100,
            table_slot: 0x7300_0008,
            table_mode: 0,
            uid: 1871,
            index: 1,
            kind: 0,
            national: 0,
            club: owner.club(),
            adjustment_flags: 0,
            game_type: 3,
            bytes: rep,
        });
        Sample {
            owner,
            module: 0x6000_0000,
            mode: 1,
            data: Some(DataBlock {
                pointer: 0x6100_0000,
                bytes: [5; BLOCK_BYTES],
            }),
            finance: [5; BLOCK_BYTES],
            reputation,
        }
    }
    fn changed(before: &Sample, field: Field, value: i32) -> Sample {
        let mut after = before.clone();
        if let Some((offset, _)) = field.data() {
            after.data.as_mut().unwrap().bytes[(offset - DATA_START) as usize] = value as u8;
        }
        if let Some(offset) = field.finance() {
            after.finance[(offset - FINANCE_START) as usize] = value as u8;
        }
        if field.is_reputation() {
            after.reputation.as_mut().unwrap().bytes[8..10]
                .copy_from_slice(&(value as i16).to_le_bytes());
        }
        after
    }
    #[test]
    fn actual_native_getter_setter_and_module_fixtures_bind_all_seven_closed_properties() {
        let getter = include_bytes!("../tests/fixtures/club-profile-getter.raw");
        let setter = include_bytes!("../tests/fixtures/club-profile-setter.raw");
        let facilities = include_bytes!("../tests/fixtures/club-facilities-setter.raw");
        let hook = include_bytes!("../tests/fixtures/club-profile-prehook.raw");
        for (bytes, sha) in [
            (&getter[..], CLUB_GETTER_SHA),
            (&setter[..], CLUB_SETTER_SHA),
            (&facilities[..], FACILITY_SETTER_SHA),
            (&hook[..], MODULE_PREHOOK_SHA),
        ] {
            assert_eq!(format!("{:x}", Sha256::digest(bytes)), sha);
        }
        for field in FIELDS {
            assert_eq!(Field::parse(field.name()).unwrap(), field);
            assert_eq!(
                selector_leaf(getter, CLUB_GETTER, 0xe476f8, 1, field.property()).unwrap(),
                field.getter_leaf()
            );
            assert_eq!(
                selector_leaf(setter, CLUB_SETTER, 0xe37554, 22, field.property()).unwrap(),
                field.setter_leaf()
            );
            assert_eq!(
                selector_leaf(
                    hook,
                    MODULE_PREHOOK,
                    MODULE_PREHOOK + 0x24,
                    2,
                    field.property()
                )
                .unwrap(),
                0x1fae95c
            );
            if let Some((offset, leaf)) = field.data() {
                assert_eq!(
                    selector_leaf(facilities, FACILITY_SETTER, 0xdeaef4, 2, field.property())
                        .unwrap(),
                    leaf
                );
                let at = (field.getter_leaf() + 4 - CLUB_GETTER) as usize;
                let word = u32::from_le_bytes(getter[at..at + 4].try_into().unwrap());
                assert_eq!(word, 0x39c00113 | ((offset as u32) << 10));
                assert_ne!(word, 0x39c00113 | (((offset + 1) as u32) << 10));
            }
        }
        for invalid in [
            "Crep",
            "Ctlv",
            "Cytv",
            "address",
            "Club.Facilities",
            "clubReputation.current",
        ] {
            assert!(Field::parse(invalid).is_err());
        }
    }
    #[test]
    fn facility_defaults_are_observed_without_becoming_scalar_inverse_authority() {
        for field in FIELDS.into_iter().filter(|field| !field.is_reputation()) {
            let before = observed(field);
            assert!(before.can_edit(field));
            for value in 1..=20 {
                assert!(field.accepts_requested(value));
                let after = changed(&before, field, value);
                assert_eq!(after.raw(field).unwrap(), value);
                assert!(after.can_edit(field));
                assert!(preserved(&before, &after, field));
                assert_eq!(changed(&after, field, before.raw(field).unwrap()), before);
            }
            for value in [-1, 0, 21] {
                assert!(!field.accepts_requested(value));
            }
            let zero = changed(&before, field, 0);
            assert!(field.accepts_observed(zero.raw(field).unwrap()));
            assert!(!zero.can_edit(field));
            if !matches!(field, Field::Training | Field::Corporate) {
                let unset = changed(&before, field, -1);
                assert!(field.accepts_observed(unset.raw(field).unwrap()));
                assert!(!unset.can_edit(field));
            }
        }
    }
    #[test]
    fn coaching_and_recruitment_require_equal_positive_duplicates_and_preserve_every_other_byte() {
        for field in [Field::YouthCoaching, Field::YouthRecruitment] {
            let before = observed(field);
            let offset = (field.finance().unwrap() - FINANCE_START) as usize;
            let mut mismatch = before.clone();
            mismatch.finance[offset] += 1;
            assert!(!mismatch.can_edit(field));
            let mut after = changed(&before, field, 20);
            assert!(preserved(&before, &after, field));
            after.finance[(offset + 1) % BLOCK_BYTES] ^= 1;
            assert!(!preserved(&before, &after, field));
            after = changed(&before, field, 20);
            after.data.as_mut().unwrap().bytes[0] ^= 1;
            assert!(!preserved(&before, &after, field));
            after = changed(&before, field, 20);
            after.module += 8;
            assert!(!preserved(&before, &after, field));
        }
    }
    #[test]
    fn club_reputation_never_admits_mode_two_manager_adjustments_or_foreign_primary_teams() {
        let field = Field::Reputation;
        let before = observed(field);
        assert!(before.can_edit(field));
        let after = changed(&before, field, 6000);
        assert!(after.can_edit(field));
        assert!(preserved(&before, &after, field));
        assert_eq!(before.guard(field).unwrap(), after.guard(field).unwrap());
        let mut invalid = before.clone();
        invalid.reputation.as_mut().unwrap().game_type = 2;
        assert!(!invalid.can_edit(field));
        assert_ne!(before.guard(field).unwrap(), invalid.guard(field).unwrap());
        invalid = before.clone();
        invalid.reputation.as_mut().unwrap().adjustment_flags = 4;
        assert!(!invalid.can_edit(field));
        invalid = before.clone();
        invalid.reputation.as_mut().unwrap().club += 8;
        assert!(!invalid.can_edit(field));
        invalid = before.clone();
        invalid.reputation.as_mut().unwrap().teams[0] += 8;
        assert!(!invalid.can_edit(field));
        invalid = changed(&before, field, 0);
        assert_eq!(invalid.raw(field).unwrap(), 0);
        assert!(!invalid.can_edit(field));
        invalid = after.clone();
        invalid.reputation.as_mut().unwrap().bytes[10] ^= 1;
        assert!(!preserved(&before, &invalid, field));
    }
}
