//! Fixed logical collection preflight for the native plain tactic snapshot.
//! This precedes any foreign encoder/clone: a capped output stream cannot
//! prevent a malformed input tree from looping before it emits a byte.
//! Source shapes are not a gameplay capability or a complete inverse proof.
use super::{
    add, dependencies::native_string, source::SourceSample, EngineScope, NativeAccess,
    VerifiedTacticProjection,
};
use crate::engine_queue::FrameIdentity;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, marker::PhantomData, rc::Rc};

const SNAPSHOT_SIZE: usize = 0x11b8;
const SLOT_SIZE: usize = 0x7c0;
const MAX_VECTOR: usize = 128;
const MAX_NODES: usize = 128;
const MAX_RECORDS: usize = 48;
const MAX_ELEMENTS: usize = 2048;
const MAX_COPY_BYTES: usize = 256 * 1024;
const MAX_ENCODED_BYTES: usize = 32 * 1024;
const SLOT_CODEC_VERSION: u32 = 0x1b00_0000;

struct Layout {
    base_vectors: [u64; 20],
    pair_vector: u64,
    formation: u64,
    slots: u64,
    role_count: u64,
    name: u64,
    embedded_formations: [u64; 10],
    dynamic_formations: [u64; 10],
    slot_trees: [u64; 3],
    instruction_groups: [u64; 22],
    default_slot_global: u64,
    default_version_constant: u64,
    slot_version: u64,
    default_numeric_table: u64,
    default_cow_string_global: u64,
    normal_default_formations_global: u64,
}
const LAYOUT: Layout = Layout {
    // 4a8bf18/288d38: eighteen4-byte vectors, plus1c8/1e0.
    base_vectors: [
        0, 0x18, 0x30, 0x48, 0x60, 0x78, 0x90, 0xa8, 0xc0, 0xd8, 0xf0, 0x108, 0x120, 0x138, 0x150,
        0x168, 0x180, 0x198, 0x1c8, 0x1e0,
    ],
    pair_vector: 0x1b0,
    formation: 0x200,
    slots: 0x1000,
    role_count: 0x10e0,
    name: 0x1088,
    // 4a80b48 passes these exact embedded objects/pointer-vector headers.
    embedded_formations: [
        0, 0x148, 0x298, 0x3e0, 0x530, 0x678, 0x7c0, 0x910, 0xa60, 0xbb0,
    ],
    dynamic_formations: [
        0xd00, 0xd18, 0xd30, 0xd48, 0xd60, 0xd78, 0xd90, 0xda8, 0xdc0, 0xdd8,
    ],
    // 4adf9ac and4a7e224: std::tree headers, not pointer vectors.
    slot_trees: [0x108, 0x760, 0x778],
    instruction_groups: [
        0x120, 0x168, 0x1b0, 0x1f8, 0x240, 0x288, 0x2d0, 0x318, 0x360, 0x3a8, 0x3f0, 0x440, 0x488,
        0x4d0, 0x518, 0x560, 0x5a8, 0x5f0, 0x638, 0x680, 0x6c8, 0x710,
    ],
    default_slot_global: 0x56d6760,
    default_version_constant: 0x52dfec8,
    slot_version: 0x7b0,
    default_numeric_table: 0x54010e8,
    default_cow_string_global: 0x56d5f70,
    normal_default_formations_global: 0x573c1c8,
};

fn default_slot_admitted(address: u64, actual_version: u32, ctor_version: u32) -> bool {
    address != 0
        && address.is_multiple_of(8)
        && actual_version == SLOT_CODEC_VERSION
        && ctor_version == SLOT_CODEC_VERSION
}

fn span(
    begin: u64,
    end: u64,
    capacity: u64,
    width: usize,
    maximum: usize,
) -> Result<usize, String> {
    let used = end
        .checked_sub(begin)
        .ok_or("Tactic collection is reversed")?;
    let allocated = capacity
        .checked_sub(begin)
        .ok_or("Tactic collection capacity is reversed")?;
    let alignment = if width.is_multiple_of(8) {
        8
    } else if width.is_multiple_of(4) {
        4
    } else if width.is_multiple_of(2) {
        2
    } else {
        1
    };
    if width == 0
        || used > allocated
        || !used.is_multiple_of(width as u64)
        || !allocated.is_multiple_of(width as u64)
        || used / width as u64 > maximum as u64
        || allocated / width as u64 > (maximum as u64).saturating_mul(2)
        || (allocated != 0 && begin == 0)
        || (begin != 0 && !begin.is_multiple_of(alignment))
    {
        return Err("Tactic collection has an invalid bounded extent".into());
    }
    Ok((used / width as u64) as usize)
}

