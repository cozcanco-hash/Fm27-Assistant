//! Private lexical exclusion for the fixed normal-tactic native route. Both
//! the queue (F0) and delivery (B0) depths remain held: a consumer can have
//! detached its batch before we acquire F0. None of these coordinates is wire
//! data, a stored capability, or a substitute for the channel/context census.
//! Source: fm27-normal-queue-guard-20261108/QUEUE-GUARD-CONTRACT.md.
use super::{add, pointer, EngineScope, NativeAccess};
use crate::{engine_queue::FrameIdentity, native_access::on_pthread};
use serde::Deserialize;
use std::{
    ffi::c_void,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

const SLOT_COUNT: usize = 3;
const MAX_QUEUED_EVENTS: u64 = 4096; // Product admission bound, not a game-wide maximum.
const EBUSY: i32 = 16; // Darwin errno.h, not a pthread object signature.
static UNRESOLVED: AtomicBool = AtomicBool::new(false);

struct Layout {
    dispatcher: u64,
    dispatcher_vptr: u64,
    dispatcher_bytes: usize,
    stride: u64,
    owner: u64,
    callable: u64,
    inline_wake: u64,
    events: u64,
    last: u64,
    queue_mutex: u64,
    delivery_mutex: u64,
    app_thread: u64,
    app_thread_vptr: u64,
    app_thread_state: u64,
    app_thread_owner: u64,
}
const LAYOUT: Layout = Layout {
    dispatcher: 0x56a4c18,
    dispatcher_vptr: 0x5696298,
    dispatcher_bytes: 0x408,
    stride: 0x150,
    owner: 8,
    callable: 0x148,
    inline_wake: 0x130,
    events: 0x58,
    last: 0x400,
    queue_mutex: 0xf0,
    delivery_mutex: 0xb0,
    app_thread: 0x56d1120,
    app_thread_vptr: 0x5694a28,
    app_thread_state: 0x38,
    app_thread_owner: 0x48,
};

#[link(name = "System")]
unsafe extern "C" {
    fn pthread_mutex_trylock(mutex: *mut c_void) -> i32;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> i32;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeSpan {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const JSON: &str = include_str!("tactic_callback_profile.json");
    if JSON.len() > 16 * 1024 {
        return Err("The compiled normal callback source profile exceeds its bound".into());
    }
    let rows: Vec<CodeSpan> = serde_json::from_str(JSON)
        .map_err(|_| "Invalid compiled normal callback source profile")?;
    if rows.len() != 39 {
        return Err("Incomplete normal callback/allocator source profile".into());
    }
    let base = scope.base();
    for row in rows {
        scope
            .memory()
            .tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    Ok(())
}

pub(super) fn unresolved() -> bool {
    UNRESOLVED.load(Ordering::Acquire)
}

fn queue_extent(begin: u64, end: u64, capacity: u64) -> Result<usize, String> {
    let used = end.checked_sub(begin).ok_or("Reversed response queue")?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Reversed response queue capacity")?;
    if !begin.is_multiple_of(8)
        || !used.is_multiple_of(8)
        || !allocated.is_multiple_of(8)
        || used > allocated
        || allocated / 8 > MAX_QUEUED_EVENTS
        || (allocated != 0 && begin == 0)
    {
        return Err("The response queue exceeds its fixed admission bound".into());
    }
    Ok(allocated as usize)
}

fn check_queue(memory: &mut NativeAccess, slot: u64) -> Result<(), String> {
    let header = memory.bytes(add(slot, LAYOUT.events)?, 24)?;
    let word = |offset| {
        u64::from_le_bytes(
            header[offset..offset + 8]
                .try_into()
                .expect("Fixed queue header"),
        )
    };
    let allocated = queue_extent(word(0), word(8), word(16))?;
    if allocated != 0 {
        // Normal append and growth move/zero existing pointer cells.
        memory.writable(word(0), allocated)?;
    }
    Ok(())
}

/// These are actual current state checks on every use. The immutable code
/// copies only prove how the fixed objects were constructed and are used.
fn allocator_and_callback(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    if memory.u64(add(base, 0x56a4a80)?)? != add(base, 0x2cd0c)?
        || memory.u8(add(base, 0x56c1668)?)? & 1 == 0
        || memory.u64(add(base, 0x56a4a90)?)? != add(base, 0x56c1630)?
        || memory.u64(add(base, 0x56d5cb8)?)? != 0
        || memory.u8(add(base, 0x56a4f38)?)? & 1 == 0
        || memory.u32(add(base, 0x56a4df8 + 0x12c)?)? != 16
        || memory.u8(add(base, 0x56a9708)?)? & 1 == 0
        || memory.u32(add(base, 0x56a96b8 + 0x38)?)? != 0x30
    {
        return Err(
            "The current normal callback, initialized pools or plain allocator are unsupported"
                .into(),
        );
    }
    Ok(())
}

fn fixed_data(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    if memory.tactic_text_literal(base, 0x52dce38, 8)? != [0, 0, 0, 0, 0x70, 0x73, 0x70, 0x67] {
        return Err("The fixed GPSP event identity changed".into());
    }
    // Actual relocated words, never chained-pointer disk bytes. This includes
    // the owned event's destructor slots as well as genuine object headers.
    for (relative, target) in [
        (0x54b2010, 0),
        (0x54b2018, 0x54b2030),
        (0x54b2020, 0x2edb0),
        (0x54b2028, 0x2ede8),
        (0x5694a80, 0),
        (0x5694a88, 0x5694ad8),
        (0x5694a90, 0x4300ca4),
        (0x5694a98, 0x4300ca8),
        (0x5694aa0, 0x4300cac),
        (0x5694aa8, 0x4300cd0),
        (0x5694ab0, 0x4300ce0),
        (0x5694ab8, 0x4300ce4),
        (0x5694ac0, 0x4300ce8),
        (0x5696288, 0),
        (0x5696290, 0x56962b8),
        (0x5696298, 0x4316854),
        (0x56962a0, 0x4316898),
        (0x5694a18, 0),
        (0x5694a20, 0x5694a68),
        (0x5694a28, 0x4300c28),
        (0x5694a30, 0x4300c64),
        (0x5694a38, 0x16aebc0),
        (0x5694a40, 0x44392fc),
        (0x5694a48, 0x4439034),
        (0x5694a50, 0x4300768),
        (0x5694a58, 0x4300b98),
        (0x5694a60, 0x43a6f80),
    ] {
        let expected = if target == 0 { 0 } else { add(base, target)? };
        if memory.tactic_relro_word(base, relative)? != expected {
            return Err("A source-qualified normal event/thread/dispatcher header changed".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    frame: FrameIdentity,
    base: u64,
    dispatcher: u64,
    app_thread: u64,
    owner: u64,
    own_slot: usize,
    last: i32,
}
impl Identity {
    fn observe(scope: &mut EngineScope) -> Result<Self, String> {
        if unresolved() {
            return Err("Normal callback lock retirement is unresolved".into());
        }
        scope.check_bound_load_lease()?;
        scope.check_idle()?;
        let frame = scope.frame_identity();
        let base = scope.base();
        let memory = scope.memory();
        fixed_data(memory, base)?;
        let dispatcher = pointer(memory.u64(add(base, LAYOUT.dispatcher)?)?)?;
        let app_thread = pointer(memory.u64(add(base, LAYOUT.app_thread)?)?)?;
        let owner = memory.u64(add(base, 0x56c10f0)?)?;
        memory.readable(dispatcher, LAYOUT.dispatcher_bytes)?;
        if !on_pthread(owner)
            || memory.u64(dispatcher)? != add(base, LAYOUT.dispatcher_vptr)?
            || memory.u64(app_thread)? != add(base, LAYOUT.app_thread_vptr)?
            || memory.tactic_relro_word(base, LAYOUT.app_thread_vptr + 0x28)?
                != add(base, 0x4300768)?
            || memory.u32(add(app_thread, LAYOUT.app_thread_state)?)? != 2
            || memory.u64(add(app_thread, LAYOUT.app_thread_owner)?)? != owner
        {
            return Err(
                "The constructed dispatcher and running APP thread do not match this callback"
                    .into(),
            );
        }
        let last = memory.u32(add(dispatcher, LAYOUT.last)?)? as i32;
        if !(0..SLOT_COUNT as i32).contains(&last) {
            return Err("The native dispatcher registration count is unsupported".into());
        }
        let mut own_slot = None;
        for index in 0..SLOT_COUNT {
            let slot = add(dispatcher, index as u64 * LAYOUT.stride)?;
            let slot_owner = memory.u64(add(slot, LAYOUT.owner)?)?;
            // Other registered handles may no longer be live pthreads. The
            // native registration search compares raw values against this
            // independently admitted current owner; never pthread_equal an
            // unrelated/possibly expired handle.
            let is_own = slot_owner == owner;
            if is_own && (index as i32 > last || own_slot.replace(index).is_some()) {
                return Err("The native APP queue owner is duplicated or unregistered".into());
            }
            let callable = memory.u64(add(slot, LAYOUT.callable)?)?;
            if callable == 0 && !is_own {
                continue; // A naturally empty notifier on another constructed slot.
            }
            let wake = add(slot, LAYOUT.inline_wake)?;
            if callable != wake || memory.u64(wake)? != add(base, 0x5694a90)? {
                return Err("An alternate native response notifier is unsupported".into());
            }
            for (offset, relative) in [
                (0x18, 0x4300cd0),
                (0x20, 0x4300ce0),
                (0x28, 0x4300ce4),
                (0x30, 0x4300ce8),
            ] {
                if memory.tactic_relro_word(base, 0x5694a90 + offset)? != add(base, relative)? {
                    return Err("The source-qualified inline native wake changed".into());
                }
            }
        }
        allocator_and_callback(memory, base)?;
        Ok(Self {
            frame,
            base,
            dispatcher,
            app_thread,
            owner,
            own_slot: own_slot.ok_or("This callback has no actual APP response queue")?,
            last,
        })
    }
}

/// One token for each successful acquisition, including the second recursive
/// proof depth. The token is consumed BEFORE attempting unlock; Drop never
/// repeats an uncertain OS call. Raw saved addresses never escape this module.
struct Locks {
    identity: Identity,
    tokens: [Option<*mut c_void>; 12],
    count: usize,
    _local: PhantomData<Rc<()>>,
}
impl Locks {
    fn acquire(scope: &mut EngineScope) -> Result<Self, String> {
        code(scope)?;
        let identity = Identity::observe(scope)?;
        // Establish all actual mapped spans before the first OS mutex use.
        for index in 0..SLOT_COUNT {
            let slot = add(identity.dispatcher, index as u64 * LAYOUT.stride)?;
            for offset in [LAYOUT.queue_mutex, LAYOUT.delivery_mutex] {
                scope.memory().writable(add(slot, offset)?, 64)?;
            }
        }
        let mut locks = Self {
            identity,
            tokens: [None; 12],
            count: 0,
            _local: PhantomData,
        };
        let acquired = (|| {
            // Try-only F0:0..2, then B0:0..2. This cannot wait for a consumer
            // that owns B0 and is itself about to enqueue under F0.
            for offset in [LAYOUT.queue_mutex, LAYOUT.delivery_mutex] {
                for index in 0..SLOT_COUNT {
                    let slot = add(identity.dispatcher, index as u64 * LAYOUT.stride)?;
                    let mutex = add(slot, offset)? as usize as *mut c_void;
                    locks.take(mutex)?;
                    locks.take(mutex)?;
                    locks.release_one()?; // Balance only the recursive proof token.
                }
            }
            locks.check(scope)?;
            Ok(())
        })();
        if let Err(error) = acquired {
            return match locks.release() {
                Ok(()) => Err(error),
                Err(cleanup) => Err(format!("{error}; {cleanup}")),
            };
        }
        Ok(locks)
    }
    fn take(&mut self, mutex: *mut c_void) -> Result<(), String> {
        if self.count >= self.tokens.len() || unresolved() {
            return Err("No normal callback lock token is available".into());
        }
        match unsafe { pthread_mutex_trylock(mutex) } {
            0 => {
                self.tokens[self.count] = Some(mutex);
                self.count += 1;
                Ok(())
            }
            EBUSY => Err("Native response delivery is busy; no tactic was submitted".into()),
            _ => Err("The constructed native mutex did not admit recursive trylock".into()),
        }
    }
    fn release_one(&mut self) -> Result<(), String> {
        let Some(index) = self.count.checked_sub(1) else {
            return Ok(());
        };
        self.count = index;
        let Some(mutex) = self.tokens[index].take() else {
            UNRESOLVED.store(true, Ordering::Release);
            return Err("A genuine native callback acquisition token was lost".into());
        };
        if unsafe { pthread_mutex_unlock(mutex) } != 0 {
            UNRESOLVED.store(true, Ordering::Release);
            return Err(
                "Native callback unlock is unresolved; further admission is disabled".into(),
            );
        }
        Ok(())
    }
    fn release(&mut self) -> Result<(), String> {
        // Only the saved genuine tokens are used after retirement begins.
        // No fresh object, mapping, lifecycle or projection read is permitted.
        let mut failed = false;
        while self.count != 0 {
            failed |= self.release_one().is_err();
        }
        if failed || unresolved() {
            Err("The normal callback locks did not all retire cleanly".into())
        } else {
            Ok(())
        }
    }
    fn check(&self, scope: &mut EngineScope) -> Result<(), String> {
        if self.count != 6 || self.tokens[..6].iter().any(Option::is_none) {
            return Err("The complete six-lock callback guard is not held".into());
        }
        if Identity::observe(scope)? != self.identity {
            return Err("The native callback owner or notifier changed while guarded".into());
        }
        for index in 0..SLOT_COUNT {
            check_queue(
                scope.memory(),
                add(self.identity.dispatcher, index as u64 * LAYOUT.stride)?,
            )?;
        }
        Ok(())
    }
}
impl Drop for Locks {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

/// Private immutable view, borrowed from a lexical owner. Neither this view
/// nor a native coordinate may become a host request, receipt or registry row.
pub(super) struct Guard<'locks>(&'locks Locks);
impl Guard<'_> {
    pub(super) fn check(&self, scope: &mut EngineScope) -> Result<(), String> {
        self.0.check(scope)
    }
}

pub(super) fn with_guard<T, U>(
    scope: &mut EngineScope,
    action: impl for<'locks> FnOnce(&mut EngineScope, &Guard<'locks>) -> Result<T, String>,
    finish: impl FnOnce(T, Result<(), String>) -> Result<U, String>,
) -> Result<U, String> {
    let mut locks = Locks::acquire(scope)?;
    let result = action(scope, &Guard(&locks));
    // The body releases its projection and ends every borrowed native use
    // before these B0/F0 primaries are retired. No new native reads follow.
    let retired = locks.release();
    match result {
        Ok(value) => finish(value, retired),
        Err(error) => match retired {
            Ok(()) => Err(error),
            Err(cleanup) => Err(format!("{error}; {cleanup}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_queue_bounds_reject_shifted_and_overflowed_headers() {
        assert_eq!(queue_extent(0x1000, 0x1010, 0x1020).unwrap(), 32);
        assert_eq!(queue_extent(0, 0, 0).unwrap(), 0);
        assert!(queue_extent(0, 8, 8).is_err());
        assert!(queue_extent(0x1001, 0x1011, 0x1021).is_err());
        assert!(queue_extent(0x1000, 0x1018, 0x1010).is_err());
        assert!(queue_extent(0x1000, 0x1000, 0x1000 + (MAX_QUEUED_EVENTS + 1) * 8).is_err());
        assert!(queue_extent(u64::MAX - 7, 0, 0).is_err());
    }
}
