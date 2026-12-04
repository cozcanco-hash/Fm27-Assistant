//! Fixed normal-export routing proof, private to the Tempo adapter. The four
//! native mutation messages must reach the existing GAME_PLUGIN listener on
//! this exact APPLICATION_THREAD. This is not an audit of every native caller,
//! nor a dispatch capability. No routing address survives this callback.
use super::{add, pointer, EngineScope, NativeAccess};
use crate::{engine_queue::FrameIdentity, native_access::on_pthread};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    ffi::c_void,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

const EVENTS: [u32; 4] = [0x67707265, 0x67707374, 0x67706372, 0x67707270];
const ALL_EVENTS: u8 = 0b1111;
const MAX_NODES: usize = 64;
const MAX_SUBSCRIPTIONS: usize = 128;
const EBUSY: i32 = 16;
static POISONED: AtomicBool = AtomicBool::new(false);
pub(super) fn unresolved() -> bool {
    POISONED.load(Ordering::Acquire)
}

#[link(name = "System")]
unsafe extern "C" {
    fn pthread_mutex_trylock(value: *mut c_void) -> i32;
    fn pthread_mutex_unlock(value: *mut c_void) -> i32;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeSpan {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const PROFILE: &str = include_str!("tactic_owner_profile.json");
    if PROFILE.len() > 4096 {
        return Err("Native owner code profile exceeds its compiled bound".into());
    }
    let rows: Vec<CodeSpan> =
        serde_json::from_str(PROFILE).map_err(|_| "Invalid fixed native owner profile")?;
    if rows.len() != 11 {
        return Err("Incomplete native event owner profile".into());
    }
    let base = scope.base();
    let memory = scope.memory();
    let mut total = 0usize;
    let mut seen = BTreeSet::new();
    for row in rows {
        total = total
            .checked_add(row.size)
            .filter(|size| *size <= 8192)
            .ok_or("Native owner code budget exceeded")?;
        if row.size == 0 || row.size > 4096 || !seen.insert(row.relative) {
            return Err("Invalid fixed native owner span".into());
        }
        memory.tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    Ok(())
}

struct MapLock(Option<*mut c_void>);
impl MapLock {
    fn acquire(memory: &mut NativeAccess, address: u64) -> Result<Self, String> {
        if POISONED.load(Ordering::Acquire) {
            return Err("A native routing mutex release is unresolved".into());
        }
        memory.writable(address, 64)?; // Darwin arm64 pthread_mutex_t.
        let value = address as usize as *mut c_void;
        match unsafe { pthread_mutex_trylock(value) } {
            0 => Ok(Self(Some(value))),
            EBUSY => Err("Native event registration is busy; no routing proof was admitted".into()),
            _ => Err("The fixed native event mutex was not acquired".into()),
        }
    }
    fn release(&mut self) -> Result<(), String> {
        let Some(value) = self.0.take() else {
            return Ok(());
        };
        // Taking first makes even an uncertain native unlock non-replayable.
        if unsafe { pthread_mutex_unlock(value) } != 0 {
            POISONED.store(true, Ordering::Release);
            return Err("Native event routing unlock failed; routing admission is disabled".into());
        }
        Ok(())
    }
}
impl Drop for MapLock {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

fn extent(begin: u64, end: u64, capacity: u64, width: usize) -> Result<usize, String> {
    let used = end
        .checked_sub(begin)
        .ok_or("Reversed native listener vector")?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Reversed native listener capacity")?;
    if !begin.is_multiple_of(8)
        || used > allocated
        || !used.is_multiple_of(width as u64)
        || !allocated.is_multiple_of(width as u64)
        || used / width as u64 > MAX_SUBSCRIPTIONS as u64
        || (allocated != 0 && begin == 0)
    {
        return Err("Native listener vector has an invalid bounded extent".into());
    }
    Ok((used / width as u64) as usize)
}

fn read_vector(memory: &mut NativeAccess, header: u64, width: usize) -> Result<Vec<u8>, String> {
    let bytes = memory.bytes(header, 24)?;
    let word = |offset: usize| {
        u64::from_le_bytes(
            bytes[offset..offset + 8]
                .try_into()
                .expect("Fixed vector header"),
        )
    };
    let count = extent(word(0), word(8), word(16), width)?;
    if count == 0 {
        return Ok(Vec::new());
    }
    memory.bytes(word(0), count * width)
}

/// Copies only selected node addresses, under the map's own mutex; caller
/// consumes them before releasing it. Validate the WHOLE bounded tree so an
/// invalid unsearched branch cannot conceal another matching subscription.
fn selected_nodes(
    mut read: impl FnMut(u64, usize) -> Result<u64, String>,
    slot: u64,
) -> Result<Vec<(u32, u64)>, String> {
    let sentinel = add(slot, 0x18)?;
    let root = read(sentinel, 8)?;
    let first = read(add(slot, 0x10)?, 8)?;
    let count = read(add(slot, 0x20)?, 8)?;
    if count > MAX_NODES as u64
        || ((count == 0) != (root == 0))
        || (count == 0 && first != sentinel)
    {
        return Err("Native listener tree count/root/sentinel is invalid".into());
    }
    let mut pending = Vec::new();
    if root != 0 {
        pending.push((root, sentinel, None, None));
    }
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::with_capacity(count as usize);
    while let Some((node, parent, lower, upper)) = pending.pop() {
        if node == 0
            || !node.is_multiple_of(8)
            || seen.len() >= MAX_NODES
            || !seen.insert(node)
            || read(add(node, 0x10)?, 8)? != parent
        {
            return Err("Native listener tree has a cycle, alias or different parent".into());
        }
        let key =
            u32::try_from(read(add(node, 0x20)?, 4)?).map_err(|_| "Invalid native event key")?;
        if lower.is_some_and(|value| key <= value) || upper.is_some_and(|value| key >= value) {
            return Err("Native listener tree ordering is invalid".into());
        }
        for (offset, lower, upper) in [(0, lower, Some(key)), (8, Some(key), upper)] {
            let child = read(add(node, offset)?, 8)?;
            if child != 0 {
                pending.push((child, node, lower, upper));
            }
        }
        ordered.push((key, node));
    }
    ordered.sort_unstable_by_key(|(key, _)| *key);
    if ordered.len() != count as usize || ordered.first().is_some_and(|(_, node)| *node != first) {
        return Err("Native listener tree size/begin does not match its graph".into());
    }
    ordered.retain(|(key, _)| EVENTS.contains(key));
    Ok(ordered)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct QueueObservation {
    owner: u64,
    mask: u8,
}
fn unique_owner(queues: &[QueueObservation], owner: u64) -> Result<(), String> {
    if owner == 0
        || queues.is_empty()
        || queues.len() > 3
        || queues.iter().any(|queue| queue.owner == 0)
        || queues.iter().filter(|queue| queue.owner == owner).count() != 1
        || queues
            .iter()
            .any(|queue| queue.owner != owner && queue.mask != 0)
        || !queues
            .iter()
            .any(|queue| queue.owner == owner && queue.mask == ALL_EVENTS)
    {
        return Err(
            "Normal tactic events are not uniquely registered on this application owner".into(),
        );
    }
    Ok(())
}

struct QueueLocks {
    pairs: Vec<(MapLock, MapLock)>,
}
impl QueueLocks {
    fn acquire(scope: &mut EngineScope, dispatcher: u64, last: i32) -> Result<Self, String> {
        let mut result = Self {
            pairs: Vec::with_capacity(3),
        };
        // Coherent registration snapshot: acquire EVERY bounded queue before
        // looking at any of their listeners. Never combine per-queue views
        // captured on different sides of a concurrent registration.
        for index in 0..=last {
            let slot = add(dispatcher, index as u64 * 0x150)?;
            // Same local order as4318410. Every acquisition is a trylock;
            // failure releases earlier guards rather than blocking a consumer.
            let outer = MapLock::acquire(scope.memory(), add(slot, 0xb0)?)?;
            let map = MapLock::acquire(scope.memory(), add(slot, 0x70)?)?;
            result.pairs.push((outer, map));
        }
        Ok(result)
    }
    fn release(&mut self) -> Result<(), String> {
        let mut failed = false;
        for (outer, map) in self.pairs.iter_mut().rev() {
            failed |= map.release().is_err();
            failed |= outer.release().is_err();
        }
        if failed {
            Err("Native event routing guards did not all release".into())
        } else {
            Ok(())
        }
    }
}
impl Drop for QueueLocks {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

fn queue(
    scope: &mut EngineScope,
    guards: &QueueLocks,
    slot: u64,
    receiver: u64,
) -> Result<QueueObservation, String> {
    if guards.pairs.is_empty()
        || guards.pairs.len() > 3
        || guards
            .pairs
            .iter()
            .any(|(outer, map)| outer.0.is_none() || map.0.is_none())
    {
        return Err("Native listener observation has no complete routing guards".into());
    }
    (|| {
        let memory = scope.memory();
        let owner = memory.u64(add(slot, 8)?)?;
        let retired_bytes = read_vector(memory, add(slot, 0x28)?, 8)?;
        let retired: BTreeSet<u64> = retired_bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|bytes| u64::from_le_bytes(*bytes))
            .collect();
        let nodes = selected_nodes(
            |address, width| match width {
                8 => memory.u64(address),
                4 => memory.u32(address).map(u64::from),
                _ => Err("Invalid fixed listener tree width".into()),
            },
            slot,
        )?;
        let mut mask = 0u8;
        let mut total = 0usize;
        for (key, node) in nodes {
            let bytes = read_vector(memory, add(node, 0x28)?, 16)?;
            total = total
                .checked_add(bytes.len() / 16)
                .filter(|value| *value <= MAX_SUBSCRIPTIONS)
                .ok_or("Native subscription budget exceeded")?;
            let mut matching = 0usize;
            for pair in bytes.as_chunks::<16>().0 {
                let observed =
                    u64::from_le_bytes(pair[..8].try_into().expect("Fixed listener pair"));
                let id = u64::from_le_bytes(pair[8..].try_into().expect("Fixed subscription ID"));
                if observed == receiver {
                    if id == 0 || retired.contains(&id) {
                        return Err("A normal tactic subscription is retired or invalid".into());
                    }
                    matching += 1;
                }
            }
            if matching > 1 {
                return Err("The same normal listener is registered twice".into());
            }
            if matching == 1 {
                let bit = EVENTS
                    .iter()
                    .position(|value| *value == key)
                    .ok_or("Unexpected fixed native event")?;
                mask |= 1 << bit;
            }
        }
        Ok(QueueObservation { owner, mask })
    })()
}

/// Same-frame routing observation. It is intentionally neither serializable
/// nor sufficient to construct DispatchAdmission. Normal storage/gameplay
/// effects, exact inverse, channel retention and commit proof remain separate.
pub(super) struct ObservedRouting<'guard> {
    frame: FrameIdentity,
    plugin: u64,
    dispatcher: u64,
    owner: u64,
    callback_guard: &'guard super::callback::Guard<'guard>,
    _local: PhantomData<Rc<()>>,
}
impl<'guard> ObservedRouting<'guard> {
    pub(super) fn verify(
        scope: &mut EngineScope,
        callback_guard: &'guard super::callback::Guard<'guard>,
    ) -> Result<Self, String> {
        // Establish genuine initialized dispatcher ownership before the old
        // map/outer verifier invokes any OS mutex API. Its recursive B0 depth
        // is additional to, and cannot retire, this lexical six-lock guard.
        callback_guard.check(scope)?;
        code(scope)?;
        let base = scope.base();
        let memory = scope.memory();
        let plugin = pointer(memory.u64(add(base, 0x5721e40)?)?)?;
        let receiver = add(plugin, 0x10)?;
        if memory.u64(plugin)? != add(base, 0x54b16e0)?
            || memory.u64(receiver)? != add(base, 0x54b1768)?
            || memory.u64(add(add(base, 0x54b1768)?, 0x10)?)? != add(base, 0x28b1c)?
        {
            return Err("The existing native event listener changed".into());
        }
        let dispatcher = pointer(memory.u64(add(base, 0x56a4c18)?)?)?;
        let owner = memory.u64(add(base, 0x56c10f0)?)?;
        if !on_pthread(owner) {
            return Err("Normal tactic routing was checked off its native owner".into());
        }
        let last = memory.u32(add(dispatcher, 0x400)?)? as i32;
        if !(0..=2).contains(&last) {
            return Err("Native event dispatcher has no bounded registered queues".into());
        }
        let mut guards = QueueLocks::acquire(scope, dispatcher, last)?;
        let observed: Result<(), String> = (|| {
            let mut queues = Vec::with_capacity(last as usize + 1);
            for index in 0..=last {
                queues.push(queue(
                    scope,
                    &guards,
                    add(dispatcher, index as u64 * 0x150)?,
                    receiver,
                )?);
            }
            unique_owner(&queues, owner)?;
            if scope.memory().u32(add(dispatcher, 0x400)?)? as i32 != last {
                return Err("Native event queues changed during owner validation".into());
            }
            Ok(())
        })();
        // No registration-map/event-walk lock crosses native model use.
        guards.release()?;
        observed?;
        let result = Self {
            frame: scope.frame_identity(),
            plugin,
            dispatcher,
            owner,
            callback_guard,
            _local: PhantomData,
        };
        result.check(scope)?;
        Ok(result)
    }
    pub(super) fn check(&self, scope: &mut EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() || POISONED.load(Ordering::Acquire) {
            return Err(
                "Native routing observation belongs to another or unresolved callback".into(),
            );
        }
        self.callback_guard.check(scope)?;
        let base = scope.base();
        let memory = scope.memory();
        if memory.u64(add(base, 0x5721e40)?)? != self.plugin
            || memory.u64(add(base, 0x56a4c18)?)? != self.dispatcher
            || memory.u64(add(base, 0x56c10f0)?)? != self.owner
            || !on_pthread(self.owner)
        {
            return Err("Native routing owner changed during the callback".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[test]
    fn owner_routing_rejects_partial_cross_thread_and_duplicate_queue_admission() {
        let own = QueueObservation {
            owner: 7,
            mask: ALL_EVENTS,
        };
        assert!(unique_owner(&[own, QueueObservation { owner: 8, mask: 0 }], 7).is_ok());
        assert!(unique_owner(&[own, QueueObservation { owner: 8, mask: 1 }], 7).is_err());
        assert!(unique_owner(&[own, own], 7).is_err());
        assert!(unique_owner(&[QueueObservation { owner: 7, mask: 7 }], 7).is_err());
        assert!(unique_owner(&[own], 8).is_err());
        assert!(extent(0x1008, 0x1028, 0x1038, 16).is_ok());
        assert!(extent(0x1008, 0x1029, 0x1038, 16).is_err());
        assert!(extent(0x1008, 0x1028, 0x1020, 16).is_err());
    }
    #[test]
    fn complete_listener_tree_validation_rejects_shifted_root_parent_and_hidden_cycle() {
        let fixture = BTreeMap::from([
            ((0x1018, 8), 0x2000),
            ((0x1010, 8), 0x2000),
            ((0x1020, 8), 1),
            ((0x2000, 8), 0),
            ((0x2008, 8), 0),
            ((0x2010, 8), 0x1018),
            ((0x2020, 4), u64::from(EVENTS[0])),
        ]);
        let inspect = |words: &BTreeMap<(u64, usize), u64>| {
            selected_nodes(
                |address, width| {
                    words
                        .get(&(address, width))
                        .copied()
                        .ok_or("Missing fixture word".into())
                },
                0x1000,
            )
        };
        assert_eq!(inspect(&fixture).unwrap(), vec![(EVENTS[0], 0x2000)]);
        let mut invalid = fixture.clone();
        invalid.insert((0x2010, 8), 0x1010);
        assert!(inspect(&invalid).is_err());
        let mut invalid = fixture.clone();
        invalid.insert((0x2008, 8), 0x2000);
        assert!(inspect(&invalid).is_err());
        let mut invalid = fixture;
        invalid.insert((0x1018, 8), 0);
        assert!(inspect(&invalid).is_err());
    }
}