#[derive(Clone, Default)]
struct Budget {
    elements: usize,
    copy_bytes: usize,
    records: usize,
    nodes: usize,
    objects: BTreeSet<u64>,
    mutable_ranges: Vec<(u64, u64)>,
    string_limit: u64,
    encoded_bytes: usize,
    count_encoding: bool,
    empty_routine_ordering: bool,
    header_slabs: Vec<HeaderSlab>,
}
#[derive(Clone)]
struct HeaderSlab {
    address: u64,
    bytes: Vec<u8>,
    used: BTreeSet<usize>,
}
impl Budget {
    /// One bounded native read for adjacent inline headers. This exists ONLY
    /// during this single shape walk. Every used header is compared against a
    /// fresh complete slab BEFORE the walk returns; no mutable bytes survive
    /// in an EncoderShape or cross a native constructor/patch/callback.
    fn slab(&mut self, memory: &mut NativeAccess, address: u64, size: usize) -> Result<(), String> {
        let end = add(address, size as u64)?;
        if size == 0
            || size > 4096
            || self.header_slabs.len() >= 256
            || self
                .header_slabs
                .iter()
                .any(|s| address < s.address + s.bytes.len() as u64 && s.address < end)
        {
            return Err("Invalid overlapping or excessive one-walk tactic header slab".into());
        }
        self.header_slabs.push(HeaderSlab {
            address,
            bytes: memory.bytes(address, size)?,
            used: BTreeSet::new(),
        });
        Ok(())
    }
    fn header(
        &mut self,
        memory: &mut NativeAccess,
        address: u64,
    ) -> Result<(Vec<u8>, bool), String> {
        let end = add(address, 24)?;
        if let Some(slab) = self
            .header_slabs
            .iter_mut()
            .find(|s| s.address <= address && end <= s.address + s.bytes.len() as u64)
        {
            let offset = (address - slab.address) as usize;
            slab.used.insert(offset);
            return Ok((slab.bytes[offset..offset + 24].to_vec(), true));
        }
        Ok((memory.bytes(address, 24)?, false))
    }
    fn finish_headers(&mut self, memory: &mut NativeAccess) -> Result<(), String> {
        for slab in &self.header_slabs {
            let actual = memory.bytes(slab.address, slab.bytes.len())?;
            if slab
                .used
                .iter()
                .any(|offset| actual[*offset..*offset + 24] != slab.bytes[*offset..*offset + 24])
            {
                return Err(
                    "An actual tactic owner header changed during its complete shape walk".into(),
                );
            }
        }
        self.header_slabs.clear();
        Ok(())
    }
    fn emit(&mut self, size: usize) -> Result<(), String> {
        if !self.count_encoding {
            return Ok(()); // Constructor-only graphs are not one encoded root.
        }
        self.encoded_bytes = self
            .encoded_bytes
            .checked_add(size)
            .filter(|bytes| *bytes <= MAX_ENCODED_BYTES)
            .ok_or("The complete snapshot exceeds its fixed native encoder sink")?;
        Ok(())
    }
    fn mutable(&mut self, address: u64, size: usize) -> Result<(), String> {
        if size == 0 {
            return Ok(());
        }
        let end = address
            .checked_add(size as u64)
            .ok_or("Tactic mutable allocation extent overflow")?;
        if address == 0
            || self.mutable_ranges.len() >= MAX_ELEMENTS
            || self
                .mutable_ranges
                .iter()
                .any(|(begin, limit)| address < *limit && *begin < end)
        {
            return Err("Tactic mutable ownership allocations alias or exceed their bound".into());
        }
        self.mutable_ranges.push((address, end));
        Ok(())
    }
    fn merge(&mut self, other: &Self) -> Result<(), String> {
        self.charge(other.elements, other.copy_bytes)?;
        self.records = self
            .records
            .checked_add(other.records)
            .filter(|v| *v <= MAX_RECORDS)
            .ok_or("Combined normal tactic record budget exceeded")?;
        self.nodes = self
            .nodes
            .checked_add(other.nodes)
            .filter(|v| *v <= MAX_NODES)
            .ok_or("Combined normal tactic tree budget exceeded")?;
        for &object in &other.objects {
            if !self.objects.insert(object) {
                return Err("Normal tactic graphs alias an owned object".into());
            }
        }
        for &(begin, end) in &other.mutable_ranges {
            self.mutable(begin, (end - begin) as usize)?;
        }
        Ok(())
    }
    fn charge(&mut self, elements: usize, bytes: usize) -> Result<(), String> {
        self.elements = self
            .elements
            .checked_add(elements)
            .filter(|value| *value <= MAX_ELEMENTS)
            .ok_or("Tactic collection element budget exceeded")?;
        self.copy_bytes = self
            .copy_bytes
            .checked_add(bytes)
            .filter(|value| *value <= MAX_COPY_BYTES)
            .ok_or("Tactic logical allocation budget exceeded")?;
        Ok(())
    }
    fn unique(&mut self, address: u64, bytes: usize) -> Result<(), String> {
        if address == 0 || !address.is_multiple_of(8) || !self.objects.insert(address) {
            return Err("Tactic owned collections contain an invalid or aliased object".into());
        }
        self.charge(1, bytes)
    }
}

