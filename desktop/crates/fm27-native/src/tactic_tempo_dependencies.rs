//! Narrow, statically evidenced finite-instruction normalizer branch. Runtime acceptance
//! remains required; this module cannot authorize a normal game event.
use super::{NumericState, TempoChoice};
use crate::native_access::{add, NativeAccess};
use sha2::{Digest, Sha256};

pub(super) const CODE_SPANS: [(u64, usize, &str); 4] = [
    (
        0x2e4fe38,
        3432,
        "c091f9c3e9b99f1945455ee24e8986e9049fbd3316b5cc59d9d0b8af30d06717",
    ),
    (
        0x4858128,
        1344,
        "63625285e2feb61581e0a0ff125b461d53f77f7c2bfa4f5587b0a48adfff0f89",
    ),
    (
        0x5312a4,
        284,
        "1506c1c9c5c1de1b869e88749030a0f5909d4e3319b4345cf18d4777eafe2a80",
    ),
    (
        0x483c058,
        324,
        "17019356e9c6001d09c32e56f38d60f5bb5356d247a35699aa453344a2617121",
    ),
];

struct Layout {
    current_name: u64,
    current_code: u64,
    current_flags: u64,
    derived_name: u64,
    derived_flags: u64,
    named_begin: u64,
    named_end: u64,
    record_stride: u64,
    record_name: u64,
    record_code: u64,
    record_flags: u64,
    record_auxiliary: u64,
    record_tail: u64,
}
const LAYOUT: Layout = Layout {
    current_name: 0xf8,
    current_code: 0x100,
    current_flags: 0x104,
    derived_name: 0x790,
    derived_flags: 0x7bf,
    named_begin: 0x11c0,
    named_end: 0x11c8,
    record_stride: 0x38,
    record_name: 0x18,
    record_code: 0x20,
    record_flags: 0x24,
    record_auxiliary: 0x28,
    record_tail: 0x30,
};

/// Canonical gameplay state, with no native addresses, refcounts or capacity.
/// The game's own event/Undo audit history is not represented as gameplay data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct State {
    version: u8,
    numeric: NumericState,
    name: Vec<u8>,
    code: u32,
    flags: u16,
    derived_name: Option<Vec<u8>>,
    derived_flags: u8,
    named: Vec<NamedState>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct NamedState {
    numeric: NumericState,
    name: Option<Vec<u8>>,
    code: u32,
    flags: u16,
    auxiliary_name: Option<Vec<u8>>,
    tail: u32,
}

impl State {
    pub(super) fn numeric_choice(
        &self,
        kind: super::InstructionKind,
    ) -> Result<TempoChoice, String> {
        self.numeric.choice_for(kind)
    }
    pub(super) fn named_digest(&self) -> Result<[u8; 32], String> {
        named_digest(&self.named)
    }
    pub(super) fn matched_record(&self) -> Result<usize, String> {
        let mut found = None;
        for (index, state) in self.named.iter().enumerate() {
            if state.name.as_deref() == Some(self.name.as_slice()) && found.replace(index).is_some()
            {
                return Err("Tempo named instruction record is ambiguous".into());
            }
        }
        let index = found.ok_or("Tempo requires one exact existing named instruction record")?;
        let record = &self.named[index];
        if record.numeric.logical_bytes() != self.numeric.logical_bytes()
            || record.code != self.code
            || record.flags != self.flags
        {
            return Err(
                "The named instruction record differs from the complete current numeric state"
                    .into(),
            );
        }
        if self.derived_flags & 2 == 0 {
            return Err("Tempo cannot preserve this tactic's normal derived-name branch".into());
        }
        Ok(index)
    }
    pub(super) fn numeric(&self) -> &NumericState {
        &self.numeric
    }

    /// Exact-name branch2e50464 updates the matching existing record with the
    /// current numeric state/flags, retaining its name/auxiliary/tail. Requiring
    /// the old record equal current state makes the same-event old ordinal an
    /// explicit candidate inverse of the complete admitted domain state.
    pub(super) fn transitioned(&self, requested: TempoChoice) -> Result<Self, String> {
        let index = self.matched_record()?;
        let mut after = self.clone();
        after.numeric = self.numeric.transitioned(requested)?;
        after.named[index].numeric = after.numeric.clone();
        after.matched_record()?;
        Ok(after)
    }

