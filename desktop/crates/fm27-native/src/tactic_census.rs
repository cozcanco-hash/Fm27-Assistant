//! Passive, bounded actual recipient/context admission for normal scalar
//! tactics. It invokes no getter, constructs no native collection and never
//! changes flags to make an unsupported world admissible. All native data
//! remains private to the same lexical six-lock engine callback.
use super::super::tactic_read::OwnedTempoBinding;
use super::{
    add, owner::ObservedRouting, pointer, source::SourceSample, EngineScope, NativeAccess,
    VerifiedTacticProjection,
};
use crate::engine_queue::FrameIdentity;
use serde::Deserialize;
use std::{cell::Cell, collections::BTreeSet, marker::PhantomData, rc::Rc};

// Product rejection limits, never claims about every valid game world.
const MAX_NODES: usize = 256;
const MAX_PAIRS: usize = 32;
const MAX_CONTEXTS: usize = 64;
const MAX_IDS: usize = 256;
const MAX_BYTES: usize = 48 * 1024;
const MAX_SPANS: usize = 2048;
const HANDLER_BYTES: usize = 0xa4f8;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    code: Vec<Code>,
    properties: Vec<u32>,
    primitives: Vec<Primitive>,
    handler_slots: Vec<(u64, u64)>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    relative: u64,
    size: usize,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Primitive {
    kind: u8,
    factory_offset: u64,
    vptr: u64,
    rtti: u64,
    slots: Vec<(u64, u64)>,
}
fn code(scope: &mut EngineScope) -> Result<Profile, String> {
    const JSON: &str = include_str!("tactic_census_profile.json");
    if JSON.len() > 128 * 1024 {
        return Err("The compiled normal census source profile exceeds its bound".into());
    }
    let profile: Profile =
        serde_json::from_str(JSON).map_err(|_| "Invalid compiled normal census source profile")?;
    if profile.code.len() > 640
        || profile.code.len() < 400
        || profile.properties.len() != 39
        || profile.primitives.len() != 4
        || profile.handler_slots.len() != 28
    {
        return Err("Incomplete fixed normal census profile".into());
    }
    let base = scope.base();
    for row in &profile.code {
        scope
            .memory()
            .tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    Ok(profile)
}

#[derive(Clone)]
struct Span {
    address: u64,
    bytes: Vec<u8>,
}
#[derive(Clone, Default)]
pub(super) struct Ledger {
    bytes: usize,
    spans: Vec<Span>,
    // owner distinguishes separate owning headers that alias one allocation.
    allocations: Vec<(u64, u64, u64)>,
}
impl Ledger {
    pub(super) fn owning_ranges(&self) -> Vec<(u64, u64)> {
        self.allocations
            .iter()
            .map(|(begin, end, _)| (*begin, *end))
            .collect()
    }
    pub(super) fn read(
        &mut self,
        memory: &mut NativeAccess,
        address: u64,
        size: usize,
    ) -> Result<Vec<u8>, String> {
        self.bytes = self
            .bytes
            .checked_add(size)
            .filter(|size| *size <= MAX_BYTES)
            .ok_or("The complete passive normal census exceeds its data bound")?;
        if self.spans.len() >= MAX_SPANS {
            return Err("The passive normal census exceeds its span bound".into());
        }
        let bytes = memory.bytes(address, size)?;
        if let Some(old) = self
            .spans
            .iter()
            .find(|span| span.address == address && span.bytes.len() == size)
        {
            // Still a fresh charged read; duplicate ownership paths cannot
            // silently combine different observations within one census.
            if old.bytes != bytes {
                return Err("A native census value changed while being observed".into());
            }
        } else {
            self.spans.push(Span {
                address,
                bytes: bytes.clone(),
            });
        }
        Ok(bytes)
    }
    pub(super) fn word(&mut self, memory: &mut NativeAccess, address: u64) -> Result<u64, String> {
        Ok(word(&self.read(memory, address, 8)?, 0))
    }
    pub(super) fn expect(
        &mut self,
        memory: &mut NativeAccess,
        address: u64,
        expected: u64,
    ) -> Result<(), String> {
        if self.word(memory, address)? != expected {
            return Err("An actual normal census class, owner or fixed slot changed".into());
        }
        Ok(())
    }
    pub(super) fn allocation(
        &mut self,
        address: u64,
        size: usize,
        owner: u64,
    ) -> Result<(), String> {
        if size == 0 {
            return Ok(());
        }
        let end = add(address, size as u64)?;
        if address == 0 || !address.is_multiple_of(8) || self.allocations.len() >= MAX_SPANS {
            return Err("A native census ownership allocation is invalid".into());
        }
        for &(begin, limit, old_owner) in &self.allocations {
            if begin == address && limit == end && old_owner == owner {
                return Ok(()); // Same actual node reached by another lookup path.
            }
            if address < limit && begin < end {
                return Err("Distinct native census owning allocations overlap".into());
            }
        }
        self.allocations.push((address, end, owner));
        Ok(())
    }
    pub(super) fn profile(
        &mut self,
        memory: &mut NativeAccess,
        base: u64,
        object: u64,
        vptr: u64,
        rtti: u64,
    ) -> Result<(), String> {
        self.expect(memory, object, add(base, vptr)?)?;
        self.expect(memory, add(base, vptr - 16)?, 0)?;
        self.expect(memory, add(base, vptr - 8)?, add(base, rtti)?)
    }
    pub(super) fn vector(
        &mut self,
        memory: &mut NativeAccess,
        header: u64,
        width: usize,
        maximum: usize,
        alignment: u64,
    ) -> Result<(u64, usize), String> {
        let raw = self.read(memory, header, 24)?;
        let (begin, end, capacity) = (word(&raw, 0), word(&raw, 8), word(&raw, 16));
        let count = extent(begin, end, capacity, width, maximum, alignment)?;
        self.allocation(begin, (capacity - begin) as usize, header)?;
        if capacity != begin {
            memory.writable(begin, (capacity - begin) as usize)?;
        }
        Ok((begin, count))
    }
    /// Borrowed database storage has the same bounded header observations,
    /// but is not a child allocation owned/deleted by the tactic aggregate.
    pub(super) fn borrowed_vector(
        &mut self,
        memory: &mut NativeAccess,
        header: u64,
        width: usize,
        maximum: usize,
        alignment: u64,
    ) -> Result<(u64, usize), String> {
        let raw = self.read(memory, header, 24)?;
        let (begin, end, capacity) = (word(&raw, 0), word(&raw, 8), word(&raw, 16));
        let count = extent(begin, end, capacity, width, maximum, alignment)?;
        if count != 0 {
            memory.readable(begin, count * width)?;
        }
        Ok((begin, count))
    }
    pub(super) fn revalidate(&self, memory: &mut NativeAccess) -> Result<(), String> {
        for span in &self.spans {
            if memory.bytes(span.address, span.bytes.len())? != span.bytes {
                return Err(
                    "The complete normal recipient/context census changed before dispatch".into(),
                );
            }
        }
        Ok(())
    }
}
pub(super) fn word(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("Fixed native word"))
}
pub(super) fn integer(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("Fixed native integer"))
}
fn extent(
    begin: u64,
    end: u64,
    capacity: u64,
    width: usize,
    maximum: usize,
    alignment: u64,
) -> Result<usize, String> {
    let used = end.checked_sub(begin).ok_or("Reversed census vector")?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Reversed census vector capacity")?;
    if width == 0
        || alignment == 0
        || !begin.is_multiple_of(alignment)
        || !used.is_multiple_of(width as u64)
        || !allocated.is_multiple_of(width as u64)
        || used > allocated
        || allocated / width as u64 > maximum as u64
        || (allocated != 0 && begin == 0)
    {
        return Err("A census vector exceeds its fixed aligned capacity bound".into());
    }
    Ok((used / width as u64) as usize)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct IdentityRecord {
    pairs: Vec<(u32, i32)>,
    special: u32,
}
impl IdentityRecord {
    fn kind(&self) -> u8 {
        self.pairs
            .binary_search_by_key(&0x31313020, |(key, _)| *key)
            .map(|index| self.pairs[index].1 as u8)
            .unwrap_or(0)
    }
}
fn ui_record(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    address: u64,
) -> Result<IdentityRecord, String> {
    let (begin, count) = ledger.vector(memory, address, 8, MAX_PAIRS, 8)?;
    let special = integer(&ledger.read(memory, add(address, 0x18)?, 4)?, 0);
    let raw = if count == 0 {
        Vec::new()
    } else {
        ledger.read(memory, begin, count * 8)?
    };
    let pairs: Vec<_> = raw
        .as_chunks::<8>()
        .0
        .iter()
        .map(|p| (integer(p, 0), integer(p, 4) as i32))
        .collect();
    if pairs.windows(2).any(|p| p[0].0 >= p[1].0) {
        return Err("A UI identity Record is not sorted and unique".into());
    }
    Ok(IdentityRecord { pairs, special })
}

struct PrimitiveSet([u64; 4]);
fn primitives(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    base: u64,
    profile: &Profile,
) -> Result<PrimitiveSet, String> {
    let factory = pointer(ledger.word(memory, add(base, 0x573bba0)?)?)?;
    let mut handlers = [0; 4];
    for row in &profile.primitives {
        let index = usize::from(row.kind);
        if index >= handlers.len() || handlers[index] != 0 || row.slots.len() != 10 {
            return Err("The fixed primitive census profile is invalid".into());
        }
        let handler = add(factory, row.factory_offset)?;
        ledger.profile(memory, base, handler, row.vptr, row.rtti)?;
        if ledger.read(memory, add(handler, 8)?, 1)? != [row.kind] {
            return Err("The current primitive handler kind differs".into());
        }
        for &(slot, target) in &row.slots {
            ledger.expect(memory, add(add(base, row.vptr)?, slot)?, add(base, target)?)?;
        }
        handlers[index] = handler;
    }
    if handlers.contains(&0) {
        return Err("A canonical initialized normal primitive is absent".into());
    }
    Ok(PrimitiveSet(handlers))
}

fn record(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    types: &PrimitiveSet,
    address: u64,
) -> Result<Vec<(u32, u8)>, String> {
    let (begin, count) = ledger.vector(memory, address, 16, MAX_PAIRS, 8)?;
    let raw = if count == 0 {
        Vec::new()
    } else {
        ledger.read(memory, begin, count * 16)?
    };
    let mut keys = BTreeSet::new();
    let mut fields = Vec::with_capacity(count);
    for (index, pair) in raw.as_chunks::<16>().0.iter().enumerate() {
        let key = integer(pair, 0);
        let cell = pointer(word(pair, 8))?;
        if !keys.insert(key) {
            return Err("A current context Record contains a duplicate field".into());
        }
        ledger.allocation(cell, 16, add(begin, index as u64 * 16)?)?;
        let value = ledger.read(memory, cell, 16)?;
        let kind = types
            .0
            .iter()
            .position(|handler| *handler == word(&value, 0))
            .ok_or("A context carrier is outside the initialized primitive subset")?
            as u8;
        if kind == 3 && value[8] > 1 {
            return Err("A context Boolean has a noncanonical actual value".into());
        }
        fields.push((key, kind));
    }
    Ok(fields)
}

fn id_vector(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    header: u64,
) -> Result<Vec<u64>, String> {
    let (begin, count) = ledger.vector(memory, header, 8, MAX_IDS, 8)?;
    let raw = if count == 0 {
        Vec::new()
    } else {
        ledger.read(memory, begin, count * 8)?
    };
    let values: Vec<_> = raw
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bytes| u64::from_le_bytes(*bytes))
        .collect();
    if values.contains(&0) || values.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err("A normal handler ID vector is not sorted, unique and nonzero".into());
    }
    Ok(values)
}