fn vector(
    memory: &mut NativeAccess,
    budget: &mut Budget,
    header: u64,
    width: usize,
    maximum: usize,
) -> Result<(u64, usize), String> {
    let (before, batched) = budget.header(memory, header)?;
    let word = |offset: usize| {
        u64::from_le_bytes(
            before[offset..offset + 8]
                .try_into()
                .expect("Fixed24-byte native header"),
        )
    };
    let begin = word(0);
    let end = word(8);
    let capacity = word(16);
    let count = span(begin, end, capacity, width, maximum)?;
    budget.mutable(
        begin,
        capacity
            .checked_sub(begin)
            .ok_or("Reversed tactic allocation")? as usize,
    )?;
    let size = count
        .checked_mul(width)
        .ok_or("Tactic collection extent overflow")?;
    // An empty destination's ordinary native vector copy can grow geometrically.
    // Charge twice the logical bytes, never trust/copy a source capacity.
    budget.charge(
        count,
        size.checked_mul(2).ok_or("Tactic copy budget overflow")?,
    )?;
    if size != 0 {
        memory.readable(begin, size)?;
    }
    if !batched && memory.bytes(header, 24)? != before {
        return Err("Tactic collection header changed during preflight".into());
    }
    Ok((begin, count))
}

fn string_at(memory: &mut NativeAccess, address: u64, limit: u64) -> Result<usize, String> {
    let pointer = memory.u64(address)?;
    let length = native_string(memory, pointer)?.map_or(0, |value| value.len());
    if length as u64 >= limit {
        return Err(
            "A real tactic string cannot be encoded under the current serializer limit".into(),
        );
    }
    if pointer != 0 {
        let count = pointer
            .checked_sub(4)
            .ok_or("Invalid native tactic string owner")?;
        if !count.is_multiple_of(4) {
            return Err("The actual native COW reference counter is unaligned".into());
        }
        memory.writable(count, 4)?;
        let references = memory.u32(count)?;
        // Conservative headroom for all COW retains in the bounded complete
        // model and its private copies, including repeated shared empty names.
        if references == 0 || references > i32::MAX as u32 - 65536 {
            return Err("Native tactic string has no bounded ordinary COW owner".into());
        }
        super::allocator::cow_extent(memory, pointer, length)?;
    }
    Ok(length)
}

fn instruction(memory: &mut NativeAccess, budget: &mut Budget, value: u64) -> Result<(), String> {
    memory.readable(value, 0x48)?;
    budget.slab(memory, add(value, 8)?, 0x38)?;
    let (_, first) = vector(memory, budget, add(value, 8)?, 24, MAX_VECTOR)?;
    let (_, second) = vector(memory, budget, add(value, 0x28)?, 16, MAX_VECTOR)?;
    budget.emit(26 + 24 * first + 12 * second)?;
    Ok(())
}

struct Node {
    address: u64,
    key: u32,
}
fn tree_nodes(
    mut word: impl FnMut(u64, usize) -> Result<u64, String>,
    tree: u64,
    maximum: usize,
) -> Result<Vec<Node>, String> {
    let sentinel = add(tree, 8)?;
    let first = word(tree, 8)?;
    let root = word(sentinel, 8)?;
    let count = word(add(tree, 0x10)?, 8)?;
    if count > maximum as u64 || ((count == 0) != (root == 0)) || (count == 0 && first != sentinel)
    {
        return Err("Tactic tree count/root/sentinel is invalid".into());
    }
    let mut pending = Vec::new();
    if root != 0 {
        pending.push((root, sentinel, None, None));
    }
    let mut seen = BTreeSet::new();
    let mut result = Vec::with_capacity(count as usize);
    while let Some((node, parent, lower, upper)) = pending.pop() {
        if node == 0
            || !node.is_multiple_of(8)
            || seen.len() >= maximum
            || seen.len() >= count as usize
            || !seen.insert(node)
            || word(add(node, 0x10)?, 8)? != parent
        {
            return Err("Tactic tree is cyclic, aliased or has a different parent".into());
        }
        let key =
            u32::try_from(word(add(node, 0x20)?, 4)?).map_err(|_| "Invalid tactic tree key")?;
        if lower.is_some_and(|bound| key <= bound) || upper.is_some_and(|bound| key >= bound) {
            return Err("Tactic tree ordering is invalid".into());
        }
        let left = word(node, 8)?;
        let right = word(add(node, 8)?, 8)?;
        if left != 0 {
            pending.push((left, node, lower, Some(key)));
        }
        if right != 0 {
            pending.push((right, node, Some(key), upper));
        }
        result.push(Node { address: node, key });
    }
    result.sort_by_key(|node| node.key);
    if result.len() != count as usize || result.first().is_some_and(|node| node.address != first) {
        return Err("Tactic tree begin/size does not match its bounded ownership graph".into());
    }
    Ok(result)
}
fn tree(
    memory: &mut NativeAccess,
    budget: &mut Budget,
    value: u64,
    instructions: bool,
) -> Result<(), String> {
    let remaining = MAX_NODES
        .checked_sub(budget.nodes)
        .ok_or("Tactic tree budget exceeded")?;
    let nodes = tree_nodes(
        |address, width| match width {
            8 => memory.u64(address),
            4 => memory.u32(address).map(u64::from),
            _ => Err("Unsupported tactic tree word".into()),
        },
        value,
        remaining,
    )?;
    budget.nodes += nodes.len();
    budget.emit(4)?;
    for node in nodes {
        budget.emit(8)?;
        budget.mutable(node.address, 0x40)?;
        budget.unique(node.address, 0x40)?;
        let width = if instructions { 0x48 } else { 8 };
        let (begin, count) = vector(memory, budget, add(node.address, 0x28)?, width, MAX_VECTOR)?;
        if instructions {
            for index in 0..count {
                instruction(memory, budget, add(begin, (index * width) as u64)?)?;
            }
        } else {
            budget.emit(6 * count)?;
        }
    }
    Ok(())
}

