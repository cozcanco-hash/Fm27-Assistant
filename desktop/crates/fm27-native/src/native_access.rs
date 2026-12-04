//! Bounded copies of this process's native data, never a task port to another
//! process. Mapping checks do not grant lifetime or field permission. Writes
//! additionally require an engine callback's current native owner/world seal;
//! callers expose only closed, field-specific operations, never these addresses.
use std::{
    marker::PhantomData,
    rc::Rc,
    time::{Duration, Instant},
};

const MAX_READ: usize = 32 * 1024;
const MAX_BYTES: usize = 128 * 1024;
const MAX_CHECKS: usize = 2048;
// Fixed complete normal Tempo profiles exceed the ordinary scalar budget
//before any data traversal. Only EngineScope's closed Tempo admission may
//select this finite budget; no request supplies a size/check/deadline knob.
const TEMPO_MAX_BYTES: usize = 512 * 1024;
const TEMPO_MAX_CHECKS: usize = 8192;
const LIMIT: Duration = Duration::from_millis(125);
const READ: i32 = 1;
const WRITE: i32 = 2;
const EXECUTE: i32 = 4;

#[link(name = "System")]
unsafe extern "C" {
    static mach_task_self_: u32;
    fn mach_vm_region(
        task: u32,
        address: *mut u64,
        size: *mut u64,
        flavor: i32,
        info: *mut i32,
        count: *mut u32,
        object: *mut u32,
    ) -> i32;
    fn mach_vm_read_overwrite(task: u32, address: u64, size: u64, data: u64, out: *mut u64) -> i32;
    fn mach_vm_write(task: u32, address: u64, data: u64, size: u32) -> i32;
    fn mach_port_deallocate(task: u32, object: u32) -> i32;
    fn pthread_self() -> usize;
    fn pthread_equal(first: usize, second: usize) -> i32;
}

pub(crate) fn on_pthread(expected: u64) -> bool {
    expected != 0 && unsafe { pthread_equal(pthread_self(), expected as usize) } != 0
}

pub(crate) fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Native address span overflow".into())
}

#[derive(Clone, Copy)]
struct WriteWorld {
    base: u64,
    app: u64,
    game: u64,
    mode: u8,
}

/// Not Send/Sync: native addresses and access authority remain in the callback
/// that resolved them. An observation-only instance never has write authority.
pub(crate) struct NativeAccess {
    task: u32,
    started: Instant,
    bytes: usize,
    checks: usize,
    copy_limit: usize,
    check_limit: usize,
    wrote: bool,
    world: Option<WriteWorld>,
    code_frame: Option<(crate::engine_queue::FrameIdentity, u64)>,
    tactic_code_copies: Option<crate::tactic_code::CodeCopies>,
    _local: PhantomData<Rc<()>>,
}

impl NativeAccess {
    pub(crate) fn new() -> Result<Self, String> {
        let task = unsafe { mach_task_self_ };
        if task == 0 {
            return Err("The current process's Mach task is unavailable".into());
        }
        Ok(Self {
            task,
            started: Instant::now(),
            bytes: 0,
            checks: 0,
            copy_limit: MAX_BYTES,
            check_limit: MAX_CHECKS,
            wrote: false,
            world: None,
            code_frame: None,
            tactic_code_copies: None,
            _local: PhantomData,
        })
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.started.elapsed() >= LIMIT {
            return Err("Native callback reached its cooperative 125ms access deadline".into());
        }
        Ok(())
    }

    /// Only EngineScope supplies this after checking its fresh native stamp.
    /// It is deliberately absent from every serialized request/response.
    pub(crate) fn authorize_world(&mut self, base: u64, app: u64, game: u64, mode: u8) {
        self.world = Some(WriteWorld {
            base,
            app,
            game,
            mode,
        });
    }
    /// EngineScope supplies its unique callback identity exactly once. This
    /// does not promote/reset the budget or authorize an observation-only read.
    pub(super) fn bind_tactic_code_frame(
        &mut self,
        frame: crate::engine_queue::FrameIdentity,
        base: u64,
    ) -> Result<(), String> {
        if self.code_frame.is_some() || self.tactic_code_copies.is_some() {
            return Err("The native reader already belongs to a tactic code frame".into());
        }
        self.code_frame = Some((frame, base));
        self.tactic_code_copies = Some(crate::tactic_code::CodeCopies::new(frame, base));
        Ok(())
    }
    /// Compiled tactic code only. Every mutable value/table/owner/vslot still
    /// uses ordinary bounded reads. No wire request chooses these coordinates.
    pub(crate) fn tactic_code(
        &mut self,
        base: u64,
        relative: u64,
        size: usize,
        expected: &str,
    ) -> Result<(), String> {
        let (frame, admitted_base) = self
            .code_frame
            .ok_or("No current native tactic code frame")?;
        if admitted_base != base || self.world.is_none_or(|world| world.base != base) {
            return Err("The tactic code frame has no matching current native world".into());
        }
        let mut copies = self
            .tactic_code_copies
            .take()
            .ok_or("The callback-local tactic code verifier is already borrowed")?;
        let result = copies.verify(self, frame, base, relative, size, expected);
        self.tactic_code_copies = Some(copies);
        result
    }