    pub(super) fn canonical_bytes(&self) -> Result<Vec<u8>, String> {
        fn append(bytes: &mut Vec<u8>, value: &[u8]) -> Result<(), String> {
            if bytes
                .len()
                .checked_add(value.len())
                .is_none_or(|count| count > 4096)
            {
                return Err("Tempo dependency state exceeds its bounded journal contract".into());
            }
            bytes.extend_from_slice(value);
            Ok(())
        }
        fn string(bytes: &mut Vec<u8>, value: Option<&[u8]>) -> Result<(), String> {
            match value {
                None => append(bytes, &u16::MAX.to_le_bytes()),
                Some(value) => {
                    let size = u16::try_from(value.len())
                        .map_err(|_| "Oversized tactic dependency name")?;
                    if size > 256 {
                        return Err("Oversized tactic dependency name".into());
                    }
                    append(bytes, &size.to_le_bytes())?;
                    append(bytes, value)
                }
            }
        }
        if self.named.len() > 8 {
            return Err("Oversized named tactic dependency array".into());
        }
        // Fixed binary numeric widths keep coverage length constant across an
        // option transition. JSON decimal widths would not have that property.
        let mut bytes = Vec::with_capacity(512);
        append(&mut bytes, b"FMTP")?;
        append(&mut bytes, &[self.version])?;
        append(&mut bytes, &self.numeric.logical_bytes())?;
        string(&mut bytes, Some(&self.name))?;
        append(&mut bytes, &self.code.to_le_bytes())?;
        append(&mut bytes, &self.flags.to_le_bytes())?;
        string(&mut bytes, self.derived_name.as_deref())?;
        append(&mut bytes, &[self.derived_flags, self.named.len() as u8])?;
        for record in &self.named {
            append(&mut bytes, &record.numeric.logical_bytes())?;
            string(&mut bytes, record.name.as_deref())?;
            append(&mut bytes, &record.code.to_le_bytes())?;
            append(&mut bytes, &record.flags.to_le_bytes())?;
            string(&mut bytes, record.auxiliary_name.as_deref())?;
            append(&mut bytes, &record.tail.to_le_bytes())?;
        }
        Ok(bytes)
    }
}

fn named_digest(values: &[NamedState]) -> Result<[u8; 32], String> {
    if values.len() > 8 {
        return Err("Named tactic values exceed the fixed bound".into());
    }
    let mut hash = Sha256::new();
    hash.update(b"fm27-named-tactic-values-v1\0");
    hash.update([values.len() as u8]);
    for value in values {
        hash.update(value.numeric.logical_bytes());
        for name in [&value.name, &value.auxiliary_name] {
            match name {
                None => hash.update(u16::MAX.to_le_bytes()),
                Some(bytes) if bytes.len() <= 256 => {
                    hash.update((bytes.len() as u16).to_le_bytes());
                    hash.update(bytes);
                }
                _ => return Err("Named tactic string exceeds the fixed bound".into()),
            }
        }
        hash.update(value.code.to_le_bytes());
        hash.update(value.flags.to_le_bytes());
        hash.update(value.tail.to_le_bytes());
    }
    Ok(hash.finalize().into())
}

/// Same logical0x38 value sequence is copied from model11c0 to persistent
/// owner+a0 by2ecd4f0→289590. This comparison deliberately excludes native
/// addresses, allocation capacities and numeric codec versions.
pub(super) fn read_named_digest(
    memory: &mut NativeAccess,
    header: u64,
) -> Result<[u8; 32], String> {
    named_digest(&read_named(memory, header)?)
}