fn formation(
    memory: &mut NativeAccess,
    budget: &mut Budget,
    value: u64,
    size: usize,
) -> Result<(), String> {
    budget.records = budget
        .records
        .checked_add(1)
        .filter(|count| *count <= MAX_RECORDS)
        .ok_or("Tactic formation record budget exceeded")?;
    budget.unique(value, size)?;
    memory.readable(value, size)?;
    budget.slab(memory, add(value, 0x20)?, 0x128)?;
    let length = string_at(memory, add(value, 8)?, budget.string_limit)?;
    budget.emit(28 + length)?;
    // All ten fixed format encoders use eight inline byte-vector controls,
    // one byte vector and one three-byte value vector. No nested pointers in
    // the latter values are traversed by the native encoder or value copier.
    for index in 0..8 {
        let (_, count) = vector(
            memory,
            budget,
            add(value, 0x20 + index * 0x20)?,
            1,
            MAX_VECTOR,
        )?;
        budget.emit(count)?;
    }
    let (_, bytes) = vector(memory, budget, add(value, 0x118)?, 1, MAX_VECTOR)?;
    // Current format60's reader invokes the actual formation vB8 when this
    // list is empty, replacing it with defaults. Such a source cannot certify
    // a lossless whole-model inverse merely because its encoder succeeded.
    if budget.count_encoding && bytes == 0 {
        budget.empty_routine_ordering = true;
    }
    let (_, triples) = vector(memory, budget, add(value, 0x130)?, 3, MAX_VECTOR)?;
    budget.emit(bytes + 3 * triples)?;
    Ok(())
}

fn slot(memory: &mut NativeAccess, budget: &mut Budget, value: u64) -> Result<(), String> {
    budget.mutable(value, SLOT_SIZE)?;
    budget.unique(value, SLOT_SIZE)?;
    memory.readable(value, SLOT_SIZE)?;
    //485716c installs all four real version scalars; assignment preserves
    // them while the ordinary encoder emits fixed current markers. Reject
    // another actual version before any foreign traversal/copy, rather than
    // silently normalize a legacy source into an apparently equal image.
    for offset in [0xf0, 0x438, 0x758, 0x7b0] {
        if memory.u32(add(value, offset)?)? != SLOT_CODEC_VERSION {
            return Err(
                "An actual tactic component version differs from its current native codec".into(),
            );
        }
    }
    budget.emit(211)?;
    for offset in [0xf8, 0x790, 0x798, 0x7a0, 0x7a8] {
        let length = string_at(memory, add(value, offset)?, budget.string_limit)?;
        budget.emit(4 + length + if offset == 0xf8 { 23 } else { 0 })?;
    }
    for offset in LAYOUT.instruction_groups {
        instruction(memory, budget, add(value, offset)?)?;
    }
    for (index, offset) in LAYOUT.slot_trees.iter().copied().enumerate() {
        tree(memory, budget, add(value, offset)?, index != 0)?;
    }
    Ok(())
}

