//! Closed Pfit match-sharpness operation, including its existing current
//! training-history sample. Normal forward/inverse dispatch only; never copy
//! native history back. Source: fm27-match-sharpness-write-20261108/README.md.
use crate::{engine_queue::EngineScope, native_access::NativeAccess};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, ffi::c_void};

pub(crate) const FIELD: &str = "matchSharpnessPercent";
pub(crate) const PLAYER_RAW: u64 = 0x250;
const PLAYER_BYTES: usize = 0x400;
const MAX_ROWS: u64 = 1_000_000;
const MAX_RELATIONS: usize = 64;
const MAX_TREE_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) player_uid: u32,
    pub(crate) person_index: u32,
    pub(crate) team_uid: u32,
    pub(crate) team_index: u32,
    pub(crate) manager_uid: u32,
    pub(crate) manager_index: u32,
}
pub(crate) fn observed(raw: i32) -> bool {
    (0..=10000).contains(&raw)
}
pub(crate) fn reversible(raw: i32) -> bool {
    (1..=10000).contains(&raw)
}
pub(crate) fn displayed(raw: i32) -> Result<Value, String> {
    if !observed(raw) {
        return Err("Match sharpness is outside its independently observed native units".into());
    }
    Ok(json!(((raw + 50) / 100).clamp(1, 100)))
}
fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Sharpness address overflow".into())
}
fn pointer(value: u64) -> Result<u64, String> {
    if value == 0 || !value.is_multiple_of(8) {
        return Err("Sharpness native owner is null or unaligned".into());
    }
    Ok(value)
}
fn word(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(
        bytes[at..at + 8]
            .try_into()
            .expect("fixed bounded native word"),
    )
}
fn half(bytes: &[u8], at: usize) -> i16 {
    i16::from_le_bytes(
        bytes[at..at + 2]
            .try_into()
            .expect("fixed bounded native halfword"),
    )
}

