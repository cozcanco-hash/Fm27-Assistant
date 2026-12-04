//! Pinned nontrivial C++ TypedValue ABI for the fixed normal Tempo Record.
//! Only EncodedTempoRecord, produced by the game's actual managed serializer,
//! can reach this constructor. Native pointers and raw bytes are never inputs
//! from a request. Parsing a Record is not gameplay dispatch authority.
use super::super::tactic_exception as boundary;
use super::{DispatchAdmission, EncodedTempoRecord, INSTRUCTION_KEY, ORDINAL_KEY};
use crate::{
    engine_queue::{EngineScope, FrameIdentity},
    native_access::{add, NativeAccess},
};
use std::{
    cell::Cell,
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};
static POISONED: AtomicBool = AtomicBool::new(false);
pub(super) fn unresolved() -> bool {
    POISONED.load(Ordering::Acquire)
}

#[repr(C)]
#[derive(Default)]
struct NativeTypedValue {
    handler: u64,
    payload: u64,
}
#[repr(C)]
struct Span {
    pointer: *const u8,
    length: usize,
}

fn check_code(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    for (offset, size, expected) in [
        (
            0x4fe58c,
            17120,
            "001ac7f9e0cfd2d37b63d35081d63d2ceb7f2b152fadc7a41f1c62c90cb57873",
        ),
        (
            0x43fbae4,
            344,
            "113cdfd6ed681a2ac1d840a0cb26a1704ff2e3033fac19d799137245681f66da",
        ),
        (
            0x4403bb0,
            52,
            "1be01036abe4ce654bfd95208f1299086742de6cfb86672f684f03c5d091d431",
        ),
        (
            0x4404b80,
            24,
            "49fcd0042e3f263dc52e2148bf5cc660d1a28a77b3cbd770141ba5f42206195f",
        ),
        (
            0x43f899c,
            96,
            "ab2c5102d013c2fee153a6b68a845b1296f1701fd974e5e37e8e11499ac5ef90",
        ),
        (
            0x4404a08,
            44,
            "b69c9550454eac18252e4279e63dd035623acc4f5d6c07a7fd9282c8c1e3901d",
        ),
        (
            0x4404b04,
            24,
            "683f4131a81d53d5ce186b51412cd20c389d3eee22e64698456544929cea8890",
        ),
    ] {
        memory.tactic_code(base, offset, size, expected)?;
    }
    Ok(())
}

fn exact_fields(
    keys: [u32; 2],
    selector: i32,
    ordinal: u32,
    expected: super::TempoChoice,
) -> Result<(), String> {
    if !((keys == [INSTRUCTION_KEY, ORDINAL_KEY]) || (keys == [ORDINAL_KEY, INSTRUCTION_KEY]))
        || selector != i32::from(expected.kind().selector())
        || ordinal != u32::from(expected.native_ordinal())
        || usize::from(expected.native_ordinal()) >= expected.kind().arity()
    {
        return Err("The native normal Tempo Record is not its exact two-field payload".into());
    }
    Ok(())
}