fn formations(
    memory: &mut NativeAccess,
    budget: &mut Budget,
    structures: u64,
) -> Result<(), String> {
    memory.readable(structures, 0xdf8)?;
    budget.slab(memory, add(structures, 0xd00)?, 10 * 24)?;
    budget.emit(6)?;
    const SURCHARGE: [usize; 10] = [0, 2, 0, 1, 0, 0, 1, 2, 1, 1];
    for (index, offset) in LAYOUT.embedded_formations.into_iter().enumerate() {
        let size = if [0, 0x298, 0x530, 0x678].contains(&offset) {
            0x148
        } else {
            0x150
        };
        formation(memory, budget, add(structures, offset)?, size)?;
        budget.emit(SURCHARGE[index])?;
    }
    for (group, offset) in LAYOUT.dynamic_formations.into_iter().enumerate() {
        let (begin, count) = vector(memory, budget, add(structures, offset)?, 8, MAX_VECTOR)?;
        budget.emit(4)?;
        for index in 0..count {
            let value = memory.u64(add(begin, index as u64 * 8)?)?;
            // Normal native pointer-vector encoders skip null entries;
            // reject them to avoid hiding a copied logical difference.
            let size = if [0xd00, 0xd30, 0xd60, 0xd78].contains(&offset) {
                0x148
            } else {
                0x150
            };
            budget.mutable(value, size)?;
            formation(memory, budget, value, size)?;
            budget.emit(SURCHARGE[group])?;
        }
    }
    Ok(())
}

/// Constructor input observation only. No native constructor/clone runs here.
///Our fixed485d52c(...,0) forwards0 to4802e30, whose48034b4 branch skips
///the default-formation graph/build. Its ordinary wrapper still invokes
///4849e04→4849f4c→cdc08(true), which copies the initialized DEFAULT slot
///before actual assignment. Other default-slot builders remain unadmitted.
pub(super) struct CloneInputs {
    source: EncoderShape,
    default_slot: u64,
    default_version: u32,
    copy_bound: usize,
    budget: Budget,
    _local: PhantomData<Rc<()>>,
}
impl CloneInputs {
    pub(super) fn original(&self) -> &EncoderShape {
        &self.source
    }
    pub(super) fn recheck(&self, scope: &mut EngineScope) -> Result<(), String> {
        self.source.check_frame(scope)?;
        scope.check_idle()?;
        let base = scope.base();
        let memory = scope.memory();
        if memory.u64(add(base, LAYOUT.default_slot_global)?)? != self.default_slot
            || memory.u32(add(base, LAYOUT.default_version_constant)?)? != self.default_version
            || memory.u32(add(self.default_slot, LAYOUT.slot_version)?)? != self.default_version
            || self.copy_bound > MAX_COPY_BYTES
        {
            return Err("Native default/source clone admission changed".into());
        }
        Ok(())
    }
    pub(super) fn source(scope: &mut EngineScope, source: &SourceSample) -> Result<Self, String> {
        let source = EncoderShape::source(scope, source)?;
        Self::with_original(scope, source)
    }
    fn with_original(scope: &mut EngineScope, source: EncoderShape) -> Result<Self, String> {
        source.check_frame(scope)?;
        let base = scope.base();
        let memory = scope.memory();
        //486ab28 scans pairs until their SECOND word is zero. Pin all98
        // pairs and that exact sentinel before allowing constructor work.
        let default_table = memory.bytes(add(base, LAYOUT.default_numeric_table)?, 784)?;
        if format!("{:x}", Sha256::digest(&default_table))
            != "a2ca6387d6812e4d3ae5ce8bf59feaf5cda3feaffc4d05ef238fe3c0de414c75"
            || default_table[780..784] != [0, 0, 0, 0]
        {
            return Err("The bounded native default instruction table/sentinel changed".into());
        }
        let mut budget = source.budget.clone();
        budget.count_encoding = false;
        budget.encoded_bytes = 0;
        // The ordinary wrapper ctor creates exactly one default slot before
        // assignment.4851c14 tail-copies the default only when its version
        // matches the version that cdc08 just wrote from52dfec8. Refuse its
        // unrelated fallback initializers rather than invoking them blindly.
        let default_slot = memory.u64(add(base, LAYOUT.default_slot_global)?)?;
        let default_version = memory.u32(add(base, LAYOUT.default_version_constant)?)?;
        if default_slot == 0 || !default_slot.is_multiple_of(8) {
            return Err("Native default slot/version is not initialized; its fallback constructor is unavailable".into());
        }
        if !default_slot_admitted(
            default_slot,
            memory.u32(add(default_slot, LAYOUT.slot_version)?)?,
            default_version,
        ) {
            return Err(
                "Native default slot codec version differs from its pinned constructor branch"
                    .into(),
            );
        }
        slot(memory, &mut budget, default_slot)?;
        // The wrapper's single-element vector can allocate one pointer.
        budget.charge(1, 16)?;
        string_at(
            memory,
            add(base, LAYOUT.default_cow_string_global)?,
            budget.string_limit,
        )?;
        if memory.u64(add(base, LAYOUT.default_slot_global)?)? != default_slot
            || memory.u32(add(base, LAYOUT.default_version_constant)?)? != default_version
            || memory.u32(add(default_slot, LAYOUT.slot_version)?)? != default_version
        {
            return Err("Native default slot owner changed during clone preflight".into());
        }
        budget.finish_headers(memory)?;
        scope.check_idle()?;
        Ok(Self {
            source,
            default_slot,
            default_version,
            copy_bound: budget.copy_bytes,
            budget,
            _local: PhantomData,
        })
    }
}