    /// Closed tactic-layout literals only. This shares immutable __TEXT bytes
    /// within the existing code frame; current __DATA/owning spans stay fresh.
    pub(super) fn tactic_text_literal(
        &mut self,
        base: u64,
        relative: u64,
        size: usize,
    ) -> Result<Vec<u8>, String> {
        let (frame, admitted_base) = self.code_frame.ok_or("No current tactic literal frame")?;
        if admitted_base != base || self.world.is_none_or(|world| world.base != base) {
            return Err("The tactic literal has no matching current native world".into());
        }
        let mut copies = self
            .tactic_code_copies
            .take()
            .ok_or("The callback-local tactic source verifier is already borrowed")?;
        let result = copies.text_literal(self, frame, base, relative, size);
        self.tactic_code_copies = Some(copies);
        result
    }

    /// Actual relocated vtable/configuration words in the pinned __DATA_CONST.
    /// Only a currently non-writable mapping can be shared. A naturally RW
    /// table is read afresh and remains charged on every use.
    pub(super) fn tactic_relro_word(&mut self, base: u64, relative: u64) -> Result<u64, String> {
        let (frame, admitted_base) = self.code_frame.ok_or("No current tactic relro frame")?;
        if admitted_base != base || self.world.is_none_or(|world| world.base != base) {
            return Err("The relocated word has no matching current native world".into());
        }
        let mut copies = self
            .tactic_code_copies
            .take()
            .ok_or("The callback-local tactic source verifier is already borrowed")?;
        let result = copies.relocated_word(self, frame, base, relative);
        self.tactic_code_copies = Some(copies);
        result
    }

    /// Called only by the sealed native Tempo entry after owner/world checks.
    /// Existing consumed counters and the original125ms start are preserved.
    pub(super) fn admit_tempo_profile_budget(&mut self) {
        self.copy_limit = TEMPO_MAX_BYTES;
        self.check_limit = TEMPO_MAX_CHECKS;
    }

    pub(crate) fn has_written(&self) -> bool {
        self.wrote
    }

    fn reserve(&mut self, size: usize) -> Result<(), String> {
        self.check()?;
        let bytes = self
            .bytes
            .checked_add(size)
            .filter(|value| *value <= self.copy_limit)
            .ok_or("Native callback exceeded its fixed copy budget")?;
        self.bytes = bytes;
        Ok(())
    }

    fn mapped(&mut self, address: u64, size: usize, required: i32) -> Result<(), String> {
        self.mapping_protection(address, size, required).map(|_| ())
    }

    fn mapping_protection(
        &mut self,
        address: u64,
        size: usize,
        required: i32,
    ) -> Result<i32, String> {
        self.check()?;
        checked_span(address, size)?;
        let checks = self
            .checks
            .checked_add(1)
            .filter(|count| *count <= self.check_limit)
            .ok_or("Native callback exceeded its mapping check budget")?;
        self.checks = checks;
        let mut found = address;
        let mut length = 0u64;
        let mut info = [0i32; 9];
        let mut count = 9u32;
        let mut object = 0u32;
        let code = unsafe {
            mach_vm_region(
                self.task,
                &mut found,
                &mut length,
                9, // SDK VM_REGION_BASIC_INFO_64 / VM_REGION_BASIC_INFO_COUNT_64.
                info.as_mut_ptr(),
                &mut count,
                &mut object,
            )
        };
        if object != 0 && unsafe { mach_port_deallocate(self.task, object) } != 0 {
            return Err("Native mapping object port release failed".into());
        }
        if code != 0 || count != 9 {
            return Err("Native mapping query failed".into());
        }
        validate_region(address, size, found, length, info[0], required)?;
        self.check()?;
        Ok(info[0])
    }

