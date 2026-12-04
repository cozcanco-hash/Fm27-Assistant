//! Exact normal model encoder input/length preflight. No target getter,
//! stream, encoder or native allocation is used here. The admitted natural
//! reference mode is deliberately narrower than the general game codec.
//! Source: fm27-normal-model-serializer-20261108/SOURCE-CONTRACT.md.
use super::{
    add,
    census::{integer, word, Ledger},
    owner::ObservedRouting,
    pointer,
    snapshot_shape::EncoderShape,
    source::SourceSample,
    EngineScope, NativeAccess, VerifiedTacticProjection,
};
use crate::engine_queue::FrameIdentity;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    marker::PhantomData,
    rc::Rc,
};

const MAX_ITEMS: usize = 128; // Product rejection bound, never a universal FM limit.
const MAX_MODEL_BYTES: usize = 32 * 1024;
const PERSON_TABLE: u64 = 0x56d2d80;
const TEAM_TABLE: u64 = 0x56d2db0;
const MAX_MODEL_REFERENCES: usize = 1024;

/// Actual current DB identities supplement the encoder, which writes indices.
/// They carry no native address or replay authority. A same-index/new-UID row
/// must not satisfy a historical whole-model guard after DB slot reuse.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ReferenceValue {
    kind: u8,
    index: u32,
    uid: u32,
}
impl ReferenceValue {
    pub(super) fn guard_bytes(&self) -> [u8; 9] {
        let mut bytes = [0; 9];
        bytes[0] = self.kind;
        bytes[1..5].copy_from_slice(&self.index.to_le_bytes());
        bytes[5..9].copy_from_slice(&self.uid.to_le_bytes());
        bytes
    }
}