pub(super) struct NativeRecord<'scope> {
    scope: &'scope mut EngineScope,
    frame: FrameIdentity,
    value: Option<Box<NativeTypedValue>>,
    destroy: usize,
    released: bool,
    attempted: Cell<bool>,
    requested: super::TempoChoice,
    _local: PhantomData<Rc<()>>,
}
impl<'scope> NativeRecord<'scope> {
    pub(super) fn parse(
        scope: &'scope mut EngineScope,
        encoded: &EncodedTempoRecord,
    ) -> Result<Self, String> {
        if POISONED.load(Ordering::Acquire) {
            return Err("A native tactic resource release is unresolved; this process cannot parse another Record".into());
        }
        if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return Err("Normal tactic Record parsing requires the pinned ARM64 host".into());
        }
        if encoded.bytes().is_empty() || encoded.bytes().len() > 512 {
            return Err("The fixed normal tactic payload exceeds its bound".into());
        }
        scope.check_idle()?;
        let base = scope.base();
        let memory = scope.memory();
        check_code(memory, base)?;
        // Do not initialize the normal native singleton/pool from this path.
        let null_handler = memory.u64(add(base, 0x56d63c0)?)?;
        if null_handler == 0 {
            return Err("Ordinary native TypedValue pools are not initialized".into());
        }
        let destroy = add(base, 0x4403bb0)? as usize;
        let mut value = Box::<NativeTypedValue>::default();
        let span = Span {
            pointer: encoded.bytes().as_ptr(),
            length: encoded.bytes().len(),
        };
        let parsed = unsafe {
            boundary::fm27_tactic_parse_record(
                add(base, 0x43fbae4)? as usize,
                (&span as *const Span).cast(),
                (value.as_mut() as *mut NativeTypedValue).cast(),
            )
        };
        if parsed != 0 {
            return Err(
                "The fixed native Record parser returned through its contained exception boundary"
                    .into(),
            );
        }
        // A successful native constructor returns a destructible handler even
        // for null/parse failure. Never call its destructor on a zero handler.
        if value.handler == 0 {
            return Err("The native fixed Record parser returned no handler".into());
        }
        let frame = scope.frame_identity();
        let mut result = Self {
            scope,
            frame,
            value: Some(value),
            destroy,
            released: false,
            attempted: Cell::new(false),
            requested: encoded.requested(),
            _local: PhantomData,
        };
        result.verify(base, encoded.requested())?;
        result.scope.check_idle()?;
        Ok(result)
    }

    fn verify(&mut self, base: u64, expected: super::TempoChoice) -> Result<(), String> {
        if self.released || self.frame != self.scope.frame_identity() {
            return Err("Native Record belongs to another or released callback lifetime".into());
        }
        let memory = self.scope.memory();
        let value = self
            .value
            .as_deref()
            .ok_or("Native Record storage has been released")?;
        let vtable = memory.u64(value.handler)?;
        // The specific trait methods used below must at least remain admitted
        // image functions; the closed payload itself is parsed afresh.
        for slot in [0x18, 0xc0] {
            let method = memory.u64(add(vtable, slot)?)?;
            memory.executable(method, 4)?;
        }
        let mut record = 0usize;
        if unsafe {
            boundary::fm27_tactic_record_map(
                add(base, 0x4404b80)? as usize,
                (value as *const NativeTypedValue).cast(),
                &mut record,
            )
        } != 0
        {
            return Err(
                "Native tactic Record conversion failed inside its exception boundary".into(),
            );
        }
        let record = record as u64;
        if record == 0 || !record.is_multiple_of(8) {
            return Err("The fixed native payload is not a Record".into());
        }
        let begin = memory.u64(record)?;
        let end = memory.u64(add(record, 8)?)?;
        if begin == 0 || !begin.is_multiple_of(8) || end.checked_sub(begin) != Some(32) {
            return Err("The native fixed Record does not contain exactly two pairs".into());
        }
        let keys = [memory.u32(begin)?, memory.u32(add(begin, 16)?)?];
        let mut selector = None;
        let mut ordinal = None;
        for (index, key) in keys.iter().copied().enumerate() {
            let value = memory.u64(add(begin, index as u64 * 16 + 8)?)?;
            if value == 0 || !value.is_multiple_of(8) {
                return Err("Native Tempo Record has a missing typed field".into());
            }
            let handler = memory.u64(value)?;
            let vtable = memory.u64(handler)?;
            let slot = match key {
                INSTRUCTION_KEY => 0x48,
                ORDINAL_KEY => 0x58,
                _ => return Err("Native Tempo Record has an unexpected key".into()),
            };
            let method = memory.u64(add(vtable, slot)?)?;
            memory.executable(method, 4)?;
            match key {
                INSTRUCTION_KEY => {
                    let mut result = 0i32;
                    if unsafe {
                        boundary::fm27_tactic_record_selector(
                            add(base, 0x4404a08)? as usize,
                            value as usize as *const _,
                            &mut result,
                        )
                    } != 0
                    {
                        return Err("Native tactic selector conversion failed inside its exception boundary".into());
                    }
                    selector = Some(result);
                }
                ORDINAL_KEY => {
                    let mut result = 0u32;
                    if unsafe {
                        boundary::fm27_tactic_record_ordinal(
                            add(base, 0x4404b04)? as usize,
                            value as usize as *const _,
                            &mut result,
                        )
                    } != 0
                    {
                        return Err(
                            "Native tactic ordinal conversion failed inside its exception boundary"
                                .into(),
                        );
                    }
                    ordinal = Some(result);
                }
                _ => unreachable!(),
            }
        }
        exact_fields(
            keys,
            selector.ok_or("Missing native instruction")?,
            ordinal.ok_or("Missing native ordinal")?,
            expected,
        )?;
        if memory.u64(record)? != begin || memory.u64(add(record, 8)?)? != end {
            return Err("The fixed native Record changed while validating its fields".into());
        }
        Ok(())
    }
    pub(super) fn with_scope<T>(
        &mut self,
        action: impl FnOnce(&mut EngineScope, NativePayload<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        if self.released || self.frame != self.scope.frame_identity() {
            return Err("Native Record is outside its original callback lifetime".into());
        }
        self.scope.check_idle()?;
        let value = self
            .value
            .as_deref()
            .ok_or("Native Record storage has been released")?;
        action(
            self.scope,
            NativePayload {
                frame: self.frame,
                value,
                attempted: &self.attempted,
                requested: self.requested,
            },
        )
    }
    pub(super) fn release(&mut self) -> Result<(), String> {
        if self.released {
            return Ok(());
        }
        self.released = true;
        let Some(mut value) = self.value.take() else {
            return Ok(());
        };
        let invalid_frame = self.frame != self.scope.frame_identity();
        if invalid_frame
            || unsafe {
                boundary::fm27_tactic_destroy_value(
                    self.destroy,
                    (value.as_mut() as *mut NativeTypedValue).cast(),
                )
            } != 0
        {
            POISONED.store(true, Ordering::Release);
            // No retry of a possibly partial native release. The borrowed
            // EngineScope keeps the ordinary release in its original callback.
            let _ = Box::leak(value);
            return Err("Native Record release is unresolved; further parsing is disabled".into());
        }
        Ok(())
    }
}
pub(super) struct NativePayload<'value> {
    frame: FrameIdentity,
    value: &'value NativeTypedValue,
    attempted: &'value Cell<bool>,
    requested: super::TempoChoice,
}
pub(super) enum NativeSubmission {
    Submitted,
    Unknown,
}
impl NativePayload<'_> {
    /// Callback-borrowed ABI argument only. No serialized/public pointer API.
    pub(super) fn as_ptr(&self, scope: &EngineScope) -> Result<*const std::ffi::c_void, String> {
        if self.frame != scope.frame_identity() {
            return Err("Native payload belongs to another callback lifetime".into());
        }
        Ok((self.value as *const NativeTypedValue).cast())
    }
    /// Only the fixed normal event may cross this boundary, once per owned
    /// payload. The admission type has no constructor until all effect/inverse
    /// predicates are proved. No return value here can confirm persistence.
    pub(super) fn submit_once(
        &self,
        scope: &mut EngineScope,
        handler: u64,
        admission: &DispatchAdmission,
    ) -> Result<NativeSubmission, String> {
        let payload = self.as_ptr(scope)?;
        admission.check(scope, handler, self.requested)?;
        scope.check_idle()?;
        let base = scope.base();
        let memory = scope.memory();
        if handler == 0
            || !handler.is_multiple_of(8)
            || memory.u64(handler)? != add(base, super::super::tactic_tempo::HANDLER_VPTR)?
            || memory.u64(add(
                add(base, super::super::tactic_tempo::HANDLER_VPTR)?,
                0x60,
            )?)? != add(base, 0x4fe58c)?
        {
            return Err(
                "Fixed normal Tempo receiver no longer matches its admitted handler".into(),
            );
        }
        if self.attempted.replace(true) {
            return Err("This native Tempo payload was already attempted; never replay it".into());
        }
        let mut attempted = 0u32;
        let status = unsafe {
            boundary::fm27_tactic_set_tempo(
                add(base, 0x4fe58c)? as usize,
                handler as usize as *mut std::ffi::c_void,
                payload,
                &mut attempted,
            )
        };
        match (status, attempted) {
            (0, 1) => Ok(NativeSubmission::Submitted),
            (_, 0) => Err("Fixed Tempo call was rejected before native dispatch".into()),
            _ => Ok(NativeSubmission::Unknown),
        }
    }
}
impl Drop for NativeRecord<'_> {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_record_rejects_option_hash_as_ordinal_and_unknown_or_duplicate_keys() {
        let groups: &[(i32, &[u32])] = &[
            (
                21,
                &[
                    1_498_756_423,
                    1_311_996_258,
                    1_496_610_426,
                    1_345_339_954,
                    543_778_113,
                ],
            ),
            (
                1,
                &[
                    1_985_571_685,
                    1_146_434_657,
                    1_483_944_022,
                    2_019_653_698,
                    1_867_543_624,
                ],
            ),
            (
                4,
                &[
                    1_716_541_542,
                    1_111_652_208,
                    1_951_095_402,
                    1_244_744_824,
                    1_347_573_861,
                ],
            ),
            (5, &[1_752_052_821, 1_934_574_368, 1_297_429_358]),
            (7, &[1_315_850_041, 1_329_030_726, 1_733_973_351]),
            (20, &[1_817_268_034, 1_196_126_273, 1_987_666_283]),
            (24, &[1_365_857_100, 1_732_331_848, 1_702_379_875]),
            (6, &[1_869_829_494, 896_626_297]),
            (18, &[844_190_326, 1_364_668_513, 1_196_903_216]),
            (19, &[946_684_999, 1_480_870_768, 1_313_559_094]),
            (
                26,
                &[1_817_334_343, 1_649_964_405, 1_850_439_286, 542_589_235],
            ),
            (27, &[2_021_157_752, 1_951_290_700, 1_799_907_952]),
            (29, &[1_730_167_140, 1_248_478_788, 1_749_839_698]),
            (32, &[1_466_265_977, 1_968_654_134]),
        ];
        for &(selector, ids) in groups {
            for (ordinal, id) in ids.iter().enumerate() {
                let choice = super::super::TempoChoice::from_option_id(*id).unwrap();
                assert!(exact_fields(
                    [INSTRUCTION_KEY, ORDINAL_KEY],
                    selector,
                    ordinal as u32,
                    choice
                )
                .is_ok());
                assert!(exact_fields(
                    [ORDINAL_KEY, INSTRUCTION_KEY],
                    selector,
                    ordinal as u32,
                    choice
                )
                .is_ok());
                assert!(exact_fields(
                    [INSTRUCTION_KEY, ORDINAL_KEY],
                    if selector == 1 { 21 } else { 1 },
                    ordinal as u32,
                    choice
                )
                .is_err());
                assert!(
                    exact_fields([INSTRUCTION_KEY, ORDINAL_KEY], selector, *id, choice).is_err()
                );
                assert!(exact_fields(
                    [INSTRUCTION_KEY, INSTRUCTION_KEY],
                    selector,
                    ordinal as u32,
                    choice
                )
                .is_err());
                assert!(
                    exact_fields([INSTRUCTION_KEY, 0], selector, ordinal as u32, choice).is_err()
                );
                assert!(exact_fields(
                    [INSTRUCTION_KEY, ORDINAL_KEY],
                    selector,
                    choice.kind().arity() as u32,
                    choice
                )
                .is_err());
            }
        }
    }
    #[test]
    fn arm64_nontrivial_value_and_input_span_have_exact_stable_widths() {
        assert_eq!(std::mem::size_of::<NativeTypedValue>(), 16);
        assert_eq!(std::mem::align_of::<NativeTypedValue>(), 8);
        assert_eq!(std::mem::size_of::<Span>(), 16);
        assert_eq!(std::mem::offset_of!(NativeTypedValue, payload), 8);
    }
}
