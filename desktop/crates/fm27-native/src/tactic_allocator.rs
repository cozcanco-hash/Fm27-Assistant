//! Passive admission of genuine initialized allocator/pool configuration.
//! No freelist reservation, heap walk, pool initialization or flag change.
//! Mutable occupancy is validated afresh and is never an equality promise.
use super::{
    add,
    census::{integer, Ledger},
    owner::ObservedRouting,
    pointer, EngineScope, NativeAccess,
};
use crate::engine_queue::FrameIdentity;
use std::{collections::BTreeMap, marker::PhantomData, rc::Rc};

const MAX_POOLS: usize = 64;
const MAX_SIZE_MAP: usize = 4096;
const MAX_BLOCKS: u32 = 4096;
const MAX_CELLS: u32 = 4_000_000;
const MAX_REFILL_COUNT: u32 = 1_000_000;
const MAX_REFILL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REQUEST: u32 = 256 * 1024; // Existing native shape copy bound.

fn refill(cell: u32, count: u32, header: u64) -> Result<(), String> {
    if cell < 8
        || !cell.is_multiple_of(8)
        || count == 0
        || count > MAX_REFILL_COUNT
        || u64::from(cell)
            .checked_mul(u64::from(count))
            .and_then(|bytes| bytes.checked_add(header))
            .is_none_or(|bytes| bytes > MAX_REFILL_BYTES)
    {
        return Err("A genuine pool refill exceeds its checked product bound".into());
    }
    Ok(())
}
fn occupancy(memory: &mut NativeAccess, pool: u64) -> Result<(), String> {
    let raw = memory.bytes(add(pool, 0x118)?, 20)?;
    for (offset, max) in [
        (0, MAX_BLOCKS),
        (4, MAX_CELLS),
        (8, MAX_CELLS),
        (12, MAX_CELLS),
    ] {
        let value = integer(&raw, offset) as i32;
        if value < 0 || value as u32 > max {
            return Err("A current pool occupancy counter is outside its structural bound".into());
        }
    }
    if raw[16] > 1 || memory.u8(add(pool, 0x129)?)? > 1 {
        return Err("A current pool synchronization byte is unsupported".into());
    }
    Ok(())
}

fn pool(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    address: u64,
    mapped: bool,
    prefix: u32,
    fixed_cell: u32,
) -> Result<(u32, u32), String> {
    let size = if mapped { 0x150 } else { 0x140 };
    memory.writable(address, size)?;
    ledger.allocation(address, size, address)?;
    ledger.expect(memory, add(address, 8)?, 0x1000)?;
    let raw = ledger.read(memory, add(address, 0x12c)?, 20)?;
    let cell = integer(&raw, 0);
    let first = integer(&raw, 4);
    let next = integer(&raw, 8);
    if raw[16] > 1 || raw[17] != 0 {
        return Err("A pool is outside the natural canonical no-trim subset".into());
    }
    // Canonical constructed mode0x1000 gives exact8-byte alignment, so the
    // linked-block refill is8+cell*N. No arbitrary OS alignment is invented.
    refill(cell, first, 8)?;
    refill(cell, next, 8)?;
    occupancy(memory, address)?;
    let payload = if mapped {
        let sizes = ledger.read(memory, add(address, 0x140)?, 12)?;
        let (total, payload, actual_prefix) =
            (integer(&sizes, 0), integer(&sizes, 4), integer(&sizes, 8));
        if actual_prefix != prefix || payload.checked_add(prefix) != Some(total) || total != cell {
            return Err("A size-mapped pool has a different actual payload/prefix/stride".into());
        }
        payload
    } else {
        if cell != fixed_cell || ![8, 16].contains(&fixed_cell) {
            return Err(
                "A current fixed native pool no longer has its exact typed cell size".into(),
            );
        }
        cell
    };
    Ok((cell, payload))
}