fn recipient(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    base: u64,
    handler: u64,
    selected: bool,
    types: &PrimitiveSet,
    profile: &Profile,
) -> Result<Vec<u64>, String> {
    ledger.allocation(handler, HANDLER_BYTES, handler)?;
    memory.readable(handler, HANDLER_BYTES)?;
    ledger.profile(memory, base, handler, super::HANDLER_VPTR, 0x54e5028)?;
    // The intrusive reference count is checked as actual valid state, not an
    // unchanged ledger value: our later owned retain adds one ordinary depth.
    reference(memory, handler)?;
    ledger.read(memory, add(handler, 0x18)?, 0x88)?;
    for &(slot, target) in &profile.handler_slots {
        ledger.expect(
            memory,
            add(add(base, super::HANDLER_VPTR)?, slot)?,
            add(base, target)?,
        )?;
    }
    if !id_vector(ledger, memory, add(handler, 0x68)?)?.is_empty() {
        return Err("A real kind126 recipient has pending normal work".into());
    }
    let active = id_vector(ledger, memory, add(handler, 0x80)?)?;
    let (begin, count) = ledger.vector(memory, add(handler, 0x38)?, 8, MAX_CONTEXTS, 8)?;
    let pointers = if count == 0 {
        Vec::new()
    } else {
        ledger.read(memory, begin, count * 8)?
    };
    let mut seen = BTreeSet::new();
    let mut found_empty = false;
    for cell in pointers.as_chunks::<8>().0 {
        let entry = pointer(u64::from_le_bytes(*cell))?;
        if !seen.insert(entry) {
            return Err("A handler context vector aliases an owning entry".into());
        }
        ledger.allocation(entry, 48, entry)?;
        let key = record(ledger, memory, types, entry)?;
        let value = record(ledger, memory, types, add(entry, 0x18)?)?;
        if key.is_empty() && !found_empty {
            found_empty = true;
            if value
                .iter()
                .any(|(property, kind)| *property == 0x65787074 && *kind != 3)
            {
                return Err("The first real default context has a non-Boolean expt carrier".into());
            }
        }
        if selected && value.iter().any(|(property, _)| *property == 0x6b314763) {
            return Err("The selected handler has unsupported old Projected context values".into());
        }
    }
    if selected {
        if ledger.read(memory, add(handler, 0x52f0)?, 1)? != [0] {
            return Err("The selected handler has an unqualified cached output list".into());
        }
        let (begin, count) = ledger.vector(memory, add(handler, 0x50)?, 72, MAX_CONTEXTS, 8)?;
        for index in 0..count {
            let row = add(begin, index as u64 * 72)?;
            record(ledger, memory, types, row)?;
            record(ledger, memory, types, add(row, 0x18)?)?;
            let (properties, length) = ledger.vector(memory, add(row, 0x30)?, 4, MAX_IDS, 4)?;
            if length != 0 {
                let raw = ledger.read(memory, properties, length * 4)?;
                let keys: Vec<_> = raw
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| u32::from_le_bytes(*p))
                    .collect();
                if keys.windows(2).any(|p| p[0] >= p[1]) {
                    return Err("A dependency row has unsorted or duplicate properties".into());
                }
            }
        }
    }
    Ok(active)
}
fn reference(memory: &mut NativeAccess, handler: u64) -> Result<(), String> {
    let refs = memory.u32(add(handler, 8)?)?;
    if refs == 0 || refs >= 1_000_000 {
        return Err("A current normal handler has no bounded live intrusive owner".into());
    }
    Ok(())
}