/// The real game's persistence path uses485d52c(...,1), whereas our detached
/// comparison deliberately uses(...,0). Only the former can first COPY the
/// initialized default set-piece container. This separate callback-local
/// observation admits that extra input graph before any normal event; it does
/// not execute a constructor or grant dispatch authority.
pub(super) struct NormalConstructorInputs {
    clone_inputs: CloneInputs,
    session: EncoderShape,
    formations: u64,
    copy_bound: usize,
    _local: PhantomData<Rc<()>>,
}
impl NormalConstructorInputs {
    pub(super) fn original(&self) -> &EncoderShape {
        self.clone_inputs.original()
    }
    pub(super) fn session(&self) -> &EncoderShape {
        &self.session
    }
    pub(super) fn source(scope: &mut EngineScope, source: &SourceSample) -> Result<Self, String> {
        let clone_inputs = CloneInputs::source(scope, source)?;
        let session = EncoderShape::session(scope, source)?;
        Self::with_shapes(scope, clone_inputs, session)
    }
    pub(super) fn from_observed_sources(
        scope: &mut EngineScope,
        source: &SourceSample,
        observations: &super::canonical::SourceObservations,
    ) -> Result<Self, String> {
        observations.check(scope, source)?;
        let [original, session] = observations.shapes();
        let clone_inputs = CloneInputs::with_original(scope, original.clone())?;
        Self::with_shapes(scope, clone_inputs, session.clone())
    }
    fn with_shapes(
        scope: &mut EngineScope,
        clone_inputs: CloneInputs,
        session: EncoderShape,
    ) -> Result<Self, String> {
        session.check_frame(scope)?;
        let base = scope.base();
        let memory = scope.memory();
        let value = memory.u64(add(base, LAYOUT.normal_default_formations_global)?)?;
        if value == 0 || !value.is_multiple_of(8) {
            return Err("Normal Tempo requires initialized default set-piece values; fallback builders are not admitted".into());
        }
        let mut budget = clone_inputs.budget.clone();
        budget.merge(&session.budget)?;
        // This is a separate initialized global container, not the embedded
        //source/session formations that lie inside their snapshot extents.
        budget.mutable(value, 0xdf8)?;
        formations(memory, &mut budget, value)?;
        budget.finish_headers(memory)?;
        if memory.u64(add(base, LAYOUT.normal_default_formations_global)?)? != value {
            return Err("Normal tactic default set-piece owner changed during preflight".into());
        }
        let result = Self {
            clone_inputs,
            session,
            formations: value,
            copy_bound: budget.copy_bytes,
            _local: PhantomData,
        };
        result.recheck(scope)?;
        Ok(result)
    }
    pub(super) fn recheck(&self, scope: &mut EngineScope) -> Result<(), String> {
        self.clone_inputs.recheck(scope)?;
        self.session.check_frame(scope)?;
        self.session.require_writable(scope)?;
        let address = add(scope.base(), LAYOUT.normal_default_formations_global)?;
        if scope.memory().u64(address)? != self.formations || self.copy_bound > MAX_COPY_BYTES {
            return Err("Normal tactic constructor input admission changed".into());
        }
        Ok(())
    }
}