/// Both normalizer and persistence assign these actual0x38 records. Validate
///their separately owned writable buffer and every ordinary COW retain input
///before foreign code, while keeping capacities/pointers out of gameplay data.
pub(super) fn named_owner(
    memory: &mut NativeAccess,
    header: u64,
) -> Result<Option<(u64, u64)>, String> {
    let values = read_named(memory, header)?;
    let begin = memory.u64(header)?;
    let end = memory.u64(add(header, 8)?)?;
    let capacity = memory.u64(add(header, 16)?)?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Reversed named tactic allocation")?;
    let used = end
        .checked_sub(begin)
        .ok_or("Reversed named tactic values")?;
    if used > allocated
        || !used.is_multiple_of(LAYOUT.record_stride)
        || !allocated.is_multiple_of(LAYOUT.record_stride)
        || used / LAYOUT.record_stride != values.len() as u64
        || allocated / LAYOUT.record_stride > 16
        || (allocated != 0 && (begin == 0 || !begin.is_multiple_of(8)))
    {
        return Err("Named tactic allocation exceeds the fixed capacity/identity bound".into());
    }
    memory.writable(header, 24)?;
    if allocated != 0 {
        memory.writable(begin, allocated as usize)?;
    }
    for index in 0..used / LAYOUT.record_stride {
        let record = add(begin, index * LAYOUT.record_stride)?;
        if memory.u32(add(record, 0x10)?)? != 0x1b00_0000 {
            return Err("A named tactic has a different actual numeric format version".into());
        }
        for offset in [LAYOUT.record_name, LAYOUT.record_auxiliary] {
            let string = memory.u64(add(record, offset)?)?;
            if string != 0 {
                let length = native_string(memory, string)?.map_or(0, |v| v.len());
                super::allocator::cow_extent(memory, string, length)?;
                let references = string
                    .checked_sub(4)
                    .ok_or("Invalid named tactic COW owner")?;
                memory.writable(references, 4)?;
                if !(1..1_000_000).contains(&memory.u32(references)?) {
                    return Err("Named tactic string has no bounded ordinary COW lifetime".into());
                }
            }
        }
    }
    if [
        memory.u64(header)?,
        memory.u64(add(header, 8)?)?,
        memory.u64(add(header, 16)?)?,
    ] != [begin, end, capacity]
    {
        return Err("Named tactic ownership changed during COW preflight".into());
    }
    Ok((allocated != 0).then_some((begin, capacity)))
}

fn read_named(memory: &mut NativeAccess, header: u64) -> Result<Vec<NamedState>, String> {
    let begin = memory.u64(header)?;
    let end = memory.u64(add(header, 8)?)?;
    let capacity = memory.u64(add(header, 16)?)?;
    let span = end
        .checked_sub(begin)
        .ok_or("Named instruction array end precedes begin")?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Named instruction capacity precedes begin")?;
    if !span.is_multiple_of(LAYOUT.record_stride)
        || !allocated.is_multiple_of(LAYOUT.record_stride)
        || span > allocated
        || span / LAYOUT.record_stride > 8
        || (allocated != 0 && (begin == 0 || !begin.is_multiple_of(8)))
    {
        return Err("Named instruction values exceed their bounded owner".into());
    }
    let mut result = Vec::with_capacity((span / LAYOUT.record_stride) as usize);
    for index in 0..span / LAYOUT.record_stride {
        let address = add(begin, index * LAYOUT.record_stride)?;
        let name_pointer = memory.u64(add(address, LAYOUT.record_name)?)?;
        let auxiliary_pointer = memory.u64(add(address, LAYOUT.record_auxiliary)?)?;
        result.push(NamedState {
            numeric: NumericState(
                memory
                    .bytes(address, super::NUMERIC_IMAGE_SIZE)?
                    .try_into()
                    .map_err(|_| "Short named numeric image")?,
            ),
            name: native_string(memory, name_pointer)?,
            code: memory.u32(add(address, LAYOUT.record_code)?)?,
            flags: memory.i16(add(address, LAYOUT.record_flags)?)? as u16,
            auxiliary_name: native_string(memory, auxiliary_pointer)?,
            tail: memory.u32(add(address, LAYOUT.record_tail)?)?,
        });
    }
    if memory.u64(header)? != begin
        || memory.u64(add(header, 8)?)? != end
        || memory.u64(add(header, 16)?)? != capacity
    {
        return Err("Named instruction owner changed during its bounded copy".into());
    }
    Ok(result)
}

pub(super) fn native_string(
    memory: &mut NativeAccess,
    address: u64,
) -> Result<Option<Vec<u8>>, String> {
    if address == 0 {
        return Ok(None);
    }
    if !address.is_multiple_of(4) {
        return Err("Native tactic string header is unaligned".into());
    }
    // Normalizer compares u32 length at pointer and contents at pointer+4.
    // Never treat this as a managed string, NUL pointer or unbounded strlen.
    let count = memory.u32(address)? as usize;
    if count > 256 {
        return Err("Native tactic name exceeds its bounded string profile".into());
    }
    let bytes = memory.bytes(add(address, 4)?, count + 1)?;
    if bytes[count] != 0
        || bytes[..count].contains(&0)
        || std::str::from_utf8(&bytes[..count]).is_err()
    {
        return Err("Native tactic name differs from its exact length/UTF-8 profile".into());
    }
    Ok(Some(bytes[..count].to_vec()))
}