/// Globals remain fresh. Only the concrete admitted encoder's no-remapping,
/// no-Actor-mutation mode is valid for a mutation-free model read phase.
pub(super) fn readonly_mode(scope: &mut EngineScope) -> Result<(), String> {
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    if memory.u64(add(base, 0x56d2c58)?)? != 0
        || memory.u8(add(base, 0x56b1dc0)?)? == 1
        || memory.u8(add(base, 0x56d34e0)?)? != 0
        || memory.u64(add(base, 0x56c1628)?)? <= 256
    {
        return Err(
            "The actual native model encoder no longer has its admitted read-only mode".into(),
        );
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const JSON: &str = include_str!("tactic_model_encoder_profile.json");
    if JSON.len() > 24 * 1024 {
        return Err("The fixed model encoder profile exceeds its bound".into());
    }
    let rows: Vec<Code> = serde_json::from_str(JSON)
        .map_err(|_| "Invalid compiled complete model encoder profile")?;
    if rows.len() != 79 {
        return Err("Incomplete complete model encoder source admission".into());
    }
    let mut seen = BTreeSet::new();
    let mut bytes = 0usize;
    let base = scope.base();
    for row in rows {
        bytes = bytes
            .checked_add(row.size)
            .filter(|n| *n <= 32 * 1024)
            .ok_or("The model encoder code exceeds its source bound")?;
        if row.size == 0 || !seen.insert(row.relative) {
            return Err("Invalid duplicate or empty model encoder function".into());
        }
        scope
            .memory()
            .tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FixedData {
    literals: Vec<Literal>,
    relocated_words: Vec<(u64, u64)>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Literal {
    relative: u64,
    bytes: Vec<u8>,
}
fn fixed_data(walker: &mut Walker<'_>) -> Result<(), String> {
    const JSON: &str = include_str!("tactic_model_data_profile.json");
    if JSON.len() > 8192 {
        return Err("The model fixed-data source exceeds its compiled bound".into());
    }
    let data: FixedData =
        serde_json::from_str(JSON).map_err(|_| "Invalid compiled fixed model data")?;
    if data.literals.len() > 40 || data.literals.is_empty() || data.relocated_words.len() != 8 {
        return Err("Incomplete compiled model literal/table admission".into());
    }
    for literal in data.literals {
        if literal.bytes.is_empty()
            || literal.bytes.len() > 8
            || walker.memory.tactic_text_literal(
                walker.base,
                literal.relative,
                literal.bytes.len(),
            )? != literal.bytes
        {
            return Err("An actual model codec literal differs from the pinned version".into());
        }
    }
    for (relative, target) in data.relocated_words {
        let expected = if target == 0 {
            0
        } else {
            add(walker.base, target)?
        };
        walker
            .ledger
            .expect(walker.memory, add(walker.base, relative)?, expected)?;
    }
    Ok(())
}

fn sum(a: usize, b: usize) -> Result<usize, String> {
    a.checked_add(b)
        .filter(|size| *size <= MAX_MODEL_BYTES)
        .ok_or_else(|| "The complete normal model exceeds its bounded encoder envelope".into())
}

struct Walker<'memory> {
    memory: &'memory mut NativeAccess,
    ledger: Ledger,
    base: u64,
    string_limit: u64,
    copy_only_names: Vec<Vec<u8>>,
    copy_only_history_words: Vec<Vec<u8>>,
    references: BTreeMap<(u8, u32), u32>,
}
impl Walker<'_> {
    fn read(&mut self, address: u64, size: usize) -> Result<Vec<u8>, String> {
        self.ledger.read(self.memory, address, size)
    }
    fn word(&mut self, address: u64) -> Result<u64, String> {
        self.ledger.word(self.memory, address)
    }
    fn vector(&mut self, address: u64, width: usize, max: usize) -> Result<(u64, usize), String> {
        let alignment = if width.is_multiple_of(8) {
            8
        } else if width.is_multiple_of(4) {
            4
        } else {
            1
        };
        let actual = self
            .ledger
            .vector(self.memory, address, width, max, alignment)?;
        Ok(actual)
    }
    fn string(&mut self, field: u64) -> Result<usize, String> {
        let value = self.word(field)?;
        if value == 0 {
            if self.string_limit == 0 {
                return Err("The actual native string serializer limit is zero".into());
            }
            return Ok(4);
        }
        let counter = value.checked_sub(4).ok_or("Invalid COW owner")?;
        if !counter.is_multiple_of(4) {
            return Err("An actual model COW reference counter is unaligned".into());
        }
        self.memory.writable(counter, 4)?;
        // Native owning copies legitimately retain the same immutable COW
        // value. Freeze its length/data, not a reference counter that those
        // admitted copies change and later restore.
        let references = integer(&self.memory.bytes(counter, 4)?, 0);
        let length = integer(&self.read(value, 4)?, 0) as usize;
        if references == 0
            || references > i32::MAX as u32 - 65536
            || length > 256
            || length as u64 >= self.string_limit
        {
            return Err("A model string has unsupported actual ownership or encoded length".into());
        }
        if length != 0 {
            self.read(add(value, 4)?, length)?;
        }
        super::allocator::cow_extent(self.memory, value, length)?;
        Ok(4 + length)
    }
    fn reference(&mut self, value: u64, table_relative: u64) -> Result<usize, String> {
        if value == 0 {
            return Ok(4);
        }
        pointer(value)?;
        let identity = self.read(add(value, 8)?, 8)?;
        let index = integer(&identity, 0) as i32;
        let uid = integer(&identity, 4);
        if index < 0 || uid == 0 || uid > i32::MAX as u32 {
            return Err(
                "A nonnull model reference has no exact current registered database identity"
                    .into(),
            );
        }
        let table = pointer(self.word(add(self.base, table_relative)?)?)?;
        let (begin, count) =
            self.ledger
                .borrowed_vector(self.memory, add(table, 0x68)?, 8, 1_000_000, 8)?;
        if index as usize >= count || self.word(add(begin, index as u64 * 8)?)? != value {
            return Err("A model reference is not the same ordinary current database row".into());
        }
        let kind = match table_relative {
            PERSON_TABLE => 0,
            TEAM_TABLE => 1,
            _ => {
                return Err("An unqualified database kind entered the model reference proof".into())
            }
        };
        if self.references.len() >= MAX_MODEL_REFERENCES
            && !self.references.contains_key(&(kind, index as u32))
        {
            return Err("The native model reference identity set exceeds its finite bound".into());
        }
        if self
            .references
            .insert((kind, index as u32), uid)
            .is_some_and(|old| old != uid)
        {
            return Err("A native model database index changed UID within its read phase".into());
        }
        Ok(5)
    }
    fn person(&mut self, value: u64) -> Result<usize, String> {
        self.reference(value, PERSON_TABLE)
    }
    fn team(&mut self, value: u64) -> Result<usize, String> {
        self.reference(value, TEAM_TABLE)?;
        Ok(6) // Fixed mode0/mode3 source: flag, mode and four-byte index.
    }
    fn numeric(&mut self, value: u64) -> Result<usize, String> {
        self.read(value, 0x38)?;
        if integer(&self.read(add(value, 0x10)?, 4)?, 0) != 0x1b00_0000 {
            return Err(
                "An actual named numeric version differs from the admitted current format".into(),
            );
        }
        // 289590 owns/copies this SECOND actual COW, whereas4a8e878 emits
        // only+18. It is a logical value, never representation padding.
        let second = self.string_value(add(value, 0x28)?)?;
        self.copy_only_names.push(second);
        sum(23, self.string(add(value, 0x18)?)?)
    }
    fn string_value(&mut self, field: u64) -> Result<Vec<u8>, String> {
        let encoded_length = self.string(field)?;
        let value = self.word(field)?;
        if encoded_length == 4 {
            return Ok(Vec::new());
        }
        self.read(add(value, 4)?, encoded_length - 4)
    }
    fn instruction(&mut self, value: u64) -> Result<usize, String> {
        self.read(value, 0x48)?;
        let (first, n) = self.vector(add(value, 8)?, 24, MAX_ITEMS)?;
        if n != 0 {
            self.read(first, n * 24)?;
        }
        let (second, m) = self.vector(add(value, 0x28)?, 16, MAX_ITEMS)?;
        if m != 0 {
            self.read(second, m * 16)?;
        }
        sum(26 + 24 * n, 12 * m)
    }
    fn rows_11c0(&mut self, model: u64) -> Result<usize, String> {
        let (begin, count) = self.vector(add(model, 0x11c0)?, 56, MAX_ITEMS)?;
        let mut bytes = 5;
        for index in 0..count {
            bytes = sum(bytes, 6 + self.numeric(add(begin, index as u64 * 56)?)?)?;
        }
        Ok(bytes)
    }
    fn rows_11d8(&mut self, model: u64) -> Result<usize, String> {
        let (begin, count) = self.vector(add(model, 0x11d8)?, 152, MAX_ITEMS)?;
        let mut bytes = 5;
        for index in 0..count {
            let row = add(begin, index as u64 * 152)?;
            self.read(row, 152)?;
            bytes = sum(bytes, 2 + self.string(add(row, 0x90)?)?)?;
            bytes = sum(bytes, self.instruction(row)?)?;
            bytes = sum(bytes, self.instruction(add(row, 0x48)?)?)?;
        }
        Ok(bytes)
    }
    fn rows_20c0(&mut self, model: u64) -> Result<usize, String> {
        // The current decoder loads this count as signed8, unlike the encoder.
        let (begin, count) = self.vector(add(model, 0x20c0)?, 8, 127)?;
        for index in 0..count {
            let row = pointer(self.word(add(begin, index as u64 * 8)?)?)?;
            self.ledger.allocation(row, 8, row)?;
            self.read(row, 8)?;
        }
        Ok(11 + 9 * count)
    }
    fn subgraph(&mut self, value: u64) -> Result<usize, String> {
        self.read(value, 0x40)?;
        // Normal copy moves this actual12-byte prefix alongside field0.
        // Its semantics are unclassified; retain it ONLY as a private exact
        // comparison guard. Never expose it as pointer-free gameplay data.
        let copied = self.read(add(value, 4)?, 12)?;
        self.copy_only_history_words.push(copied);
        let (first, n) = self.vector(add(value, 0x10)?, 20, MAX_ITEMS)?;
        if n != 0 {
            self.read(first, n * 20)?;
        }
        let (second, m) = self.vector(add(value, 0x28)?, 32, MAX_ITEMS)?;
        let mut bytes = 9 + 20 * n;
        for index in 0..m {
            let row = add(second, index as u64 * 32)?;
            self.read(row, 32)?;
            let (nested, count) = self.vector(add(row, 8)?, 20, MAX_ITEMS)?;
            if count != 0 {
                self.read(nested, count * 20)?;
            }
            bytes = sum(bytes, 5 + 20 * count)?;
        }
        Ok(bytes)
    }
    fn half(&mut self, value: u64) -> Result<usize, String> {
        let mut bytes = 41;
        for outer in 0..7 {
            for inner in 0..5 {
                let (begin, count) =
                    self.vector(add(value, outer * 0x78 + inner * 0x18)?, 40, MAX_ITEMS)?;
                if count != 0 {
                    self.read(begin, count * 40)?;
                }
                bytes = sum(bytes, 36 * count)?;
            }
        }
        for offset in [0x348, 0x360] {
            let (begin, count) = self.vector(add(value, offset)?, 144, MAX_ITEMS)?;
            for index in 0..count {
                let row = add(begin, index as u64 * 144)?;
                self.read(add(row, 0x80)?, 12)?;
                bytes = sum(bytes, 14 + self.subgraph(row)?)?;
                bytes = sum(bytes, self.subgraph(add(row, 0x40)?)?)?;
            }
        }
        Ok(bytes)
    }
    fn history(&mut self, value: u64) -> Result<usize, String> {
        let mut bytes = sum(8, self.half(value)?)?;
        bytes = sum(bytes, self.half(add(value, 0x378)?)?)?;
        let (begin, count) = self.vector(add(value, 0x6f0)?, 32, MAX_ITEMS)?;
        for index in 0..count {
            let row = add(begin, index as u64 * 32)?;
            let raw = self.read(row, 32)?;
            bytes = sum(bytes, 17 + self.person(word(&raw, 0))?)?;
            bytes = sum(bytes, self.person(word(&raw, 8))?)?;
        }
        let (begin, count) = self.vector(add(value, 0x708)?, 48, MAX_ITEMS)?;
        for index in 0..count {
            let row = add(begin, index as u64 * 48)?;
            self.read(row, 48)?;
            let (packed, n) = self.vector(row, 8, MAX_ITEMS)?;
            if n != 0 {
                self.read(packed, n * 8)?;
            }
            bytes = sum(bytes, 23 + 9 * n)?;
        }
        self.read(add(value, 0x720)?, 4)?;
        Ok(bytes)
    }
    fn named(&mut self, value: u64) -> Result<usize, String> {
        self.ledger.allocation(value, 56, value)?;
        self.read(value, 56)?;
        let mut bytes = sum(16, self.string(value)?)?;
        bytes = sum(bytes, self.string(add(value, 0x20)?)?)?;
        let (begin, count) = self.vector(add(value, 8)?, 8, MAX_ITEMS)?;
        for index in 0..count {
            let row = pointer(self.word(add(begin, index as u64 * 8)?)?)?;
            self.ledger.allocation(row, 48, row)?;
            self.read(row, 48)?;
            bytes = sum(bytes, 33 + self.string(add(row, 0x18)?)?)?;
        }
        Ok(bytes)
    }
    fn index_tail(&mut self, model: u64) -> Result<usize, String> {
        let root = self.word(add(self.base, 0x56d2d78)?)?;
        if root == 0 {
            return Ok(4);
        }
        let list = pointer(self.word(add(root, 0x88)?)?)?;
        let (_, root_count) = self
            .ledger
            .borrowed_vector(self.memory, list, 8, 1_000_000, 8)?;
        if root_count == 0 {
            return Ok(4);
        }
        let table = pointer(self.word(add(self.base, PERSON_TABLE)?)?)?;
        let (begin, count) =
            self.ledger
                .borrowed_vector(self.memory, add(table, 0x68)?, 8, 1_000_000, 8)?;
        let actual = self.read(add(model, 0x1028)?, 26 * 4)?;
        let mut bytes = 4;
        for item in actual.as_chunks::<4>().0 {
            let index = i32::from_le_bytes(*item);
            if index < 0 {
                continue;
            }
            if index as usize >= count {
                return Err(
                    "A model index would enter an unqualified alternate Person database".into(),
                );
            }
            let person = self.word(add(begin, index as u64 * 8)?)?;
            if person == 0 {
                continue;
            }
            if integer(&self.read(add(person, 8)?, 4)?, 0) as i32 != index {
                return Err("A resolved Person does not roundtrip its actual native index".into());
            }
            bytes = sum(bytes, self.person(person)?)?;
        }
        Ok(bytes)
    }
    fn complete_base(&mut self, model: u64, snapshot_length: usize) -> Result<usize, String> {
        self.ledger
            .profile(self.memory, self.base, model, 0x55fa890, 0x55fa8b0)?;
        self.ledger.expect(
            self.memory,
            add(self.base, 0x55fa8a0)?,
            add(self.base, 0x2e8d524)?,
        )?;
        let mut length = sum(3268, snapshot_length)?;
        length = sum(length, self.rows_11c0(model)?)?;
        length = sum(length, self.rows_11d8(model)?)?;
        //26 fixed POD rows: no pointers, variable extents or callbacks. The
        // closed bounded writer captures every actual119-byte logical value;
        // copying their raw padding into a second ledger adds no shape bound
        // or authored evidence. Keep the whole source extent readable.
        self.memory.readable(add(model, 0x11f0)?, 26 * 144)?;
        length = sum(length, self.rows_20c0(model)?)?;
        self.read(add(model, 0x2090)?, 0x30)?;
        self.read(add(model, 0x20d8)?, 9)?;
        self.read(add(model, 0x20e8)?, 2)?;
        sum(length, self.index_tail(model)?)
    }
}

/// Typed actual source base, with its own full preflight. A primary model's
/// size never stands in for a second base's actual collections and tail.
pub(super) struct CompleteBaseShape {
    frame: FrameIdentity,
    model: u64,
    length: usize,
    ledger: Ledger,
    snapshot: EncoderShape,
    copy_only_names: Vec<Vec<u8>>,
    references: Vec<ReferenceValue>,
    _local: PhantomData<Rc<()>>,
}
impl CompleteBaseShape {
    pub(super) fn check_frame(&self, scope: &EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("The model base observation belongs to another callback".into());
        }
        self.snapshot.check_frame(scope)
    }
    pub(super) fn projection(
        scope: &mut EngineScope,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
        secondary: bool,
    ) -> Result<Self, String> {
        routing.check(scope)?;
        let snapshot = EncoderShape::projection_base(scope, projection, secondary)?;
        let model = add(projection.model, if secondary { 0x20f0 } else { 0 })?;
        let result = Self::read(scope, model, snapshot)?;
        routing.check(scope)?;
        Ok(result)
    }
    /// # Safety
    /// The root must be a complete private cd7d4/27cd1c owner in this exact
    /// callback. Only the closed OwnedModel factory may invoke this path.
    pub(super) unsafe fn detached(
        scope: &mut EngineScope,
        root: u64,
        secondary: bool,
    ) -> Result<Self, String> {
        let model = add(root, if secondary { 0x20f0 } else { 0 })?;
        let snapshot = unsafe { EncoderShape::detached(scope, add(model, 8)?) }?;
        Self::read(scope, model, snapshot)
    }
    fn read(scope: &mut EngineScope, model: u64, snapshot: EncoderShape) -> Result<Self, String> {
        code(scope)?;
        let frame = scope.frame_identity();
        let base = scope.base();
        let mut walker = Walker {
            memory: scope.memory(),
            ledger: Ledger::default(),
            base,
            string_limit: 0,
            copy_only_names: Vec::new(),
            copy_only_history_words: Vec::new(),
            references: BTreeMap::new(),
        };
        fixed_data(&mut walker)?;
        walker.string_limit = walker.word(add(base, 0x56c1628)?)?;
        walker
            .ledger
            .expect(walker.memory, add(base, 0x56d2c58)?, 0)?;
        if walker.read(add(base, 0x56b1dc0)?, 1)? == [1]
            || walker.read(add(base, 0x56d34e0)?, 1)? != [0]
        {
            return Err("The complete base requires unsupported reference codec effects".into());
        }
        let length = walker.complete_base(model, snapshot.encoded_length())?;
        let ledger = walker.ledger;
        Ok(Self {
            frame,
            model,
            length,
            ledger,
            snapshot,
            copy_only_names: walker.copy_only_names,
            references: walker
                .references
                .into_iter()
                .map(|((kind, index), uid)| ReferenceValue { kind, index, uid })
                .collect(),
            _local: PhantomData,
        })
    }
    pub(super) fn check(
        &self,
        scope: &mut EngineScope,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<(), String> {
        if self.model != projection.model && self.model != add(projection.model, 0x20f0)? {
            return Err("The complete tactic base belongs to another callback or owner".into());
        }
        routing.check(scope)?;
        self.check_current(scope)
    }
    pub(super) fn check_current(&self, scope: &mut EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("The complete tactic base belongs to another callback".into());
        }
        self.ledger.revalidate(scope.memory())?;
        // This address originated only in a qualified projection or the
        // complete private owner; never a serialized request.
        let actual = unsafe { EncoderShape::detached(scope, add(self.model, 8)?) }?;
        if actual.encoded_length() != self.snapshot.encoded_length() {
            return Err("The complete base changed before its bounded encoder".into());
        }
        Ok(())
    }
    pub(super) fn address(&self) -> u64 {
        self.model
    }
    pub(super) fn encoded_length(&self) -> usize {
        self.length
    }
    pub(super) fn snapshot(&self) -> &EncoderShape {
        &self.snapshot
    }
    pub(super) fn copy_only_names(&self) -> &[Vec<u8>] {
        &self.copy_only_names
    }
    pub(super) fn reference_values(&self) -> &[ReferenceValue] {
        &self.references
    }
}

pub(super) struct ModelEnvelopeShape {
    frame: FrameIdentity,
    model: u64,
    length: usize,
    ledger: Ledger,
    primary_ledger: Ledger,
    slots: Vec<(u64, usize)>,
    snapshot_length: usize,
    copy_only_history_words: Vec<Vec<u8>>,
    references: Vec<ReferenceValue>,
    _local: PhantomData<Rc<()>>,
}
impl ModelEnvelopeShape {
    pub(super) fn check_frame(&self, scope: &EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("The model envelope observation belongs to another callback".into());
        }
        Ok(())
    }
    pub(super) fn observe(
        scope: &mut EngineScope,
        source: &SourceSample,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<Self, String> {
        routing.check(scope)?;
        source.check_frame(scope)?;
        let primary = CompleteBaseShape::projection(scope, projection, routing, false)?;
        let result = Self::read(scope, source, projection.model, &primary)?;
        routing.check(scope)?;
        Ok(result)
    }
    /// # Safety
    /// model must be the complete closed private model owner for this scope.
    /// The same current-world source is still required for all DB references.
    pub(super) unsafe fn detached(
        scope: &mut EngineScope,
        source: &SourceSample,
        model: u64,
    ) -> Result<Self, String> {
        source.check_frame(scope)?;
        let primary = unsafe { CompleteBaseShape::detached(scope, model, false) }?;
        Self::read(scope, source, model, &primary)
    }
    pub(super) fn from_primary(
        scope: &mut EngineScope,
        source: &SourceSample,
        primary: &CompleteBaseShape,
    ) -> Result<Self, String> {
        Self::read(scope, source, primary.address(), primary)
    }
    fn read(
        scope: &mut EngineScope,
        source: &SourceSample,
        model: u64,
        primary: &CompleteBaseShape,
    ) -> Result<Self, String> {
        code(scope)?;
        primary.check_frame(scope)?;
        if primary.address() != model {
            return Err("The primary model observation belongs to another root".into());
        }
        let snapshot_length = primary.snapshot.encoded_length();
        let frame = scope.frame_identity();
        let base = scope.base();
        let mut walker = Walker {
            memory: scope.memory(),
            ledger: Ledger::default(),
            base,
            string_limit: 0,
            copy_only_names: Vec::new(),
            copy_only_history_words: Vec::new(),
            references: BTreeMap::new(),
        };
        fixed_data(&mut walker)?;
        walker
            .ledger
            .profile(walker.memory, base, model, 0x55fa890, 0x55fa8b0)?;
        walker.ledger.expect(
            walker.memory,
            add(base, 0x55fa890 + 0x10)?,
            add(base, 0x2e8d524)?,
        )?;
        walker
            .ledger
            .expect(walker.memory, add(base, 0x56d2c58)?, 0)?;
        if walker.read(add(base, 0x56b1dc0)?, 1)? == [1]
            || walker.read(add(base, 0x56d34e0)?, 1)? != [0]
        {
            return Err(
                "The normal model requires unsupported reference serialization effects".into(),
            );
        }
        walker.string_limit = walker.word(add(base, 0x56c1628)?)?;
        walker.ledger.allocation(model, 0x51a0, model)?;
        walker.memory.readable(model, 0x51a0)?;
        let (team, manager) = source.projection_links();
        walker
            .ledger
            .expect(walker.memory, add(model, 0x5178)?, team)?;
        walker
            .ledger
            .expect(walker.memory, add(model, 0x5180)?, manager)?;
        let mut length = sum(33, primary.encoded_length())?;
        length = sum(length, walker.history(add(model, 0x49a0)?)?)?;
        let (people, count) = walker.vector(add(model, 0x50c8)?, 8, MAX_ITEMS)?;
        let (flags, flag_count) = walker.vector(add(model, 0x50e0)?, 1, MAX_ITEMS)?;
        let (teams, team_count) = walker.vector(add(model, 0x50f8)?, 8, MAX_ITEMS)?;
        if count != flag_count || count != team_count {
            return Err("The three actual paired model vectors have different lengths".into());
        }
        if count != 0 {
            walker.read(flags, count)?;
        }
        for index in 0..count {
            let person = walker.word(add(people, index as u64 * 8)?)?;
            let team = walker.word(add(teams, index as u64 * 8)?)?;
            length = sum(length, walker.person(person)? + 1 + walker.team(team)?)?;
        }
        let (people, count) = walker.vector(add(model, 0x5110)?, 8, MAX_ITEMS)?;
        for index in 0..count {
            let person = walker.word(add(people, index as u64 * 8)?)?;
            length = sum(length, walker.person(person)?)?;
        }
        let (rows, count) = walker.vector(add(model, 0x5128)?, 8, MAX_ITEMS)?;
        for index in 0..count {
            let row = pointer(walker.word(add(rows, index as u64 * 8)?)?)?;
            walker.ledger.allocation(row, 0x70, row)?;
            walker.read(row, 0x70)?;
            length = sum(length, 105 + walker.string(add(row, 0x68)?)?)?;
        }
        let (rows, count) = walker.vector(add(model, 0x5140)?, 8, MAX_ITEMS)?;
        for index in 0..count {
            let row = pointer(walker.word(add(rows, index as u64 * 8)?)?)?;
            length = sum(length, walker.named(row)?)?;
        }
        let (rows, count) = walker.vector(add(model, 0x5160)?, 8, 3)?;
        let mut slots = Vec::with_capacity(count + 1);
        for index in 0..count {
            let row = walker.word(add(rows, index as u64 * 8)?)?;
            if row != 0 {
                pointer(row)?;
                slots.push((row, 0)); // Exact Slot length comes from its existing graph preflight.
            }
        }
        let second_person = walker.word(add(model, 0x5188)?)?;
        // The fixed33 outer bytes already include the fixed6-byte Team ref.
        walker.team(team)?;
        length = sum(length, walker.person(manager)?)?;
        length = sum(length, walker.person(second_person)?)?;
        let tail = walker.read(add(model, 0x5190)?, 9)?;
        match tail[8] {
            0 => (),
            1 => slots.push((add(model, 0x41e0)?, 0)),
            _ => return Err("The actual optional model-slot flag is noncanonical".into()),
        }
        let ledger = walker.ledger;
        let copy_only_history_words = walker.copy_only_history_words;
        let references = walker
            .references
            .into_iter()
            .map(|((kind, index), uid)| ReferenceValue { kind, index, uid })
            .collect();
        for (address, bytes) in &mut slots {
            *bytes = EncoderShape::slot_encoded_length(scope, *address)?;
            length = sum(length, *bytes)?;
        }
        source.check_frame(scope)?;
        Ok(Self {
            frame,
            model,
            length,
            ledger,
            primary_ledger: primary.ledger.clone(),
            slots,
            snapshot_length,
            copy_only_history_words,
            references,
            _local: PhantomData,
        })
    }
    pub(super) fn check(
        &self,
        scope: &mut EngineScope,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<(), String> {
        if self.frame != scope.frame_identity() || self.model != projection.model {
            return Err("The normal model envelope belongs to a different frame or owner".into());
        }
        routing.check(scope)?;
        self.check_current(scope)?;
        routing.check(scope)
    }
    pub(super) fn check_current(&self, scope: &mut EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("The native model envelope belongs to a different callback".into());
        }
        self.ledger.revalidate(scope.memory())?;
        self.primary_ledger.revalidate(scope.memory())?;
        let actual = unsafe { EncoderShape::detached(scope, add(self.model, 8)?) }?;
        if actual.encoded_length() != self.snapshot_length {
            return Err("The actual snapshot encoded size changed before native work".into());
        }
        for (address, length) in &self.slots {
            if EncoderShape::slot_encoded_length(scope, *address)? != *length {
                return Err("An actual auxiliary model slot changed its encoded size".into());
            }
        }
        Ok(())
    }
    pub(super) fn encoded_length(&self) -> usize {
        self.length
    }
    pub(super) fn address(&self) -> u64 {
        self.model
    }
    pub(super) fn copy_only_history_words(&self) -> &[Vec<u8>] {
        &self.copy_only_history_words
    }
    pub(super) fn reference_values(&self) -> &[ReferenceValue] {
        &self.references
    }
}

/// All mutable ownership buffers reached by ordinary aggregate assignment.
/// Inline roots are covered by the single outer extent; every external owner
/// is separately disjoint. COW strings/current DB objects remain borrowed
/// under their own real retain/world checks, never owned mutable buffers.
pub(super) struct ModelCopyShape {
    frame: FrameIdentity,
    model: u64,
    ranges: Vec<(u64, u64)>,
    _local: PhantomData<Rc<()>>,
}
impl ModelCopyShape {
    pub(super) fn check_root(&self, scope: &EngineScope, model: u64) -> Result<(), String> {
        if self.frame != scope.frame_identity() || self.model != model {
            return Err(
                "The complete model observation belongs to another root or callback".into(),
            );
        }
        Ok(())
    }
    /// # Safety
    /// Both base snapshots were fully encoded by the current closed read-only
    /// canonical phase, which already qualified their exact routine classes.
    pub(super) unsafe fn from_observed(
        scope: &mut EngineScope,
        envelope: ModelEnvelopeShape,
        primary: CompleteBaseShape,
        secondary: CompleteBaseShape,
        embedded: super::snapshot_shape::SlotShape,
    ) -> Result<Self, String> {
        Self::collect_with_embedded(scope, envelope, primary, secondary, Some(embedded))
    }
    pub(super) fn projection(
        scope: &mut EngineScope,
        source: &SourceSample,
        projection: &VerifiedTacticProjection,
        routing: &ObservedRouting<'_>,
    ) -> Result<Self, String> {
        let primary = CompleteBaseShape::projection(scope, projection, routing, false)?;
        let envelope = ModelEnvelopeShape::from_primary(scope, source, &primary)?;
        let secondary = CompleteBaseShape::projection(scope, projection, routing, true)?;
        let result = Self::collect(scope, envelope, primary, secondary)?;
        routing.check(scope)?;
        Ok(result)
    }
    /// # Safety
    /// model is a complete private aggregate returned by the fixed native
    /// constructor/copy, still owned on this same lexical engine callback.
    pub(super) unsafe fn detached(
        scope: &mut EngineScope,
        source: &SourceSample,
        model: u64,
    ) -> Result<Self, String> {
        let primary = unsafe { CompleteBaseShape::detached(scope, model, false) }?;
        let envelope = ModelEnvelopeShape::from_primary(scope, source, &primary)?;
        let secondary = unsafe { CompleteBaseShape::detached(scope, model, true) }?;
        Self::collect(scope, envelope, primary, secondary)
    }
    fn collect(
        scope: &mut EngineScope,
        envelope: ModelEnvelopeShape,
        primary: CompleteBaseShape,
        secondary: CompleteBaseShape,
    ) -> Result<Self, String> {
        Self::collect_with_embedded(scope, envelope, primary, secondary, None)
    }
    fn collect_with_embedded(
        scope: &mut EngineScope,
        envelope: ModelEnvelopeShape,
        primary: CompleteBaseShape,
        secondary: CompleteBaseShape,
        embedded_shape: Option<super::snapshot_shape::SlotShape>,
    ) -> Result<Self, String> {
        const MAX_RANGES: usize = 4096;
        let model = envelope.model;
        // This is the preflighted actual model extent, not a sizeof claim.
        let outer = (model, add(model, 0x51a0)?);
        let mut ranges = envelope.ledger.owning_ranges();
        ranges.extend(primary.ledger.owning_ranges());
        ranges.extend(secondary.ledger.owning_ranges());
        let routines_already_qualified = embedded_shape.is_some();
        for base in [&primary, &secondary] {
            ranges.extend(
                base.snapshot
                    .owning_ranges()
                    .iter()
                    .copied()
                    .filter(|range| range.0 != base.snapshot.address()),
            );
            // Qualify exact dynamic routine classes even though the own-type
            // encoder uses fixed functions. Ordinary cleanup/copy needs them.
            if !routines_already_qualified {
                super::set_piece::targets(scope, base.snapshot())?;
            }
        }
        let embedded = add(model, 0x41e0)?;
        let mut slots = envelope
            .slots
            .iter()
            .map(|(address, _)| *address)
            .filter(|address| *address != embedded)
            .collect::<Vec<_>>();
        slots.push(embedded); // Assignment always copies it, including flag0.
        let mut embedded_shape = embedded_shape;
        for address in slots {
            let slot = if address == embedded {
                match embedded_shape.take() {
                    Some(shape) => shape,
                    None => super::snapshot_shape::SlotShape::read(scope, address)?,
                }
            } else {
                super::snapshot_shape::SlotShape::read(scope, address)?
            };
            slot.check_frame(scope)?;
            if slot.address() != address {
                return Err("The observed embedded slot belongs to another model".into());
            }
            ranges.extend(
                slot.owning_ranges()
                    .iter()
                    .copied()
                    .filter(|range| address != embedded || range.0 != embedded),
            );
            if ranges.len() > MAX_RANGES {
                return Err(
                    "Complete native model ownership exceeds its fixed range budget".into(),
                );
            }
        }
        if ranges.len() > MAX_RANGES || !ranges.contains(&outer) {
            return Err("The complete native model has no bounded actual outer owner".into());
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err("Distinct complete native model ownership buffers overlap".into());
        }
        scope.check_idle()?;
        Ok(Self {
            frame: scope.frame_identity(),
            model,
            ranges,
            _local: PhantomData,
        })
    }
    pub(super) fn independent_of(&self, scope: &EngineScope, other: &Self) -> Result<(), String> {
        if self.frame != scope.frame_identity()
            || self.frame != other.frame
            || self.model == other.model
        {
            return Err(
                "Complete model ownership belongs to another callback or the same root".into(),
            );
        }
        let (mut a, mut b) = (0, 0);
        while a < self.ranges.len() && b < other.ranges.len() {
            let left = self.ranges[a];
            let right = other.ranges[b];
            if left.0 < right.1 && right.0 < left.1 {
                return Err("The private complete tactic model aliases a live source owner".into());
            }
            if left.1 <= right.0 {
                a += 1;
            } else {
                b += 1;
            }
        }
        Ok(())
    }
    pub(super) fn require_writable(&self, scope: &mut EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("The writable model belongs to another callback".into());
        }
        for (begin, end) in &self.ranges {
            scope.memory().writable(*begin, (end - begin) as usize)?;
        }
        Ok(())
    }
    pub(super) fn excludes_foreign_range(
        &self,
        scope: &EngineScope,
        range: (u64, u64),
    ) -> Result<(), String> {
        if self.frame != scope.frame_identity()
            || self
                .ranges
                .iter()
                .any(|(begin, end)| range.0 < *end && *begin < range.1)
        {
            return Err(
                "Foreign authoritative named storage aliases the actual H model owner".into(),
            );
        }
        Ok(())
    }
    pub(super) fn independent_of_snapshot(
        &self,
        scope: &EngineScope,
        other: &EncoderShape,
    ) -> Result<(), String> {
        other.check_frame(scope)?;
        if self.frame != scope.frame_identity()
            || self.ranges.iter().any(|left| {
                other
                    .owning_ranges()
                    .iter()
                    .any(|right| left.0 < right.1 && right.0 < left.1)
            })
        {
            return Err(
                "An aggregate tactic owner aliases authoritative source/session storage".into(),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_model_length_rejects_native_width_overflow_before_foreign_work() {
        assert_eq!(sum(33, 3268).unwrap(), 3301);
        assert!(sum(MAX_MODEL_BYTES, 1).is_err());
        assert!(sum(usize::MAX, 1).is_err());
    }
    #[test]
    fn historical_guard_distinguishes_reused_indices_and_different_db_kinds() {
        let old = ReferenceValue {
            kind: 0,
            index: 7,
            uid: 101,
        };
        let reused = ReferenceValue {
            kind: 0,
            index: 7,
            uid: 202,
        };
        let team = ReferenceValue {
            kind: 1,
            index: 7,
            uid: 101,
        };
        // The native encoder's index bytes are identical in all three cases.
        assert_eq!(old.guard_bytes()[1..5], reused.guard_bytes()[1..5]);
        assert_ne!(old.guard_bytes(), reused.guard_bytes());
        assert_ne!(old.guard_bytes(), team.guard_bytes());
    }
}