fn context_pool(ledger: &mut Ledger, memory: &mut NativeAccess, base: u64) -> Result<u64, String> {
    if ledger.read(memory, add(base, 0x56a9708)?, 1)?[0] & 1 == 0 {
        return Err("The genuine context-entry pool is not initialized".into());
    }
    let address = add(base, 0x56a96b8)?;
    memory.writable(address, 0x50)?;
    ledger.allocation(address, 0x50, address)?;
    ledger.expect(memory, add(address, 8)?, 0x1000)?;
    let raw = ledger.read(memory, add(address, 0x38)?, 18)?;
    if integer(&raw, 0) != 48 || raw[16] > 1 || raw[17] != 0 {
        return Err("The context pool is outside the actual48-byte no-trim subset".into());
    }
    refill(48, integer(&raw, 4), 0)?;
    refill(48, integer(&raw, 8), 0)?;
    // The APP-confined pool has no mutex. Its old block pointer vector only
    // moves on growth; natural trim0 excludes a free-all pointer traversal.
    context_occupancy(memory, address)?;
    Ok(address)
}
fn context_occupancy(memory: &mut NativeAccess, address: u64) -> Result<(), String> {
    // Refill legitimately appends a block and may replace this vector's
    // allocation. Bound its fresh owning header on every check; freezing its
    // old end/capacity would turn an ordinary successful refill into Unknown.
    Ledger::default().vector(memory, add(address, 0x10)?, 8, MAX_BLOCKS as usize, 8)?;
    let raw = memory.bytes(add(address, 0x30)?, 8)?;
    if integer(&raw, 0) > MAX_CELLS || integer(&raw, 4) > MAX_CELLS {
        return Err("The current APP-owned context occupancy exceeds its bound".into());
    }
    Ok(())
}

/// A genuine ordinary COW free uses the separate initialized string allocator
/// and its8-byte allocation prefix, not the default allocator. The exact4-byte
/// request atp-12 selects a pool; the other prefix word has no invented type.
pub(super) fn cow_extent(
    memory: &mut NativeAccess,
    value: u64,
    length: usize,
) -> Result<(), String> {
    if value == 0 {
        return Ok(());
    }
    let counter = value
        .checked_sub(4)
        .ok_or("Invalid actual COW counter address")?;
    let header = counter
        .checked_sub(8)
        .ok_or("Invalid actual COW allocation prefix")?;
    if !counter.is_multiple_of(8) || length > 256 {
        return Err("The real COW allocation does not have its ordinary alignment/extent".into());
    }
    let request = memory.u32(header)?;
    if request
        < (length as u32)
            .checked_add(9)
            .ok_or("COW request size overflow")?
        || request > MAX_REQUEST
    {
        return Err("The real COW allocation header does not contain its bounded string".into());
    }
    memory.writable(header, request as usize + 8)
}

struct PlainAllocator {
    identity: Ledger,
    pools: Vec<u64>,
}
impl PlainAllocator {
    fn observe(
        memory: &mut NativeAccess,
        address: u64,
        fixed_prefix: Option<u32>,
    ) -> Result<Self, String> {
        let mut ledger = Ledger::default();
        let prefix = integer(&ledger.read(memory, add(address, 0x30)?, 4)?, 0);
        if prefix > 4096
            || !prefix.is_multiple_of(8)
            || prefix.checked_add(MAX_REQUEST).is_none()
            || fixed_prefix.is_some_and(|expected| prefix != expected)
        {
            return Err("The actual native allocator has an unsupported prefix".into());
        }
        let mode = ledger.read(memory, add(address, 0x34)?, 1)?[0];
        let mut identity = Ledger::default();
        identity.read(memory, add(address, 0x30)?, 5)?;
        if mode == 1 {
            identity.read(memory, address, 48)?;
        }
        let mut pools = Vec::new();
        if mode == 1 {
            let (begin, count) = ledger.vector(memory, address, 8, MAX_POOLS, 8)?;
            let pointers = if count == 0 {
                Vec::new()
            } else {
                ledger.read(memory, begin, count * 8)?
            };
            let mut owned = BTreeMap::new();
            for bytes in pointers.as_chunks::<8>().0 {
                let pool_address = pointer(u64::from_le_bytes(*bytes))?;
                if owned.contains_key(&pool_address) {
                    return Err("The allocator aliases an owning pool".into());
                }
                let (_, payload) = pool(&mut ledger, memory, pool_address, true, prefix, 0)?;
                owned.insert(pool_address, payload);
                pools.push(pool_address);
            }
            let (begin, count) = ledger.vector(memory, add(address, 0x18)?, 8, MAX_SIZE_MAP, 8)?;
            let raw = if count == 0 {
                Vec::new()
            } else {
                ledger.read(memory, begin, count * 8)?
            };
            for (size, bytes) in raw.as_chunks::<8>().0.iter().enumerate() {
                let pool_address = u64::from_le_bytes(*bytes);
                if pool_address != 0
                    && owned
                        .get(&pool_address)
                        .is_none_or(|payload| *payload < size as u32)
                {
                    return Err(
                        "An actual size-map entry is not a suitable owned native pool".into(),
                    );
                }
            }
        }
        //4355604 initializes the complete map. The closed operational
        // allocation/free paths in this same guarded callback read that
        // configuration and mutate only pool blocks/occupancy. Keep the full
        // qualification callback-local; freshly compare actual prefix/mode/
        // both owning header identities and pool occupancy on every check.
        // This is not a process cache or a general immutability assertion.
        Ok(Self { identity, pools })
    }
    fn check(&self, memory: &mut NativeAccess) -> Result<(), String> {
        self.identity.revalidate(memory)?;
        for pool in &self.pools {
            occupancy(memory, *pool)?;
        }
        Ok(())
    }
}

