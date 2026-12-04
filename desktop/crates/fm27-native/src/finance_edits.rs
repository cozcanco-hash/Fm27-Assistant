//! Three fixed club finance fields on the verified native owner thread.
//!
//! Static authority: native-model/finance-edit-20261107/. This module is not a
//! generic native property/memory interface. Callers must supply the current
//! manager club UID/index from a fresh owned managed anchor, persist intent
//! before invoking `apply`, and treat any error after dispatch as uncertain.
//! The normal balance property setter also changes income/expense counters;
//! this adapter instead changes only its four-byte balance scalar. Transfer
//! and weekly wage budget use the game's typed-property setter. Neither route
//! acknowledges a managed cache, a setter return value, or a file save.

use crate::engine_queue::EngineScope;
use crate::native_access::NativeAccess;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{ffi::c_void, sync::OnceLock};

const CLUB_MANAGER_SLOT: u64 = 0x56d2d28;
const MODE_BYTE: u64 = 0x56d34e0;
const MANAGER_VPTR: u64 = 0x55a1508;
const MANAGER_TYPE_INFO: u64 = 0x55a2f68;
const CLUB_VPTR: u64 = 0x559cf48;
const CLUB_TYPE_INFO: u64 = 0x559da18;
const FINANCE_VPTR: u64 = 0x559df18;
const FINANCE_TYPE_INFO: u64 = 0x559e450;
const CLUB_SETTER: u64 = 0xe374e8;
const FINANCE_SETTER: u64 = 0xe7e19c;
const I32_CONSTRUCTOR: u64 = 0x4403ec0;
const I32_TRAIT_VPTR: u64 = 0x569cc88;
const I32_TRAIT_GETTER: u64 = 0x4406ef8;
const I32_SINGLETON_SLOT: u64 = 0x573bba0;
const MAX_ROWS: u64 = 1_000_000;
const AMOUNT_OFFSETS: [u64; 3] = [0x0c, 0x7c4, 0x808];
const ACCOUNTING_OFFSETS: [u64; 4] = [0x278, 0x4a8, 0x318, 0x548];
const WAGE_SENTINEL_OFFSET: u64 = 0x7dc;
const WAGE_LINKED_OFFSET: u64 = 0x80c;
const TRANSFER_SUPPLEMENT_MODE: u64 = 0x56d4999;
const TRANSFER_DOMAIN_SERVICE: u64 = 0x56d2b10;
const TRANSFER_DOMAIN_VPTR: u64 = 0x55dfbd8;
const TRANSFER_DOMAIN_TYPE_INFO: u64 = 0x55dfcd0;
const TRANSFER_DOMAIN_GATE: u64 = 0x1ffd5f0;
const TRANSFER_DOMAIN_RULE: u64 = 0x2dccf6c;
const TRANSFER_DOMAIN_RULE_FLAGS: u64 = 0x56d4972;
const TRANSFER_GETTER: u64 = 0xe86224;
const MAX_RELATIONSHIPS: u64 = 64;
const BALANCE_RELATIONSHIP_KINDS: u32 = 0x1001f0;
static PROCESS_NONCE: OnceLock<Result<[u8; 32], String>> = OnceLock::new();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Field {
    Balance,
    TransferBudget,
    WeeklyWageBudget,
}