pub(super) fn read(
    memory: &mut NativeAccess,
    team: u64,
    tactic: u64,
    numeric: &NumericState,
) -> Result<State, String> {
    let name_address = memory.u64(add(tactic, LAYOUT.current_name)?)?;
    let name = native_string(memory, name_address)?
        .filter(|v| !v.is_empty())
        .ok_or("Tempo requires an existing bounded named tactic")?;
    let code = memory.u32(add(tactic, LAYOUT.current_code)?)?;
    let flags = memory.i16(add(tactic, LAYOUT.current_flags)?)? as u16;
    let derived_name_address = memory.u64(add(tactic, LAYOUT.derived_name)?)?;
    let derived_name = native_string(memory, derived_name_address)?;
    let derived_flags = memory.u8(add(tactic, LAYOUT.derived_flags)?)?;
    let named = read_named(memory, add(team, LAYOUT.named_begin)?)?;
    let result = State {
        version: 2,
        numeric: numeric.clone(),
        name,
        code,
        flags,
        derived_name,
        derived_flags,
        named,
    };
    result.matched_record()?;
    result.canonical_bytes()?;
    if memory.u64(add(tactic, LAYOUT.current_name)?)? != name_address
        || memory.u64(add(tactic, LAYOUT.derived_name)?)? != derived_name_address
    {
        return Err("Tactic name/record owners changed during bounded dependency copy".into());
    }
    Ok(result)
}

/// Independent persistent source values. This reads the existing profile+a0
///named values, rather than recycling an earlier UI projection as readback.
pub(super) fn from_stored(
    memory: &mut NativeAccess,
    slot: &super::source::SlotState,
    named_header: u64,
) -> Result<State, String> {
    let name = slot
        .name
        .clone()
        .filter(|value| !value.is_empty())
        .ok_or("Stored Tempo requires an existing named tactic")?;
    let result = State {
        version: 2,
        numeric: slot.numeric.clone(),
        name,
        code: slot.code,
        flags: slot.flags,
        derived_name: slot.derived_name.clone(),
        derived_flags: slot.derived_flags,
        named: read_named(memory, named_header)?,
    };
    result.matched_record()?;
    result.canonical_bytes()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let numeric = NumericState([0; super::super::NUMERIC_IMAGE_SIZE]);
        let named = vec![NamedState {
            numeric: numeric.clone(),
            name: Some(b"ExactName".to_vec()),
            code: 17,
            flags: 5,
            auxiliary_name: Some(b"Aux".to_vec()),
            tail: 9,
        }];
        State {
            version: 1,
            numeric,
            name: b"ExactName".to_vec(),
            code: 17,
            flags: 5,
            derived_name: Some(b"Unique derived".to_vec()),
            derived_flags: 2,
            named,
        }
    }
    #[test]
    fn narrow_named_record_transition_and_inverse_cover_all_domain_dependencies() {
        for kind in super::super::InstructionKind::ALL {
            for old in 0..kind.arity() as u8 {
                let before = state().transitioned(kind.choice(old)).unwrap();
                for option in 0..kind.arity() as u8 {
                    let choice = kind.choice(option);
                    let after = before.transitioned(choice).unwrap();
                    assert_eq!(after.transitioned(kind.choice(old)).unwrap(), before);
                    assert_eq!(after.name, before.name);
                    assert_eq!(after.derived_name, before.derived_name);
                    assert_eq!(
                        after.named[0].auxiliary_name,
                        before.named[0].auxiliary_name
                    );
                    assert!(after.canonical_bytes().unwrap().len() <= 4096);
                    assert_eq!(
                        after.canonical_bytes().unwrap().len(),
                        before.canonical_bytes().unwrap().len()
                    );
                    assert_eq!(after.named[0].numeric, after.numeric);
                    for other in super::super::InstructionKind::ALL {
                        if other != kind {
                            assert_eq!(
                                after.numeric.choice_for(other).unwrap(),
                                before.numeric.choice_for(other).unwrap()
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn rejects_unmatched_duplicate_different_image_and_uncovered_derived_branch() {
        let mut value = state();
        value.named.clear();
        assert!(value.matched_record().is_err());
        let mut value = state();
        value.named.push(value.named[0].clone());
        assert!(value.matched_record().is_err());
        let mut value = state();
        value.named[0].flags ^= 1;
        assert!(value.matched_record().is_err());
        let mut value = state();
        value.derived_flags = 0;
        assert!(value.matched_record().is_err());
    }
}
