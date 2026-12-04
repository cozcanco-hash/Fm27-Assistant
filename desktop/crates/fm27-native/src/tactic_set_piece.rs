//! Exact observations of the routine bytes refreshed by normal kind29 commit.
//! These values are retained separately, never silently normalized away from
//! the full canonical guard. This module does not authorize an action/inverse.
use super::{add, profile, snapshot_shape::EncoderShape, EngineScope, NativeAccess};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, marker::PhantomData, rc::Rc};

const MAX_ROUTINES: usize = 38; // Snapshot shape admits at most48 incl10 templates.
const CONTAINER: u64 = 0x200;
const SCORE: u64 = 0x15;
const COUNT_TABLE: u64 = 0x53ffb00;

struct RoutineProfile {
    header: u64,
    vptr: u64,
    rtti: u64,
    kind_getter: u64,
}
// Indexed by the ACTUAL native category0..9, not embedded layout order.
const ROUTINES: [RoutineProfile; 10] = [
    RoutineProfile {
        header: 0xd00,
        vptr: 0x54dd9a0,
        rtti: 0x54dda90,
        kind_getter: 0x487c9c,
    },
    RoutineProfile {
        header: 0xd30,
        vptr: 0x54dddd0,
        rtti: 0x54ddec0,
        kind_getter: 0x4882c4,
    },
    RoutineProfile {
        header: 0xd90,
        vptr: 0x54de5e8,
        rtti: 0x54de6f0,
        kind_getter: 0x488a94,
    },
    RoutineProfile {
        header: 0xdc0,
        vptr: 0x54dea30,
        rtti: 0x54deb38,
        kind_getter: 0x488ea4,
    },
    RoutineProfile {
        header: 0xd60,
        vptr: 0x54de1e8,
        rtti: 0x54de2d8,
        kind_getter: 0x4886b4,
    },
    RoutineProfile {
        header: 0xd18,
        vptr: 0x54ddba0,
        rtti: 0x54ddcc0,
        kind_getter: 0x487fac,
    },
    RoutineProfile {
        header: 0xd48,
        vptr: 0x54ddfd0,
        rtti: 0x54de0d8,
        kind_getter: 0x4884b4,
    },
    RoutineProfile {
        header: 0xda8,
        vptr: 0x54de800,
        rtti: 0x54de920,
        kind_getter: 0x488c94,
    },
    RoutineProfile {
        header: 0xdd8,
        vptr: 0x54dec48,
        rtti: 0x54ded50,
        kind_getter: 0x4890a4,
    },
    RoutineProfile {
        header: 0xd78,
        vptr: 0x54de3e8,
        rtti: 0x54de4d8,
        kind_getter: 0x4888a4,
    },
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeSpan {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const PROFILE: &str = include_str!("tactic_set_piece_profile.json");
    if PROFILE.len() > 4096 {
        return Err("Set-piece effect profile exceeds its fixed bound".into());
    }
    let rows: Vec<CodeSpan> =
        serde_json::from_str(PROFILE).map_err(|_| "Invalid compiled set-piece effect profile")?;
    if rows.len() != 14 {
        return Err("Incomplete fixed set-piece effect profile".into());
    }
    let base = scope.base();
    let memory = scope.memory();
    let mut total = 0usize;
    for row in rows {
        total = total
            .checked_add(row.size)
            .filter(|size| *size <= 4096)
            .ok_or("Set-piece effect code budget exceeded")?;
        if row.size == 0 || row.size > 1024 {
            return Err("Invalid fixed set-piece effect span".into());
        }
        if row.relative == COUNT_TABLE {
            if row.size != 160 {
                return Err("Invalid fixed set-piece category table extent".into());
            }
            if format!(
                "{:x}",
                Sha256::digest(memory.tactic_text_literal(base, row.relative, row.size)?)
            ) != row.sha256
            {
                return Err("Normal set-piece effect enumeration changed".into());
            }
        } else {
            memory.tactic_code(base, row.relative, row.size, &row.sha256)?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RoutineValue {
    kind: u8,
    index: u8,
    value: u8,
}
/// Owned, pointer-free values in exact category/index order. No wire, raw
/// native object or callback lifetime escapes in this representation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct EffectValues(Vec<RoutineValue>);
impl EffectValues {
    pub(super) fn append_values(&self, output: &mut Vec<u8>) {
        output.extend_from_slice(&(self.0.len() as u16).to_le_bytes());
        for row in &self.0 {
            output.extend_from_slice(&[row.kind, row.index, row.value]);
        }
    }
    pub(super) fn value_bytes(&self) -> usize {
        2 + self.0.len() * 3
    }
    pub(super) fn is_normalized(&self) -> bool {
        self.0.iter().all(|value| value.value == 0)
    }
    pub(super) fn digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"fm27-kind29-routine-effect-values-v1\0");
        hash.update((self.0.len() as u32).to_le_bytes());
        for row in &self.0 {
            hash.update([row.kind, row.index, row.value]);
        }
        hash.finalize().into()
    }
}

fn extent(begin: u64, end: u64, capacity: u64, remaining: usize) -> Result<usize, String> {
    let length = end
        .checked_sub(begin)
        .ok_or("Reversed set-piece effect vector")?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Reversed set-piece effect capacity")?;
    if length > allocated
        || !length.is_multiple_of(8)
        || !allocated.is_multiple_of(8)
        || length / 8 > remaining as u64
        || (begin != 0 && !begin.is_multiple_of(8))
        || (allocated != 0 && begin == 0)
    {
        return Err("Set-piece effect vector exceeds the admitted snapshot shape".into());
    }
    Ok((length / 8) as usize)
}

fn sample(
    memory: &mut NativeAccess,
    base: u64,
    snapshot: u64,
) -> Result<(EffectValues, Vec<u64>), String> {
    let container = add(snapshot, CONTAINER)?;
    let mut values = Vec::new();
    let mut addresses = Vec::new();
    for (kind, row) in ROUTINES.iter().enumerate() {
        let header = add(container, row.header)?;
        let before = memory.bytes(header, 24)?;
        let word =
            |at: usize| u64::from_le_bytes(before[at..at + 8].try_into().expect("Fixed header"));
        let begin = word(0);
        let count = extent(begin, word(8), word(16), MAX_ROUTINES - values.len())?;
        for index in 0..count {
            let address = memory.u64(add(begin, index as u64 * 8)?)?;
            if address == 0 || !address.is_multiple_of(8) {
                return Err("Normal set-piece effect target is absent or misaligned".into());
            }
            profile(memory, base, address, row.vptr, row.rtti)?;
            if memory.u64(add(add(base, row.vptr)?, 0x38)?)? != add(base, row.kind_getter)? {
                return Err(
                    "Normal set-piece effect target has a different native category".into(),
                );
            }
            values.push(RoutineValue {
                kind: kind as u8,
                index: index as u8,
                value: memory.u8(add(address, SCORE)?)?,
            });
            addresses.push(address);
        }
        if memory.bytes(header, 24)? != before {
            return Err("Normal set-piece effect vector changed during observation".into());
        }
    }
    Ok((EffectValues(values), addresses))
}

/// Callback-local enumeration. Unlike EffectValues this holds addresses and
/// must never cross an asynchronous boundary or become serialized evidence.
#[derive(Eq, PartialEq)]
pub(super) struct Targets {
    frame: crate::engine_queue::FrameIdentity,
    snapshot: u64,
    values: EffectValues,
    addresses: Vec<u64>,
    _local: PhantomData<Rc<()>>,
}
impl Targets {
    pub(super) fn independent_copy_of(&self, source: &Self) -> Result<(), String> {
        if self.frame != source.frame
            || self.snapshot == source.snapshot
            || self.values != source.values
            || !disjoint(&self.addresses, &source.addresses)
        {
            return Err(
                "Detached routine values are different or still alias source records".into(),
            );
        }
        Ok(())
    }
    pub(super) fn normalize_owned(
        &self,
        scope: &mut EngineScope,
        shape: &EncoderShape,
        owner: &super::snapshot_clone::DetachedOwnerSeal,
    ) -> Result<(), String> {
        owner.check(scope, shape)?;
        if self.frame != scope.frame_identity()
            || self.snapshot != shape.address()
            || targets(scope, shape)? != *self
        {
            return Err("Detached routine normalization owner changed".into());
        }
        // Validate every private destination before writing any. Only an
        // OwnedSnapshot with proved disjoint native routine allocations can
        // construct the seal; no source/projection shape can mint it.
        for address in &self.addresses {
            scope.memory().writable(add(*address, SCORE)?, 1)?;
        }
        for address in &self.addresses {
            unsafe { (add(*address, SCORE)? as usize as *mut u8).write(0) };
        }
        let after = targets(scope, shape)?;
        if after.addresses != self.addresses || !only_scores_cleared(&self.values, &after.values) {
            return Err(
                "Detached routine normalization changed category/topology or failed readback"
                    .into(),
            );
        }
        scope.check_idle()
    }
}
fn disjoint(copy: &[u64], source: &[u64]) -> bool {
    let unique: BTreeSet<_> = copy.iter().copied().collect();
    unique.len() == copy.len() && copy.iter().all(|value| !source.contains(value))
}
fn only_scores_cleared(before: &EffectValues, after: &EffectValues) -> bool {
    before.0.len() == after.0.len()
        && before
            .0
            .iter()
            .zip(&after.0)
            .all(|(a, b)| a.kind == b.kind && a.index == b.index && b.value == 0)
}

pub(super) fn targets(scope: &mut EngineScope, shape: &EncoderShape) -> Result<Targets, String> {
    shape.check_frame(scope)?;
    scope.check_idle()?;
    code(scope)?;
    let base = scope.base();
    let before = sample(scope.memory(), base, shape.address())?;
    let after = sample(scope.memory(), base, shape.address())?;
    scope.check_idle()?;
    if before != after {
        return Err("Normal set-piece effect owners/values changed during observation".into());
    }
    Ok(Targets {
        frame: scope.frame_identity(),
        snapshot: shape.address(),
        values: after.0,
        addresses: after.1,
        _local: PhantomData,
    })
}

pub(super) fn inspect(
    scope: &mut EngineScope,
    shape: &EncoderShape,
) -> Result<EffectValues, String> {
    Ok(targets(scope, shape)?.values)
}
/// # Safety
/// The caller holds the actual snapshot owner excluded for a consecutive
/// closed read-only encoder phase. No logical routine mutation/callback may
/// occur between this observation and that phase's bounded native writesink.
pub(super) unsafe fn inspect_readonly(
    scope: &mut EngineScope,
    shape: &EncoderShape,
) -> Result<EffectValues, String> {
    shape.check_frame(scope)?;
    code(scope)?;
    let base = scope.base();
    let result = sample(scope.memory(), base, shape.address())?.0;
    scope.check_idle()?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn category_layout_is_native_kind_order_and_rejects_shifted_vector_extent() {
        assert_eq!(ROUTINES[1].header, 0xd30);
        assert_eq!(ROUTINES[5].header, 0xd18);
        assert_eq!(extent(0x1000, 0x1010, 0x1018, 2).unwrap(), 2);
        assert!(extent(0x1000, 0x1010, 0x1018, 1).is_err());
        assert!(extent(0x1004, 0x1014, 0x101c, 2).is_err());
        assert!(extent(0x1000, 0x1010, 0x1008, 2).is_err());
    }
    #[test]
    fn effect_identity_retains_category_index_and_exact_preexisting_score() {
        let value = EffectValues(vec![RoutineValue {
            kind: 1,
            index: 0,
            value: 50,
        }]);
        for changed in [
            RoutineValue {
                kind: 5,
                index: 0,
                value: 50,
            },
            RoutineValue {
                kind: 1,
                index: 1,
                value: 50,
            },
            RoutineValue {
                kind: 1,
                index: 0,
                value: 51,
            },
        ] {
            assert_ne!(value.digest(), EffectValues(vec![changed]).digest());
        }
        let zero = EffectValues(vec![RoutineValue {
            kind: 1,
            index: 0,
            value: 0,
        }]);
        assert!(only_scores_cleared(&value, &zero));
        assert!(!only_scores_cleared(
            &value,
            &EffectValues(vec![RoutineValue {
                kind: 5,
                index: 0,
                value: 0
            }])
        ));
        assert!(!only_scores_cleared(&value, &value));
        assert!(disjoint(&[0x3000, 0x4000], &[0x1000, 0x2000]));
        assert!(!disjoint(&[0x1000], &[0x1000]));
        assert!(!disjoint(&[0x3000, 0x3000], &[0x1000]));
    }
}