/// The ordered observation includes every branch/identity read, not just the
/// values to change. The same owner-thread read graph must survive dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    address: u64,
    bytes: Vec<u8>,
}
struct Watch<'a> {
    memory: &'a mut NativeAccess,
    base: u64,
    spans: Vec<Span>,
}
impl Watch<'_> {
    fn bytes(&mut self, address: u64, bytes: usize) -> Result<Vec<u8>, String> {
        let value = self.memory.bytes(address, bytes)?;
        self.spans.push(Span {
            address,
            bytes: value.clone(),
        });
        Ok(value)
    }
    fn u64(&mut self, address: u64) -> Result<u64, String> {
        Ok(word(&self.bytes(address, 8)?, 0))
    }
    fn u32(&mut self, address: u64) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.bytes(address, 4)?
                .try_into()
                .map_err(|_| "Sharpness u32 width")?,
        ))
    }
    fn u8(&mut self, address: u64) -> Result<u8, String> {
        Ok(self.bytes(address, 1)?[0])
    }
    fn header(&mut self, vptr: u64, top: i64, rtti: u64) -> Result<(), String> {
        if self.u64(vptr.checked_sub(16).ok_or("Sharpness vtable underflow")?)? as i64 != top
            || self.u64(vptr.checked_sub(8).ok_or("Sharpness RTTI underflow")?)? != rtti
        {
            return Err("Sharpness concrete native type header changed".into());
        }
        Ok(())
    }
    fn profile(&mut self, object: u64, vptr: u64, rtti: u64) -> Result<(), String> {
        let vptr = add(self.base, vptr)?;
        if self.u64(object)? != vptr {
            return Err("Sharpness concrete native owner changed".into());
        }
        self.header(vptr, 0, add(self.base, rtti)?)
    }
    fn method(&mut self, vptr: u64, offset: u64, expected: u64) -> Result<(), String> {
        if self.u64(add(self.base, vptr + offset)?)? != add(self.base, expected)? {
            return Err("Sharpness fixed normal native method changed".into());
        }
        Ok(())
    }
    fn row(&mut self, slot: u64, index: u32, vptr: u64, rtti: u64) -> Result<u64, String> {
        let manager = pointer(self.u64(add(self.base, slot)?)?)?;
        self.profile(manager, vptr, rtti)?;
        let mode = self.u8(add(self.base, 0x56d34e0)?)?;
        let header = if mode & 1 == 0 {
            add(manager, 0x68)?
        } else {
            pointer(self.u64(add(manager, 0x88)?)?)?
        };
        let begin = pointer(self.u64(header)?)?;
        let end = pointer(self.u64(add(header, 8)?)?)?;
        let count = end
            .checked_sub(begin)
            .filter(|n| n.is_multiple_of(8))
            .ok_or("Sharpness table span is reversed")?
            / 8;
        if count == 0 || count > MAX_ROWS || u64::from(index) >= count {
            return Err("Sharpness target is outside its exact native table".into());
        }
        pointer(self.u64(add(begin, u64::from(index) * 8)?)?)
    }
    fn relations_do_not_recurse(&mut self, club: u64, body: &[u8]) -> Result<(), String> {
        if body[0xba] != 0 || body[0x163] & 16 != 0 {
            return Ok(());
        }
        let begin = word(body, 0x118);
        let end = word(body, 0x120);
        let count = end
            .checked_sub(begin)
            .filter(|n| n.is_multiple_of(8))
            .ok_or("Sharpness related-Club span is reversed")?
            / 8;
        if count > MAX_RELATIONS as u64 || count > 0 && pointer(begin).is_err() {
            return Err("Sharpness related-Club read is outside its bounded source branch".into());
        }
        for i in 0..count {
            let relation = pointer(self.u64(add(begin, i * 8)?)?)?;
            let bytes = self.bytes(relation, 0x31)?;
            let kind = bytes[0x30];
            if word(&bytes, 8) == club && kind <= 20 && (0x1001f0u32 & (1 << kind)) != 0 {
                if word(&bytes, 0) != 0 {
                    return Err(
                        "Sharpness normal contract resolver would follow another Club".into(),
                    );
                }
                break;
            }
        }
        Ok(())
    }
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
        return Err("Pinned match-sharpness normal source changed".into());
    }
    Ok(address)
}
fn proofs(scope: &mut EngineScope) -> Result<(), String> {
    let base = scope.base();
    for (rva, bytes, sha) in [
        (
            0x1f9f69c,
            8,
            "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
        ),
        (
            0x1f9ee04,
            1992,
            "02cf2c7ea7a4923bcfdaeb9d34cf17ad4debb2e341844640084368c96ca0517f",
        ),
        (
            0x1562f74,
            1876,
            "48b5cce22ae90e4f705ee86a8f546e253c3dd81f3e6eedbe867e9d94cdc99f94",
        ),
        (
            0x14ff2b0,
            424,
            "1afd685cfb6d1d2730e4f8ce4ab0e12a5903cdca70bfd118a7421a3ab05ebb30",
        ),
        (
            0x14e8cac,
            1920,
            "8cd55d26727899d9768b94ff2ab285f188641a6be3d0e8bc534d46512d41e43c",
        ),
        (
            0xd3aea8,
            14052,
            "03e50e5f82710e82bf99bc381044939ddcd89d638a048756e924e811d074b3b2",
        ),
        (
            0xd19e70,
            64,
            "8524c610b87f4e027f09e18dee9d59f06a679a29f92f068dbc16a6f70a6b64d0",
        ),
        (
            0xcb8c68,
            20,
            "25c942ded4925619f93fb980c3fde293992b8e61aa50588e1f093c2a01e5cabb",
        ),
        (
            0xcb85fc,
            1644,
            "671f408e0f459d91457c63d89717b3937b07703b9bdeebfe868c1ad1baa62b62",
        ),
        (
            0x129fffc,
            8,
            "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
        ),
        (
            0xd88c8c,
            8,
            "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
        ),
        (
            0x1f9ce2c,
            12,
            "409a02a691a3a3cfa1e04cc8ae60ab9a4f896c95a1d936be39fc32ddc229cfb6",
        ),
        (
            0x2cec658,
            1332,
            "ea441336e1a71d9a3183c8f003645e2186ec9aea82a218ce3e2e9b51ae642aad",
        ),
        (
            0x2c98dbc,
            564,
            "a46e0ab942fdbeefca263ed71d6885049b730746b6bde10b7ed74940be3d956e",
        ),
        (
            0x1300058,
            8,
            "5103ba3de080c52a046485f800433848701faa49ab8f60241a80987ca249d7ac",
        ),
        (
            0x1300074,
            20,
            "3f6f9d5a8b337d573adebd2a1339b59a12468aba23fb837448a097c1ff86c9fa",
        ),
        (
            0x4403ec0,
            52,
            "ea20969dfa47a597da99f1a795dc53936e24c8ffcdbac1573b8f15b9c6570c0a",
        ),
        (
            0x4406ef8,
            8,
            "1254a6c437cb5cd460d6794cf8ebf1defe342c04a4e1428fd6a07ed1415f633d",
        ),
    ] {
        code(scope.memory(), base, rva, bytes, sha)?;
    }
    Ok(())
}
fn history_index(count: u8, head: u8) -> Option<usize> {
    if !(1..=7).contains(&count) || head > 6 || count != 7 && head != 0 {
        return None;
    }
    let sum = usize::from(count) + usize::from(head) - 1;
    let index = if sum > 6 { sum - 7 } else { sum };
    (index < usize::from(count) && index <= 6).then_some(index)
}
fn eligible_component(bytes: &[u8]) -> bool {
    bytes.len() == 0x4c && (bytes[0x4b] == 0 || word(bytes, 0) == word(bytes, 8))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    target: Target,
    player: u64,
    contract: u64,
    history_node: u64,
    history_index: usize,
    raw: i16,
    spans: Vec<Span>,
}
impl Sample {
    fn guard(&self) -> Result<String, String> {
        let mut hash = Sha256::new();
        hash.update(b"fm27-match-sharpness-owner-and-current-history/v2");
        for n in [
            self.target.player_uid,
            self.target.person_index,
            self.target.team_uid,
            self.target.team_index,
            self.target.manager_uid,
            self.target.manager_index,
        ] {
            hash.update(n.to_le_bytes());
        }
        for owner in [
            self.player,
            self.contract,
            self.history_node,
            self.history_index as u64,
        ] {
            hash.update(owner.to_le_bytes());
        }
        for span in &self.spans {
            hash.update(span.address.to_le_bytes());
            hash.update((span.bytes.len() as u64).to_le_bytes());
            let mut bytes = span.bytes.clone();
            if span.address == self.player && bytes.len() == PLAYER_BYTES {
                crate::scalar_guard_footprint::player(&mut bytes)?;
            } else if span.address == self.contract && bytes.len() == 0xc8 {
                crate::scalar_guard_footprint::contract(&mut bytes)?;
            } else if span.address == self.history_node && bytes.len() == 0x38 {
                let at = 0x22 + self.history_index * 2;
                bytes
                    .get_mut(at..at + 2)
                    .ok_or("Sharpness history guard index is outside its node")?
                    .fill(0);
            }
            hash.update(bytes);
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}
fn history_node(watch: &mut Watch<'_>, owner: u64, uid: u32) -> Result<(u64, usize, i16), String> {
    let tree = watch.bytes(add(owner, 0x80)?, 24)?;
    let root = pointer(word(&tree, 8))?;
    let count = word(&tree, 16);
    if count == 0 || count > MAX_ROWS {
        return Err("Sharpness history tree count is unavailable".into());
    }
    let sentinel = add(owner, 0x88)?;
    let mut node = root;
    let mut parent = sentinel;
    let mut candidate = None;
    let mut seen = BTreeSet::new();
    let (mut lower, mut upper) = (None, None);
    loop {
        if seen.len() >= MAX_TREE_DEPTH || !seen.insert(node) {
            return Err("Sharpness history search is too deep or cyclic".into());
        }
        let bytes = watch.bytes(pointer(node)?, 0x38)?;
        let key = i32::from_le_bytes(bytes[0x1c..0x20].try_into().expect("fixed history UID"));
        if key <= 0
            || lower.is_some_and(|n| key <= n)
            || upper.is_some_and(|n| key >= n)
            || word(&bytes, 0x10) != parent
        {
            return Err("Sharpness history order or parent identity conflicts".into());
        }
        let next = if key < uid as i32 {
            lower = Some(key);
            word(&bytes, 8)
        } else {
            upper = Some(key);
            candidate = Some((node, bytes.clone()));
            word(&bytes, 0)
        };
        if next == 0 {
            break;
        }
        parent = node;
        node = next;
    }
    let (address, bytes) =
        candidate.ok_or("No existing sharpness history UID node; no allocation permitted")?;
    if u32::from_le_bytes(bytes[0x1c..0x20].try_into().expect("history UID")) != uid {
        return Err("No exact existing sharpness history UID node; no insertion permitted".into());
    }
    let index = history_index(bytes[0x20], bytes[0x30])
        .ok_or("Current sharpness history would append, rotate or change count")?;
    Ok((address, index, half(&bytes, 0x22 + index * 2)))
}
fn sample(scope: &mut EngineScope, target: Target) -> Result<Sample, String> {
    if [target.player_uid, target.team_uid, target.manager_uid]
        .into_iter()
        .any(|n| n == 0 || n > i32::MAX as u32)
    {
        return Err("Invalid current sharpness owner UID".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let mut w = Watch {
        memory: scope.memory(),
        base,
        spans: Vec::new(),
    };
    if w.u8(add(base, 0x56d4987)?)? != 1 || matches!(w.u8(add(base, 0x56d4951)?)?, 1 | 2) {
        return Err("Sharpness model is unavailable in this native game type/mode".into());
    }
    pointer(w.u64(add(base, 0x56d48b8)?)?)?;
    w.u32(add(base, 0x56b1db8)?)?; // normal native day/time guard
    let provider = pointer(w.u64(add(base, 0x56d2d08)?)?)?;
    w.profile(provider, 0x55def88, 0x55df338)?;
    w.method(0x55def88, 0x38, 0x1f9f69c)?;
    w.method(0x55def88, 0x358, 0x1f9ee04)?;
    // Pure PM-property lookup returns0 for this fixed non-PM field, so the
    // normal generic prefix cannot allocate or mutate a property bitset.
    let lookup: unsafe extern "C" fn(u32) -> u64 =
        unsafe { std::mem::transmute(add(base, 0x14e8cac)? as usize) };
    if unsafe { lookup(0x50666974) } != 0 {
        return Err("Fixed normal model prefix did not reject this non-PM property".into());
    }
    let person = w.row(0x56d2d80, target.person_index, 0x55a19b8, 0x55a3058)?;
    let player = pointer(
        person
            .checked_sub(0x388)
            .ok_or("Sharpness Player underflow")?,
    )?;
    w.profile(player, 0x5588ee8, 0x558ee60)?;
    let body = w.bytes(player, PLAYER_BYTES)?;
    if word(&body, 0x388) != add(base, 0x558a780)?
        || u32::from_le_bytes(body[0x390..0x394].try_into().expect("Person index"))
            != target.person_index
        || u32::from_le_bytes(body[0x394..0x398].try_into().expect("Person UID"))
            != target.player_uid
        || word(&body, 0x278) != add(base, 0x5589a90)?
        || word(&body, 0x120) != 0
    {
        return Err(
            "Sharpness Player/Person identity or alternate Team resolver is unavailable".into(),
        );
    }
    w.header(add(base, 0x558a780)?, -0x388, add(base, 0x558ee60)?)?;
    w.header(add(base, 0x5589a90)?, -0x278, add(base, 0x558ee60)?)?;
    if w.u64(add(base, 0x5588ee8 - 0x20)?)? != 0x278
        || w.u64(add(base, 0x5588ee8 - 0x18)?)? != 0x388
        || w.u64(add(base, 0x558a780 - 0x3d0)?)? as i64 != -0x110
    {
        return Err("Sharpness native vbase conversion changed".into());
    }
    w.method(0x558a780, 0x3c0, 0xcb8c68)?;
    let actual_person = add(player, 0x278)?;
    let blocker = word(&body, 0x278 + 0x48);
    if blocker != 0 && !eligible_component(&w.bytes(pointer(blocker)?, 0x4c)?) {
        return Err("Sharpness history is blocked by an active nonempty native component".into());
    }
    let team = w.row(0x56d2db0, target.team_index, 0x55a1c88, 0x55a30e8)?;
    w.profile(team, 0x55c2e40, 0x55c3088)?;
    let team_bytes = w.bytes(team, 0x88)?;
    if word(&body, 0x128) != team
        || u32::from_le_bytes(team_bytes[8..12].try_into().expect("Team index"))
            != target.team_index
        || u32::from_le_bytes(team_bytes[12..16].try_into().expect("Team UID")) != target.team_uid
        || team_bytes[0x28] != 0
        || team_bytes[0x2f] != 0
    {
        return Err("Sharpness Player does not belong to the exact managed main Team".into());
    }
    let context = word(&team_bytes, 0x50);
    if context != 0 && w.u32(add(pointer(context)?, 0xc)?)? == 6 {
        return Err("Sharpness normal resolver would enter an alternate Team context".into());
    }
    let club = pointer(word(&team_bytes, 0x30))?;
    w.profile(club, 0x559cf48, 0x559da18)?;
    let club_bytes = w.bytes(club, 0x168)?;
    w.relations_do_not_recurse(club, &club_bytes)?;
    if w.u64(add(actual_person, 0x78)?)? != 0 {
        return Err("Sharpness requires the single exact current FULL_CONTRACT route".into());
    }
    let holder = pointer(w.u64(add(actual_person, 0x80)?)?)?;
    let contracts = w.bytes(holder, 32)?;
    if word(&contracts, 0) != 0 || word(&contracts, 8) != 0 || word(&contracts, 24) != 0 {
        return Err("Sharpness normal contract lookup has alternate owners".into());
    }
    let contract = pointer(word(&contracts, 16))?;
    w.profile(contract, 0x55abd68, 0x55abd40)?;
    let contract_bytes = w.bytes(contract, 0xc8)?;
    if word(&contract_bytes, 8) != person || word(&contract_bytes, 16) != team {
        return Err("Sharpness FULL_CONTRACT owner/Team differs from the current player".into());
    }
    w.method(0x55abd68, 0x90, 0x129fffc)?;
    w.method(0x55abd68, 0x98, 0xd88c8c)?;
    let manager_person = w.row(0x56d2d80, target.manager_index, 0x55a19b8, 0x55a3058)?;
    let human = pointer(
        manager_person
            .checked_sub(0x548)
            .ok_or("Sharpness manager conversion underflow")?,
    )?;
    w.profile(human, 0x55ac480, 0x55b25f8)?;
    if w.u64(manager_person)? != add(base, 0x55ad820)?
        || w.u32(add(manager_person, 8)?)? != target.manager_index
        || w.u32(add(manager_person, 12)?)? != target.manager_uid
        || word(&team_bytes, 0x80) != human
        || w.u64(add(base, 0x55ac480 - 0x20)?)? != 0x548
        || w.u64(add(base, 0x55ad820 - 0x700)?)? as i64 != -0x548
    {
        return Err("Sharpness current Human manager differs from the exact managed anchor".into());
    }
    w.header(add(base, 0x55ad820)?, -0x548, add(base, 0x55b25f8)?)?;
    w.method(0x55ad820, 0x1b0, 0x1300058)?;
    w.method(0x55ad820, 0x6f0, 0x1300074)?;
    let provider = pointer(w.u64(add(base, 0x56d2d08)?)?)?;
    w.profile(provider, 0x55def88, 0x55df338)?;
    w.method(0x55def88, 0x300, 0x1f9ce2c)?;
    let training = pointer(w.u64(add(base, 0x56a5740)?)?)?;
    w.profile(training, 0x55f9778, 0x55f9818)?;
    w.bytes(training, 0xe8)?;
    let (history_node, history_index, history_raw) =
        history_node(&mut w, training, target.player_uid)?;
    let raw = half(&body, PLAYER_RAW as usize);
    if !observed(i32::from(raw)) || history_raw != raw {
        return Err(
            "Sharpness current sample and raw field do not have an exact reversible inverse".into(),
        );
    }
    let getter: unsafe extern "C" fn(*const c_void, bool) -> i16 =
        unsafe { std::mem::transmute(add(base, 0xd19e70)? as usize) };
    // false is the read-only leaf. true would dispatch another provider update.
    if unsafe { getter(player as *const c_void, false) } != raw {
        return Err("Ordinary native Pfit getter conflicts with independent storage read".into());
    }
    let result = Sample {
        target,
        player,
        contract,
        history_node,
        history_index,
        raw,
        spans: w.spans,
    };
    scope.check_idle()?;
    Ok(result)
}
fn stable(scope: &mut EngineScope, target: Target) -> Result<Sample, String> {
    let first = sample(scope, target)?;
    let second = sample(scope, target)?;
    if first != second {
        return Err("Sharpness owner/history changed during independent inspection".into());
    }
    Ok(second)
}

fn preserved(before: &Sample, after: &Sample) -> bool {
    let Some(player_raw) = before.player.checked_add(PLAYER_RAW) else {
        return false;
    };
    let Some(history_offset) = before
        .history_index
        .checked_mul(2)
        .and_then(|n| n.checked_add(0x22))
        .and_then(|n| u64::try_from(n).ok())
    else {
        return false;
    };
    let Some(history_raw) = before.history_node.checked_add(history_offset) else {
        return false;
    };
    let mut expected = before.clone();
    expected.raw = after.raw;
    for (span, observed) in expected.spans.iter_mut().zip(&after.spans) {
        for selected in [player_raw, history_raw] {
            for byte in 0..2 {
                let Some(address) = selected.checked_add(byte) else {
                    return false;
                };
                if let Some(at) = address
                    .checked_sub(span.address)
                    .and_then(|at| usize::try_from(at).ok())
                    .filter(|at| *at < span.bytes.len())
                {
                    let Some(value) = observed.bytes.get(at) else {
                        return false;
                    };
                    span.bytes[at] = *value;
                }
            }
        }
    }
    expected == *after
}

pub(crate) fn inspect(scope: &mut EngineScope, target: Target) -> Result<Value, String> {
    proofs(scope)?;
    let value = stable(scope, target)?;
    Ok(
        json!({"phase":"ready","field":FIELD,"playerId":target.player_uid,"personIndex":target.person_index,"value":displayed(i32::from(value.raw))?,"nativeValue":value.raw,"canEdit":reversible(i32::from(value.raw)),"guard":value.guard()?,"directSharpnessPercentUnits":true,"historyInverseVerified":true}),
    )
}
#[repr(C, align(8))]
struct Carrier {
    handler: u64,
    payload: i32,
    padding: u32,
}
unsafe extern "C" {
    fn fm27_model_set_u32_noexcept(
        entry: usize,
        player: *mut c_void,
        data_id: u32,
        carrier: *const c_void,
        attempted: *mut u32,
        handled: *mut u32,
    ) -> u32;
}
fn dispatch(scope: &mut EngineScope, before: &Sample, requested: i16) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    memory.writable(add(before.player, PLAYER_RAW)?, 2)?;
    memory.writable(
        add(before.history_node, 0x22 + before.history_index as u64 * 2)?,
        2,
    )?;
    let singleton = pointer(memory.u64(add(base, 0x573bba0)?)?)?;
    let handler = add(singleton, 0x28)?;
    if memory.u64(handler)? != add(base, 0x569cc88)?
        || memory.u8(add(handler, 8)?)? != 1
        || memory.u64(add(base, 0x569cc88 + 0x48)?)? != add(base, 0x4406ef8)?
    {
        return Err("Initialized sharpness Int32 carrier changed".into());
    }
    let mut carrier = Carrier {
        handler: 0,
        payload: 0,
        padding: 0,
    };
    let construct: unsafe extern "C" fn(*mut Carrier, i32) -> *mut Carrier =
        unsafe { std::mem::transmute(add(base, 0x4403ec0)? as usize) };
    if !std::ptr::eq(
        unsafe { construct(&mut carrier, i32::from(requested)) },
        &carrier,
    ) || carrier.handler != handler
        || carrier.payload != i32::from(requested)
    {
        return Err("Sharpness integer carrier did not preserve its exact value".into());
    }
    scope.check_idle()?;
    if sample(scope, before.target)? != *before {
        return Err("Sharpness complete owner/history changed before normal dispatch".into());
    }
    scope.check_before_scalar_write()?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u32_noexcept(
            add(base, 0xd3aea8)? as usize,
            before.player as *mut c_void,
            0x50666974,
            (&carrier as *const Carrier).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if !crate::player_edits::model_dispatch_returned(status, attempted, handled) {
        return Err(
            "Sharpness model call did not establish a verified result; outcome is unknown; do not retry".into(),
        );
    }
    Ok(())
}
pub(crate) fn apply(
    scope: &mut EngineScope,
    target: Target,
    expected: i32,
    requested: i32,
    guard: &str,
) -> Result<Value, String> {
    if expected == requested || !reversible(expected) || !reversible(requested) {
        return Err(
            "Sharpness forward and exact inverse must use distinct positive native1-10000".into(),
        );
    }
    proofs(scope)?;
    let before = stable(scope, target)?;
    if i32::from(before.raw) != expected || before.guard()? != guard {
        return Err("Sharpness exact value, native owner or history conflicts".into());
    }
    dispatch(scope, &before, requested as i16)?;
    let after = stable(scope, target).map_err(|_| {
        "Sharpness model was dispatched; independent full readback is unknown; do not retry"
    })?;
    if i32::from(after.raw) != requested || !preserved(&before, &after) {
        return Err("Sharpness model was dispatched; current history or neighbouring native state differs; do not retry".into());
    }
    Ok(
        json!({"phase":"verified","field":FIELD,"playerId":target.player_uid,"personIndex":target.person_index,"guard":guard,"before":displayed(expected)?,"after":displayed(requested)?,"nativeBefore":expected,"nativeAfter":requested,"nativeOwnerThread":true,"nativeReadbackVerified":true,"neighbouringFieldsPreserved":true,"normalSharpnessModelUpdate":true,"historyInverseVerified":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sharpness_display_and_inverse_are_separate_from_condition() {
        assert_eq!(displayed(0).unwrap(), json!(1));
        assert_eq!(displayed(5949).unwrap(), json!(59));
        assert_eq!(displayed(5950).unwrap(), json!(60));
        assert_eq!(displayed(10000).unwrap(), json!(100));
        assert!(!reversible(0));
        assert!(reversible(1));
        assert!(displayed(10001).is_err());
    }
    #[test]
    fn existing_history_overwrite_never_appends_or_rotates() {
        for count in 0..=8 {
            for head in 0..=7 {
                let index = history_index(count, head);
                if (1..=7).contains(&count) && head <= 6 && (count == 7 || head == 0) {
                    assert!(index.is_some_and(|i| i < usize::from(count) && i < 7));
                } else {
                    assert!(index.is_none());
                }
            }
        }
        let mut node = [0u8; 0x38];
        node[0x20] = 7;
        node[0x30] = 4;
        let selected = history_index(7, 4).unwrap();
        for i in 0..7 {
            node[0x22 + i * 2..0x24 + i * 2].copy_from_slice(&(6000i16 + i as i16).to_le_bytes());
        }
        let old = node;
        let at = 0x22 + selected * 2;
        let raw = half(&node, at);
        node[at..at + 2].copy_from_slice(&10000i16.to_le_bytes());
        node[at..at + 2].copy_from_slice(&raw.to_le_bytes());
        assert_eq!(old, node);
    }
    fn fixture() -> Sample {
        let player = 0x1000;
        let history_node = 0x2000;
        let mut body = vec![0x11u8; PLAYER_BYTES];
        body[PLAYER_RAW as usize..PLAYER_RAW as usize + 2].copy_from_slice(&5949i16.to_le_bytes());
        let mut history = vec![0x22u8; 0x38];
        history[0x20] = 7;
        history[0x30] = 4;
        let history_index = history_index(7, 4).unwrap();
        history[0x22 + history_index * 2..0x24 + history_index * 2]
            .copy_from_slice(&5949i16.to_le_bytes());
        let mut contract = vec![0x33u8; 0xc8];
        contract[0x20..0x24].copy_from_slice(&10000u32.to_le_bytes());
        contract[0x48..0x4c].copy_from_slice(&((2030u32 << 16) | (127 << 9) | 365).to_le_bytes());
        Sample {
            target: Target {
                player_uid: 1,
                person_index: 2,
                team_uid: 3,
                team_index: 4,
                manager_uid: 5,
                manager_index: 6,
            },
            player,
            contract: 0x3000,
            history_node,
            history_index,
            raw: 5949,
            spans: vec![
                Span {
                    address: player,
                    bytes: body,
                },
                Span {
                    address: history_node,
                    bytes: history,
                },
                Span {
                    address: 0x3000,
                    bytes: contract,
                },
            ],
        }
    }
    #[test]
    fn owner_guard_is_stable_for_sibling_closed_scalars_but_receipts_are_not() {
        let before = fixture();
        let guard = before.guard().unwrap();
        for at in crate::player_attribute_fields::FIELDS
            .iter()
            .map(|spec| spec.offset)
            .chain(
                crate::player_attribute_fields::POSITIONS
                    .iter()
                    .map(|spec| spec.offset()),
            )
            .chain(
                crate::player_attribute_fields::REPUTATIONS
                    .iter()
                    .map(|spec| spec.offset),
            )
            .chain(
                crate::player_edits::owner_guard_cells()
                    .into_iter()
                    .map(|(at, _)| at),
            )
            .chain([crate::morale_edits::PLAYER_RAW])
        {
            let mut sibling = before.clone();
            sibling.spans[0].bytes[at as usize] ^= 1;
            assert_eq!(
                guard,
                sibling.guard().unwrap(),
                "sibling Player cell {at:x}"
            );
            assert_ne!(before, sibling);
            assert!(!preserved(&before, &sibling));
        }
        for at in [0x20, 0x48, 0x4a] {
            let mut sibling = before.clone();
            sibling.spans[2].bytes[at] ^= 1;
            assert_eq!(
                guard,
                sibling.guard().unwrap(),
                "sibling contract term {at:x}"
            );
            assert!(!preserved(&before, &sibling));
        }
    }
    #[test]
    fn exact_sharpness_readback_masks_only_player_and_current_history_halfwords() {
        let before = fixture();
        let guard = before.guard().unwrap();
        let mut changed = before.clone();
        changed.raw = 10000;
        changed.spans[0].bytes[PLAYER_RAW as usize..PLAYER_RAW as usize + 2]
            .copy_from_slice(&10000i16.to_le_bytes());
        let at = 0x22 + changed.history_index * 2;
        changed.spans[1].bytes[at..at + 2].copy_from_slice(&10000i16.to_le_bytes());
        assert_eq!(guard, changed.guard().unwrap());
        assert!(preserved(&before, &changed));
        for (span_index, span) in before.spans.iter().enumerate() {
            for byte in 0..span.bytes.len() {
                if span_index == 0 && (PLAYER_RAW as usize..PLAYER_RAW as usize + 2).contains(&byte)
                    || span_index == 1 && (at..at + 2).contains(&byte)
                {
                    continue;
                }
                let mut drift = changed.clone();
                drift.spans[span_index].bytes[byte] ^= 1;
                assert!(
                    !preserved(&before, &drift),
                    "extra receipt byte {span_index}:{byte:x}"
                );
            }
        }
        for (span, at) in [
            (0, 0x120),
            (0, 0x128),
            (0, 0x270),
            (0, 0x278 + 0x80),
            (0, 0x388),
            (0, 0x394),
            (1, 0x20),
            (1, 0x30),
            (1, 0x22),
            (2, 0),
            (2, 8),
            (2, 0x10),
            (2, 0x2b),
            (2, 0x44),
        ] {
            let mut drift = changed.clone();
            drift.spans[span].bytes[at] ^= 1;
            assert_ne!(guard, drift.guard().unwrap());
        }
        let mut changed_time = changed.clone();
        changed_time.spans[2].bytes[0x49] ^= 2;
        assert_ne!(guard, changed_time.guard().unwrap());
        assert!(!preserved(&before, &changed_time));
        let mut shifted_layout = changed.clone();
        shifted_layout.spans[0].bytes[PLAYER_RAW as usize + 2..PLAYER_RAW as usize + 4]
            .copy_from_slice(&10000i16.to_le_bytes());
        assert_eq!(guard, shifted_layout.guard().unwrap());
        assert!(!preserved(&before, &shifted_layout));
        let mut reused_node = changed.clone();
        reused_node.history_node += 0x100;
        assert_ne!(guard, reused_node.guard().unwrap());
        assert!(!preserved(&before, &reused_node));
        let mut rotated_index = changed.clone();
        rotated_index.history_index += 1;
        assert_ne!(guard, rotated_index.guard().unwrap());
        assert!(!preserved(&before, &rotated_index));
        let mut rebound_contract = changed.clone();
        rebound_contract.contract += 0x100;
        assert_ne!(guard, rebound_contract.guard().unwrap());
        assert!(!preserved(&before, &rebound_contract));
        let mut other_owner = changed;
        other_owner.target.manager_uid += 1;
        assert_ne!(guard, other_owner.guard().unwrap());
    }
    #[test]
    fn active_nonempty_unknown_components_are_not_assumed_harmless() {
        let mut bytes = [0u8; 0x4c];
        assert!(eligible_component(&bytes));
        bytes[0x4b] = 1;
        assert!(eligible_component(&bytes));
        bytes[0] = 8;
        assert!(!eligible_component(&bytes));
        bytes[0x4b] = 0;
        assert!(eligible_component(&bytes));
        assert!(!eligible_component(&bytes[..0x4b]));
    }
}