impl Field {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "clubBalance" => Ok(Self::Balance),
            "clubTransferBudget" => Ok(Self::TransferBudget),
            "clubWeeklyWageBudget" => Ok(Self::WeeklyWageBudget),
            _ => Err("Unsupported fixed club finance field".into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Balance => "clubBalance",
            Self::TransferBudget => "clubTransferBudget",
            Self::WeeklyWageBudget => "clubWeeklyWageBudget",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Balance => 0,
            Self::TransferBudget => 1,
            Self::WeeklyWageBudget => 2,
        }
    }

    fn minimum(self) -> i32 {
        if self == Self::Balance {
            i32::MIN
        } else {
            0
        }
    }

    fn accepts(self, value: i32) -> bool {
        value >= self.minimum() && (self != Self::TransferBudget || value == 0 || value >= 500)
    }

    fn native_property(self) -> Option<u32> {
        match self {
            Self::Balance => None,
            Self::TransferBudget => Some(0x43746663), // Ctfc, current budget
            Self::WeeklyWageBudget => Some(0x43777762), // Cwwb, pounds/week
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Identity {
    base: u64,
    manager: u64,
    mode: u8,
    vector_header: u64,
    begin: u64,
    end: u64,
    slot: u64,
    club: u64,
    finance: u64,
    uid: u32,
    index: u32,
}

impl Identity {
    fn guard(&self) -> Result<String, String> {
        let nonce = PROCESS_NONCE
            .get_or_init(|| {
                let mut bytes = [0u8; 32];
                getrandom::fill(&mut bytes)
                    .map_err(|_| "Cannot create native finance process identity".to_owned())?;
                Ok(bytes)
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let mut hash = Sha256::new();
        hash.update(b"fm27-fixed-club-finance-v1");
        hash.update(nonce);
        for word in [
            self.base,
            self.manager,
            u64::from(self.mode),
            self.vector_header,
            self.begin,
            self.end,
            self.slot,
            self.club,
            self.finance,
            u64::from(self.uid),
            u64::from(self.index),
        ] {
            hash.update(word.to_le_bytes());
        }
        // Identity only: every field on this same club shares the guard. The
        // expected raw value is checked separately for every apply and undo.
        Ok(format!("{:x}", hash.finalize()))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Sample {
    identity: Identity,
    amounts: [i32; 3],
    accounting: [i32; 4],
    balance_owner: BalanceOwner,
    wage_dependencies: WageDependencies,
    transfer_supplement_mode: u8,
    transfer_read: TransferRead,
}

/// Read-only native Club ownership for the closed profile adapter. This keeps
/// all existing finance observations opaque and unchanged. It cannot cross
/// an engine callback thread or become a serialized address capability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProfileOwner {
    sample: Sample,
    local: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl ProfileOwner {
    pub(crate) fn base(&self) -> u64 {
        self.sample.identity.base
    }
    pub(crate) fn club(&self) -> u64 {
        self.sample.identity.club
    }
    pub(crate) fn finance(&self) -> u64 {
        self.sample.identity.finance
    }
    pub(crate) fn guard(&self) -> Result<String, String> {
        self.sample.identity.guard()
    }
}
pub(crate) fn profile_owner(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
) -> Result<ProfileOwner, String> {
    sample(scope, uid, index).map(|sample| ProfileOwner {
        sample,
        local: std::marker::PhantomData,
    })
}

#[cfg(test)]
pub(crate) fn profile_owner_fixture() -> ProfileOwner {
    ProfileOwner {
        sample: tests::observed(),
        local: std::marker::PhantomData,
    }
}

impl Sample {
    fn can_edit(&self, field: Field) -> bool {
        field.accepts(self.amounts[field.index()])
            && match field {
                Field::Balance => self.balance_owner.owns(&self.identity),
                Field::TransferBudget => {
                    self.transfer_supplement_mode == 0
                        && self.transfer_read.rule_flags & 1 != 0
                        && !self.balance_owner.suppresses_transfer()
                }
                Field::WeeklyWageBudget => self.amounts[2] != self.wage_dependencies.sentinel,
            }
    }

    fn accepts_requested(&self, field: Field, value: i32) -> bool {
        field.accepts(value)
            && (field != Field::WeeklyWageBudget || value != self.wage_dependencies.sentinel)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct WageDependencies {
    sentinel: i32,
    linked: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TransferRead {
    service: u64,
    rule_flags: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Relationship {
    address: u64,
    owner: u64,
    kind: Option<u8>,
    target: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct BalanceOwner {
    flags: u8,
    begin: u64,
    end: u64,
    relationships: Vec<Relationship>,
    club: u64,
    finance: u64,
}

impl BalanceOwner {
    fn owns(&self, identity: &Identity) -> bool {
        self.club == identity.club && self.finance == identity.finance
    }

    fn suppresses_transfer(&self) -> bool {
        self.relationships
            .iter()
            .any(|relationship| relationship.target.is_some_and(|target| target != 0))
    }
}

/// The ordinary OverallBalance producer uses the first eligible relationship,
/// or the club itself if that relationship has a null target. It does not
/// recursively follow the target's own relationships. No game getter is called.
fn balance_owner(
    mut read: impl FnMut(u64, usize) -> Result<u64, String>,
    club: u64,
) -> Result<BalanceOwner, String> {
    let flags = read(add(club, 0x163)?, 1)? as u8;
    let mut proof = BalanceOwner {
        flags,
        begin: 0,
        end: 0,
        relationships: Vec::new(),
        club,
        finance: 0,
    };
    if flags & 0x10 != 0 {
        return Ok(proof);
    }
    proof.begin = read(add(club, 0x118)?, 8)?;
    proof.end = read(add(club, 0x120)?, 8)?;
    let bytes = proof
        .end
        .checked_sub(proof.begin)
        .ok_or("Native club relationship vector end precedes begin")?;
    if !proof.begin.is_multiple_of(8)
        || !proof.end.is_multiple_of(8)
        || !bytes.is_multiple_of(8)
        || bytes / 8 > MAX_RELATIONSHIPS
        || (bytes != 0 && proof.begin == 0)
    {
        return Err("Native club relationship vector has an unsupported bounded shape".into());
    }
    for index in 0..bytes / 8 {
        let address = pointer(read(add(proof.begin, index * 8)?, 8)?)?;
        let owner = read(add(address, 8)?, 8)?;
        let mut relationship = Relationship {
            address,
            owner,
            kind: None,
            target: None,
        };
        if owner == club {
            let kind = read(add(address, 0x30)?, 1)? as u8;
            relationship.kind = Some(kind);
            if kind <= 20 && BALANCE_RELATIONSHIP_KINDS & (1u32 << kind) != 0 {
                let target = read(address, 8)?;
                relationship.target = Some(target);
                proof.relationships.push(relationship);
                if target != 0 {
                    proof.club = pointer(target)?;
                }
                return Ok(proof);
            }
        }
        proof.relationships.push(relationship);
    }
    Ok(proof)
}

fn add(base: u64, offset: u64) -> Result<u64, String> {
    base.checked_add(offset)
        .ok_or_else(|| "Native finance address overflow".into())
}

fn pointer(value: u64) -> Result<u64, String> {
    if value == 0 || !value.is_multiple_of(8) {
        return Err("Invalid native club finance pointer".into());
    }
    Ok(value)
}

fn profile(
    memory: &mut NativeAccess,
    base: u64,
    object: u64,
    expected_vptr: u64,
    expected_type_info: u64,
) -> Result<(), String> {
    let vptr = memory.u64(object)?;
    if vptr != add(base, expected_vptr)?
        || memory.u64(
            vptr.checked_sub(16)
                .ok_or("Invalid finance vtable header")?,
        )? != 0
        || memory.u64(vptr.checked_sub(8).ok_or("Invalid finance RTTI header")?)?
            != add(base, expected_type_info)?
    {
        return Err("The concrete native club finance profile changed".into());
    }
    Ok(())
}

fn scalar_load(word: u32, register: u32, offset: u64) -> bool {
    word & 0xffc00000 == 0xb9400000
        && (word >> 5) & 31 == register
        && u64::from((word >> 10) & 4095) * 4 == offset
}

fn check_layout(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    // Independent original loads: plain balance getter, current-transfer
    // setter's old-value observation, and weekly-wage getter.
    for (address, instruction, register, offset) in [
        (0xe84bbc, 0xb9400c00, 0, AMOUNT_OFFSETS[0]),
        (0xe7e340, 0xb947c676, 19, AMOUNT_OFFSETS[1]),
        (0xe7dffc, 0xb9480814, 0, AMOUNT_OFFSETS[2]),
    ] {
        if !scalar_load(instruction, register, offset)
            || memory.u32(add(base, address)?)? != instruction
        {
            return Err("Native club finance scalar layout proof changed".into());
        }
    }
    // Pin the ordinary balance owner's relationship traversal, the transfer
    // supplement mode/clamp, the wage recalculation comparison and its stores.
    for (relative, size, sha) in [
        (
            0x1a3b30c,
            108,
            "407f3e5a0abf39ec7815a051b20772d4d2e25a1ad2cb4781e78d99eb30242f0a",
        ),
        (
            0xe862fc,
            200,
            "2b0348e9c8c4fb6d85b05b6fdb0e360f6d37c2026898867e33b75f24ba6c30c0",
        ),
        (
            0x1a3b484,
            40,
            "85e2473ba2eaea444d022264b2a044a2fe652447db122365413437da3a0674cc",
        ),
        (
            0xe88800,
            56,
            "61ddfc249e39bda52ab1b5446efd5abec53edc5db69f8b2cf5b99b15f5385a2a",
        ),
    ] {
        code(memory, base, relative, size, sha)?;
    }
    Ok(())
}

fn sample(scope: &mut EngineScope, uid: u32, index: u32) -> Result<Sample, String> {
    if uid == 0 || uid > i32::MAX as u32 || u64::from(index) >= MAX_ROWS {
        return Err("Invalid current-manager club identity".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    check_layout(memory, base)?;
    let manager = pointer(memory.u64(add(base, CLUB_MANAGER_SLOT)?)?)?;
    profile(memory, base, manager, MANAGER_VPTR, MANAGER_TYPE_INFO)?;
    let mode = memory.u8(add(base, MODE_BYTE)?)?;
    let vector_header = if mode & 1 == 0 {
        add(manager, 0x68)?
    } else {
        pointer(memory.u64(add(manager, 0x88)?)?)?
    };
    let begin = pointer(memory.u64(vector_header)?)?;
    let end = pointer(memory.u64(add(vector_header, 8)?)?)?;
    let size = end
        .checked_sub(begin)
        .ok_or("Native club vector end precedes begin")?;
    if size == 0 || !size.is_multiple_of(8) || size / 8 > MAX_ROWS || u64::from(index) >= size / 8 {
        return Err("The current club index exceeds the selected native vector".into());
    }
    let slot = add(begin, u64::from(index) * 8)?;
    let club = pointer(memory.u64(slot)?)?;
    profile(memory, base, club, CLUB_VPTR, CLUB_TYPE_INFO)?;
    if memory.u32(add(club, 0x0c)?)? != uid {
        return Err("Native club UID differs from the fresh owned manager club".into());
    }
    let finance = pointer(memory.u64(add(club, 0x150)?)?)?;
    profile(memory, base, finance, FINANCE_VPTR, FINANCE_TYPE_INFO)?;
    let mut balance_owner = balance_owner(
        |address, width| match width {
            1 => memory.u8(address).map(u64::from),
            8 => memory.u64(address),
            _ => Err("Unsupported fixed finance identity read width".into()),
        },
        club,
    )?;
    if balance_owner.club != club {
        profile(memory, base, balance_owner.club, CLUB_VPTR, CLUB_TYPE_INFO)?;
    }
    balance_owner.finance = pointer(memory.u64(add(balance_owner.club, 0x150)?)?)?;
    profile(
        memory,
        base,
        balance_owner.finance,
        FINANCE_VPTR,
        FINANCE_TYPE_INFO,
    )?;
    let transfer_service = pointer(memory.u64(add(base, TRANSFER_DOMAIN_SERVICE)?)?)?;
    profile(
        memory,
        base,
        transfer_service,
        TRANSFER_DOMAIN_VPTR,
        TRANSFER_DOMAIN_TYPE_INFO,
    )?;
    if memory.u64(add(base, TRANSFER_DOMAIN_VPTR + 0x48)?)? != add(base, TRANSFER_DOMAIN_GATE)? {
        return Err("The ordinary native current-transfer domain gate changed".into());
    }
    if memory.u64(add(base, CLUB_VPTR + 0x10)?)? != add(base, CLUB_SETTER)?
        || memory.u64(add(base, FINANCE_VPTR + 0x20)?)? != add(base, FINANCE_SETTER)?
    {
        return Err("The fixed native club finance setter slots changed".into());
    }
    let mut amounts = [0; 3];
    for (value, offset) in amounts.iter_mut().zip(AMOUNT_OFFSETS) {
        *value = memory.i32(add(finance, offset)?)?;
    }
    let mut accounting = [0; 4];
    for (value, offset) in accounting.iter_mut().zip(ACCOUNTING_OFFSETS) {
        *value = memory.i32(add(finance, offset)?)?;
    }
    Ok(Sample {
        identity: Identity {
            base,
            manager,
            mode,
            vector_header,
            begin,
            end,
            slot,
            club,
            finance,
            uid,
            index,
        },
        amounts,
        accounting,
        balance_owner,
        wage_dependencies: WageDependencies {
            sentinel: memory.i32(add(finance, WAGE_SENTINEL_OFFSET)?)?,
            linked: memory.i32(add(finance, WAGE_LINKED_OFFSET)?)?,
        },
        transfer_supplement_mode: memory.u8(add(base, TRANSFER_SUPPLEMENT_MODE)?)?,
        transfer_read: TransferRead {
            service: transfer_service,
            rule_flags: memory.u8(add(base, TRANSFER_DOMAIN_RULE_FLAGS)?)?,
        },
    })
}

pub(crate) fn inspect(
    scope: &mut EngineScope,
    club_uid: u32,
    club_index: u32,
    field: Field,
) -> Result<Value, String> {
    let first = sample(scope, club_uid, club_index)?;
    let second = sample(scope, club_uid, club_index)?;
    if first != second {
        return Err("Club finances changed during native inspection".into());
    }
    let value = second.amounts[field.index()];
    let mut can_edit = second.can_edit(field);
    if field == Field::TransferBudget && can_edit {
        can_edit = ordinary_transfer(scope, &second)? == value;
        if sample(scope, club_uid, club_index)? != second {
            return Err("Club finances changed during ordinary native inspection".into());
        }
    }
    let mut result = json!({
        "phase":"ready", "field":field.name(), "clubId":club_uid,
        "clubIndex":club_index, "value":value, "nativeValue":value,
        "canEdit":can_edit, "guard":second.identity.guard()?,
        "currency":"GBP", "period":if field==Field::WeeklyWageBudget { Some("week") } else { None },
        "minimum":field.minimum(), "maximum":i32::MAX
    });
    if field == Field::WeeklyWageBudget {
        result["forbiddenNativeValue"] = json!(second.wage_dependencies.sentinel);
    }
    Ok(result)
}

#[repr(C, align(8))]
struct NativeI32 {
    handler: u64,
    value: i32,
    padding: u32,
}

fn code(
    memory: &mut NativeAccess,
    base: u64,
    relative: u64,
    size: usize,
    expected_sha: &str,
) -> Result<u64, String> {
    let address = add(base, relative)?;
    let mut hash = Sha256::new();
    // The largest selected body is 56KiB. Each mapping/copy stays inside the
    // native access layer's per-read bound and the whole job's 128KiB budget.
    for offset in (0..size).step_by(16 * 1024) {
        let count = (size - offset).min(16 * 1024);
        let at = add(address, offset as u64)?;
        memory.executable(at, count)?;
        hash.update(memory.bytes(at, count)?);
    }
    if format!("{:x}", hash.finalize()) != expected_sha {
        return Err("Pinned native club finance operation bytes changed".into());
    }
    Ok(address)
}

/// Invoke the exact ordinary current-budget calculation, only on its closed
/// readonly route. With supplement mode0, w3/w4=0 and rule flag bit0 set,
/// its only nested call is GAME_CLUB_FINANCE_BASE's gate. That gate's rule
/// helper immediately returns0; its remaining code only reads the already
/// bounded club relationship vector. No accounting, lazy initialization,
/// allocation, manager callbacks or budget stores are reachable on this route.
fn ordinary_transfer(scope: &mut EngineScope, observed: &Sample) -> Result<i32, String> {
    if !observed.can_edit(Field::TransferBudget) || scope.base() != observed.identity.base {
        return Err("The readonly ordinary current-transfer route is unavailable".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    let getter = code(
        memory,
        base,
        TRANSFER_GETTER,
        1160,
        "4752e21c2333f4890f06116124e43d09e6b7965f3de1dc7b3b2095095c7052fa",
    )?;
    code(
        memory,
        base,
        TRANSFER_DOMAIN_GATE,
        144,
        "404359ce74e2d1e99aebe8965e1063ab64e900e78b88e2200180882549701b54",
    )?;
    code(
        memory,
        base,
        TRANSFER_DOMAIN_RULE,
        500,
        "1d06290d9c6cba759a50be889bc5692cf6fa90c530682d9f77f28c9e6a702943",
    )?;
    if memory.u64(add(base, TRANSFER_DOMAIN_SERVICE)?)? != observed.transfer_read.service
        || memory.u8(add(base, TRANSFER_DOMAIN_RULE_FLAGS)?)? != observed.transfer_read.rule_flags
        || memory.u8(add(base, TRANSFER_SUPPLEMENT_MODE)?)? != 0
        || memory.u64(add(base, TRANSFER_DOMAIN_VPTR + 0x48)?)? != add(base, TRANSFER_DOMAIN_GATE)?
    {
        return Err("The ordinary current-transfer readonly context changed".into());
    }
    profile(
        memory,
        base,
        observed.transfer_read.service,
        TRANSFER_DOMAIN_VPTR,
        TRANSFER_DOMAIN_TYPE_INFO,
    )?;
    // The game's actual CFda producer uses these exact five argument values,
    // a direct signed32 return in w0, and no hidden result pointer.
    let calculate: unsafe extern "C" fn(*const c_void, *const c_void, i32, i32, i32) -> i32 =
        unsafe { std::mem::transmute(getter as usize) };
    let value = unsafe {
        calculate(
            observed.identity.finance as *const c_void,
            observed.identity.club as *const c_void,
            1,
            0,
            0,
        )
    };
    scope.check_idle()?;
    Ok(value)
}

unsafe extern "C" {
    fn fm27_model_set_u8_noexcept(
        entry: usize,
        owner: *mut c_void,
        data_id: u32,
        carrier: *const c_void,
        attempted: *mut u32,
        handled: *mut u32,
    ) -> u32;
}
fn invoke_budget_setter(
    scope: &mut EngineScope,
    before: &Sample,
    property: u32,
    requested: i32,
) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    let constructor = code(
        memory,
        base,
        I32_CONSTRUCTOR,
        52,
        "ea20969dfa47a597da99f1a795dc53936e24c8ffcdbac1573b8f15b9c6570c0a",
    )?;
    let setter = code(
        memory,
        base,
        CLUB_SETTER,
        56056,
        "86401a59a79545e565a6ef78ee5be614190d7e5aa3fec642c4695f7a69a02cea",
    )?;
    code(
        memory,
        base,
        FINANCE_SETTER,
        680,
        "1d4b8c1a499936b761ec2eab6e7462160ebe6852d7a1c0a282e43ad7d327520e",
    )?;
    let selected_offset = match property {
        0x43746663 => AMOUNT_OFFSETS[1],
        0x43777762 => AMOUNT_OFFSETS[2],
        _ => return Err("Unsupported native club budget operation".into()),
    };
    memory.writable(add(before.identity.finance, selected_offset)?, 4)?;
    // Require initialization before invoking the constructor: its factory
    // must not allocate/initialize a native singleton under the callback lock.
    let singleton = pointer(memory.u64(add(base, I32_SINGLETON_SLOT)?)?)?;
    let expected_handler = add(singleton, 0x28)?;
    if memory.u64(expected_handler)? != add(base, I32_TRAIT_VPTR)?
        || memory.u8(add(expected_handler, 8)?)? != 1
        || memory.u64(add(base, I32_TRAIT_VPTR + 0x48)?)? != add(base, I32_TRAIT_GETTER)?
    {
        return Err("The initialized native finance signed-32 handler changed".into());
    }
    let mut input = NativeI32 {
        handler: 0,
        value: 0,
        padding: 0,
    };
    // The exact constructor initializes a signed-32 trait and payload; no
    // managed TypedValue, object pointer, or fabricated enum is passed here.
    let create: unsafe extern "C" fn(*mut NativeI32, i32) -> *mut NativeI32 =
        unsafe { std::mem::transmute(constructor as usize) };
    let created = unsafe { create(&mut input, requested) };
    if !std::ptr::eq(created, &input)
        || input.value != requested
        || input.handler != expected_handler
    {
        return Err("The native finance Int32 constructor ABI changed".into());
    }
    let handler = pointer(input.handler)?;
    let memory = scope.memory();
    if memory.u64(handler)? != add(base, I32_TRAIT_VPTR)?
        || memory.u8(add(handler, 8)?)? != 1
        || memory.u64(add(base, I32_TRAIT_VPTR + 0x48)?)? != add(base, I32_TRAIT_GETTER)?
    {
        return Err("The native finance signed-32 value trait changed".into());
    }
    scope.check_idle()?;
    if sample(scope, before.identity.uid, before.identity.index)? != *before {
        return Err("Club finance identity changed while preparing the native value".into());
    }
    // Preserve all checks, logging, and field-specific behavior in the game's
    // own property setter. Its Boolean return is deliberately not an ack.
    scope.check_before_scalar_write()?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u8_noexcept(
            setter as usize,
            before.identity.club as *mut c_void,
            property,
            (&input as *const NativeI32).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if !crate::player_edits::model_dispatch_completed(status, attempted) {
        return Err("Club budget model call did not establish a completed result; outcome is unknown; do not retry".into());
    }
    Ok(())
}

fn acknowledged(before: &Sample, after: &Sample, field: Field, requested: i32) -> bool {
    if before.identity != after.identity
        || before.accounting != after.accounting
        || before.balance_owner != after.balance_owner
        || before.wage_dependencies != after.wage_dependencies
        || before.transfer_supplement_mode != after.transfer_supplement_mode
        || before.transfer_read != after.transfer_read
    {
        return false;
    }
    before
        .amounts
        .iter()
        .zip(after.amounts)
        .enumerate()
        .all(|(index, (old, new))| {
            new == if index == field.index() {
                requested
            } else {
                *old
            }
        })
}

/// After the first native mutation, every error is an uncertain outcome. The
/// outer durable journal must never retry or automatically restore it.
pub(crate) fn apply(
    scope: &mut EngineScope,
    club_uid: u32,
    club_index: u32,
    field: Field,
    expected: i32,
    requested: i32,
    guard: &str,
) -> Result<Value, String> {
    if expected == requested || !field.accepts(expected) || !field.accepts(requested) {
        return Err("Club finance edit has invalid units, range, or unchanged value".into());
    }
    let before = sample(scope, club_uid, club_index)?;
    if !before.can_edit(field) || !before.accepts_requested(field, requested) {
        return Err("Club finance edit cannot preserve its ordinary value and exact undo".into());
    }
    if before.identity.guard()? != guard || before.amounts[field.index()] != expected {
        return Err("Native club finance identity or expected value changed".into());
    }
    if sample(scope, club_uid, club_index)? != before {
        return Err("Club finances changed before native dispatch".into());
    }
    if field == Field::TransferBudget && ordinary_transfer(scope, &before)? != expected {
        return Err("Ordinary current-transfer value differs from its native scalar".into());
    }
    match field.native_property() {
        Some(property) => invoke_budget_setter(scope, &before, property, requested)?,
        None => {
            // The ordinary Ccba setter would book a new credit/debit, and its
            // inverse would book another one. A fixed four-byte checked write
            // preserves all four accounting counters and supports exact undo.
            scope.check_before_scalar_write()?;
            scope
                .memory()
                .write_i32(add(before.identity.finance, AMOUNT_OFFSETS[0])?, requested)?;
        }
    }
    let after = sample(scope, club_uid, club_index)
        .map_err(|_| "Native finance update was dispatched; readback is unknown; do not retry")?;
    let ordinary_after = if field == Field::TransferBudget {
        Some(ordinary_transfer(scope, &after).map_err(|_| {
            "Native finance update was dispatched; ordinary readback is unknown; do not retry"
        })?)
    } else {
        None
    };
    let fresh = sample(scope, club_uid, club_index).map_err(|_| {
        "Native finance update was dispatched; final identity is unknown; do not retry"
    })?;
    if after != fresh
        || !acknowledged(&before, &after, field, requested)
        || ordinary_after.is_some_and(|value| value != requested)
    {
        return Err("Native finance update was dispatched; exact readback or accounting guard failed; do not retry".into());
    }
    if field == Field::TransferBudget {
        let ordinary_fresh = ordinary_transfer(scope, &fresh).map_err(|_| {
            "Native finance update was dispatched; final ordinary readback is unknown; do not retry"
        })?;
        let final_sample = sample(scope, club_uid, club_index).map_err(|_| {
            "Native finance update was dispatched; final ordinary identity is unknown; do not retry"
        })?;
        if ordinary_fresh != requested || final_sample != after {
            return Err("Native finance update was dispatched; final ordinary value or dependency guard failed; do not retry".into());
        }
    }
    Ok(json!({
        "phase":"verified", "field":field.name(), "clubId":club_uid,
        "clubIndex":club_index, "guard":guard, "before":expected, "after":requested,
        "nativeBefore":expected, "nativeAfter":requested, "nativeOwnerThread":true,
        "nativeReadbackVerified":true, "accountingCountersUnchanged":true,
        "ordinaryReadbackVerified":true,
        "currency":"GBP", "period":if field==Field::WeeklyWageBudget { Some("week") } else { None },
        "nativeUpdate":if field==Field::Balance { "fixedBalanceScalar" } else { "typedPropertySetter" }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn observed() -> Sample {
        Sample {
            identity: Identity {
                base: 0x1000_0000,
                manager: 0x2000_0000,
                mode: 0,
                vector_header: 0x2000_0068,
                begin: 0x3000_0000,
                end: 0x3001_0000,
                slot: 0x3000_0008,
                club: 0x4000_0000,
                finance: 0x5000_0000,
                uid: 1871,
                index: 1,
            },
            amounts: [76_068_832, 8_590_319, 2_395_158],
            accounting: [20_000, 40_000, 60_000, 80_000],
            balance_owner: BalanceOwner {
                flags: 0x10,
                begin: 0,
                end: 0,
                relationships: Vec::new(),
                club: 0x4000_0000,
                finance: 0x5000_0000,
            },
            wage_dependencies: WageDependencies {
                sentinel: -1,
                linked: 1_000_000,
            },
            transfer_supplement_mode: 0,
            transfer_read: TransferRead {
                service: 0x6000_0000,
                rule_flags: 1,
            },
        }
    }

    #[test]
    fn finance_receipt_rejects_bookkeeping_changes_and_wrong_record() {
        let before = observed();
        let mut after = before.clone();
        after.amounts[0] += 100;
        assert!(acknowledged(&before, &after, Field::Balance, 76_068_932));
        for index in 0..4 {
            let mut contaminated = after.clone();
            contaminated.accounting[index] += 100;
            assert!(!acknowledged(
                &before,
                &contaminated,
                Field::Balance,
                76_068_932
            ));
        }
        after.identity.finance += 8;
        assert!(!acknowledged(&before, &after, Field::Balance, 76_068_932));
    }

    #[test]
    fn budget_receipt_requires_exact_value_and_unchanged_other_finances() {
        let before = observed();
        let mut after = before.clone();
        after.amounts[2] = 2_400_000;
        assert!(acknowledged(
            &before,
            &after,
            Field::WeeklyWageBudget,
            2_400_000
        ));
        assert!(!acknowledged(
            &before,
            &after,
            Field::WeeklyWageBudget,
            2_400_001
        ));
        after.amounts[1] += 1;
        assert!(!acknowledged(
            &before,
            &after,
            Field::WeeklyWageBudget,
            2_400_000
        ));
    }

    #[test]
    fn signed_balance_and_fixed_budget_surface_have_distinct_ranges() {
        assert!(Field::Balance.accepts(i32::MIN));
        assert!(Field::Balance.accepts(i32::MAX));
        for field in [Field::TransferBudget, Field::WeeklyWageBudget] {
            assert!(!field.accepts(-1));
            assert!(field.accepts(0));
            assert!(field.accepts(i32::MAX));
        }
        for input in ["address", "OverallBalance", "Ctfc", "Club.TotalDebt"] {
            assert!(Field::parse(input).is_err());
        }
        assert_eq!(Field::parse("clubBalance").unwrap(), Field::Balance);
        assert_eq!(std::mem::size_of::<NativeI32>(), 16);
        assert_eq!(std::mem::align_of::<NativeI32>(), 8);
    }

    #[test]
    fn shifted_finance_layout_cannot_pass_the_original_native_load_anchors() {
        for (instruction, register, offset) in [
            (0xb9400c00, 0, AMOUNT_OFFSETS[0]),
            (0xb947c676, 19, AMOUNT_OFFSETS[1]),
            (0xb9480814, 0, AMOUNT_OFFSETS[2]),
        ] {
            assert!(scalar_load(instruction, register, offset));
            assert!(!scalar_load(instruction, register, offset + 4));
            assert!(!scalar_load(instruction, (register + 1) % 31, offset));
        }
    }

    #[test]
    fn current_transfer_budget_excludes_display_gap_and_supplement_modes() {
        let mut sample = observed();
        assert!(sample.can_edit(Field::TransferBudget));
        assert!(sample.accepts_requested(Field::TransferBudget, 0));
        assert!(sample.accepts_requested(Field::TransferBudget, 500));
        for amount in 1..500 {
            assert!(!sample.accepts_requested(Field::TransferBudget, amount));
            sample.amounts[1] = amount;
            assert!(!sample.can_edit(Field::TransferBudget));
        }
        sample.amounts[1] = 8_590_319;
        for mode in [1, 2, u8::MAX] {
            sample.transfer_supplement_mode = mode;
            assert!(!sample.can_edit(Field::TransferBudget));
        }
        sample.transfer_supplement_mode = 0;
        sample.transfer_read.rule_flags = 0;
        assert!(!sample.can_edit(Field::TransferBudget));
        sample.transfer_read.rule_flags = 1;
        assert!(sample.can_edit(Field::TransferBudget));
        sample.balance_owner.relationships.push(Relationship {
            address: 0x7000_0000,
            owner: sample.identity.club,
            kind: Some(4),
            target: Some(sample.identity.club),
        });
        // Even a self-target relation causes the ordinary gate to suppress
        // transfer funds. An equal current zero would not authorize an edit.
        assert!(!sample.can_edit(Field::TransferBudget));
        let before = observed();
        let mut after = before.clone();
        after.amounts[1] = 9_000_000;
        after.transfer_supplement_mode = 1;
        assert!(!acknowledged(
            &before,
            &after,
            Field::TransferBudget,
            9_000_000
        ));
        after.transfer_supplement_mode = 0;
        after.transfer_read.service += 8;
        assert!(!acknowledged(
            &before,
            &after,
            Field::TransferBudget,
            9_000_000
        ));
    }

    #[test]
    fn ordinary_balance_owner_uses_first_eligible_relation_and_null_fallback() {
        use std::collections::BTreeMap;
        let original = observed();
        let club = original.identity.club;
        let begin = 0x6000_0000;
        let mut cells = BTreeMap::from([
            ((club + 0x163, 1), 0),
            ((club + 0x118, 8), begin),
            ((club + 0x120, 8), begin + 32),
            ((begin, 8), 0x7000_0000),
            ((begin + 8, 8), 0x7000_0100),
            ((begin + 16, 8), 0x7000_0200),
            ((0x7000_0008, 8), club + 8), // incoming: do not read kind
            ((0x7000_0108, 8), club),
            ((0x7000_0130, 1), 3), // not in the exact native kind mask
            ((0x7000_0208, 8), club),
            ((0x7000_0230, 1), 4),
            ((0x7000_0200, 8), club + 0x1000),
            // The fourth vector slot deliberately has no mapped value. The
            // native producer stops at the first eligible relationship.
        ]);
        let resolve = |cells: &BTreeMap<(u64, usize), u64>| {
            balance_owner(
                |address, width| {
                    cells
                        .get(&(address, width))
                        .copied()
                        .ok_or_else(|| "Unmapped identity read".to_owned())
                },
                club,
            )
        };
        let mut alternate = resolve(&cells).unwrap();
        assert_eq!(alternate.club, club + 0x1000);
        assert_eq!(alternate.relationships.len(), 3);
        // Equal amounts or even an aliased finance pointer cannot authorize a
        // balance edit for an ordinary UI that selected a different club.
        alternate.finance = original.identity.finance;
        let mut redirected = original.clone();
        redirected.balance_owner = alternate;
        assert!(!redirected.can_edit(Field::Balance));
        assert!(redirected.can_edit(Field::WeeklyWageBudget));

        cells.insert((0x7000_0200, 8), 0);
        let mut fallback = resolve(&cells).unwrap();
        assert_eq!(fallback.club, club);
        fallback.finance = original.identity.finance;
        assert!(fallback.owns(&original.identity));

        // Native flag bit4 bypasses the vector entirely, including malformed
        // entries. Supply only the flag cell to prove no hidden traversal.
        let bypass = resolve(&BTreeMap::from([((club + 0x163, 1), 0x10)])).unwrap();
        assert_eq!(bypass.club, club);
        assert!(bypass.relationships.is_empty());
    }

    #[test]
    fn ordinary_balance_owner_rejects_unbounded_or_unaligned_relation_vectors() {
        let club = observed().identity.club;
        let begin = 0x6000_0000;
        for (first, end) in [
            (begin, begin - 8),
            (begin + 1, begin + 9),
            (begin, begin + 1),
            (begin, begin + (MAX_RELATIONSHIPS + 1) * 8),
            (0, 8),
        ] {
            let result = balance_owner(
                |address, width| match (address, width) {
                    (address, 1) if address == club + 0x163 => Ok(0),
                    (address, 8) if address == club + 0x118 => Ok(first),
                    (address, 8) if address == club + 0x120 => Ok(end),
                    _ => panic!("Malformed vector must fail before dereferencing a row"),
                },
                club,
            );
            assert!(result.is_err());
        }
        let empty = balance_owner(
            |address, width| match (address, width) {
                (address, 1) if address == club + 0x163 => Ok(0),
                (address, 8) if [club + 0x118, club + 0x120].contains(&address) => Ok(0),
                _ => panic!("Empty vector has no relationship row"),
            },
            club,
        )
        .unwrap();
        assert_eq!(empty.club, club);
    }

    #[test]
    fn wage_sentinel_and_dependent_drift_cannot_authorize_apply_or_undo() {
        let mut before = observed();
        before.wage_dependencies.sentinel = 2_395_158;
        assert!(!before.can_edit(Field::WeeklyWageBudget));
        assert!(!before.accepts_requested(Field::WeeklyWageBudget, 2_395_158));
        before.wage_dependencies.sentinel = 3_000_000;
        assert!(before.can_edit(Field::WeeklyWageBudget));
        assert!(!before.accepts_requested(Field::WeeklyWageBudget, 3_000_000));
        assert!(before.accepts_requested(Field::WeeklyWageBudget, 2_400_000));

        let mut after = before.clone();
        after.amounts[2] = 2_400_000;
        assert!(acknowledged(
            &before,
            &after,
            Field::WeeklyWageBudget,
            2_400_000
        ));
        after.wage_dependencies.linked += 1;
        assert!(!acknowledged(
            &before,
            &after,
            Field::WeeklyWageBudget,
            2_400_000
        ));
        after.wage_dependencies.linked -= 1;
        after.wage_dependencies.sentinel += 1;
        assert!(!acknowledged(
            &before,
            &after,
            Field::WeeklyWageBudget,
            2_400_000
        ));
        after = before.clone();
        after.amounts[0] += 1;
        after.balance_owner.begin = 8;
        assert!(!acknowledged(
            &before,
            &after,
            Field::Balance,
            before.amounts[0] + 1
        ));
    }
}