struct HandlerNode {
    address: u64,
    handler: u64,
    key: IdentityRecord,
}
fn handler_tree(
    ledger: &mut Ledger,
    memory: &mut NativeAccess,
    manager: u64,
) -> Result<Vec<HandlerNode>, String> {
    let header = ledger.read(memory, manager, 24)?;
    let (minimum, root, count) = (word(&header, 0), word(&header, 8), word(&header, 16));
    let sentinel = add(manager, 8)?;
    if count > MAX_NODES as u64
        || (count == 0) != (root == 0)
        || (count == 0 && minimum != sentinel)
    {
        return Err("The complete native handler tree has an invalid header".into());
    }
    let mut pending = Vec::new();
    if root != 0 {
        pending.push((
            root,
            sentinel,
            None::<IdentityRecord>,
            None::<IdentityRecord>,
        ));
    }
    let mut seen = BTreeSet::new();
    let mut handlers = BTreeSet::new();
    let mut nodes = Vec::new();
    while let Some((node, parent, lower, upper)) = pending.pop() {
        pointer(node)?;
        if !seen.insert(node) || seen.len() > MAX_NODES {
            return Err("The native handler tree contains a cycle or aliased node".into());
        }
        ledger.allocation(node, 72, node)?;
        let raw = ledger.read(memory, node, 72)?;
        if word(&raw, 16) != parent || raw[24] > 1 {
            return Err("A native handler node has a shifted parent or invalid color".into());
        }
        let key = ui_record(ledger, memory, add(node, 0x20)?)?;
        //77eebc is lexicographic {unsigned id,signed value}, then prefix
        // length. The special cache word does NOT participate in ordering.
        if lower.as_ref().is_some_and(|low| key.pairs <= low.pairs)
            || upper.as_ref().is_some_and(|high| key.pairs >= high.pairs)
        {
            return Err("The complete native handler tree ordering is invalid".into());
        }
        let handler = pointer(word(&raw, 64))?;
        if !handlers.insert(handler) || ui_record(ledger, memory, add(handler, 0x18)?)? != key {
            return Err("A handler does not own its complete copied tree identity".into());
        }
        for (child, lower, upper) in [
            (word(&raw, 0), lower, Some(key.clone())),
            (word(&raw, 8), Some(key.clone()), upper),
        ] {
            if child != 0 {
                pending.push((child, node, lower, upper));
            }
        }
        nodes.push(HandlerNode {
            address: node,
            handler,
            key,
        });
    }
    nodes.sort_unstable_by(|a, b| a.key.pairs.cmp(&b.key.pairs));
    if nodes.len() != count as usize || nodes.first().is_some_and(|node| node.address != minimum) {
        return Err("The handler tree count/minimum differs from its complete graph".into());
    }
    Ok(nodes)
}