pub(super) struct AllocatorShape {
    frame: FrameIdentity,
    base: u64,
    ledger: Ledger,
    pools: Vec<u64>,
    context: u64,
    general: PlainAllocator,
    cow: PlainAllocator,
    _local: PhantomData<Rc<()>>,
}
impl AllocatorShape {
    pub(super) fn observe(
        scope: &mut EngineScope,
        routing: &ObservedRouting<'_>,
    ) -> Result<Self, String> {
        routing.check(scope)?;
        let frame = scope.frame_identity();
        let base = scope.base();
        let memory = scope.memory();
        let mut ledger = Ledger::default();
        if ledger.read(memory, add(base, 0x56c1668)?, 1)?[0] & 1 == 0
            || ledger.read(memory, add(base, 0x56c1910)?, 1)?[0] & 1 == 0
            || ledger.read(memory, add(base, 0x56a4f38)?, 1)?[0] & 1 == 0
        {
            return Err("The current native allocation pools are not initialized".into());
        }
        ledger.expect(memory, add(base, 0x56a4a90)?, add(base, 0x56c1630)?)?;
        ledger.expect(memory, add(base, 0x56d5cb8)?, 0)?;
        let general = PlainAllocator::observe(memory, add(base, 0x56c1630)?, None)?;
        let cow = PlainAllocator::observe(memory, add(base, 0x56c18d8)?, Some(8))?;
        let mut pools = Vec::new();
        let typed = add(base, 0x56a4df8)?;
        pool(&mut ledger, memory, typed, false, 0, 16)?;
        pools.push(typed);
        if ledger.read(memory, add(base, 0x56a5a58)?, 1)?[0] & 1 == 0 {
            return Err("The genuine own-eight-byte-row pool is not initialized".into());
        }
        let own_eight = add(base, 0x56a5918)?;
        pool(&mut ledger, memory, own_eight, false, 0, 8)?;
        pools.push(own_eight);
        let context = context_pool(&mut ledger, memory, base)?;
        routing.check(scope)?;
        Ok(Self {
            frame,
            base,
            ledger,
            pools,
            context,
            general,
            cow,
            _local: PhantomData,
        })
    }
    pub(super) fn check(
        &self,
        scope: &mut EngineScope,
        routing: &ObservedRouting<'_>,
    ) -> Result<(), String> {
        if self.frame != scope.frame_identity() || self.base != scope.base() {
            return Err("The allocation admission belongs to another native callback".into());
        }
        routing.check(scope)?;
        self.ledger.revalidate(scope.memory())?;
        self.general.check(scope.memory())?;
        self.cow.check(scope.memory())?;
        for pool in &self.pools {
            occupancy(scope.memory(), *pool)?;
        }
        context_occupancy(scope.memory(), self.context)?;
        routing.check(scope)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refill_bounds_cover_both_configuration_paths_without_claiming_free_cells() {
        assert!(refill(16, 16384, 8).is_ok());
        assert!(refill(48, 64, 0).is_ok());
        assert!(refill(0, 64, 8).is_err());
        assert!(refill(16, 0, 8).is_err());
        assert!(refill(17, 64, 8).is_err());
        assert!(refill(u32::MAX - 7, MAX_REFILL_COUNT, 8).is_err());
    }
}
