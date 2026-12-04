//! Finite preferred-move normal-model adapter, behind the scalar coordinator.
//! Source authority: work/fm27-preferred-moves-20261108. This is a Boolean
//! membership operation, never trait-training completion or a raw mask write.
//! The normal setter's audit/network behavior is retained. Undo restores the
//! selected trait value and cannot rewind audit/network or simulation history.

use crate::{
    engine_queue::{EngineScope, FrameIdentity},
    native_access::NativeAccess,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    marker::PhantomData,
    rc::Rc,
    sync::OnceLock,
};

const PLAYER_BYTES: usize = 0x400;
const MOVE_OFFSET: usize = 0x308;
const KNOWN_MASK: u64 = 0xffdc_ffff_ffff_ffff;
const MAX_ROWS: u64 = 1_000_000;
const LOOKUP: u64 = 0x14e8cac;
const ATTRIBUTE_HANDLER: u64 = 0x1562f74;
const SETTER: u64 = 0xd3aea8;
const GETTER: u64 = 0xd19000;
const CONSTRUCTOR: u64 = 0x4403e8c;
const PUBLIC_KINDS: u8 = 1;
const EDITOR_ONLY_KIND: u8 = 8;
type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Registry {
    schema: String,
    native_arm64_sha256: String,
    known_mask: String,
    ordinary_kind_proof: Code,
    moves: Vec<Spec>,
    code: Vec<Code>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Code {
    #[serde(default)]
    name: String,
    relative: u64,
    bytes: usize,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Spec {
    key: String,
    public_field: String,
    label: String,
    property: u32,
    mask: String,
    ordinary_kind: u8,
}
impl Spec {
    fn mask(&self) -> Result<u64> {
        parse_mask(&self.mask)
    }
}
fn parse_mask(value: &str) -> Result<u64> {
    if value.len() != 16
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("Preferred move mask is outside its compiled registry".into());
    }
    u64::from_str_radix(value, 16).map_err(|_| "Invalid fixed preferred move mask".into())
}
fn hex(value: &str, bytes: usize) -> bool {
    value.len() == bytes
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn ordinary_kind(mask: u64) -> u8 {
    // Full byte-pinned15007fc: known bits61/62 are kind8. Only1/8 are
    // represented by the61 labelled editor keys; unknown bits are not keys.
    if mask & ((1u64 << 61) | (1u64 << 62)) != 0 {
        EDITOR_ONLY_KIND
    } else {
        PUBLIC_KINDS
    }
}
fn registry() -> Result<&'static Registry> {
    static REGISTRY: OnceLock<Result<Registry>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            let text = include_str!("preferred_moves_registry.json");
            if text.len() > 24 * 1024 {
                return Err("Fixed preferred move registry is oversized".into());
            }
            let registry: Registry =
                serde_json::from_str(text).map_err(|_| "Invalid fixed preferred move registry")?;
            if registry.schema != "fm27-preferred-moves-fixed/v1"
                || registry.native_arm64_sha256
                    != "180ec7c132b60f7e4129aee1a3f6e4aaf86f72b3b7ff3fb3a685bdb26e2dff6c"
                || parse_mask(&registry.known_mask)? != KNOWN_MASK
                || registry.moves.len() != 61
                || registry.code.len() != 21
            {
                return Err("Incomplete preferred move image/catalogue proof".into());
            }
            let mut keys = BTreeSet::new();
            let mut public_fields = BTreeSet::new();
            let mut masks = 0u64;
            for spec in &registry.moves {
                let key = spec.key.as_bytes();
                let mask = spec.mask()?;
                if key.len() != 4
                    || &key[..2] != b"PM"
                    || !key.iter().all(u8::is_ascii_alphanumeric)
                    || spec.property
                        != u32::from_be_bytes(
                            key.try_into().map_err(|_| "Preferred move key width")?,
                        )
                    || !keys.insert(&spec.key)
                    || !spec.public_field.starts_with("trait")
                    || spec.public_field.len() > 96
                    || !spec.public_field.bytes().all(|b| b.is_ascii_alphanumeric())
                    || !public_fields.insert(&spec.public_field)
                    || !mask.is_power_of_two()
                    || masks & mask != 0
                    || mask & KNOWN_MASK != mask
                    || spec.ordinary_kind != ordinary_kind(mask)
                    || spec.label.is_empty()
                    || spec.label.len() > 160
                    || spec.label.chars().any(char::is_control)
                {
                    return Err("Invalid, duplicate or unproved finite preferred move".into());
                }
                masks |= mask;
            }
            if masks != KNOWN_MASK {
                return Err("Preferred move known-bit footprint is incomplete".into());
            }
            let mut names = BTreeSet::new();
            for code in &registry.code {
                if !names.insert(&code.name)
                    || fixed_entry(&code.name) != Some(code.relative)
                    || code.bytes == 0
                    || code.bytes > 32 * 1024
                    || !hex(&code.sha256, 64)
                {
                    return Err("Preferred move code profile is not the closed fixed family".into());
                }
            }
            let kind = &registry.ordinary_kind_proof;
            if kind.relative != 0x15007fc || kind.bytes != 924 || !hex(&kind.sha256, 64) {
                return Err("Ordinary trait-display kind proof is incomplete".into());
            }
            Ok(registry)
        })
        .as_ref()
        .map_err(Clone::clone)
}
fn fixed_entry(name: &str) -> Option<u64> {
    Some(match name {
        "normalPlayerSetter" => SETTER,
        "providerUnhandled" => 0x1f9f69c,
        "providerHandler" => 0x1f9ee04,
        "attributeHandler" => ATTRIBUTE_HANDLER,
        "moveLookup" => LOOKUP,
        "moveHandler" => 0x14ff2b0,
        "moveLabel" => 0x14ff458,
        "moveGetter" => GETTER,
        "personToPlayer" => 0xd5c610,
        "booleanConstructor" => CONSTRUCTOR,
        "valueTypes" => 0x4403cd4,
        "valueKind" => 0x28e28,
        "booleanValue" => 0x4406c44,
        "booleanCrossValue" => 0x4406c74,
        "maskValue" => 0x44076e0,
        "maskSameComparison" => 0x440766c,
        "maskCrossComparison" => 0x4407680,
        "auditRecordKind" => 0xca452c,
        "changeAudit" => 0x11d9874,
        "auditSubmit" => 0x76a06c,
        "auditRoute" => 0x76fdd4,
        _ => return None,
    })
}