struct ChannelTree {
    sentinel: u64,
    root: u64,
    minimum: u64,
    count: usize,
    seen: BTreeSet<u64>,
}
impl ChannelTree {
    fn observe(
        ledger: &mut Ledger,
        memory: &mut NativeAccess,
        manager: u64,
    ) -> Result<Self, String> {
        let header = ledger.read(memory, add(manager, 0x18)?, 24)?;
        let (minimum, root, count) = (word(&header, 0), word(&header, 8), word(&header, 16));
        let sentinel = add(manager, 0x20)?;
        if count > MAX_NODES as u64
            || (count == 0) != (root == 0)
            || (count == 0 && minimum != sentinel)
        {
            return Err("The actual channel tree header exceeds its fixed bound".into());
        }
        Ok(Self {
            sentinel,
            root,
            minimum,
            count: count as usize,
            seen: BTreeSet::new(),
        })
    }
    fn lower_bound(
        &mut self,
        ledger: &mut Ledger,
        memory: &mut NativeAccess,
        key: u64,
    ) -> Result<Option<(u64, u64)>, String> {
        let (mut node, mut parent) = (self.root, self.sentinel);
        let (mut lower, mut upper, mut candidate) = (None, None, None);
        let mut path = BTreeSet::new();
        while node != 0 {
            pointer(node)?;
            if !path.insert(node) || path.len() > self.count {
                return Err("A current channel lookup has a cycle or exceeds its count".into());
            }
            self.seen.insert(node);
            if self.seen.len() > self.count {
                return Err("The union of actual channel paths exceeds the tree count".into());
            }
            ledger.allocation(node, 120, node)?;
            let raw = ledger.read(memory, node, 120)?;
            let observed = word(&raw, 32);
            if word(&raw, 16) != parent
                || raw[24] > 1
                || lower.is_some_and(|low| observed <= low)
                || upper.is_some_and(|high| observed >= high)
            {
                return Err(
                    "An actual channel lookup has a shifted parent or invalid ordering".into(),
                );
            }
            parent = node;
            if observed < key {
                lower = Some(observed);
                node = word(&raw, 8);
            } else {
                candidate = Some((observed, add(node, 0x28)?));
                upper = Some(observed);
                node = word(&raw, 0); // Equality continues left, exactly77ae60.
            }
        }
        Ok(candidate)
    }
}

