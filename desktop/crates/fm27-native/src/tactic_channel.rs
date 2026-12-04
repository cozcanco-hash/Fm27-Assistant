//! Exact owned Tempo channel lookup. A retained managed binding is necessary
//! but never sufficient for a normal gameplay dispatch capability. This module
//! only links that private binding to its actual handler/projection and owns an
//! ordinary intrusive reference for the duration of the native callback.
use super::super::tactic_read::OwnedTempoBinding;
use super::{
    add, pointer, profile, source::SourceSample, EngineScope, NativeAccess,
    VerifiedTacticProjection,
};
use std::{
    collections::BTreeSet,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

const DATA_SYSTEM: u64 = 0x56a4a98;
const MODEL_VPTR: u64 = 0x55fa890;
const MODEL_RTTI: u64 = 0x55fa8b0;
const MAX_CHANNELS: usize = 256;
const MAX_REFS: u32 = 1_000_000;
const HANDLER_SLOTS: &[(u64, u64)] = &[
    (8, 0x56ed8c),
    (0x60, 0x4fe58c),
    (0xf0, 0x56ee5c),
    (0x100, 0x56f044),
    (0x148, 0x56ee50),
    (0x158, 0x10aaec),
    (0x168, 0x520900),
];
const NOTIFICATION_TUPLE: u64 = 0x52f3128;
const NOTIFICATION_WORDS: [u32; 2] = [0x356b626b, 0x6b315470];
fn notification_tuple_matches(bytes: &[u8]) -> bool {
    bytes.len() == 8
        && bytes
            .as_chunks::<4>()
            .0
            .iter()
            .zip(NOTIFICATION_WORDS)
            .all(|(word, expected)| u32::from_le_bytes(*word) == expected)
}

static RELEASE_UNRESOLVED: AtomicBool = AtomicBool::new(false);
pub(super) fn unresolved() -> bool {
    RELEASE_UNRESOLVED.load(Ordering::Acquire)
}
struct Layout {
    manager: u64,
    tree: u64,
    key: u64,
    value: u64,
    property: u64,
    reference_count: u64,
    model: u64,
    model_team: u64,
    model_person: u64,
    invalid_flags: u64,
    update_state: u64,
    dirty: u64,
}
const LAYOUT: Layout = Layout {
    manager: 0x18,
    tree: 0x20,
    key: 0x20,
    value: 0x28,
    property: 0x44,
    reference_count: 8,
    model: 0x5350,
    model_team: 0x5178,
    model_person: 0x5180,
    invalid_flags: 0x9c,
    update_state: 0x9d,
    dirty: 0x534d,
};

fn find_channel(
    mut word: impl FnMut(u64) -> Result<u64, String>,
    header: u64,
    key: u64,
) -> Result<Option<u64>, String> {
    if key == 0 {
        return Err("The owned Tempo channel key is absent".into());
    }
    let mut node = word(header)?;
    let mut parent = header;
    let mut seen = BTreeSet::new();
    let (mut lower, mut upper) = (None, None);
    while node != 0 {
        pointer(node)?;
        if seen.len() >= MAX_CHANNELS || !seen.insert(node) || word(add(node, 0x10)?)? != parent {
            return Err("The owned channel tree changed or exceeds its bound".into());
        }
        let actual = word(add(node, LAYOUT.key)?)?;
        if actual == 0
            || lower.is_some_and(|value| actual <= value)
            || upper.is_some_and(|value| actual >= value)
        {
            return Err("The owned channel tree ordering is invalid".into());
        }
        if actual == key {
            return Ok(Some(add(node, LAYOUT.value)?));
        }
        parent = node;
        if key < actual {
            upper = Some(actual);
            node = word(node)?;
        } else {
            lower = Some(actual);
            node = word(add(node, 8)?)?;
        }
    }
    Ok(None)
}

const CODE_PROFILE: &[(u64, usize, &str)] = &[
    (
        0x77ae60,
        76,
        "6b177fe461f2633db79de2378229fae51cf8144aefe5c2607102b2cbbe982dda",
    ),
    (
        0x769694,
        28,
        "d6fed5629408940733e9bcdcbb340aff0f97a99382df6f4db26a082bd90d3120",
    ),
    (
        0x56ed8c,
        48,
        "69d30eaf92bd17f93942c650ce7a4c33b31a1c9841d73c7ba91bdba8ac81c415",
    ),
    (
        0x56ee50,
        12,
        "e9f80b71d3f0ea45584ead02ac1b839fc45332783843a6a22883ed65344ab46a",
    ),
    (
        0x56ee5c,
        12,
        "e9f80b71d3f0ea45584ead02ac1b839fc45332783843a6a22883ed65344ab46a",
    ),
    (
        0x56f044,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0x10aaec,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0x520900,
        408,
        "e19b049b080bbf7941c9b8f2101cdf48147e334680e613b7b8f75c7e7ee23fe3",
    ),
    // 0x5404bc is an interior path of this complete function body.
    (
        0x53f4dc,
        5840,
        "dd44937b0d82f65655089bae418244949e923501e73d664736fba2064dda6b8e",
    ),
    // Exact branch thunk; destination0x2ecd4f0 is already pinned by source.
    (
        0x2ecec34,
        4,
        "1224a45328c41f214e4328f82ec480fcf99719e5b83924c1614af51247622fca",
    ),
];
fn check_code(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    for &(offset, size, expected) in CODE_PROFILE {
        memory.tactic_code(base, offset, size, expected)?;
    }
    if !notification_tuple_matches(&memory.bytes(add(base, NOTIFICATION_TUPLE)?, 8)?) {
        return Err("The fixed normal tactic notification tuple changed".into());
    }
    Ok(())
}

/// Callback-local passive link observation. Every native field is copied
/// through bounded Mach reads; no native handler is dereferenced or retained.
/// The retained root is rechecked on main before publishing this observation.
/// This deliberately supplies no lifetime or normal-dispatch authority.
pub(super) fn observe(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    source: &SourceSample,
) -> Result<VerifiedTacticProjection, String> {
    source.check_frame(scope)?;
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    check_code(memory, base)?;
    let system = pointer(memory.u64(add(base, DATA_SYSTEM)?)?)?;
    let manager = pointer(memory.u64(add(system, LAYOUT.manager)?)?)?;
    let header = add(manager, LAYOUT.tree)?;
    let channel = find_channel(|address| memory.u64(address), header, binding.key())?
        .ok_or("The retained Tempo channel no longer exists")?;
    if memory.u32(add(channel, LAYOUT.property)?)? != binding.compiled_property() {
        return Err(
            "The owned binding no longer names the fixed normal instruction property".into(),
        );
    }
    let handler = pointer(memory.u64(channel)?)?;
    profile(
        memory,
        base,
        handler,
        super::HANDLER_VPTR,
        super::HANDLER_RTTI,
    )?;
    if memory.u8(add(handler, LAYOUT.invalid_flags)?)? & 1 != 0
        || memory.u8(add(handler, LAYOUT.update_state)?)? == 1
        || memory.u8(add(handler, LAYOUT.dirty)?)? != 0
    {
        return Err("The owned tactic handler needs its ordinary game refresh".into());
    }
    let vtable = memory.u64(handler)?;
    for &(slot, expected) in HANDLER_SLOTS {
        if memory.u64(add(vtable, slot)?)? != add(base, expected)? {
            return Err("The actual owned tactic handler slot changed".into());
        }
    }
    let model = add(handler, LAYOUT.model)?;
    profile(memory, base, model, MODEL_VPTR, MODEL_RTTI)?;
    let (db_team, person) = source.projection_links();
    if memory.u64(add(model, LAYOUT.model_team)?)? != db_team
        || memory.u64(add(model, LAYOUT.model_person)?)? != person
    {
        return Err("The owned tactic projection belongs to another stored Team/manager".into());
    }
    let result = VerifiedTacticProjection {
        frame: scope.frame_identity(),
        db_team,
        handler,
        model,
        _private: (),
        _local: PhantomData,
    };
    scope.check_idle()?;
    Ok(result)
}

/// Callback-local intrusive ownership. Ordinary C++ retain is Relaxed ldadd;
/// release is AcqRel ldaddal and invokes the deleting destructor only at one.
/// This object is deliberately !Send/!Sync and is not a gameplay admission.
pub(super) struct OwnedProjection<'scope> {
    scope: &'scope mut EngineScope,
    projection: VerifiedTacticProjection,
    count: *mut u32,
    deleting_destructor: usize,
    released: bool,
    _local: PhantomData<Rc<()>>,
}
impl<'scope> OwnedProjection<'scope> {
    /// # Safety
    /// The caller must independently prove exclusion against native channel
    /// replacement on its actual owner thread. EngineScope's gameplay-world
    /// permit and a managed binding alone do not prove this. No production
    /// caller may cross this boundary without the lexical six-lock callback
    /// guard carried by ObservedRouting; the passive read uses observe.
    pub(super) unsafe fn hold_after_owner_verified(
        scope: &'scope mut EngineScope,
        binding: &OwnedTempoBinding,
        source: &SourceSample,
        routing: &super::owner::ObservedRouting,
    ) -> Result<Self, String> {
        if RELEASE_UNRESOLVED.load(Ordering::Acquire) {
            return Err("An owned native handler release is unresolved".into());
        }
        routing.check(scope)?;
        let projection = observe(scope, binding, source)?;
        let handler = projection.handler;
        let base = scope.base();
        let memory = scope.memory();
        let count = add(handler, LAYOUT.reference_count)?;
        memory.writable(count, 4)?;
        let count = count as *mut u32;
        let deleting_destructor = add(base, 0x56ed8c)? as usize;
        // The retained managed root remains alive throughout this callback;
        // the channel owns this exact handler. A zero count is never revived.
        let refs = unsafe { AtomicU32::from_ptr(count) };
        // fetch_update supports the workspace's1.90 MSRV; its replacement is
        // only stable in1.95. Both use the same ordinary atomic retain loop.
        #[allow(deprecated)]
        refs.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            if value > 0 && value < MAX_REFS {
                Some(value + 1)
            } else {
                None
            }
        })
        .map_err(|_| "The owned tactic handler reference is invalid")?;
        let result = Self {
            scope,
            projection,
            count,
            deleting_destructor,
            released: false,
            _local: PhantomData,
        };
        if observe(result.scope, binding, source)?.handler != handler {
            return Err("The owned Tempo channel handler changed during retain".into());
        }
        result.scope.check_idle()?;
        routing.check(result.scope)?;
        Ok(result)
    }
    pub(super) fn with_scope<T>(
        &mut self,
        action: impl FnOnce(&mut EngineScope, &VerifiedTacticProjection) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.released || self.projection.frame != self.scope.frame_identity() {
            return Err("Owned native handler is outside its original callback lifetime".into());
        }
        self.scope.check_idle()?;
        action(self.scope, &self.projection)
    }
    pub(super) fn release(&mut self) -> Result<(), String> {
        if self.released {
            return Ok(());
        }
        // The borrowed EngineScope prevents a retained handler from outliving
        // its callback. Check its opaque seal before touching the native RC.
        self.released = true;
        if self.projection.frame != self.scope.frame_identity() {
            RELEASE_UNRESOLVED.store(true, Ordering::Release);
            return Err("Native handler release belongs to another callback lifetime".into());
        }
        #[allow(deprecated)] // Workspace1.90 MSRV.
        let previous = unsafe { AtomicU32::from_ptr(self.count) }
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |value| {
                value.checked_sub(1)
            })
            .map_err(|_| {
                RELEASE_UNRESOLVED.store(true, Ordering::Release);
                "Native handler reference was already empty"
            })?;
        if previous == 1
            && unsafe {
                super::super::tactic_exception::fm27_tactic_destroy_value(
                    self.deleting_destructor,
                    self.projection.handler as usize as *mut std::ffi::c_void,
                )
            } != 0
        {
            // A deleting dtor may already have released part or all of this
            // object. Never retry it and never let its exception cross Rust.
            RELEASE_UNRESOLVED.store(true, Ordering::Release);
            return Err("Native handler destruction is unresolved; retention is disabled".into());
        }
        Ok(())
    }
}
impl Drop for OwnedProjection<'_> {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[test]
    fn normal_notification_callback_pins_cover_the_full_enclosing_functions() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/tactic-channel-notification-profile.json"
        ))
        .unwrap();
        let profiles = fixture["profiles"].as_array().unwrap();
        for relative in [0x520900, 0x53f4dc, 0x2ecec34] {
            let source = profiles
                .iter()
                .find(|row| row["requested"] == format!("0x{relative:x}"))
                .unwrap();
            let pinned = CODE_PROFILE.iter().find(|row| row.0 == relative).unwrap();
            assert_eq!(source["isFunctionStart"], true);
            assert_eq!(source["start"], source["requested"]);
            assert_eq!(source["bytes"].as_u64(), Some(pinned.1 as u64));
            assert_eq!(source["sha256"], pinned.2);
        }
        assert!(HANDLER_SLOTS.contains(&(0x168, 0x520900)));
        assert_eq!(0x520900 + 408, 0x520a98);
        let containing = CODE_PROFILE.iter().find(|row| row.0 == 0x53f4dc).unwrap();
        assert_eq!(containing.0 + containing.1 as u64, 0x540bac);
        assert!((containing.0..containing.0 + containing.1 as u64).contains(&0x5404bc));
        assert!(!CODE_PROFILE.iter().any(|row| row.0 == 0x5404bc));
        // The branch destination remains owned by tactic_source's profile.
        assert!(!CODE_PROFILE.iter().any(|row| row.0 == 0x2ecd4f0));
    }
    #[test]
    fn notification_tuple_requires_both_exact_little_endian_words() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/tactic-channel-notification-profile.json"
        ))
        .unwrap();
        let tuple = fixture["profiles"].as_array().unwrap().last().unwrap();
        assert_eq!(tuple["start"], format!("0x{NOTIFICATION_TUPLE:x}"));
        let raw = tuple["raw"].as_str().unwrap();
        let bytes: Vec<_> = (0..raw.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&raw[at..at + 2], 16).unwrap())
            .collect();
        assert!(notification_tuple_matches(&bytes));
        assert!(!notification_tuple_matches(&bytes[1..]));
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(!notification_tuple_matches(&longer));
        for index in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[index] ^= 1;
            assert!(!notification_tuple_matches(&changed));
        }
    }
    #[test]
    fn exact_channel_lookup_rejects_absent_stale_and_shifted_identity() {
        let words = BTreeMap::from([
            (0x1000, 0x2000),
            (0x2010, 0x1000),
            (0x2020, 11),
            (0x2000, 0),
            (0x2008, 0),
        ]);
        let find = |key| {
            find_channel(
                |address| {
                    words
                        .get(&address)
                        .copied()
                        .ok_or("Missing bounded tree word".into())
                },
                0x1000,
                key,
            )
        };
        assert_eq!(find(11).unwrap(), Some(0x2028));
        assert_eq!(find(10).unwrap(), None);
        assert!(find_channel(
            |address| words
                .get(&address)
                .copied()
                .ok_or("Missing bounded tree word".into()),
            0x1008,
            11
        )
        .is_err());
        let mut invalid = words.clone();
        invalid.insert(0x2010, 0x3000);
        assert!(find_channel(
            |address| invalid
                .get(&address)
                .copied()
                .ok_or("Missing bounded tree word".into()),
            0x1000,
            11
        )
        .is_err());
    }
}