/// Passive decoding proof. Construction checks actual pinned getter, selector
/// and disclosure code bytes copied by the existing bounded record reader.
/// This grants no ownership, native-call or write capability.
pub(crate) struct PassiveProfile {
    _private: (),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PassiveObservation {
    // Preserve all64bits in two-pass equality, including the three unknowns.
    // Neither this type nor its raw bitset is serializable.
    raw: u64,
    values: BTreeMap<String, bool>,
}
impl PassiveObservation {
    pub(crate) fn values(&self) -> &BTreeMap<String, bool> {
        &self.values
    }
}
impl PassiveProfile {
    pub(crate) fn verify(offset: u64, getter: &[u8], selector: &[u8], kind: &[u8]) -> Result<Self> {
        if offset != MOVE_OFFSET as u64 {
            return Err("Preferred move passive layout differs from its exact getter proof".into());
        }
        let registry = registry()?;
        for (entry, bytes) in [(GETTER, getter), (LOOKUP, selector), (0x15007fc, kind)] {
            let profile = if entry == registry.ordinary_kind_proof.relative {
                &registry.ordinary_kind_proof
            } else {
                registry
                    .code
                    .iter()
                    .find(|code| code.relative == entry)
                    .ok_or("Missing closed passive preferred move code profile")?
            };
            if bytes.len() != profile.bytes
                || format!("{:x}", Sha256::digest(bytes)) != profile.sha256
            {
                return Err(
                    "Passive preferred move code differs from the pinned normal getter/catalogue"
                        .into(),
                );
            }
        }
        for spec in &registry.moves {
            if mask_lookup(selector, spec.property)? != spec.mask()? {
                return Err(
                    "Passive preferred move selector differs from a known membership bit".into(),
                );
            }
        }
        Ok(Self { _private: () })
    }
    pub(crate) fn observe(&self, raw: u64) -> Result<PassiveObservation> {
        let values = registry()?
            .moves
            .iter()
            .map(|spec| Ok((spec.public_field.clone(), raw & spec.mask()? != 0)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        Ok(PassiveObservation { raw, values })
    }
}
/// Not deserializable or constructible from an address/property/mask. Integration
/// must map its own closed host field to one exact existing PMxx key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Field(usize);
impl Field {
    pub(crate) fn parse_public(name: &str) -> Result<Self> {
        registry()?
            .moves
            .iter()
            .position(|spec| spec.public_field == name)
            .map(Self)
            .ok_or_else(|| "Unsupported fixed public preferred move field".into())
    }
    pub(crate) fn name(self) -> &'static str {
        &self
            .spec()
            .expect("validated private preferred move field")
            .public_field
    }
    #[cfg(test)]
    pub(crate) fn parse(key: &str) -> Result<Self> {
        registry()?
            .moves
            .iter()
            .position(|spec| spec.key == key)
            .map(Self)
            .ok_or_else(|| "Unsupported fixed preferred move key".into())
    }
    fn spec(self) -> Result<&'static Spec> {
        registry()?
            .moves
            .get(self.0)
            .ok_or_else(|| "Invalid private preferred move ordinal".into())
    }
    #[cfg(test)]
    pub(crate) fn key(self) -> Result<&'static str> {
        Ok(&self.spec()?.key)
    }
    #[cfg(test)]
    pub(crate) fn hidden(self) -> Result<bool> {
        Ok(self.spec()?.ordinary_kind == EDITOR_ONLY_KIND)
    }
}
#[cfg(test)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CatalogueEntry {
    key: String,
    label: String,
    ordinary_kind: u8,
    ordinary_visible: bool,
    requires_hidden_information: bool,
}
#[cfg(test)]
pub(crate) fn catalogue() -> Result<Vec<CatalogueEntry>> {
    Ok(registry()?
        .moves
        .iter()
        .map(|spec| CatalogueEntry {
            key: spec.key.clone(),
            label: spec.label.clone(),
            ordinary_kind: spec.ordinary_kind,
            ordinary_visible: spec.ordinary_kind == PUBLIC_KINDS,
            requires_hidden_information: spec.ordinary_kind == EDITOR_ONLY_KIND,
        })
        .collect())
}
/// Fresh internally captured identity only. This type has no serde path and
/// grants no permission outside the caller's current EngineScope/roster proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) player_uid: u32,
    pub(crate) person_index: u32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Inspection {
    key: String,
    player_id: u32,
    person_index: u32,
    value: bool,
    guard: String,
    can_edit: bool,
    ordinary_kind: u8,
    requires_hidden_information: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Completion {
    key: String,
    player_id: u32,
    person_index: u32,
    before: bool,
    after: bool,
    guard: String,
    native_readback_verified: bool,
    other_bits_and_neighbours_preserved: bool,
    normal_model_update: bool,
    audit_history_reversed: bool,
}
#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) attempted: bool,
    pub(crate) message: String,
}
impl Failure {
    fn rejected(message: String) -> Self {
        Self {
            attempted: false,
            message,
        }
    }
    fn uncertain(message: &str) -> Self {
        Self {
            attempted: true,
            message: message.into(),
        }
    }
}
fn add(address: u64, offset: u64) -> Result<u64> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Preferred move address overflow".into())
}
fn pointer(value: u64) -> Result<u64> {
    if value == 0 || !value.is_multiple_of(8) {
        Err("Preferred move owner is null or unaligned".into())
    } else {
        Ok(value)
    }
}
fn word(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("fixed player word"))
}
fn instruction(bytes: &[u8], pc: usize) -> Result<u32> {
    bytes
        .get(pc..pc + 4)
        .ok_or_else(|| "Preferred move selector left its fixed body".into())
        .map(|v| u32::from_le_bytes(v.try_into().expect("fixed instruction")))
}
/// Interpret only the pinned allocation-free mask selector. No foreign helper
/// is called, and the trace accepts no load/store/call or unchecked branch.
fn mask_lookup(bytes: &[u8], property: u32) -> Result<u64> {
    if bytes.len() != 1920 {
        return Err("Short preferred move selector".into());
    }
    let mut regs = [0u64; 32];
    regs[0] = u64::from(property);
    let mut comparison = None;
    let mut pc = 0usize;
    for _ in 0..128 {
        let w = instruction(bytes, pc)?;
        let op = w & 0x7f80_0000;
        if matches!(op, 0x5280_0000 | 0x7280_0000 | 0x1280_0000) {
            let register = (w & 31) as usize;
            let shift = ((w >> 21) & 3) * 16;
            let wide = w >> 31 != 0;
            if ![0, 8].contains(&register) || (!wide && shift > 16) {
                return Err("Unsupported preferred move selector register".into());
            }
            let value = u64::from((w >> 5) & 65535) << shift;
            let limit = if wide { u64::MAX } else { u64::from(u32::MAX) };
            regs[register] = match op {
                0x5280_0000 => value,
                0x7280_0000 => (regs[register] & !(65535u64 << shift)) | value,
                _ => !value,
            } & limit;
            pc += 4;
        } else if w & 0xffe0_fc1f == 0x6b00_001f {
            if (w >> 5) & 31 != 0 || (w >> 16) & 31 != 8 {
                return Err("Unsupported preferred move comparison".into());
            }
            comparison = Some((regs[0] as u32 as i32).cmp(&(regs[8] as u32 as i32)));
            pc += 4;
        } else if w & 0xff00_0010 == 0x5400_0000 {
            use std::cmp::Ordering;
            let cmp = comparison.ok_or("Preferred move branch lacks comparison")?;
            let take = match w & 15 {
                0 => cmp == Ordering::Equal,
                1 => cmp != Ordering::Equal,
                12 => cmp == Ordering::Greater,
                13 => cmp != Ordering::Greater,
                _ => return Err("Unsupported preferred move branch condition".into()),
            };
            let delta = ((((w >> 5) & 0x7ffff) as i32) << 13) >> 11;
            pc = if take {
                usize::try_from(pc as i64 + i64::from(delta))
                    .map_err(|_| "Preferred move branch underflow")?
            } else {
                pc + 4
            };
        } else if w == 0xd65f_03c0 {
            return Ok(regs[0]);
        } else {
            return Err("Preferred move selector contains a foreign operation".into());
        }
    }
    Err("Preferred move selector exceeded its bounded trace".into())
}
fn attribute_unhandled(bytes: &[u8], property: u32) -> Result<()> {
    if bytes.len() != 1876 || property >> 16 != 0x504d {
        return Err("Preferred move is not a non-attribute PM DataId".into());
    }
    let mut register = 0u32;
    let mut comparison = None;
    let mut pc = 0x1cusize;
    for _ in 0..80 {
        if pc == 0x744 {
            return Ok(());
        } // Pinned return0 epilogue15636b8.
        let w = instruction(bytes, pc)?;
        let op = w & 0xff80_0000;
        if matches!(op, 0x5280_0000 | 0x7280_0000) {
            let shift = ((w >> 21) & 3) * 16;
            if w & 31 != 8 || shift > 16 {
                return Err("Unsupported PM attribute-prefix register".into());
            }
            let value = ((w >> 5) & 65535) << shift;
            register = if op == 0x5280_0000 {
                value
            } else {
                (register & !(65535 << shift)) | value
            };
            pc += 4;
        } else if w & 0xffe0_fc1f == 0x6b00_001f {
            if (w >> 5) & 31 != 1 || (w >> 16) & 31 != 8 {
                return Err("Unsupported PM attribute-prefix compare".into());
            }
            comparison = Some((property as i32).cmp(&(register as i32)));
            pc += 4;
        } else if w & 0xff00_0010 == 0x5400_0000 {
            use std::cmp::Ordering;
            let cmp = comparison.ok_or("PM attribute-prefix branch lacks comparison")?;
            let take = match w & 15 {
                0 => cmp == Ordering::Equal,
                1 => cmp != Ordering::Equal,
                12 => cmp == Ordering::Greater,
                13 => cmp != Ordering::Greater,
                _ => return Err("Unsupported PM attribute-prefix condition".into()),
            };
            let delta = ((((w >> 5) & 0x7ffff) as i32) << 13) >> 11;
            pc = if take {
                usize::try_from(pc as i64 + i64::from(delta))
                    .map_err(|_| "PM attribute-prefix underflow")?
            } else {
                pc + 4
            };
        } else {
            return Err("PM DataId would enter a handled attribute branch".into());
        }
    }
    Err("PM attribute-prefix exceeded its bounded trace".into())
}
fn verify_code(scope: &mut EngineScope, spec: &Spec) -> Result<()> {
    scope.check_idle()?;
    let base = scope.base();
    let registry = registry()?;
    for code in registry
        .code
        .iter()
        .chain(std::iter::once(&registry.ordinary_kind_proof))
    {
        let at = add(base, code.relative)?;
        let memory = scope.memory();
        memory.executable(at, code.bytes)?;
        let bytes = memory.bytes(at, code.bytes)?;
        if format!("{:x}", Sha256::digest(&bytes)) != code.sha256 {
            return Err("Pinned preferred move normal code changed".into());
        }
        if code.relative == LOOKUP && mask_lookup(&bytes, spec.property)? != spec.mask()? {
            return Err("Preferred move registry differs from the real normal selector".into());
        }
        if code.relative == ATTRIBUTE_HANDLER {
            attribute_unhandled(&bytes, spec.property)?;
        }
    }
    scope.check_idle()
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    address: u64,
    bytes: Vec<u8>,
}
struct Watch<'a> {
    memory: &'a mut NativeAccess,
    base: u64,
    spans: Vec<Span>,
}
impl Watch<'_> {
    fn bytes(&mut self, address: u64, size: usize) -> Result<Vec<u8>> {
        let bytes = self.memory.bytes(address, size)?;
        self.spans.push(Span {
            address,
            bytes: bytes.clone(),
        });
        Ok(bytes)
    }
    fn u64(&mut self, address: u64) -> Result<u64> {
        Ok(word(&self.bytes(address, 8)?, 0))
    }
    fn u8(&mut self, address: u64) -> Result<u8> {
        Ok(self.bytes(address, 1)?[0])
    }
    fn header(&mut self, vptr: u64, top: i64, rtti: u64) -> Result<()> {
        if self.u64(vptr.checked_sub(16).ok_or("PM header underflow")?)? as i64 != top
            || self.u64(vptr.checked_sub(8).ok_or("PM RTTI underflow")?)? != rtti
        {
            return Err("Preferred move concrete type header changed".into());
        }
        Ok(())
    }
    fn profile(&mut self, object: u64, vptr: u64, rtti: u64) -> Result<()> {
        let vp = add(self.base, vptr)?;
        if self.u64(object)? != vp {
            return Err("Preferred move concrete owner changed".into());
        }
        self.header(vp, 0, add(self.base, rtti)?)
    }
    fn method(&mut self, vptr: u64, slot: u64, target: u64) -> Result<()> {
        if self.u64(add(self.base, vptr + slot)?)? != add(self.base, target)? {
            return Err("Preferred move fixed native method changed".into());
        }
        Ok(())
    }
}
/// A distinct nonzero-PM prefix witness. Never obtained from the shared
/// Fallback observer, whose zero-mask requirement intentionally rejects PM.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Prefix {
    provider: u64,
    property: u32,
    mask: u64,
}
fn prefix(w: &mut Watch<'_>, spec: &Spec) -> Result<Prefix> {
    if spec.property >> 16 != 0x504d || spec.property == 0x5069626c {
        return Err("Unsupported preferred move prefix DataId".into());
    }
    let provider = pointer(w.u64(add(w.base, 0x56d2d08)?)?)?;
    w.profile(provider, 0x55def88, 0x55df338)?;
    w.method(0x55def88, 0x38, 0x1f9f69c)?;
    w.method(0x55def88, 0x358, 0x1f9ee04)?;
    Ok(Prefix {
        provider,
        property: spec.property,
        mask: spec.mask()?,
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    frame: FrameIdentity,
    target: Target,
    player: u64,
    mask: u64,
    prefix: Prefix,
    spans: Vec<Span>,
    _local: PhantomData<Rc<()>>,
}
pub(crate) fn normalize_known(bytes: &mut [u8]) -> Result<()> {
    if bytes.len() != PLAYER_BYTES {
        return Err("Preferred move guard requires the complete Player snapshot".into());
    }
    let raw = word(bytes, MOVE_OFFSET);
    bytes[MOVE_OFFSET..MOVE_OFFSET + 8].copy_from_slice(&(raw & !KNOWN_MASK).to_le_bytes());
    Ok(())
}
impl Sample {
    fn guard(&self) -> Result<String> {
        let mut hash = Sha256::new();
        hash.update(b"fm27-finite-preferred-move-owner/v1");
        hash.update(self.target.player_uid.to_le_bytes());
        hash.update(self.target.person_index.to_le_bytes());
        hash.update(self.prefix.property.to_le_bytes());
        for span in &self.spans {
            hash.update(span.address.to_le_bytes());
            hash.update((span.bytes.len() as u64).to_le_bytes());
            let mut bytes = span.bytes.clone();
            if span.address == self.player && bytes.len() == PLAYER_BYTES {
                crate::scalar_guard_footprint::player(&mut bytes)?;
            }
            hash.update(bytes);
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}
fn sample(scope: &mut EngineScope, target: Target, spec: &Spec) -> Result<Sample> {
    if target.player_uid == 0
        || target.player_uid > i32::MAX as u32
        || u64::from(target.person_index) >= MAX_ROWS
    {
        return Err("Invalid fresh preferred move Player identity".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let frame = scope.frame_identity();
    let mut w = Watch {
        memory: scope.memory(),
        base,
        spans: Vec::new(),
    };
    if w.u8(add(base, 0x56d4987)?)? != 1 {
        return Err("Preferred moves require the verified loaded-game mode".into());
    }
    pointer(w.u64(add(base, 0x56d48b8)?)?)?;
    let prefix = prefix(&mut w, spec)?;
    let manager = pointer(w.u64(add(base, 0x56d2d80)?)?)?;
    w.profile(manager, 0x55a19b8, 0x55a3058)?;
    let mode = w.u8(add(base, 0x56d34e0)?)?;
    let header = if mode & 1 == 0 {
        add(manager, 0x68)?
    } else {
        pointer(w.u64(add(manager, 0x88)?)?)?
    };
    let begin = pointer(w.u64(header)?)?;
    let end = pointer(w.u64(add(header, 8)?)?)?;
    let span = end
        .checked_sub(begin)
        .ok_or("Reversed preferred move Person rows")?;
    if span == 0
        || !span.is_multiple_of(8)
        || span / 8 > MAX_ROWS
        || u64::from(target.person_index) >= span / 8
    {
        return Err("Preferred move Person row/index is out of bounds".into());
    }
    let person = pointer(w.u64(add(begin, u64::from(target.person_index) * 8)?)?)?;
    let player = pointer(
        person
            .checked_sub(0x388)
            .ok_or("Preferred move Player underflow")?,
    )?;
    w.profile(player, 0x5588ee8, 0x558ee60)?;
    let body = w.bytes(player, PLAYER_BYTES)?;
    if word(&body, 0x388) != add(base, 0x558a780)?
        || word(&body, 0x278) != add(base, 0x5589a90)?
        || u32::from_le_bytes(body[0x390..0x394].try_into().expect("Person index"))
            != target.person_index
        || u32::from_le_bytes(body[0x394..0x398].try_into().expect("Person UID"))
            != target.player_uid
        || !(0..=10000).contains(&i16::from_le_bytes(
            body[0x254..0x256].try_into().expect("Condition anchor"),
        ))
    {
        return Err("Preferred move Player/Person identity or record anchor changed".into());
    }
    w.header(add(base, 0x558a780)?, -0x388, add(base, 0x558ee60)?)?;
    w.header(add(base, 0x5589a90)?, -0x278, add(base, 0x558ee60)?)?;
    if w.u64(add(base, 0x5588ee8 - 0x20)?)? != 0x278
        || w.u64(add(base, 0x5588ee8 - 0x18)?)? != 0x388
        || w.u64(add(base, 0x5589a90 - 0x18)?)? != 0x110
        || w.u64(add(base, 0x558a780 - 0x6f0)?)? as i64 != -0x388
    {
        return Err("Preferred move Player/actual Person virtual-base conversion changed".into());
    }
    w.method(0x558a780, 0x6e0, 0xd5c610)?;
    w.method(0x5588ee8, 0x510, GETTER)?;
    w.method(0x5588ee8, 0x5e0, SETTER)?;
    w.method(0x558a780, 0x40, 0xca452c)?;
    // Require existing real scalar handlers. Never initialize the factory or
    // manufacture a game handler/vtable. Constructor's taken branch is pure.
    let types = pointer(w.u64(add(base, 0x573bba0)?)?)?;
    if w.u64(add(types, 0x18)?)? != add(base, 0x569cb88)?
        || w.u8(add(types, 0x20)?)? != 3
        || w.u64(add(types, 0x58)?)? != add(base, 0x569cf88)?
        || w.u8(add(types, 0x60)?)? != 0x18
    {
        return Err("Preferred move initialized Boolean/UInt64 handlers changed".into());
    }
    for (vptr, slot, entry) in [
        (0x569cb88, 0x10, 0x28e28),
        (0x569cb88, 0x38, 0x4406c44),
        (0x569cb88, 0x60, 0x4406c74),
        (0x569cf88, 0x10, 0x28e28),
        (0x569cf88, 0x28, 0x440766c),
        (0x569cf88, 0x30, 0x4407680),
        (0x569cf88, 0x48, 0x44076e0),
    ] {
        w.method(vptr, slot, entry)?;
    }
    // Observe the actual ordinary audit receiver identity only. Do not read,
    // suppress, clear or rewind its concurrent queue/job/network state.
    let audit = pointer(w.u64(add(base, 0x56a49e0)?)?)?;
    w.profile(audit, 0x54eda20, 0x54eda60)?;
    if w.u8(add(audit, 0x198)?)? > 1 {
        return Err("Normal AUDIT receiver enabled state is invalid".into());
    }
    w.u8(add(base, 0x56d498a)?)?;
    w.u8(add(base, 0x56d498b)?)?;
    let mask = word(&body, MOVE_OFFSET);
    let read: unsafe extern "C" fn(*const c_void) -> u64 =
        unsafe { std::mem::transmute(add(base, GETTER)? as usize) };
    if unsafe { read(player as *const c_void) } != mask {
        return Err("Independent normal preferred move getter disagrees with storage".into());
    }
    let result = Sample {
        frame,
        target,
        player,
        mask,
        prefix,
        spans: w.spans,
        _local: PhantomData,
    };
    scope.check_idle()?;
    if frame != scope.frame_identity() {
        return Err("Preferred move observation crossed its callback lifetime".into());
    }
    Ok(result)
}
fn stable(scope: &mut EngineScope, target: Target, spec: &Spec) -> Result<Sample> {
    let before = sample(scope, target, spec)?;
    let after = sample(scope, target, spec)?;
    if before != after {
        return Err("Preferred move owner or whole Player state changed during inspection".into());
    }
    Ok(after)
}
fn preserved(before: &Sample, after: &Sample, mask: u64, requested: bool) -> bool {
    let mut expected = before.clone();
    expected.mask = if requested {
        before.mask | mask
    } else {
        before.mask & !mask
    };
    if after.mask != expected.mask {
        return false;
    }
    for span in &mut expected.spans {
        if span.address == before.player && span.bytes.len() == PLAYER_BYTES {
            let Ok(bytes) = expected_body(&span.bytes, mask, requested) else {
                return false;
            };
            span.bytes = bytes;
        }
    }
    expected == *after
}
/// The only permitted authored record delta, independent of native addresses
/// and callback tokens. Unknown bits and every other byte remain exact.
fn expected_body(before: &[u8], mask: u64, requested: bool) -> Result<Vec<u8>> {
    if before.len() != PLAYER_BYTES || !mask.is_power_of_two() || mask & KNOWN_MASK != mask {
        return Err("Preferred move expected body is outside its fixed one-bit footprint".into());
    }
    let mut expected = before.to_vec();
    let raw = word(before, MOVE_OFFSET);
    let next = if requested { raw | mask } else { raw & !mask };
    expected[MOVE_OFFSET..MOVE_OFFSET + 8].copy_from_slice(&next.to_le_bytes());
    Ok(expected)
}
pub(crate) fn inspect(scope: &mut EngineScope, target: Target, field: Field) -> Result<Inspection> {
    let spec = field.spec()?;
    verify_code(scope, spec)?;
    let before = stable(scope, target, spec)?;
    Ok(Inspection {
        key: spec.key.clone(),
        player_id: target.player_uid,
        person_index: target.person_index,
        value: before.mask & spec.mask()? != 0,
        guard: before.guard()?,
        can_edit: true,
        ordinary_kind: spec.ordinary_kind,
        requires_hidden_information: spec.ordinary_kind == EDITOR_ONLY_KIND,
    })
}

/// Scalar coordinator envelope. The public wire keeps Boolean types; the
/// native property, mask and audit receiver never become request authority.
pub(crate) fn inspect_scalar(
    scope: &mut EngineScope,
    target: Target,
    field: Field,
) -> Result<Value> {
    let value = inspect(scope, target, field)?;
    Ok(json!({
        "field": field.name(), "playerId": value.player_id,
        "personIndex": value.person_index, "value": value.value,
        "nativeValue": value.value, "guard": value.guard,
        "canEdit": value.can_edit, "directBooleanMembership": true,
    }))
}
#[repr(C, align(8))]
struct BoolCarrier {
    handler: u64,
    value: u8,
    padding: [u8; 7],
}
unsafe extern "C" {
    fn fm27_model_set_u32_noexcept(
        entry: usize,
        player: *mut c_void,
        data_id: u32,
        carrier: *const c_void,
        attempted: *mut u32,
        handled: *mut u32,
    ) -> u32;
}
fn dispatch(
    scope: &mut EngineScope,
    before: &Sample,
    spec: &Spec,
    requested: bool,
) -> std::result::Result<(), Failure> {
    let base = scope.base();
    scope.check_idle().map_err(Failure::rejected)?;
    if before.frame != scope.frame_identity() {
        return Err(Failure::rejected(
            "Preferred move capability belongs to another callback".into(),
        ));
    }
    scope
        .memory()
        .writable(
            add(before.player, MOVE_OFFSET as u64).map_err(Failure::rejected)?,
            8,
        )
        .map_err(Failure::rejected)?;
    let types = pointer(
        scope
            .memory()
            .u64(add(base, 0x573bba0).map_err(Failure::rejected)?)
            .map_err(Failure::rejected)?,
    )
    .map_err(Failure::rejected)?;
    let handler = add(types, 0x18).map_err(Failure::rejected)?;
    if scope.memory().u64(handler).map_err(Failure::rejected)?
        != add(base, 0x569cb88).map_err(Failure::rejected)?
        || scope
            .memory()
            .bytes(add(types, 0x20).map_err(Failure::rejected)?, 1)
            .map_err(Failure::rejected)?
            != [3]
    {
        return Err(Failure::rejected(
            "Normal initialized Boolean handler changed before construction".into(),
        ));
    }
    let mut carrier = BoolCarrier {
        handler: 0,
        value: 0,
        padding: [0; 7],
    };
    let construct: unsafe extern "C" fn(*mut BoolCarrier, bool) -> *mut BoolCarrier =
        unsafe { std::mem::transmute(add(base, CONSTRUCTOR).map_err(Failure::rejected)? as usize) };
    if !std::ptr::eq(unsafe { construct(&mut carrier, requested) }, &carrier)
        || carrier.handler != handler
        || carrier.value != u8::from(requested)
        || carrier.padding != [0; 7]
    {
        return Err(Failure::rejected(
            "Normal Boolean carrier did not preserve exactly0/1".into(),
        ));
    }
    scope.check_idle().map_err(Failure::rejected)?;
    if sample(scope, before.target, spec).map_err(Failure::rejected)? != *before {
        return Err(Failure::rejected(
            "Preferred move full sample changed immediately before dispatch".into(),
        ));
    }
    scope
        .check_before_scalar_write()
        .map_err(Failure::rejected)?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u32_noexcept(
            add(base, SETTER).map_err(Failure::rejected)? as usize,
            before.player as *mut c_void,
            spec.property,
            (&carrier as *const BoolCarrier).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if status != 0 || attempted != 1 || handled != 1 {
        return Err(if attempted != 0 {
            Failure::uncertain(
                "Normal preferred move was dispatched; native result/audit outcome is uncertain; do not retry",
            )
        } else {
            Failure::rejected(
                "Preferred move boundary rejected the dispatch before invocation".into(),
            )
        });
    }
    Ok(())
}
pub(crate) fn apply(
    scope: &mut EngineScope,
    target: Target,
    field: Field,
    expected: bool,
    requested: bool,
    guard: &str,
) -> std::result::Result<Completion, Failure> {
    if expected == requested || !hex(guard, 64) {
        return Err(Failure::rejected(
            "Preferred move must change one Boolean with a current opaque guard".into(),
        ));
    }
    let spec = field.spec().map_err(Failure::rejected)?;
    verify_code(scope, spec).map_err(Failure::rejected)?;
    let before = stable(scope, target, spec).map_err(Failure::rejected)?;
    let mask = spec.mask().map_err(Failure::rejected)?;
    if (before.mask & mask != 0) != expected || before.guard().map_err(Failure::rejected)? != guard
    {
        return Err(Failure::rejected(
            "Preferred move current value or owner conflicts with this edit".into(),
        ));
    }
    dispatch(scope, &before, spec, requested)?;
    let after=stable(scope,target,spec).map_err(|_|Failure::uncertain("Preferred move dispatched; independent whole-bitset readback is unavailable; do not retry"))?;
    if (after.mask & mask != 0) != requested || !preserved(&before, &after, mask, requested) {
        return Err(Failure::uncertain(
            "Preferred move dispatched; selected bit or other63bits/neighbours conflict; do not retry",
        ));
    }
    Ok(Completion {
        key: spec.key.clone(),
        player_id: target.player_uid,
        person_index: target.person_index,
        before: expected,
        after: requested,
        guard: guard.into(),
        native_readback_verified: true,
        other_bits_and_neighbours_preserved: true,
        normal_model_update: true,
        audit_history_reversed: false,
    })
}

pub(crate) fn apply_scalar(
    scope: &mut EngineScope,
    target: Target,
    field: Field,
    expected: bool,
    requested: bool,
    guard: &str,
) -> Result<Value> {
    let result = apply(scope, target, field, expected, requested, guard).map_err(|failure| {
        if failure.attempted {
            format!(
                "Preferred move outcome unknown after entry; do not retry: {}",
                failure.message
            )
        } else {
            failure.message
        }
    })?;
    Ok(json!({
        "phase": "verified", "field": field.name(), "playerId": result.player_id,
        "guard": result.guard, "before": result.before, "after": result.after,
        "nativeBefore": result.before, "nativeAfter": result.after,
        "nativeOwnerThread": true, "nativeReadbackVerified": result.native_readback_verified,
        "otherBitsAndNeighboursPreserved": result.other_bits_and_neighbours_preserved,
        "normalPreferredMoveModelUpdate": result.normal_model_update,
        "auditHistoryReversed": result.audit_history_reversed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SELECTOR: &[u8] = include_bytes!("../tests/fixtures/preferred-move-selector.raw");
    const ATTRIBUTES: &[u8] =
        include_bytes!("../tests/fixtures/preferred-move-attribute-prefix.raw");
    #[test]
    fn finite_registry_matches_actual_selector_and_preserves_display_disclosure() {
        let registry = registry().unwrap();
        let public_catalogue = catalogue().unwrap();
        assert_eq!(public_catalogue.len(), 61);
        for (native, public) in registry
            .moves
            .iter()
            .zip(fm27_core::preferred_moves::FIELDS)
        {
            assert_eq!(native.public_field, public.field.name());
            assert_eq!(native.label, public.label);
            assert_eq!(
                native.key,
                fm27_core::preferred_moves::native_key(public.field).unwrap()
            );
            assert_eq!(
                Field::parse_public(public.field.name()).unwrap().name(),
                public.field.name()
            );
            assert!(Field::parse_public(&native.key).is_err());
        }
        for spec in &registry.moves {
            assert_eq!(Field::parse(&spec.key).unwrap().key().unwrap(), spec.key);
            assert_eq!(
                mask_lookup(SELECTOR, spec.property).unwrap(),
                spec.mask().unwrap()
            );
            assert!(attribute_unhandled(ATTRIBUTES, spec.property).is_ok());
            assert_eq!(
                Field::parse(&spec.key).unwrap().hidden().unwrap(),
                matches!(spec.key.as_str(), "PMdf" | "PMdp")
            );
        }
        for key in ["PMxx", "PMrl ", "0x504d726c", "Pprm", "../PMrl", ""] {
            assert!(Field::parse(key).is_err());
        }
        assert_eq!(
            registry
                .moves
                .iter()
                .filter(|spec| spec.ordinary_kind == PUBLIC_KINDS)
                .count(),
            59
        );
        assert_eq!(mask_lookup(SELECTOR, 0x50434142).unwrap(), 0);
        assert!(attribute_unhandled(ATTRIBUTES, 0x50446163).is_err());
    }
    #[test]
    fn normalization_removes_known61bits_only_and_keeps_all_three_unknowns() {
        let mut bytes = [0x55; PLAYER_BYTES];
        let original = bytes;
        bytes[MOVE_OFFSET..MOVE_OFFSET + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        normalize_known(&mut bytes).unwrap();
        assert_eq!(word(&bytes, MOVE_OFFSET), !KNOWN_MASK);
        for i in 0..PLAYER_BYTES {
            if !(MOVE_OFFSET..MOVE_OFFSET + 8).contains(&i) {
                assert_eq!(bytes[i], original[i]);
            }
        }
        assert!(normalize_known(&mut bytes[..PLAYER_BYTES - 1]).is_err());
        assert_eq!((!KNOWN_MASK).count_ones(), 3);
    }
    #[test]
    fn shifted_selector_layout_is_rejected_without_foreign_invocation() {
        assert!(mask_lookup(&SELECTOR[4..], 0x504d726c).is_err());
        let mut changed = SELECTOR.to_vec();
        changed[..4].copy_from_slice(&0xf9400000u32.to_le_bytes());
        assert!(mask_lookup(&changed, 0x504d726c).is_err());
        assert_eq!(std::mem::size_of::<BoolCarrier>(), 16);
        assert_eq!(std::mem::align_of::<BoolCarrier>(), 8);
    }
    #[test]
    fn expected_body_admits_one_trait_only_and_never_unknown_or_neighbour_deltas() {
        let mut before = [0x55; PLAYER_BYTES];
        before[MOVE_OFFSET..MOVE_OFFSET + 8].copy_from_slice(&(!KNOWN_MASK).to_le_bytes());
        for spec in &registry().unwrap().moves {
            let mask = spec.mask().unwrap();
            let enabled = expected_body(&before, mask, true).unwrap();
            assert_eq!(word(&enabled, MOVE_OFFSET), !KNOWN_MASK | mask);
            assert_eq!(expected_body(&enabled, mask, false).unwrap(), before);
            let mut other_bit = enabled.clone();
            other_bit[MOVE_OFFSET..MOVE_OFFSET + 8]
                .copy_from_slice(&(word(&enabled, MOVE_OFFSET) ^ (1u64 << 48)).to_le_bytes());
            assert_ne!(other_bit, expected_body(&before, mask, true).unwrap());
            let mut neighbour = enabled;
            neighbour[MOVE_OFFSET - 1] ^= 1;
            assert_ne!(neighbour, expected_body(&before, mask, true).unwrap());
        }
        for mask in [0, 3, 1u64 << 48, 1u64 << 49, 1u64 << 53] {
            assert!(expected_body(&before, mask, true).is_err());
        }
        assert!(expected_body(&before[..PLAYER_BYTES - 1], 1, true).is_err());
    }
    unsafe extern "C" {
        fn fm27_preferred_moves_boundary_contract_fixture() -> u32;
    }
    #[test]
    fn cpp_boundary_preserves_attempted_and_contains_own_partial_exception() {
        // Own mock only; execution is deferred with all other tests.
        assert_eq!(
            unsafe { fm27_preferred_moves_boundary_contract_fixture() },
            0
        );
    }
}