/// Callback-local opaque shape. Its addresses never become serialized proof.
/// This covers encoder traversal only; normal COPY traversal must also be
/// independently admitted before a detached native clone can be allocated.
#[derive(Clone)]
pub(super) struct EncoderShape {
    frame: FrameIdentity,
    address: u64,
    slots: Vec<u64>,
    budget: Budget,
    _local: PhantomData<Rc<()>>,
}
pub(super) struct SlotShape {
    frame: FrameIdentity,
    address: u64,
    budget: Budget,
    _local: PhantomData<Rc<()>>,
}
impl SlotShape {
    pub(super) fn read(scope: &mut EngineScope, address: u64) -> Result<Self, String> {
        scope.check_idle()?;
        let frame = scope.frame_identity();
        let base = scope.base();
        let memory = scope.memory();
        let mut budget = Budget {
            string_limit: memory.u64(add(base, 0x56c1628)?)?,
            count_encoding: true,
            ..Budget::default()
        };
        slot(memory, &mut budget, address)?;
        budget.finish_headers(memory)?;
        Ok(Self {
            frame,
            address,
            budget,
            _local: PhantomData,
        })
    }
    pub(super) fn check_frame(&self, scope: &EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("The complete tactic slot belongs to another callback".into());
        }
        Ok(())
    }
    pub(super) fn encoded_length(&self) -> usize {
        self.budget.encoded_bytes
    }
    pub(super) fn address(&self) -> u64 {
        self.address
    }
    pub(super) fn owning_ranges(&self) -> &[(u64, u64)] {
        &self.budget.mutable_ranges
    }
}
impl EncoderShape {
    pub(super) fn slot_encoded_length(
        scope: &mut EngineScope,
        address: u64,
    ) -> Result<usize, String> {
        Ok(SlotShape::read(scope, address)?.encoded_length())
    }
    pub(super) fn owning_ranges(&self) -> &[(u64, u64)] {
        &self.budget.mutable_ranges
    }
    pub(super) fn excludes(&self, range: (u64, u64)) -> Result<(), String> {
        if self
            .budget
            .mutable_ranges
            .iter()
            .any(|(begin, end)| range.0 < *end && *begin < range.1)
        {
            return Err("Named tactic storage aliases another mutable snapshot owner".into());
        }
        Ok(())
    }
    pub(super) fn independent_of(&self, other: &Self) -> Result<(), String> {
        if self.frame != other.frame
            || self.budget.mutable_ranges.iter().any(|(start, end)| {
                other
                    .budget
                    .mutable_ranges
                    .iter()
                    .any(|(other_start, other_end)| start < other_end && other_start < end)
            })
        {
            return Err(
                "Normal tactic source/destination mutable graphs are not independent".into(),
            );
        }
        Ok(())
    }
    pub(super) fn require_writable(&self, scope: &mut EngineScope) -> Result<(), String> {
        self.check_frame(scope)?;
        for &(begin, end) in &self.budget.mutable_ranges {
            scope.memory().writable(begin, (end - begin) as usize)?;
        }
        Ok(())
    }
    /// # Safety
    /// address must point to a fully constructed, privately owned native
    /// snapshot in THIS scope. Only the closed OwnedSnapshot owner calls this.
    pub(super) unsafe fn detached(scope: &mut EngineScope, address: u64) -> Result<Self, String> {
        Self::read(scope, address)
    }
    pub(super) fn check_frame(&self, scope: &EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("Native tactic shape belongs to another callback lifetime".into());
        }
        Ok(())
    }
    pub(super) fn address(&self) -> u64 {
        self.address
    }
    pub(super) fn slots(&self) -> &[u64] {
        &self.slots
    }
    pub(super) fn logical_copy_bound(&self) -> usize {
        self.budget.copy_bytes
    }
    pub(super) fn encoded_length(&self) -> usize {
        self.budget.encoded_bytes
    }
    pub(super) fn lossless_orderings(&self) -> bool {
        !self.budget.empty_routine_ordering
    }
    pub(super) fn source(scope: &mut EngineScope, source: &SourceSample) -> Result<Self, String> {
        let address = source.snapshot_address(scope)?;
        Self::read(scope, address)
    }
    pub(super) fn session(scope: &mut EngineScope, source: &SourceSample) -> Result<Self, String> {
        let address = source.session_snapshot_address(scope)?;
        Self::read(scope, address)
    }
    pub(super) fn projection(
        scope: &mut EngineScope,
        projection: &VerifiedTacticProjection,
    ) -> Result<Self, String> {
        Self::projection_base(scope, projection, false)
    }
    pub(super) fn projection_base(
        scope: &mut EngineScope,
        projection: &VerifiedTacticProjection,
        secondary: bool,
    ) -> Result<Self, String> {
        if projection.frame != scope.frame_identity() {
            return Err("Native tactic projection belongs to another callback lifetime".into());
        }
        Self::read(
            scope,
            add(projection.model, if secondary { 0x20f8 } else { 8 })?,
        )
    }
    fn read(scope: &mut EngineScope, address: u64) -> Result<Self, String> {
        scope.check_idle()?;
        let frame = scope.frame_identity();
        let base = scope.base();
        let memory = scope.memory();
        let mut budget = Budget {
            string_limit: memory.u64(add(base, 0x56c1628)?)?,
            count_encoding: true,
            ..Budget::default()
        };
        budget.emit(792)?;
        budget.slab(memory, address, 21 * 24)?;
        budget.mutable(address, SNAPSHOT_SIZE)?;
        budget.unique(address, SNAPSHOT_SIZE)?;
        memory.readable(address, SNAPSHOT_SIZE)?;
        for offset in LAYOUT.base_vectors {
            let (_, count) = vector(memory, &mut budget, add(address, offset)?, 4, MAX_VECTOR)?;
            budget.emit(5 * count)?;
        }
        let (_, pairs) = vector(
            memory,
            &mut budget,
            add(address, LAYOUT.pair_vector)?,
            2,
            MAX_VECTOR,
        )?;
        budget.emit(2 * pairs)?;
        let structures = add(address, LAYOUT.formation)?;
        formations(memory, &mut budget, structures)?;
        let (begin, count) = vector(memory, &mut budget, add(address, LAYOUT.slots)?, 8, 3)?;
        if count == 0 {
            return Err("Tactic snapshot has no actual slot".into());
        }
        let mut slots = Vec::with_capacity(count);
        for index in 0..count {
            let value = memory.u64(add(begin, index as u64 * 8)?)?;
            slot(memory, &mut budget, value)?;
            slots.push(value);
        }
        let role_count = memory.u8(add(address, LAYOUT.role_count)?)?;
        if role_count > 25 {
            return Err("Tactic inline role count exceeds its copied0x11c value extent".into());
        }
        budget.emit(26 * usize::from(role_count))?;
        let name = string_at(memory, add(address, LAYOUT.name)?, budget.string_limit)?;
        budget.emit(name)?;
        budget.finish_headers(memory)?;
        scope.check_idle()?;
        Ok(Self {
            frame,
            address,
            slots,
            budget,
            _local: PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[test]
    fn constructor_default_slot_rejects_shifted_version_before_foreign_allocation() {
        let mut slot = vec![0u8; SLOT_SIZE];
        slot[0x7b0..0x7b4].copy_from_slice(&[0, 0, 0, 0x1b]);
        let version =
            |offset: usize| u32::from_le_bytes(slot[offset..offset + 4].try_into().unwrap());
        assert!(default_slot_admitted(0x1000, version(0x7b0), 0x1b00_0000));
        assert!(!default_slot_admitted(0x1000, version(0x7b4), 0x1b00_0000));
        assert!(!default_slot_admitted(0x1000, version(0x7b0), 0x1a00_0000));
        assert!(!default_slot_admitted(0, version(0x7b0), 0x1b00_0000));
        assert!(!default_slot_admitted(0x1004, version(0x7b0), 0x1b00_0000));
    }
    #[test]
    fn collection_bounds_reject_wrap_truncation_and_oversized_foreign_traversal() {
        assert_eq!(span(0x1000, 0x100c, 0x1018, 3, 4).unwrap(), 4);
        assert!(span(0x1000, 0x100c, 0x1009, 3, 4).is_err());
        assert!(span(0x1000, 0x100d, 0x1018, 3, 4).is_err());
        assert!(span(0x1000, 0x1018, 0x1018, 3, 4).is_err());
        assert!(span(u64::MAX - 3, 1, 1, 4, 4).is_err());
        assert!(span(0x1004, 0x100c, 0x1014, 8, 4).is_err());
        let mut budget = Budget::default();
        assert!(budget.unique(0x1000, 8).is_ok());
        assert!(budget.unique(0x1000, 8).is_err());
        assert!(budget.charge(MAX_ELEMENTS, 0).is_err());
        assert!(span(0x1000, 0x1000, 0x1000 + 8 * 9, 8, 4).is_err());
    }
    #[test]
    fn source_destination_aliases_are_rejected_including_empty_reserved_buffers() {
        let mut source = Budget::default();
        source.mutable(0x1000, 0x40).unwrap();
        source.mutable(0x1040, 0x10).unwrap();
        assert!(source.mutable(0x1038, 0x10).is_err());
        let mut destination = Budget::default();
        destination.mutable(0x1048, 8).unwrap();
        assert!(source.merge(&destination).is_err());
        let mut separate = Budget::default();
        separate.mutable(0x2000, 8).unwrap();
        assert!(source.merge(&separate).is_ok());
    }
    #[test]
    fn preflight_rejects_cyclic_incorrect_parent_and_leftmost_tree_before_foreign_call() {
        let data = BTreeMap::from([
            ((0x1000, 8), 0x2000),
            ((0x1008, 8), 0x2000),
            ((0x1010, 8), 1),
            ((0x2000, 8), 0),
            ((0x2008, 8), 0),
            ((0x2010, 8), 0x1008),
            ((0x2020, 4), 7),
        ]);
        let read = |data: &BTreeMap<(u64, usize), u64>| {
            tree_nodes(
                |address, width| {
                    data.get(&(address, width))
                        .copied()
                        .ok_or("Missing bounded tree fixture word".into())
                },
                0x1000,
                4,
            )
        };
        assert_eq!(read(&data).unwrap().len(), 1);
        let mut invalid = data.clone();
        invalid.insert((0x2000, 8), 0x2000);
        assert!(read(&invalid).is_err());
        let mut invalid = data.clone();
        invalid.insert((0x2010, 8), 0x1000);
        assert!(read(&invalid).is_err());
        let mut invalid = data;
        invalid.insert((0x1000, 8), 0x3000);
        assert!(read(&invalid).is_err());
    }
}