    pub(super) fn immutable_mapping(&mut self, address: u64, size: usize) -> Result<bool, String> {
        Ok(self.mapping_protection(address, size, READ)? & WRITE == 0)
    }

    pub(crate) fn readable(&mut self, address: u64, size: usize) -> Result<(), String> {
        self.mapped(address, size, READ)
    }

    pub(crate) fn writable(&mut self, address: u64, size: usize) -> Result<(), String> {
        self.mapped(address, size, READ | WRITE)
    }

    pub(crate) fn executable(&mut self, address: u64, size: usize) -> Result<(), String> {
        self.mapped(address, size, READ | EXECUTE)
    }

    pub(crate) fn bytes(&mut self, address: u64, size: usize) -> Result<Vec<u8>, String> {
        if size == 0 || size > MAX_READ {
            return Err("Native copy size is outside its bounded read contract".into());
        }
        self.reserve(size)?;
        self.readable(address, size)?;
        let mut bytes = vec![0u8; size];
        let mut copied = 0u64;
        let code = unsafe {
            mach_vm_read_overwrite(
                self.task,
                address,
                size as u64,
                bytes.as_mut_ptr() as usize as u64,
                &mut copied,
            )
        };
        if code != 0 || copied != size as u64 {
            return Err("Native Mach copy failed or returned a short span".into());
        }
        self.check()?;
        Ok(bytes)
    }

    pub(crate) fn u8(&mut self, address: u64) -> Result<u8, String> {
        Ok(self.bytes(address, 1)?[0])
    }

    pub(crate) fn i16(&mut self, address: u64) -> Result<i16, String> {
        Ok(i16::from_le_bytes(
            self.bytes(address, 2)?
                .try_into()
                .map_err(|_| "Native i16 width changed")?,
        ))
    }

    pub(crate) fn u32(&mut self, address: u64) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.bytes(address, 4)?
                .try_into()
                .map_err(|_| "Native u32 width changed")?,
        ))
    }

    pub(crate) fn i32(&mut self, address: u64) -> Result<i32, String> {
        Ok(i32::from_le_bytes(
            self.bytes(address, 4)?
                .try_into()
                .map_err(|_| "Native i32 width changed")?,
        ))
    }

    pub(crate) fn u64(&mut self, address: u64) -> Result<u64, String> {
        Ok(u64::from_le_bytes(
            self.bytes(address, 8)?
                .try_into()
                .map_err(|_| "Native u64 width changed")?,
        ))
    }

    fn check_write_world(&mut self) -> Result<(), String> {
        let world = self.world.ok_or("No native engine-scope write authority")?;
        if self.u8(add(world.base, 0x56c10e8)?)? != 1
            || !on_pthread(self.u64(add(world.base, 0x56c10f0)?)?)
            || self.u64(add(world.base, 0x56a49a8)?)? != world.app
            || self.u64(world.app)? != add(world.base, 0x54b1998)?
            || self.u64(add(world.base, 0x56d48b8)?)? != world.game
            || self.u8(add(world.game, 0x64)?)? != 0
            || self.u8(add(world.game, 0x110)?)? != 0
            || self.u8(add(world.base, 0x56d34e0)?)? != world.mode
        {
            return Err(
                "Native owner, loaded world or idle state changed before the scalar store".into(),
            );
        }
        Ok(())
    }

    fn write_scalar(&mut self, address: u64, bytes: &[u8]) -> Result<(), String> {
        if !matches!(bytes.len(), 1 | 2 | 4) || !address.is_multiple_of(bytes.len() as u64) {
            return Err("Native scalar store has an unsupported width or alignment".into());
        }
        self.check_write_world()?;
        self.reserve(bytes.len())?;
        self.writable(address, bytes.len())?;
        // Mark before crossing the write boundary: any error/late receipt
        // after this point is not evidence that the engine data was unchanged.
        self.wrote = true;
        let code = unsafe {
            mach_vm_write(
                self.task,
                address,
                bytes.as_ptr() as usize as u64,
                bytes.len() as u32,
            )
        };
        if code != 0 {
            return Err(
                "Native scalar store returned an error after dispatch; outcome is unknown".into(),
            );
        }
        self.check()?;
        let matches = match bytes.len() {
            1 => self.u8(address)? == bytes[0],
            2 => self.i16(address)?.to_le_bytes().as_slice() == bytes,
            4 => self.i32(address)?.to_le_bytes().as_slice() == bytes,
            _ => false,
        };
        if !matches {
            return Err("Native scalar store readback differs; outcome is unknown".into());
        }
        self.check_write_world()
    }

    /// Field-specific private callers must validate their exact identity,
    /// expected value and domain before invoking these fixed-width stores.
    pub(crate) fn write_i16(&mut self, address: u64, value: i16) -> Result<(), String> {
        self.write_scalar(address, &value.to_le_bytes())
    }

    pub(crate) fn write_i32(&mut self, address: u64, value: i32) -> Result<(), String> {
        self.write_scalar(address, &value.to_le_bytes())
    }

    /// Private to the finite Staff original-receipt adapter. Field, original
    /// byte, Main/load/lifetime and whole-body guards are proved by that caller;
    /// this method independently retains the actual one-byte write boundary.
    pub(super) fn write_original_staff_byte(
        &mut self,
        address: u64,
        value: u8,
    ) -> Result<(), String> {
        self.write_scalar(address, &[value])
    }
}

