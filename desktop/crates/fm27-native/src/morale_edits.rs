//! Closed normal Pmor base-morale scalar. No stochastic morale action,
//! alternative context or history mutation. Normal setter + pure clamp and
//! read-only getter. Source: fm27-morale-write-20261108/README.md.
use crate::{engine_queue::EngineScope, native_access::NativeAccess};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::ffi::c_void;

pub(crate) const FIELD: &str = "morale";
pub(crate) const PLAYER_RAW: u64 = 0x264;
const PLAYER_BYTES: usize = 0x400;
const MAX_ROWS: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) player_uid: u32,
    pub(crate) person_index: u32,
}
pub(crate) fn observed(raw: i32) -> bool {
    (0..=20).contains(&raw)
}
pub(crate) fn reversible(raw: i32) -> bool {
    (1..=20).contains(&raw)
}
pub(crate) fn displayed(raw: i32) -> Result<Value, String> {
    if !observed(raw) {
        return Err("Morale is outside its independently observed native units".into());
    }
    Ok(json!(raw))
}
fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Morale address overflow".into())
}
fn pointer(value: u64) -> Result<u64, String> {
    if value == 0 || !value.is_multiple_of(8) {
        return Err("Morale native owner is null or unaligned".into());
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
                .map_err(|_| "Morale u32 width")?,
        ))
    }
    fn u8(&mut self, address: u64) -> Result<u8, String> {
        Ok(self.bytes(address, 1)?[0])
    }
    fn header(&mut self, vptr: u64, top: i64, rtti: u64) -> Result<(), String> {
        if self.u64(vptr.checked_sub(16).ok_or("Morale vtable underflow")?)? as i64 != top
            || self.u64(vptr.checked_sub(8).ok_or("Morale RTTI underflow")?)? != rtti
        {
            return Err("Morale concrete native type header changed".into());
        }
        Ok(())
    }
    fn profile(&mut self, object: u64, vptr: u64, rtti: u64) -> Result<(), String> {
        let vptr = add(self.base, vptr)?;
        if self.u64(object)? != vptr {
            return Err("Morale concrete native owner changed".into());
        }
        self.header(vptr, 0, add(self.base, rtti)?)
    }
    fn method(&mut self, vptr: u64, offset: u64, expected: u64) -> Result<(), String> {
        if self.u64(add(self.base, vptr + offset)?)? != add(self.base, expected)? {
            return Err("Morale fixed normal native method changed".into());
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
            .ok_or("Morale table span is reversed")?
            / 8;
        if count == 0 || count > MAX_ROWS || u64::from(index) >= count {
            return Err("Morale target is outside its exact native table".into());
        }
        pointer(self.u64(add(begin, u64::from(index) * 8)?)?)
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
        return Err("Pinned match-morale normal source changed".into());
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
            0xd0ced8,
            1376,
            "e96955d86727a2bf257b7eb24818c6dc880cbb92f53bac0bc672869d66ccf7f1",
        ),
        (
            0xd32ba8,
            156,
            "4377bd874657fc744891029715eece46b28da6bf2b8199db6c1b156b90f8742c",
        ),
        (
            0xcf61d4,
            8,
            "f10092875137d34211416ece3325437ad942308c82b64bd3c93d238b9c5d1605",
        ),
        (
            0xd5c42c,
            68,
            "1bcc066caf632fb28eb7ee290488925481fa1319a2245735b5245ac6bffa1a65",
        ),
        (
            0x148f4c0,
            84,
            "0bbcb291971498f3812946f0484bef7bbd3cc1cef6299c9ddfb13971e8e8326e",
        ),
        (
            0xca4640,
            24,
            "0a3f211c122334f1ccd799afcee3155b50897632e8b5fa2d6a97f6c15006c8eb",
        ),
        (
            0x3d574b0,
            412,
            "78b0d4b5f4560c664509fecaf04e43d17aa48dce579c84d5aa02e1fac5491664",
        ),
        (
            0xcb373c,
            76,
            "3d26e3e6eabeea20de4e0ea5686076797c9ea84f4100baa33b2512a68d7f68e5",
        ),
        (
            0xcb42ac,
            40,
            "76f8bba6ae58f5c78e1afa66cf450a6fc42a2db0a5c5a03bf29f193eeedd75f3",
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
fn valid_date(raw: u32) -> bool {
    let year = raw >> 16;
    let day = raw & 511;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    (1901..=9999).contains(&year) && (1..=if leap { 366 } else { 365 }).contains(&day)
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    target: Target,
    player: u64,
    raw: i16,
    spans: Vec<Span>,
}
impl Sample {
    fn guard(&self) -> Result<String, String> {
        let mut hash = Sha256::new();
        hash.update(b"fm27-base-morale-owner-and-range/v2");
        hash.update(self.target.player_uid.to_le_bytes());
        hash.update(self.target.person_index.to_le_bytes());
        hash.update(self.player.to_le_bytes());
        for span in &self.spans {
            hash.update(span.address.to_le_bytes());
            hash.update((span.bytes.len() as u64).to_le_bytes());
            let mut bytes = span.bytes.clone();
            if span.address == self.player && bytes.len() == PLAYER_BYTES {
                crate::scalar_guard_footprint::player(&mut bytes)?;
            }
            hash.update(bytes);
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}
fn sample(scope: &mut EngineScope, target: Target) -> Result<Sample, String> {
    if target.player_uid == 0 || target.player_uid > i32::MAX as u32 {
        return Err("Invalid current player UID for morale".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let mut w = Watch {
        memory: scope.memory(),
        base,
        spans: Vec::new(),
    };
    if w.u8(add(base, 0x56d4987)?)? != 1 || matches!(w.u8(add(base, 0x56d4951)?)?, 1 | 2) {
        return Err("Normal full-range morale is unavailable in this game mode".into());
    }
    w.u8(add(base, 0x56d4950)?)?;
    pointer(w.u64(add(base, 0x56d48b8)?)?)?;
    let today = w.u32(add(base, 0x56b1db8)?)?;
    if !valid_date(today) || w.u32(add(base, 0x52efdf0)?)? != 0x076c0001 {
        return Err("Morale age context would require an unverified native date fallback".into());
    }
    let provider = pointer(w.u64(add(base, 0x56d2d08)?)?)?;
    w.profile(provider, 0x55def88, 0x55df338)?;
    w.method(0x55def88, 0x38, 0x1f9f69c)?;
    w.method(0x55def88, 0x358, 0x1f9ee04)?;
    // Pure PM-property lookup returns0 for this fixed non-PM field, so the
    // normal generic prefix cannot allocate or mutate a property bitset.
    let lookup: unsafe extern "C" fn(u32) -> u64 =
        unsafe { std::mem::transmute(add(base, 0x14e8cac)? as usize) };
    if unsafe { lookup(0x506d6f72) } != 0 {
        return Err("Fixed normal model prefix did not reject this non-PM property".into());
    }
    let person = w.row(0x56d2d80, target.person_index, 0x55a19b8, 0x55a3058)?;
    let player = pointer(person.checked_sub(0x388).ok_or("Morale Player underflow")?)?;
    w.profile(player, 0x5588ee8, 0x558ee60)?;
    let body = w.bytes(player, PLAYER_BYTES)?;
    if word(&body, 0x388) != add(base, 0x558a780)?
        || u32::from_le_bytes(body[0x390..0x394].try_into().expect("Person index"))
            != target.person_index
        || u32::from_le_bytes(body[0x394..0x398].try_into().expect("Person UID"))
            != target.player_uid
        || word(&body, 0x278) != add(base, 0x5589a90)?
    {
        return Err("Morale Player/Person native identity changed".into());
    }
    w.header(add(base, 0x558a780)?, -0x388, add(base, 0x558ee60)?)?;
    w.header(add(base, 0x5589a90)?, -0x278, add(base, 0x558ee60)?)?;
    if w.u64(add(base, 0x5588ee8 - 0x20)?)? != 0x278
        || w.u64(add(base, 0x5588ee8 - 0x18)?)? != 0x388
    {
        return Err("Morale Player/Person vbase conversions changed".into());
    }
    for offset in [0x1c8, 0x390, 0x3a8] {
        if w.u64(add(base, 0x558a780 - offset)?)? as i64 != -0x110 {
            return Err("Morale birth/history actual-person conversion changed".into());
        }
    }
    for (vp, offset, function) in [
        (0x558a780, 0x138, 0x148f4c0),
        (0x558a780, 0x1b8, 0xca4640),
        (0x558a780, 0x398, 0xcb42ac),
        (0x558a780, 0x380, 0xcb373c),
        (0x5589a90, 0x258, 0xcf61d4),
        (0x5588ee8, 0x288, 0xd5c42c),
    ] {
        w.method(vp, offset, function)?;
    }
    let actual_person = add(player, 0x278)?;
    let birth = u32::from_le_bytes(
        body[0x278 + 0x58..0x278 + 0x5c]
            .try_into()
            .expect("native birthdate"),
    );
    if !valid_date(birth) {
        return Err(
            "Morale birthdate is invalid/default; ordinary age getter is unavailable".into(),
        );
    }
    if w.u64(add(actual_person, 0x78)?)? != 0 {
        return Err("Morale normalization would inspect a different history owner".into());
    }
    let holder = pointer(w.u64(add(actual_person, 0x80)?)?)?;
    if word(&w.bytes(holder, 32)?, 0) != 0 {
        return Err("Morale normalization would inspect contract history".into());
    }
    let raw = i16::from(body[PLAYER_RAW as usize] as i8);
    if !observed(i32::from(raw)) {
        return Err("Current native morale is outside exact0-20 levels".into());
    }
    // Both selected history getters are now proven pure NULL. All remaining
    // clamp callees are fixed arithmetic/loads; valid dates exclude its only
    // global fallback store. Endpoints prove the whole monotonic1-20 inverse.
    let normalize: unsafe extern "C" fn(*const c_void, i32, i32) -> i32 =
        unsafe { std::mem::transmute(add(base, 0xd0ced8)? as usize) };
    if unsafe { normalize(player as *const c_void, 1, 1) } != 1
        || unsafe { normalize(player as *const c_void, 20, 1) } != 20
    {
        return Err("Current morale context narrows the normal1-20 reversible range".into());
    }
    let read: unsafe extern "C" fn(*const c_void, bool) -> i8 =
        unsafe { std::mem::transmute(add(base, 0xd32ba8)? as usize) };
    // false is the base Pmor value; true can resolve another context and is forbidden.
    if i16::from(unsafe { read(player as *const c_void, false) }) != raw {
        return Err("Independent normal morale getter differs from native storage".into());
    }
    let result = Sample {
        target,
        player,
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
        return Err("Morale normalization inputs changed during independent inspection".into());
    }
    Ok(second)
}

fn preserved(before: &Sample, after: &Sample) -> bool {
    let Some(selected) = before.player.checked_add(PLAYER_RAW) else {
        return false;
    };
    let mut expected = before.clone();
    expected.raw = after.raw;
    for (span, observed) in expected.spans.iter_mut().zip(&after.spans) {
        if let Some(at) = selected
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
    expected == *after
}

pub(crate) fn inspect(scope: &mut EngineScope, target: Target) -> Result<Value, String> {
    proofs(scope)?;
    let value = stable(scope, target)?;
    Ok(
        json!({"phase":"ready","field":FIELD,"playerId":target.player_uid,"personIndex":target.person_index,"value":displayed(i32::from(value.raw))?,"nativeValue":value.raw,"canEdit":reversible(i32::from(value.raw)),"guard":value.guard()?,"directMoraleLevelUnits":true,"inverseRangeVerified":true}),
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
    memory.writable(add(before.player, PLAYER_RAW)?, 1)?;
    let singleton = pointer(memory.u64(add(base, 0x573bba0)?)?)?;
    let handler = add(singleton, 0x28)?;
    if memory.u64(handler)? != add(base, 0x569cc88)?
        || memory.u8(add(handler, 8)?)? != 1
        || memory.u64(add(base, 0x569cc88 + 0x48)?)? != add(base, 0x4406ef8)?
    {
        return Err("Initialized morale Int32 carrier changed".into());
    }
    let mut value = Carrier {
        handler: 0,
        payload: 0,
        padding: 0,
    };
    let construct: unsafe extern "C" fn(*mut Carrier, i32) -> *mut Carrier =
        unsafe { std::mem::transmute(add(base, 0x4403ec0)? as usize) };
    if !std::ptr::eq(
        unsafe { construct(&mut value, i32::from(requested)) },
        &value,
    ) || value.handler != handler
        || value.payload != i32::from(requested)
    {
        return Err("Morale integer carrier did not preserve its value".into());
    }
    scope.check_idle()?;
    if sample(scope, before.target)? != *before {
        return Err("Morale full reversible context changed before model dispatch".into());
    }
    scope.check_before_scalar_write()?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u32_noexcept(
            add(base, 0xd3aea8)? as usize,
            before.player as *mut c_void,
            0x506d6f72,
            (&value as *const Carrier).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if !crate::player_edits::model_dispatch_returned(status, attempted, handled) {
        return Err("Morale model call did not establish a verified result; outcome is unknown; do not retry".into());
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
        return Err("Morale forward/inverse require distinct exact positive1-20 levels".into());
    }
    proofs(scope)?;
    let before = stable(scope, target)?;
    if i32::from(before.raw) != expected || before.guard()? != guard {
        return Err("Morale exact value, owner or full inverse-range context conflicts".into());
    }
    dispatch(scope, &before, requested as i16)?;
    let after = stable(scope, target).map_err(|_| {
        "Morale model was dispatched; independent readback is unknown; do not retry"
    })?;
    if i32::from(after.raw) != requested || !preserved(&before, &after) {
        return Err("Morale model was dispatched; selected byte or complete neighbour readback conflicts; do not retry".into());
    }
    Ok(
        json!({"phase":"verified","field":FIELD,"playerId":target.player_uid,"personIndex":target.person_index,"guard":guard,"before":displayed(expected)?,"after":displayed(requested)?,"nativeBefore":expected,"nativeAfter":requested,"nativeOwnerThread":true,"nativeReadbackVerified":true,"neighbouringFieldsPreserved":true,"normalMoraleModelUpdate":true,"inverseRangeVerified":true}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn morale_is_a_level_with_truthful_zero_and_exact_positive_inverse() {
        assert_eq!(displayed(0).unwrap(), json!(0));
        assert!(!reversible(0));
        for n in 1..=20 {
            assert_eq!(displayed(n).unwrap(), json!(n));
            assert!(reversible(n));
        }
        assert!(displayed(-1).is_err());
        assert!(displayed(21).is_err());
    }
    #[test]
    fn age_fallback_is_excluded_before_normalization() {
        assert!(!valid_date(0x076c0001));
        assert!(!valid_date(0));
        assert!(valid_date((2024 << 16) | 366));
        assert!(!valid_date((2025 << 16) | 366));
        assert!(valid_date((2026 << 16) | 312));
        assert!(!valid_date((2026 << 16) | 511));
    }
    fn fixture() -> Sample {
        let mut body = vec![0x11u8; PLAYER_BYTES];
        body[PLAYER_RAW as usize] = 12;
        Sample {
            target: Target {
                player_uid: 1,
                person_index: 2,
            },
            player: 0x1000,
            raw: 12,
            spans: vec![Span {
                address: 0x1000,
                bytes: body,
            }],
        }
    }
    #[test]
    fn sibling_closed_cells_do_not_rebind_the_public_owner_guard() {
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
            .chain([crate::match_sharpness::PLAYER_RAW])
        {
            let mut sibling = before.clone();
            sibling.spans[0].bytes[at as usize] ^= 1;
            assert_eq!(guard, sibling.guard().unwrap(), "sibling cell {at:x}");
            assert_ne!(before, sibling);
            assert!(!preserved(&before, &sibling), "not a morale receipt {at:x}");
        }
    }
    #[test]
    fn full_morale_readback_allows_only_its_selected_byte() {
        let before = fixture();
        let guard = before.guard().unwrap();
        let mut changed = before.clone();
        changed.raw = 20;
        changed.spans[0].bytes[PLAYER_RAW as usize] = 20;
        assert_eq!(guard, changed.guard().unwrap());
        assert!(preserved(&before, &changed));
        for byte in 0..PLAYER_BYTES {
            if byte == PLAYER_RAW as usize {
                continue;
            }
            let mut drift = changed.clone();
            drift.spans[0].bytes[byte] ^= 1;
            assert!(!preserved(&before, &drift), "extra receipt byte {byte:x}");
        }
        for at in [
            0,
            PLAYER_RAW as usize - 1,
            PLAYER_RAW as usize + 1,
            0x120,
            0x128,
            0x278 + 0x58,
            0x278 + 0x78,
            0x278 + 0x80,
            0x270,
            0x278,
            0x388,
            0x390,
            0x394,
        ] {
            let mut drift = changed.clone();
            drift.spans[0].bytes[at] ^= 1;
            assert_ne!(guard, drift.guard().unwrap());
        }
        let mut shifted = changed;
        shifted.spans[0].bytes[PLAYER_RAW as usize + 1] = 20;
        assert_ne!(guard, shifted.guard().unwrap());
        assert!(!preserved(&before, &shifted));
        let mut rebound = before.clone();
        rebound.player += 8;
        assert_ne!(guard, rebound.guard().unwrap());
        assert!(!preserved(&before, &rebound));
        let mut other_uid = before.clone();
        other_uid.target.player_uid += 1;
        assert_ne!(guard, other_uid.guard().unwrap());
        assert!(!preserved(&before, &other_uid));
    }
}
