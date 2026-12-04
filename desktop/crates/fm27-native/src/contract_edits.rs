//! Two closed current-player FULL_CONTRACT scalars on the native owner thread.
//! Source authority: work/fm27-contract-write-20261108. No loan, future-transfer,
//! rolling, clause or start-date operation is admitted. Calls use the normal
//! fixed model setter; snapshots are compared and never restored by raw stores.
use crate::{
    engine_queue::EngineScope,
    finance_edits::{self, ProfileOwner},
    native_access::NativeAccess,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const FULL_VPTR: u64 = 0x55abd68;
const FULL_RTTI: u64 = 0x55abd40;
const FULL_SETTER: u64 = 0x1285b54;
const FULL_BYTES: usize = 0xc8;
const DATE_HANDLER: u64 = 0x56d5878;
const DATE_HANDLER_READY: u64 = 0x56d58a8;
const MAX_ROWS: u64 = 1_000_000;
const MAX_WEEKLY_WAGE: i32 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    WeeklyWage,
    EndDate,
}
impl Field {
    fn observation_eligible(self, contract_flags: u8) -> bool {
        self != Self::EndDate || contract_flags & 8 == 0
    }
    pub(crate) fn parse(name: &str) -> Result<Self, String> {
        match name {
            "playerWeeklyWage" => Ok(Self::WeeklyWage),
            "contractEndDate" => Ok(Self::EndDate),
            _ => Err("Unsupported fixed current-contract field".into()),
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::WeeklyWage => "playerWeeklyWage",
            Self::EndDate => "contractEndDate",
        }
    }
    fn property(self) -> u32 {
        match self {
            Self::WeeklyWage => 0x43777761,
            Self::EndDate => 0x43656461,
        }
    }
    fn offset(self) -> usize {
        match self {
            Self::WeeklyWage => 0x20,
            Self::EndDate => 0x48,
        }
    }
    pub(crate) fn requested(self, raw: i32) -> bool {
        match self {
            Self::WeeklyWage => (1..=MAX_WEEKLY_WAGE).contains(&raw),
            Self::EndDate => Date::raw(raw as u32).is_ok(),
        }
    }
    pub(crate) fn displayed(self, raw: i32) -> Result<Value, String> {
        match self {
            Self::WeeklyWage if raw >= 0 => Ok(json!(raw)),
            Self::WeeklyWage => Err("Current contract wage is not whole positive GBP/week".into()),
            Self::EndDate => Ok(json!(Date::raw(raw as u32)?.iso())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) player_uid: u32,
    pub(crate) person_index: u32,
    pub(crate) club_index: u32,
}

/// A calendar date only. Native time bits remain in the raw observation and
/// must be preserved; this is not SI.Core.DateTime's opaque Int64 carrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Date {
    year: u16,
    ordinal: u16,
}
impl Date {
    fn leap(year: u16) -> bool {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    }
    fn raw(raw: u32) -> Result<Self, String> {
        let date = Self {
            year: (raw >> 16) as u16,
            ordinal: (raw & 511) as u16,
        };
        if !(1901..=9999).contains(&date.year)
            || !(1..=if Self::leap(date.year) { 366 } else { 365 }).contains(&date.ordinal)
        {
            return Err("Contract date is default, invalid or outside Gregorian1901-9999".into());
        }
        Ok(date)
    }
    fn parse(text: &str) -> Result<Self, String> {
        let bytes = text.as_bytes();
        if bytes.len() != 10
            || bytes[4] != b'-'
            || bytes[7] != b'-'
            || bytes
                .iter()
                .enumerate()
                .any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
        {
            return Err("Calendar date requires exact ISO YYYY-MM-DD".into());
        }
        let year = text[..4]
            .parse::<u16>()
            .map_err(|_| "Invalid calendar year")?;
        let month = text[5..7]
            .parse::<usize>()
            .map_err(|_| "Invalid calendar month")?;
        let day = text[8..]
            .parse::<u16>()
            .map_err(|_| "Invalid calendar day")?;
        let days = [
            31u16,
            if Self::leap(year) { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        if !(1..=12).contains(&month) || !(1..=days[month - 1]).contains(&day) {
            return Err("Invalid Gregorian month/day".into());
        }
        Self::raw((u32::from(year) << 16) | u32::from(days[..month - 1].iter().sum::<u16>() + day))
    }
    fn iso(self) -> String {
        let days = [
            31u16,
            if Self::leap(self.year) { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        let mut day = self.ordinal;
        for (index, length) in days.into_iter().enumerate() {
            if day <= length {
                return format!("{:04}-{:02}-{:02}", self.year, index + 1, day);
            }
            day -= length;
        }
        unreachable!("validated ordinal")
    }
}
pub(crate) fn valid_calendar_text(text: &str) -> bool {
    Date::parse(text).is_ok()
}

fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Contract address overflow".into())
}
fn pointer(address: u64) -> Result<u64, String> {
    if address == 0 || !address.is_multiple_of(8) {
        return Err("Current contract native identity is null or unaligned".into());
    }
    Ok(address)
}
fn header(memory: &mut NativeAccess, vptr: u64, top: i64, rtti: u64) -> Result<(), String> {
    if memory.u64(vptr.checked_sub(16).ok_or("Contract type underflow")?)? as i64 != top
        || memory.u64(vptr.checked_sub(8).ok_or("Contract RTTI underflow")?)? != rtti
    {
        return Err("Current contract concrete type header changed".into());
    }
    Ok(())
}
fn profile(
    memory: &mut NativeAccess,
    base: u64,
    object: u64,
    vptr: u64,
    rtti: u64,
) -> Result<(), String> {
    if memory.u64(object)? != add(base, vptr)? {
        return Err("Current contract owner concrete profile changed".into());
    }
    header(memory, add(base, vptr)?, 0, add(base, rtti)?)
}
fn code(
    memory: &mut NativeAccess,
    base: u64,
    rva: u64,
    bytes: usize,
    sha: &str,
) -> Result<u64, String> {
    let address = add(base, rva)?;
    memory.executable(address, bytes)?;
    if format!("{:x}", Sha256::digest(memory.bytes(address, bytes)?)) != sha {
        return Err("Pinned current-contract source bytes changed".into());
    }
    Ok(address)
}
fn proofs(scope: &mut EngineScope) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    for (rva, bytes, sha) in [
        (
            FULL_SETTER,
            3000,
            "8fefcd02bbc04f7ecbafe5487acb3994eb9232d9b48e9841a731e9b8ef5cced8",
        ),
        (
            0xffbd20,
            4208,
            "d029d9ce4ccb06ae346301bdabbad580111d7c2654af514bbf3b9ab236ed6419",
        ),
        (
            0xd8bab4,
            1800,
            "c6d959fb324912889530da8fb408dca4751aea9deeb00a88fabe37c78c8b26dd",
        ),
        (
            0xcb36f4,
            40,
            "3739183cbdb5909945715dee328b36ba0d7141c38782f1487d2c1c7e3f3ad477",
        ),
        (
            0xd8c3c0,
            8,
            "1f31d5ff0e22c7c2e3b958e4e0186cb71a2e67a614d53dd8d744824fcd4b1d53",
        ),
        (
            0x12920f8,
            108,
            "900da63a273d69f6ef1328bd1bcddb70863a3006d26c24dcbb41180d85dfcd18",
        ),
        (
            0x42f038c,
            160,
            "504885d6951f9a98d88aba8b55ca286cb6c92798412784f36389292f6df05a6b",
        ),
        (
            0x42f042c,
            124,
            "b574d8db4e8b2e2895ed03f49c530b245e205cc4f18c5cbbffb5de989244b788",
        ),
        (
            0xfeca24,
            2236,
            "9cd22b947622dc9b18efa496f90b16e29ed8a729eec4f9e06ce60c0061b66b63",
        ),
        (
            0x18a9d18,
            56,
            "f9d7bbf76182344ac8a16ba95a06972beb9bf81cf3d699316ee5551f18c00b54",
        ),
        (
            0x42e97b8,
            196,
            "f6877417785c99224bcc98e6a07aea4a623ad63d0f3ac1610898ad34aff0a5bc",
        ),
        (
            0x42eeed8,
            808,
            "f0117e7aca8325b983f34533a0f758e26ad65bed600a0fc4d5ad54ccd69832e0",
        ),
        (
            0x186914,
            508,
            "e0a817a412db3ab9b7f88f43dbae5491b2e2643999c1a04f5d2979b34ab2198b",
        ),
        (
            0x18a9f54,
            456,
            "62a5a3d3bcf041bdb241a72a1ebede1325468bb52bc8e7c4a5369547bfe5498d",
        ),
        (
            0x42c9e10,
            1512,
            "fcd3022df75ea5155d48bd4feb4615a40b472d9a0a6b2a7d607a4e846e0c1372",
        ),
        (
            0x42cc2c4,
            1196,
            "2b50caba4ed117ed4be83551ca5972ccef5dec7232dbee919d1d668ba370de80",
        ),
    ] {
        code(memory, base, rva, bytes, sha)?;
    }
    // Exact cumulative days-minus-one tables used by the normal date decoder.
    for (rva, values) in [
        (
            0x52de714,
            [-1i16, 30, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334],
        ),
        (
            0x52de72c,
            [-1i16, 30, 58, 89, 119, 150, 180, 211, 242, 272, 303, 333],
        ),
    ] {
        let expected: Vec<u8> = values.into_iter().flat_map(i16::to_le_bytes).collect();
        if memory.bytes(add(base, rva)?, 24)? != expected {
            return Err("Native Gregorian month tables changed".into());
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Table {
    manager: u64,
    mode: u8,
    header: u64,
    begin: u64,
    end: u64,
    slot: u64,
    object: u64,
}
fn row(memory: &mut NativeAccess, base: u64, manager: u64, index: u32) -> Result<Table, String> {
    let mode = memory.u8(add(base, 0x56d34e0)?)?;
    let header = if mode & 1 == 0 {
        add(manager, 0x68)?
    } else {
        pointer(memory.u64(add(manager, 0x88)?)?)?
    };
    let begin = pointer(memory.u64(header)?)?;
    let end = pointer(memory.u64(add(header, 8)?)?)?;
    let bytes = end
        .checked_sub(begin)
        .filter(|n| n.is_multiple_of(8))
        .ok_or("Contract owner table is reversed")?;
    if bytes == 0 || bytes / 8 > MAX_ROWS || u64::from(index) >= bytes / 8 {
        return Err("Current contract owner index is outside its native table".into());
    }
    let slot = add(begin, u64::from(index) * 8)?;
    Ok(Table {
        manager,
        mode,
        header,
        begin,
        end,
        slot,
        object: pointer(memory.u64(slot)?)?,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    owner: ProfileOwner,
    target: Target,
    game: u64,
    person: Table,
    player: u64,
    actual_person: u64,
    holder: u64,
    holder_bytes: [u8; 24],
    contract: u64,
    body: [u8; FULL_BYTES],
    team: Table,
    team_uid: u32,
    today_raw: u32,
    date_handler_ready: bool,
}
impl Sample {
    fn raw(&self, field: Field) -> i32 {
        let at = field.offset();
        i32::from_le_bytes(
            self.body[at..at + 4]
                .try_into()
                .expect("fixed contract scalar"),
        )
    }
    fn minimum(&self) -> Result<Date, String> {
        let start = Date::raw(u32::from_le_bytes(
            self.body[0x44..0x48].try_into().expect("fixed date"),
        ))?;
        Ok(start.max(Date::raw(self.today_raw)?))
    }
    fn accepts(&self, field: Field, raw: i32) -> bool {
        if self.body[0x2b] & 8 != 0 || !field.requested(raw) {
            return false;
        }
        let Ok(minimum) = self.minimum() else {
            return false;
        };
        let Ok(current_end) = Date::raw(self.raw(Field::EndDate) as u32) else {
            return false;
        };
        if current_end < minimum {
            return false;
        }
        match field {
            Field::WeeklyWage => true,
            Field::EndDate => {
                self.date_handler_ready && Date::raw(raw as u32).is_ok_and(|date| date >= minimum)
            }
        }
    }
    fn guard(&self, field: Field) -> Result<String, String> {
        let mut hash = Sha256::new();
        hash.update(b"fm27-current-full-contract-owner/v2");
        hash.update(self.owner.guard()?.as_bytes());
        hash.update(field.name().as_bytes());
        for value in [
            self.game,
            self.player,
            self.actual_person,
            self.holder,
            self.contract,
            u64::from(self.target.player_uid),
            u64::from(self.target.person_index),
            u64::from(self.target.club_index),
            u64::from(self.team_uid),
            u64::from(self.today_raw),
        ] {
            hash.update(value.to_le_bytes());
        }
        for table in [&self.person, &self.team] {
            for value in [
                table.manager,
                u64::from(table.mode),
                table.header,
                table.begin,
                table.end,
                table.slot,
                table.object,
            ] {
                hash.update(value.to_le_bytes());
            }
        }
        hash.update(self.holder_bytes);
        let mut body = self.body;
        crate::scalar_guard_footprint::contract(&mut body)?;
        hash.update(body);
        if field == Field::EndDate {
            hash.update([u8::from(self.date_handler_ready)]);
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}

fn sample(scope: &mut EngineScope, target: Target, field: Field) -> Result<Sample, String> {
    if target.player_uid == 0 || target.player_uid > i32::MAX as u32 {
        return Err("Invalid owned player UID for current contract".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    if memory.u8(add(base, 0x56d4987)?)? != 1 {
        return Err("Current contract edits require the verified loaded-game mode".into());
    }
    let game = pointer(memory.u64(add(base, 0x56d48b8)?)?)?;
    let manager = pointer(memory.u64(add(base, 0x56d2d80)?)?)?;
    profile(memory, base, manager, 0x55a19b8, 0x55a3058)?;
    let person = row(memory, base, manager, target.person_index)?;
    let person_vptr = add(base, 0x558a780)?;
    if memory.u64(person.object)? != person_vptr
        || memory.u32(add(person.object, 8)?)? != target.person_index
        || memory.u32(add(person.object, 0xc)?)? != target.player_uid
        || memory.u64(person_vptr - 0x6f0)? as i64 != -0x388
        || memory.u64(person_vptr - 0x3e0)? as i64 != -0x110
        || memory.u64(add(person_vptr, 0x3d0)?)? != add(base, 0xcb36f4)?
    {
        return Err("Current contract Person table/UID/vbase/getter changed".into());
    }
    header(memory, person_vptr, -0x388, add(base, 0x558ee60)?)?;
    let player = pointer(
        person
            .object
            .checked_sub(0x388)
            .ok_or("Contract Player underflow")?,
    )?;
    profile(memory, base, player, 0x5588ee8, 0x558ee60)?;
    let actual_person = add(player, 0x278)?;
    if memory.u64(actual_person)? != add(base, 0x5589a90)? {
        return Err("Current contract actual-person base changed".into());
    }
    header(memory, add(base, 0x5589a90)?, -0x278, add(base, 0x558ee60)?)?;
    let holder = pointer(memory.u64(add(actual_person, 0x80)?)?)?;
    let holder_bytes: [u8; 24] = memory
        .bytes(holder, 24)?
        .try_into()
        .map_err(|_| "Short current-contract holder")?;
    let contract = pointer(u64::from_le_bytes(
        holder_bytes[16..24].try_into().expect("holder pointer"),
    ))?;
    profile(memory, base, contract, FULL_VPTR, FULL_RTTI)?;
    if memory.u64(add(base, FULL_VPTR + 0x10)?)? != add(base, FULL_SETTER)?
        || memory.u64(add(base, FULL_VPTR + 0x48)?)? != add(base, 0xd8c3c0)?
        || memory.u64(add(base, FULL_VPTR + 0xf0)?)? != add(base, 0x12920f8)?
    {
        return Err("Current FULL_CONTRACT normal scalar methods changed".into());
    }
    let body: [u8; FULL_BYTES] = memory
        .bytes(contract, FULL_BYTES)?
        .try_into()
        .map_err(|_| "Short FULL_CONTRACT body")?;
    if u64::from_le_bytes(body[8..16].try_into().expect("Person backlink")) != person.object {
        return Err("Current FULL_CONTRACT belongs to a different Person".into());
    }
    let team_pointer = pointer(u64::from_le_bytes(
        body[16..24].try_into().expect("employer Team"),
    ))?;
    profile(memory, base, team_pointer, 0x55c2e40, 0x55c3088)?;
    let club_pointer = pointer(memory.u64(add(team_pointer, 0x30)?)?)?;
    profile(memory, base, club_pointer, 0x559cf48, 0x559da18)?;
    let club_uid = memory.u32(add(club_pointer, 0xc)?)?;
    if memory.u32(add(club_pointer, 8)?)? != target.club_index
        || memory.u8(add(team_pointer, 0x2f)?)? != 0
    {
        return Err("Contract employer differs from the currently managed Club index".into());
    }
    let team_manager = pointer(memory.u64(add(base, 0x56d2db0)?)?)?;
    profile(memory, base, team_manager, 0x55a1c88, 0x55a30e8)?;
    let team_index = memory.u32(add(team_pointer, 8)?)?;
    let team = row(memory, base, team_manager, team_index)?;
    let team_uid = memory.u32(add(team_pointer, 0xc)?)?;
    if team.object != team_pointer || team_uid == 0 || team_uid > i32::MAX as u32 {
        return Err("Current contract employer differs from its exact native Team row".into());
    }
    let today_raw = memory.u32(add(base, 0x56b1db8)?)?;
    let date_handler_ready = memory.u8(add(base, DATE_HANDLER_READY)?)? & 1 == 1
        && memory.u64(add(base, DATE_HANDLER)?)? == add(base, 0x5694340)?
        && memory.u8(add(base, DATE_HANDLER + 8)?)? == 0x20;
    let owner = finance_edits::profile_owner(scope, club_uid, target.club_index)?;
    if owner.club() != club_pointer {
        return Err("Contract employer differs from the admitted current Club table row".into());
    }
    let observed = Sample {
        owner,
        target,
        game,
        person,
        player,
        actual_person,
        holder,
        holder_bytes,
        contract,
        body,
        team,
        team_uid,
        today_raw,
        date_handler_ready,
    };
    // These exact ordinary native getters read the actual record independently.
    // Rolling EndDate's stored word is not its actual ordinary date. Deny the
    // observation itself rather than publishing that word with canEdit=false.
    if !field.observation_eligible(observed.body[0x2b]) {
        return Err(
            "Rolling contract EndDate is derived; stored-date observation unavailable".into(),
        );
    }
    let getter: unsafe extern "C" fn(*const std::ffi::c_void) -> u32 = unsafe {
        std::mem::transmute(add(
            base,
            if field == Field::WeeklyWage {
                0xd8c3c0
            } else {
                0x12920f8
            },
        )? as usize)
    };
    if unsafe { getter(contract as *const std::ffi::c_void) } != observed.raw(field) as u32 {
        return Err("Ordinary current-contract getter differs from native storage".into());
    }
    scope.check_idle()?;
    Ok(observed)
}
fn stable(scope: &mut EngineScope, target: Target, field: Field) -> Result<Sample, String> {
    let first = sample(scope, target, field)?;
    let second = sample(scope, target, field)?;
    if first != second {
        return Err("Current contract changed during independent native inspection".into());
    }
    Ok(second)
}
pub(crate) fn inspect(
    scope: &mut EngineScope,
    target: Target,
    field: Field,
) -> Result<Value, String> {
    proofs(scope)?;
    let observed = stable(scope, target, field)?;
    let raw = observed.raw(field);
    let mut reply = json!({"phase":"ready","field":field.name(),"playerId":target.player_uid,"personIndex":target.person_index,"clubIndex":target.club_index,"value":field.displayed(raw)?,"nativeValue":raw,"guard":observed.guard(field)?,"canEdit":observed.accepts(field,raw)});
    if field == Field::EndDate {
        reply["minimumCalendarDate"] = json!(observed.minimum()?.iso());
        reply["directCalendarDateUnits"] = json!(true);
    } else {
        reply["directWeeklyGbpUnits"] = json!(true);
    }
    Ok(reply)
}

#[repr(C, align(8))]
struct Carrier {
    handler: u64,
    payload: u32,
    padding: u32,
}
unsafe extern "C" {
    fn fm27_model_set_u32_noexcept(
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
    field: Field,
    requested: i32,
) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    memory.writable(add(before.contract, field.offset() as u64)?, 4)?;
    let mut value = Carrier {
        handler: 0,
        payload: 0,
        padding: 0,
    };
    if field == Field::WeeklyWage {
        let constructor = code(
            memory,
            base,
            0x4403ec0,
            52,
            "ea20969dfa47a597da99f1a795dc53936e24c8ffcdbac1573b8f15b9c6570c0a",
        )?;
        let singleton = pointer(memory.u64(add(base, 0x573bba0)?)?)?;
        let handler = add(singleton, 0x28)?;
        if memory.u64(handler)? != add(base, 0x569cc88)?
            || memory.u8(add(handler, 8)?)? != 1
            || memory.u64(add(base, 0x569cc88 + 0x48)?)? != add(base, 0x4406ef8)?
        {
            return Err("Initialized current-contract Int32 carrier changed".into());
        }
        let construct: unsafe extern "C" fn(*mut Carrier, i32) -> *mut Carrier =
            unsafe { std::mem::transmute(constructor as usize) };
        if !std::ptr::eq(unsafe { construct(&mut value, requested) }, &value)
            || value.handler != handler
            || value.payload != requested as u32
        {
            return Err("Current-contract integer carrier did not preserve its value".into());
        }
    } else {
        if !before.date_handler_ready {
            return Err("Normal Date handler has not been initialized by the game".into());
        }
        let raw = requested as u32;
        value.handler = add(base, DATE_HANDLER)?;
        value.payload = ((raw >> 16) << 17) | ((raw & 511) << 8) | ((raw >> 9) & 127);
    }
    scope.check_idle()?;
    if sample(scope, before.target, field)? != *before {
        return Err("Current contract changed immediately before normal model dispatch".into());
    }
    scope.check_before_scalar_write()?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u32_noexcept(
            add(base, FULL_SETTER)? as usize,
            before.contract as *mut std::ffi::c_void,
            field.property(),
            (&value as *const Carrier).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if !crate::player_edits::model_dispatch_returned(status, attempted, handled) {
        return Err(
            "Contract model call did not establish a verified result; outcome is unknown; do not retry".into(),
        );
    }
    Ok(())
}
fn preserved(before: &Sample, after: &Sample, field: Field) -> bool {
    let mut expected = before.clone();
    expected.body[field.offset()..field.offset() + 4]
        .copy_from_slice(&after.body[field.offset()..field.offset() + 4]);
    expected == *after
}
pub(crate) fn apply(
    scope: &mut EngineScope,
    target: Target,
    field: Field,
    expected: i32,
    requested: i32,
    guard: &str,
) -> Result<Value, String> {
    if expected == requested
        || !field.requested(expected)
        || !field.requested(requested)
        || (field == Field::EndDate && ((expected as u32 ^ requested as u32) & 0xfe00) != 0)
    {
        return Err(
            "Contract scalar/inverse bounds or preserved date time bits are invalid".into(),
        );
    }
    proofs(scope)?;
    let before = stable(scope, target, field)?;
    if before.raw(field) != expected
        || !before.accepts(field, expected)
        || !before.accepts(field, requested)
        || before.guard(field)? != guard
    {
        return Err(
            "Current contract identity, exact value, minimum date or reversible bounds conflict"
                .into(),
        );
    }
    dispatch(scope, &before, field, requested)?;
    let after = stable(scope, target, field).map_err(|_| {
        "Contract operation was dispatched; independent readback is unknown; do not retry"
    })?;
    if after.raw(field) != requested
        || !after.accepts(field, requested)
        || !preserved(&before, &after, field)
    {
        return Err("Contract operation was dispatched; selected scalar or complete neighbour readback conflicts; do not retry".into());
    }
    Ok(
        json!({"phase":"verified","field":field.name(),"playerId":target.player_uid,"personIndex":target.person_index,"clubIndex":target.club_index,"guard":guard,"before":field.displayed(expected)?,"after":field.displayed(requested)?,"nativeBefore":expected,"nativeAfter":requested,"nativeOwnerThread":true,"nativeReadbackVerified":true,"neighbouringFieldsPreserved":true,"accountingCountersUnchanged":true,"normalContractModelUpdate":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn derived_rolling_end_date_is_not_a_current_scalar_observation() {
        assert!(Field::EndDate.observation_eligible(0));
        assert!(!Field::EndDate.observation_eligible(8));
        assert!(!Field::EndDate.observation_eligible(0xff));
        assert!(Field::WeeklyWage.observation_eligible(8));
        assert!(Field::WeeklyWage.observation_eligible(0xff));
    }
    fn observed() -> Sample {
        let table = Table {
            manager: 0x1000,
            mode: 0,
            header: 0x1100,
            begin: 0x2000,
            end: 0x2008,
            slot: 0x2000,
            object: 0x3000,
        };
        let mut body = [0u8; FULL_BYTES];
        body[0x20..0x24].copy_from_slice(&10_000i32.to_le_bytes());
        body[0x44..0x48].copy_from_slice(&((2020u32 << 16) | 1).to_le_bytes());
        body[0x48..0x4c].copy_from_slice(&((2030u32 << 16) | (127 << 9) | 365).to_le_bytes());
        Sample {
            owner: finance_edits::profile_owner_fixture(),
            target: Target {
                player_uid: 42,
                person_index: 0,
                club_index: 0,
            },
            game: 0x4000,
            person: table.clone(),
            player: 0x5000,
            actual_person: 0x5278,
            holder: 0x6000,
            holder_bytes: [0; 24],
            contract: 0x7000,
            body,
            team: table,
            team_uid: 17,
            today_raw: (2026 << 16) | 1,
            date_handler_ready: true,
        }
    }
    #[test]
    fn exact_calendar_ordinal_bounds_and_time_preservation() {
        assert_eq!(Date::raw((2024 << 16) | 60).unwrap().iso(), "2024-02-29");
        assert_eq!(Date::raw((2100 << 16) | 60).unwrap().iso(), "2100-03-01");
        assert!(Date::raw((2100 << 16) | 366).is_err());
        assert!(Date::raw((1900 << 16) | 1).is_err());
        for time in [0, 1, 127] {
            let raw = (2026 << 16) | (time << 9) | 365;
            let carrier = ((raw >> 16) << 17) | ((raw & 511) << 8) | ((raw >> 9) & 127);
            let decoded = ((carrier >> 17) << 16) | ((carrier & 127) << 9) | ((carrier >> 8) & 511);
            assert_eq!(decoded, raw);
        }
    }
    #[test]
    fn wage_cap_is_an_explicit_symmetric_product_limit() {
        assert!(!Field::WeeklyWage.requested(0));
        assert!(Field::WeeklyWage.requested(1));
        assert!(Field::WeeklyWage.requested(MAX_WEEKLY_WAGE));
        assert!(!Field::WeeklyWage.requested(MAX_WEEKLY_WAGE + 1));
        assert!(Field::parse("PFwa").is_err());
        assert!(Field::parse("contractStartDate").is_err());
    }
    #[test]
    fn rolling_expired_and_before_start_contracts_cannot_be_changed() {
        let mut value = observed();
        assert!(value.accepts(Field::WeeklyWage, 1));
        assert!(value.accepts(Field::EndDate, (2027 << 16) | 1));
        assert!(!value.accepts(Field::EndDate, (2025 << 16) | 365));
        value.body[0x44..0x48].copy_from_slice(&((2028u32 << 16) | 1).to_le_bytes());
        assert!(!value.accepts(Field::EndDate, (2027 << 16) | 1));
        value.body[0x2b] |= 8;
        assert!(!value.accepts(Field::WeeklyWage, 100));
        assert!(!value.accepts(Field::EndDate, (2029 << 16) | 1));
        value = observed();
        value.today_raw = (2031 << 16) | 1;
        assert!(!value.accepts(Field::WeeklyWage, 100));
        assert!(!value.accepts(Field::EndDate, (2032 << 16) | 1));
    }
    #[test]
    fn complete_contract_neighbours_and_owner_clock_survive_only_one_scalar() {
        for field in [Field::WeeklyWage, Field::EndDate] {
            let before = observed();
            let mut after = before.clone();
            after.body[field.offset()] ^= 1;
            assert!(preserved(&before, &after, field));
            assert_eq!(before.guard(field).unwrap(), after.guard(field).unwrap());
            for byte in 0..FULL_BYTES {
                if (field.offset()..field.offset() + 4).contains(&byte) {
                    continue;
                }
                let mut drift = after.clone();
                drift.body[byte] ^= 1;
                assert!(!preserved(&before, &drift, field));
            }
            let mut drift = after.clone();
            drift.today_raw += 1;
            assert!(!preserved(&before, &drift, field));
            let mut drift = after.clone();
            drift.holder_bytes[16] ^= 8;
            assert!(!preserved(&before, &drift, field));
            let mut drift = after.clone();
            drift.person.object += 8;
            assert!(!preserved(&before, &drift, field));
        }
    }
    #[test]
    fn sibling_contract_terms_keep_owner_guard_without_weakening_neighbour_proof() {
        let before = observed();
        for (inspected, sibling, next) in [
            (Field::EndDate, Field::WeeklyWage, 20_000u32),
            (
                Field::WeeklyWage,
                Field::EndDate,
                (2031 << 16) | (127 << 9) | 365,
            ),
        ] {
            let mut after = before.clone();
            after.body[sibling.offset()..sibling.offset() + 4].copy_from_slice(&next.to_le_bytes());
            assert_eq!(
                before.guard(inspected).unwrap(),
                after.guard(inspected).unwrap()
            );
            assert_eq!(before.raw(inspected), after.raw(inspected));
            assert!(after.accepts(inspected, after.raw(inspected)));
            assert_ne!(before, after);
            assert!(!preserved(&before, &after, inspected));
        }
    }
    #[test]
    fn contract_owner_lifetime_unknown_bytes_and_native_time_remain_bound() {
        let before = observed();
        for field in [Field::WeeklyWage, Field::EndDate] {
            let guard = before.guard(field).unwrap();
            for byte in [0, 8, 0x10, 0x18, 0x2b, 0x43, 0x44, 0x47, 0xc7] {
                let mut drift = before.clone();
                drift.body[byte] ^= 1;
                assert_ne!(
                    guard,
                    drift.guard(field).unwrap(),
                    "contract anchor {byte:x}"
                );
            }
            let mut time = before.clone();
            time.body[0x49] ^= 2;
            assert_ne!(guard, time.guard(field).unwrap());
            let mut other_contract = before.clone();
            other_contract.contract += 8;
            assert_ne!(guard, other_contract.guard(field).unwrap());
            let mut rebound_holder = before.clone();
            rebound_holder.holder_bytes[16] ^= 8;
            assert_ne!(guard, rebound_holder.guard(field).unwrap());
            let mut other_day = before.clone();
            other_day.today_raw += 1;
            assert_ne!(guard, other_day.guard(field).unwrap());
            let mut other_row = before.clone();
            other_row.person.object += 8;
            assert_ne!(guard, other_row.guard(field).unwrap());
        }
    }
    #[test]
    fn calendar_text_is_canonical_without_epoch_or_default_guessing() {
        assert!(valid_calendar_text("2024-02-29"));
        for text in [
            "2023-02-29",
            "1900-01-01",
            "2026-1-01",
            "2026-01-00",
            "2026-01-01T00:00:00",
            "２０２６-01-01",
        ] {
            assert!(!valid_calendar_text(text));
        }
    }
}
