//! Detached normal snapshot copy and numeric prediction, with no gameplay
//! target/event. All traversal is bounded before the first foreign constructor.
//! Storage is Rust-owned exactly as the audited game call owns stack storage;
//! the four ordinary member cleanup helpers never delete that outer storage.
use super::super::tactic_exception as boundary;
use super::{
    add,
    canonical::{self, AuthoredObservation, CanonicalObservation, EncoderAdmission},
    snapshot_shape::{CloneInputs, EncoderShape},
    source::SourceSample,
    EngineScope, NumericState, TempoChoice,
};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    ffi::c_void,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

const WORDS: usize = 0x11b8 / 8;
static POISONED: AtomicBool = AtomicBool::new(false);
pub(super) fn unresolved() -> bool {
    POISONED.load(Ordering::Acquire)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeSpan {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const PROFILE: &str = include_str!("tactic_copy_profile.json");
    if PROFILE.len() > 32 * 1024 {
        return Err("Native clone profile exceeds its compiled bound".into());
    }
    let entries: Vec<CodeSpan> =
        serde_json::from_str(PROFILE).map_err(|_| "Invalid compiled native copy profile")?;
    if entries.len() < 80 || entries.len() > 128 {
        return Err("Incomplete native copy/cleanup profile".into());
    }
    let mut seen = BTreeSet::new();
    let mut bytes = 0usize;
    let base = scope.base();
    let memory = scope.memory();
    for entry in entries {
        bytes = bytes
            .checked_add(entry.size)
            .filter(|size| *size <= 64 * 1024)
            .ok_or("Native copy code profile budget exceeded")?;
        if entry.size == 0 || entry.size > 32 * 1024 || !seen.insert(entry.relative) {
            return Err("Invalid native copy profile span".into());
        }
        memory.tactic_code(base, entry.relative, entry.size, &entry.sha256)?;
    }
    if memory.u64(add(base, 0x56a4a90)?)? == 0 {
        return Err("The native copy allocator is not already initialized".into());
    }
    Ok(())
}

pub(super) struct OwnedSnapshot<'scope> {
    scope: &'scope mut EngineScope,
    storage: Option<Box<[u64; WORDS]>>,
    constructed: bool,
    released: u8,
    failed_release: bool,
    helpers: [usize; 4],
    admission: EncoderAdmission,
    independent_routines: bool,
}
/// Only a completed, source-disjoint OwnedSnapshot constructs this callback
/// seal. It grants access to that private allocation, never a game target.
pub(super) struct DetachedOwnerSeal {
    frame: crate::engine_queue::FrameIdentity,
    address: u64,
    _local: PhantomData<Rc<()>>,
}
impl DetachedOwnerSeal {
    pub(super) fn check(&self, scope: &EngineScope, shape: &EncoderShape) -> Result<(), String> {
        shape.check_frame(scope)?;
        if self.frame != scope.frame_identity() || self.address != shape.address() {
            return Err("Detached snapshot seal belongs to another owner/callback".into());
        }
        Ok(())
    }
}
impl<'scope> OwnedSnapshot<'scope> {
    pub(super) fn copy(
        scope: &'scope mut EngineScope,
        source: &SourceSample,
        admission: EncoderAdmission,
    ) -> Result<Self, String> {
        if POISONED.load(Ordering::Acquire) {
            return Err("A native detached snapshot release is unresolved; no further clone may run in this process".into());
        }
        admission.check(scope)?;
        source.check_frame(scope)?;
        scope.check_idle()?;
        code(scope)?;
        let inputs = CloneInputs::source(scope, source)?;
        inputs.recheck(scope)?;
        let source_address = inputs.original().address();
        let original_slots = inputs.original().slots().to_vec();
        let original_routines = super::set_piece::targets(scope, inputs.original())?;
        let base = scope.base();
        let helpers = [
            add(base, 0x4388838)? as usize,
            add(base, 0x48497b8)? as usize,
            add(base, 0x480a3bc)? as usize,
            add(base, 0xceda8)? as usize,
        ];
        let storage = Box::new([0u64; WORDS]);
        let mut result = Self {
            scope,
            storage: Some(storage),
            constructed: false,
            released: 0,
            failed_release: false,
            helpers,
            admission,
            independent_routines: false,
        };
        let target = result.address()?;
        let mut constructed = 0u32;
        let status = unsafe {
            boundary::fm27_tactic_construct_snapshot(
                add(base, 0x485d52c)? as usize,
                target as usize as *mut c_void,
                &mut constructed,
            )
        };
        // Only a completed normal constructor creates member cleanup authority.
        // A contained ctor exception already unwound its own partial members.
        result.constructed = constructed == 1;
        if status != 0 || !result.constructed {
            return Err("The detached native snapshot constructor did not complete".into());
        }
        inputs.recheck(result.scope)?;
        let status = unsafe {
            boundary::fm27_tactic_copy_snapshot(
                add(base, 0x288d38)? as usize,
                target as usize as *mut c_void,
                source_address as usize as *const c_void,
            )
        };
        if status != 0 {
            return Err("The normal detached snapshot assignment did not complete; its constructed owner will be cleaned up".into());
        }
        result.scope.check_idle()?;
        let shape = unsafe { EncoderShape::detached(result.scope, target) }?;
        shape.independent_of(inputs.original())?;
        if shape.slots().len() != original_slots.len()
            || shape
                .slots()
                .iter()
                .any(|value| original_slots.contains(value))
        {
            return Err(
                "The normal snapshot copy did not allocate independent mutable slots".into(),
            );
        }
        let copied_routines = super::set_piece::targets(result.scope, &shape)?;
        copied_routines.independent_copy_of(&original_routines)?;
        if super::set_piece::targets(result.scope, inputs.original())? != original_routines {
            return Err("Source routine owners/values changed across detached copy".into());
        }
        result.independent_routines = true;
        Ok(result)
    }
    fn address(&self) -> Result<u64, String> {
        self.storage
            .as_ref()
            .map(|value| value.as_ptr() as usize as u64)
            .ok_or("Detached snapshot storage has been released".into())
    }
    pub(super) fn patch_numeric(
        &mut self,
        slot: u8,
        before: &NumericState,
        requested: TempoChoice,
    ) -> Result<(), String> {
        self.admission.check(self.scope)?;
        self.scope.check_idle()?;
        if !self.constructed || self.released != 0 {
            return Err("Detached snapshot is not a complete live owner".into());
        }
        let address = self.address()?;
        let shape = unsafe { EncoderShape::detached(self.scope, address) }?;
        let target = *shape
            .slots()
            .get(usize::from(slot))
            .ok_or("Detached numeric target slot is absent")?;
        let field = add(target, 0xe0)?;
        if self.scope.memory().bytes(field, 21)? != before.bytes() {
            return Err("Detached numeric copy differs from the observed source".into());
        }
        let requested = before.transitioned(requested)?;
        self.scope.memory().writable(field, 21)?;
        // This allocation was created by the normal copy, is distinct from
        // every source slot, and cannot leave this borrowed EngineScope.
        // No source/shared string or instruction collection is written.
        unsafe {
            std::ptr::copy_nonoverlapping(
                requested.bytes().as_ptr(),
                field as usize as *mut u8,
                21,
            );
        }
        if self.scope.memory().bytes(field, 21)? != requested.bytes() {
            return Err("Detached numeric prediction readback differs".into());
        }
        self.scope.check_idle()
    }
    pub(super) fn encode(&mut self) -> Result<CanonicalObservation, String> {
        self.admission.check(self.scope)?;
        let address = self.address()?;
        let shape = unsafe { EncoderShape::detached(self.scope, address) }?;
        canonical::encode_admitted(self.scope, &shape, &self.admission)
    }
    pub(super) fn encode_authored(&mut self) -> Result<AuthoredObservation, String> {
        self.admission.check(self.scope)?;
        self.scope.check_idle()?;
        if !self.constructed || self.released != 0 || !self.independent_routines {
            return Err(
                "Authored comparison requires a complete source-disjoint private clone".into(),
            );
        }
        let address = self.address()?;
        let shape = unsafe { EncoderShape::detached(self.scope, address) }?;
        let owner = DetachedOwnerSeal {
            frame: self.scope.frame_identity(),
            address,
            _local: PhantomData,
        };
        let targets = super::set_piece::targets(self.scope, &shape)?;
        targets.normalize_owned(self.scope, &shape, &owner)?;
        canonical::encode_authored_admitted(self.scope, &shape, &self.admission, &owner)
    }
    pub(super) fn release(&mut self) -> Result<(), String> {
        let Some(storage) = self.storage.as_ref() else {
            return if self.failed_release {
                Err("Native detached snapshot cleanup remains quarantined".into())
            } else {
                Ok(())
            };
        };
        let address = storage.as_ptr() as usize as u64;
        if self.constructed {
            let offsets = [0x1088, 0xff8, 0x200, 0];
            while self.released < 4 {
                let index = usize::from(self.released);
                // Mark BEFORE a possibly partial destructor. Never replay it.
                self.released += 1;
                let target = address
                    .checked_add(offsets[index])
                    .ok_or("Detached cleanup address overflow")?;
                if unsafe {
                    boundary::fm27_tactic_destroy_value(
                        self.helpers[index],
                        target as usize as *mut c_void,
                    )
                } != 0
                {
                    self.failed_release = true;
                }
            }
        }
        self.constructed = false;
        if self.failed_release {
            POISONED.store(true, Ordering::Release);
            // One bounded owner may remain partially released. Do not free
            // its outer storage or guess which internal fields can be retried.
            // The poisoned factory prevents a second quarantined allocation.
            if let Some(storage) = self.storage.take() {
                let _ = Box::leak(storage);
            }
            return Err("Native detached snapshot cleanup failed; the bounded owner is quarantined and cloning is disabled".into());
        }
        self.storage.take();
        Ok(())
    }
}
impl Drop for OwnedSnapshot<'_> {
    fn drop(&mut self) {
        let _ = self.release();
    }
}