pub(super) struct PassiveNormalCensus {
    frame: FrameIdentity,
    base: u64,
    handler: u64,
    property: u32,
    serialized_identity_pairs: usize,
    recipients: Vec<u64>,
    ledger: Ledger,
    consumed: Cell<bool>,
    _local: PhantomData<Rc<()>>,
}
impl PassiveNormalCensus {
    pub(super) fn observe(
        scope: &mut EngineScope,
        binding: &OwnedTempoBinding,
        source: &SourceSample,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<Self, String> {
        routing.check(scope)?;
        binding.check_load(scope)?;
        source.check_frame(scope)?;
        let profile = code(scope)?;
        let frame = scope.frame_identity();
        let base = scope.base();
        let memory = scope.memory();
        let mut ledger = Ledger::default();
        let system = pointer(ledger.word(memory, add(base, 0x56a4a98)?)?)?;
        ledger.profile(memory, base, system, 0x54edf40, 0x54edfa0)?;
        let manager = pointer(ledger.word(memory, add(system, 0x18)?)?)?;
        memory.readable(manager, 0x70)?;
        let types = primitives(&mut ledger, memory, base, &profile)?;
        if !record(&mut ledger, memory, &types, add(base, 0x56d6300)?)?.is_empty() {
            return Err("The actual initialized broadcast default context is nonempty".into());
        }
        let mut recipients = Vec::new();
        let mut active = None;
        let mut serialized_identity_pairs = None;
        for node in handler_tree(&mut ledger, memory, manager)? {
            if node.key.kind() != 126 {
                if node.handler == projection.handler {
                    return Err("The selected handler does not have actual kind126 identity".into());
                }
                continue;
            }
            let selected = node.handler == projection.handler;
            let ids = recipient(
                &mut ledger,
                memory,
                base,
                node.handler,
                selected,
                &types,
                &profile,
            )?;
            recipients.push(node.handler);
            if selected {
                active = Some(ids);
                let pairs = node.key.pairs.len() + usize::from(node.key.special != u32::MAX);
                if pairs > 255 {
                    return Err(
                        "The selected identity cannot be serialized without truncation".into(),
                    );
                }
                serialized_identity_pairs = Some(pairs);
            }
        }
        let active = active
            .ok_or("The selected owned handler is absent from the complete recipient tree")?;
        let mut tree = ChannelTree::observe(&mut ledger, memory, manager)?;
        if let Some((_, minimum)) = tree.lower_bound(&mut ledger, memory, 0)? {
            if minimum.checked_sub(0x28) != Some(tree.minimum) {
                return Err("The actual channel-tree minimum is inconsistent".into());
            }
        }
        let mut bound = false;
        for id in active {
            let (found, channel) = tree
                .lower_bound(&mut ledger, memory, id)?
                .filter(|(key, _)| *key == id)
                .ok_or("An active normal interest has no exact existing channel")?;
            ledger.expect(memory, channel, projection.handler)?;
            let property = integer(&ledger.read(memory, add(channel, 0x44)?, 4)?, 0);
            if !profile.properties.contains(&property) {
                return Err(
                    "An active normal interest is outside the closed dependency subset".into(),
                );
            }
            record(&mut ledger, memory, &types, add(channel, 8)?)?;
            if found == binding.key() {
                if property != binding.compiled_property() || bound {
                    return Err("The selected normal channel/property binding differs".into());
                }
                bound = true;
            }
        }
        if !bound {
            return Err("The selected normal binding is not an existing active interest".into());
        }
        routing.check(scope)?;
        binding.check_load(scope)?;
        source.check_frame(scope)?;
        Ok(Self {
            frame,
            base,
            handler: projection.handler,
            property: binding.compiled_property(),
            serialized_identity_pairs: serialized_identity_pairs
                .ok_or("No complete selected serialized identity was observed")?,
            recipients,
            ledger,
            consumed: Cell::new(false),
            _local: PhantomData,
        })
    }
    pub(super) fn serialized_identity_pairs(&self) -> usize {
        self.serialized_identity_pairs
    }
    pub(super) fn check_preparation(
        &self,
        scope: &mut EngineScope,
        binding: &OwnedTempoBinding,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<(), String> {
        if self.consumed.get()
            || self.frame != scope.frame_identity()
            || self.base != scope.base()
            || self.handler != projection.handler
            || self.property != binding.compiled_property()
        {
            return Err(
                "The private normal census belongs to a different or consumed frame".into(),
            );
        }
        routing.check(scope)?;
        binding.check_load(scope)?;
        self.ledger.revalidate(scope.memory())?;
        for handler in &self.recipients {
            reference(scope.memory(), *handler)?;
        }
        routing.check(scope)
    }
    pub(super) fn consume_before_dispatch(
        &self,
        scope: &mut EngineScope,
        binding: &OwnedTempoBinding,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<(), String> {
        self.check_preparation(scope, binding, projection, routing)?;
        if self.consumed.replace(true) {
            return Err("The private normal census has already admitted a native event".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_kind_is_masked_and_order_uses_signed_values_without_special_word() {
        let a = IdentityRecord {
            pairs: vec![(0x31313020, 382)],
            special: 1,
        };
        assert_eq!(a.kind(), 126);
        let mut b = a.clone();
        b.special = 99;
        assert_eq!(a.pairs.cmp(&b.pairs), std::cmp::Ordering::Equal);
        assert_ne!(a, b);
        assert!(vec![(1u32, -1i32)] < vec![(1, 0)]);
        assert!(extent(0x1008, 0x1028, 0x1038, 16, 32, 8).is_ok());
        assert!(extent(0x1009, 0x1029, 0x1039, 16, 32, 8).is_err());
        assert!(extent(0x1008, 0x1028, 0x1018, 16, 32, 8).is_err());
    }
}