fn checked_span(address: u64, size: usize) -> Result<u64, String> {
    if address == 0 || size == 0 || size > MAX_READ {
        return Err("Invalid bounded native address span".into());
    }
    add(address, size as u64)
}

fn validate_region(
    address: u64,
    size: usize,
    start: u64,
    length: u64,
    protection: i32,
    required: i32,
) -> Result<(), String> {
    let end = checked_span(address, size)?;
    if length == 0
        || start > address
        || end > add(start, length)?
        || protection & !7 != 0
        || protection & required != required
        || required & WRITE != 0 && protection & EXECUTE != 0
        || required & EXECUTE != 0 && protection & WRITE != 0
    {
        return Err("Native span lacks its required existing mapping protection".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_validation_rejects_holes_overflow_and_write_to_code() {
        assert!(validate_region(0x1000, 4, 0x1000, 0x1000, 3, READ | WRITE).is_ok());
        assert!(validate_region(0x1000, 4, 0x1000, 0x1000, 5, READ | EXECUTE).is_ok());
        for (address, size, start, length, protection, required) in [
            (0x1000, 4, 0x2000, 0x1000, 3, READ),
            (0x1fff, 4, 0x1000, 0x1000, 3, READ),
            (0x1000, 4, 0x1000, 0x1000, 1, READ | WRITE),
            (0x1000, 4, 0x1000, 0x1000, 7, READ | WRITE),
            (0x1000, 4, 0x1000, 0x1000, 7, READ | EXECUTE),
            (u64::MAX - 1, 4, u64::MAX - 4, 4, 3, READ),
        ] {
            assert!(validate_region(address, size, start, length, protection, required).is_err());
        }
    }

    #[test]
    fn copies_are_bounded_and_never_silently_truncated() {
        let mut access = NativeAccess::new().unwrap();
        let sample = [0x12u8, 0x34, 0x56, 0x78];
        let address = sample.as_ptr() as usize as u64;
        assert_eq!(access.bytes(address, 4).unwrap(), sample);
        assert_eq!(access.i16(address).unwrap(), 0x3412);
        assert!(access.bytes(address, MAX_READ + 1).is_err());
        assert!(access.bytes(0, 4).is_err());
        assert!(access.bytes(address, 0).is_err());
        access.bytes = MAX_BYTES;
        assert!(access.bytes(address, 1).is_err());
    }

    #[test]
    fn observation_access_cannot_write_even_a_valid_own_process_cell() {
        let mut access = NativeAccess::new().unwrap();
        let mut cell = 9740i16;
        let address = (&mut cell as *mut i16) as usize as u64;
        assert!(access.write_i16(address, 9700).is_err());
        assert_eq!(cell, 9740);
        assert!(!access.has_written());
    }
}
#[test]
fn tempo_budget_preserves_consumed_work_and_original_deadline() {
    let mut access = NativeAccess::new().unwrap();
    access.reserve(MAX_BYTES).unwrap();
    assert!(access.reserve(1).is_err());
    let consumed = access.bytes;
    let started = access.started;
    access.admit_tempo_profile_budget();
    assert_eq!(access.bytes, consumed);
    assert_eq!(access.started, started);
    access.reserve(TEMPO_MAX_BYTES - consumed).unwrap();
    assert!(access.reserve(1).is_err());
    access.started = Instant::now() - LIMIT;
    access.admit_tempo_profile_budget();
    assert!(access.check().is_err());
    assert!(access.world.is_none());
}
