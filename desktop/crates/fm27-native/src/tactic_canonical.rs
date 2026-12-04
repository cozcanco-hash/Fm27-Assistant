//! Fixed, bounded native snapshot encoder. The decoder-owned canonical bytes
//! stay private; this module does not emit a tactic action capability. Native
//! encoder output is not yet complete gameplay/inverse evidence by itself:
//! normal transport quantization and sibling Team effects still need admission.
use super::{
    add, dependencies::native_string, snapshot_shape::EncoderShape, source::SourceSample,
    EngineScope, VerifiedTacticProjection,
};
use crate::engine_queue::FrameIdentity;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, ffi::c_void};

const MAX_OUTPUT: usize = 32 * 1024;
const MAX_SPANS: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeSpan {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    const PROFILE: &str = include_str!("tactic_encoder_profile.json");
    if PROFILE.len() > 32 * 1024 {
        return Err("Native tactic encoder profile exceeds its bound".into());
    }
    let profile: Vec<CodeSpan> = serde_json::from_str(PROFILE)
        .map_err(|_| "Invalid compiled native tactic encoder profile")?;
    if profile.len() > MAX_SPANS || profile.len() < 50 {
        return Err("Incomplete compiled native tactic encoder profile".into());
    }
    let mut seen = BTreeSet::new();
    let mut total = 0usize;
    for span in profile {
        total = total
            .checked_add(span.size)
            .filter(|size| *size <= 32 * 1024)
            .ok_or("Native tactic encoder code budget exceeded")?;
        if span.size == 0 || span.size > 32 * 1024 || !seen.insert(span.relative) {
            return Err("Duplicate or invalid tactic encoder code span".into());
        }
        memory.tactic_code(base, span.relative, span.size, &span.sha256)?;
    }
    // The ordinary initialized string allocator/length policy is required.
    // No cctor/singleton initialization is invoked by a canonical observation.
    //4383554 accepts a string only when its length is STRICTLY below this
    // initialized policy. All preflighted names may be up to256bytes.
    if memory.u64(add(base, 0x56a4a90)?)? == 0 || memory.u64(add(base, 0x56c1628)?)? <= 256 {
        return Err("Ordinary native serialization pools are not initialized".into());
    }
    Ok(())
}

/// Complete ordinary encoder bytes plus exact value augmentation remain an
/// observation. No Serialize/Deserialize exposes them as a public write plan.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct CanonicalObservation {
    digest: [u8; 32],
    encoded_length: usize,
    minute_aligned: bool,
    routine_effects: super::set_piece::EffectValues,
    encoded: Vec<u8>,
    exact_time: i64,
    name: Vec<u8>,
    selector: [u8; 2],
}
impl CanonicalObservation {
    pub(super) fn digest(&self) -> &[u8; 32] {
        &self.digest
    }
    pub(super) fn encoded_length(&self) -> usize {
        self.encoded_length
    }
    pub(super) fn minute_aligned(&self) -> bool {
        self.minute_aligned
    }
    pub(super) fn routine_effects(&self) -> &super::set_piece::EffectValues {
        &self.routine_effects
    }
    /// Actual pointer-free values, not a digest substituted for dependency
    ///state. The fixed format is versioned and length-prefixed; reject larger
    ///snapshots BEFORE allocating a journal payload. The full source values
    ///remain distinct from a detached authored-normalized image.
    pub(super) fn semantic_bytes(&self) -> Result<Vec<u8>, String> {
        let size = 4usize
            .checked_add(4 + self.encoded.len())
            .and_then(|size| size.checked_add(8 + 2 + self.name.len() + 2))
            .and_then(|size| size.checked_add(self.routine_effects.value_bytes()))
            .filter(|size| *size <= 4096)
            .ok_or("The complete tactic semantic image exceeds its4096-byte journal bound")?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(size)
            .map_err(|_| "Tactic semantic image allocation failed")?;
        result.extend_from_slice(b"FTS1");
        result.extend_from_slice(&(self.encoded.len() as u32).to_le_bytes());
        result.extend_from_slice(&self.encoded);
        result.extend_from_slice(&self.exact_time.to_le_bytes());
        result.extend_from_slice(&(self.name.len() as u16).to_le_bytes());
        result.extend_from_slice(&self.name);
        result.extend_from_slice(&self.selector);
        self.routine_effects.append_values(&mut result);
        Ok(result)
    }
}

/// A second comparison on a source-disjoint private copy. Only the exact
/// known derived routine byte15 values are normalized in that copy. The full
/// live canonical guard remains separate and is never weakened by this type.
#[derive(Clone)]
pub(super) struct AuthoredObservation(CanonicalObservation);
impl AuthoredObservation {
    pub(super) fn digest(&self) -> &[u8; 32] {
        self.0.digest()
    }
    pub(super) fn semantic_bytes(&self) -> Result<Vec<u8>, String> {
        self.0.semantic_bytes()
    }
}

#[derive(Clone, Copy)]
pub(super) struct EncoderAdmission(FrameIdentity);
impl EncoderAdmission {
    pub(super) fn check(&self, scope: &EngineScope) -> Result<(), String> {
        if self.0 != scope.frame_identity() {
            return Err("Native encoder admission belongs to another callback lifetime".into());
        }
        Ok(())
    }
}
pub(super) struct CanonicalFrame<'scope> {
    scope: &'scope mut EngineScope,
    admission: EncoderAdmission,
}
/// Fresh authoritative source/session observations for one mutation-free
/// phase. Reused only by sibling/semantic checks in that same phase; never
/// carried across a domain commit or actual H assignment.
pub(super) struct SourceObservations {
    stored_shape: EncoderShape,
    session_shape: EncoderShape,
    stored: CanonicalObservation,
    session: CanonicalObservation,
}
impl SourceObservations {
    pub(super) fn check(&self, scope: &EngineScope, source: &SourceSample) -> Result<(), String> {
        self.stored_shape.check_frame(scope)?;
        self.session_shape.check_frame(scope)?;
        if self.stored_shape.address() != source.snapshot_address(scope)?
            || self.session_shape.address() != source.session_snapshot_address(scope)?
        {
            return Err(
                "The fresh source observations belong to another actual destination".into(),
            );
        }
        Ok(())
    }
    pub(super) fn stored(&self) -> &CanonicalObservation {
        &self.stored
    }
    pub(super) fn session(&self) -> &CanonicalObservation {
        &self.session
    }
    pub(super) fn shapes(&self) -> [&EncoderShape; 2] {
        [&self.stored_shape, &self.session_shape]
    }
}

/// Full successful base writer plus exact authored plain augmentation. These
/// actual bytes remain private observations, never deserializable authority.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct CompleteBaseImage {
    encoded: Vec<u8>,
    plain: CanonicalObservation,
    copy_only_names: Vec<Vec<u8>>,
    references: Vec<super::model_shape::ReferenceValue>,
}
#[derive(Clone, PartialEq, Eq)]
pub(in super::super) struct CompleteModelImage {
    encoded: Vec<u8>,
    bases: [CompleteBaseImage; 2],
    embedded_slot: CompleteSlotImage,
    // Compare-only copied native values whose logical type is unclassified.
    // They are not exported/persisted as gameplay data or dereferenced later.
    copy_only_history_words: Vec<Vec<u8>>,
    references: Vec<super::model_shape::ReferenceValue>,
}
/// Ephemeral observation of ONE mutation-free read phase. The same preflighted
/// owned graph serves the closed read-only encoder sequence and its ownership
/// comparison; it is discarded before any structural/native mutation.
pub(super) struct ModelObservation {
    image: CompleteModelImage,
    ownership: super::model_shape::ModelCopyShape,
    slots: Vec<u64>,
}
impl ModelObservation {
    pub(super) fn slot(&self, index: u8) -> Result<u64, String> {
        self.slots
            .get(usize::from(index))
            .copied()
            .ok_or("The observed private tactic slot is absent".into())
    }
    pub(super) fn image(&self) -> &CompleteModelImage {
        &self.image
    }
    pub(super) fn ownership(&self) -> &super::model_shape::ModelCopyShape {
        &self.ownership
    }
    pub(super) fn into_parts(self) -> (CompleteModelImage, super::model_shape::ModelCopyShape) {
        (self.image, self.ownership)
    }
}
#[derive(Clone, PartialEq, Eq)]
struct CompleteSlotImage {
    encoded: Vec<u8>,
    version: u32,
}
impl CompleteModelImage {
    pub(super) fn plain(&self) -> &CanonicalObservation {
        &self.bases[0].plain
    }
    pub(super) fn bases_equivalent(&self) -> bool {
        self.bases[0] == self.bases[1]
    }
    pub(super) fn digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"fm27-complete-own-model-observation-v2\0");
        hash.update((self.encoded.len() as u32).to_le_bytes());
        hash.update(&self.encoded);
        hash.update((self.embedded_slot.encoded.len() as u32).to_le_bytes());
        hash.update(&self.embedded_slot.encoded);
        hash.update(self.embedded_slot.version.to_le_bytes());
        hash.update((self.copy_only_history_words.len() as u32).to_le_bytes());
        for word in &self.copy_only_history_words {
            hash.update((word.len() as u32).to_le_bytes());
            hash.update(word);
        }
        hash.update((self.references.len() as u32).to_le_bytes());
        for reference in &self.references {
            hash.update(reference.guard_bytes());
        }
        for base in &self.bases {
            hash.update((base.encoded.len() as u32).to_le_bytes());
            hash.update(&base.encoded);
            hash.update(base.plain.digest());
            hash.update((base.copy_only_names.len() as u32).to_le_bytes());
            for name in &base.copy_only_names {
                hash.update((name.len() as u32).to_le_bytes());
                hash.update(name);
            }
            hash.update((base.references.len() as u32).to_le_bytes());
            for reference in &base.references {
                hash.update(reference.guard_bytes());
            }
        }
        hash.finalize().into()
    }
}
impl<'scope> CanonicalFrame<'scope> {
    pub(super) fn observe_sources(
        &mut self,
        source: &SourceSample,
    ) -> Result<SourceObservations, String> {
        let stored_shape = EncoderShape::source(self.scope, source)?;
        let session_shape = EncoderShape::session(self.scope, source)?;
        let stored = self.encode(&stored_shape)?;
        let session = self.encode(&session_shape)?;
        self.scope.check_idle()?;
        Ok(SourceObservations {
            stored_shape,
            session_shape,
            stored,
            session,
        })
    }
    /// # Safety
    /// root belongs to the complete private OwnedModel on this callback.
    pub(super) unsafe fn detached_plain(
        &mut self,
        root: u64,
    ) -> Result<CanonicalObservation, String> {
        let shape = unsafe { EncoderShape::detached(self.scope, add(root, 8)?) }?;
        self.encode(&shape)
    }
    pub(super) fn begin(scope: &'scope mut EngineScope) -> Result<Self, String> {
        scope.check_idle()?;
        code(scope)?;
        let admission = EncoderAdmission(scope.frame_identity());
        Ok(Self { scope, admission })
    }
    pub(super) fn stored(&mut self, source: &SourceSample) -> Result<CanonicalObservation, String> {
        let shape = EncoderShape::source(self.scope, source)?;
        self.encode(&shape)
    }
    pub(super) fn session(
        &mut self,
        source: &SourceSample,
    ) -> Result<CanonicalObservation, String> {
        let shape = EncoderShape::session(self.scope, source)?;
        self.encode(&shape)
    }
    /// # Safety
    /// The linked UI handler must be owned/excluded on this EngineScope's
    /// actual registered native channel owner. A passive Mach link alone is
    /// insufficient for this foreign traversal. No caller currently invokes it.
    pub(super) unsafe fn projection(
        &mut self,
        projection: &VerifiedTacticProjection,
        routing: &super::owner::ObservedRouting,
        source: &SourceSample,
    ) -> Result<CanonicalObservation, String> {
        routing.check(self.scope)?;
        let shape = EncoderShape::projection(self.scope, projection)?;
        shape.independent_of(&EncoderShape::source(self.scope, source)?)?;
        shape.independent_of(&EncoderShape::session(self.scope, source)?)?;
        let result = self.encode(&shape)?;
        routing.check(self.scope)?;
        Ok(result)
    }
    pub(super) unsafe fn complete_projection_base(
        &mut self,
        projection: &VerifiedTacticProjection,
        routing: &super::owner::ObservedRouting<'_>,
        secondary: bool,
    ) -> Result<CompleteBaseImage, String> {
        let shape = super::model_shape::CompleteBaseShape::projection(
            self.scope, projection, routing, secondary,
        )?;
        shape.check(self.scope, projection, routing)?;
        let result = self.complete_base(&shape)?;
        shape.check(self.scope, projection, routing)?;
        Ok(result)
    }
    fn complete_base(
        &mut self,
        shape: &super::model_shape::CompleteBaseShape,
    ) -> Result<CompleteBaseImage, String> {
        shape.check_frame(self.scope)?;
        super::model_shape::readonly_mode(self.scope)?;
        // This method is called only inside the qualified consecutive
        // read-only model phase; its source owner cannot mutate routines.
        let plain = encode_impl(self.scope, shape.snapshot(), &self.admission, true)?;
        let mut encoded = Vec::new();
        encoded
            .try_reserve_exact(MAX_OUTPUT)
            .map_err(|_| "Complete tactic base allocation failed")?;
        encoded.resize(MAX_OUTPUT, 0);
        let mut length = 0usize;
        let mut success = 0u32;
        self.admission.check(self.scope)?;
        let status = unsafe {
            super::super::tactic_exception::fm27_tactic_encode_snapshot(
                add(self.scope.base(), 0x483b60c)? as usize,
                shape.address() as usize as *const c_void,
                encoded.as_mut_ptr(),
                MAX_OUTPUT,
                &mut length,
                &mut success,
            )
        };
        if !completed_output(status, success, length) || length != shape.encoded_length() {
            return Err("The complete native tactic base could not be encoded exactly".into());
        }
        encoded.truncate(length);
        self.scope.check_idle()?;
        Ok(CompleteBaseImage {
            encoded,
            plain,
            copy_only_names: shape.copy_only_names().to_vec(),
            references: shape.reference_values().to_vec(),
        })
    }
    /// # Safety
    /// The projection must remain normally retained and excluded on this
    /// exact APP callback for the complete source traversal.
    pub(super) unsafe fn complete_projection_model(
        &mut self,
        source: &SourceSample,
        projection: &VerifiedTacticProjection,
        routing: &super::owner::ObservedRouting<'_>,
    ) -> Result<CompleteModelImage, String> {
        Ok(unsafe { self.observe_projection_model(source, projection, routing) }?.image)
    }
    /// # Safety
    /// Same exclusive current-H/APP/queue borrow as complete_projection_model.
    /// The fixed encoders run consecutively with no mutator/callback between.
    pub(super) unsafe fn observe_projection_model(
        &mut self,
        source: &SourceSample,
        projection: &VerifiedTacticProjection,
        routing: &super::owner::ObservedRouting<'_>,
    ) -> Result<ModelObservation, String> {
        routing.check(self.scope)?;
        let primary_shape = super::model_shape::CompleteBaseShape::projection(
            self.scope, projection, routing, false,
        )?;
        let envelope = super::model_shape::ModelEnvelopeShape::from_primary(
            self.scope,
            source,
            &primary_shape,
        )?;
        let secondary_shape = super::model_shape::CompleteBaseShape::projection(
            self.scope, projection, routing, true,
        )?;
        let primary = self.complete_base(&primary_shape)?;
        let secondary = self.complete_base(&secondary_shape)?;
        let encoded = self.model_bytes(&envelope)?;
        let embedded =
            super::snapshot_shape::SlotShape::read(self.scope, add(projection.model, 0x41e0)?)?;
        let embedded_slot = self.complete_slot(&embedded)?;
        let image = CompleteModelImage {
            encoded,
            bases: [primary, secondary],
            embedded_slot,
            copy_only_history_words: envelope.copy_only_history_words().to_vec(),
            references: envelope.reference_values().to_vec(),
        };
        let slots = primary_shape.snapshot().slots().to_vec();
        let ownership = unsafe {
            super::model_shape::ModelCopyShape::from_observed(
                self.scope,
                envelope,
                primary_shape,
                secondary_shape,
                embedded,
            )
        }?;
        routing.check(self.scope)?;
        source.check_frame(self.scope)?;
        self.scope.check_idle()?;
        Ok(ModelObservation {
            image,
            ownership,
            slots,
        })
    }
    /// # Safety
    /// root is the constructed independent closed OwnedModel, borrowed in
    /// this same callback. No raw caller/native packet can grant this access.
    pub(super) unsafe fn complete_detached_model(
        &mut self,
        source: &SourceSample,
        root: u64,
    ) -> Result<CompleteModelImage, String> {
        Ok(unsafe { self.observe_detached_model(source, root) }?.image)
    }
    /// # Safety
    /// Same exclusive fully constructed private owner; no native mutator may
    /// run between this one phase's preflight and its read-only encoders.
    pub(super) unsafe fn observe_detached_model(
        &mut self,
        source: &SourceSample,
        root: u64,
    ) -> Result<ModelObservation, String> {
        let primary_shape =
            unsafe { super::model_shape::CompleteBaseShape::detached(self.scope, root, false) }?;
        let envelope = super::model_shape::ModelEnvelopeShape::from_primary(
            self.scope,
            source,
            &primary_shape,
        )?;
        let secondary_shape =
            unsafe { super::model_shape::CompleteBaseShape::detached(self.scope, root, true) }?;
        let primary = self.complete_base(&primary_shape)?;
        let secondary = self.complete_base(&secondary_shape)?;
        let encoded = self.model_bytes(&envelope)?;
        let embedded = super::snapshot_shape::SlotShape::read(self.scope, add(root, 0x41e0)?)?;
        let embedded_slot = self.complete_slot(&embedded)?;
        let image = CompleteModelImage {
            encoded,
            bases: [primary, secondary],
            embedded_slot,
            copy_only_history_words: envelope.copy_only_history_words().to_vec(),
            references: envelope.reference_values().to_vec(),
        };
        let slots = primary_shape.snapshot().slots().to_vec();
        let ownership = unsafe {
            super::model_shape::ModelCopyShape::from_observed(
                self.scope,
                envelope,
                primary_shape,
                secondary_shape,
                embedded,
            )
        }?;
        source.check_frame(self.scope)?;
        self.scope.check_idle()?;
        Ok(ModelObservation {
            image,
            ownership,
            slots,
        })
    }
    fn complete_slot(
        &mut self,
        shape: &super::snapshot_shape::SlotShape,
    ) -> Result<CompleteSlotImage, String> {
        let address = shape.address();
        self.admission.check(self.scope)?;
        shape.check_frame(self.scope)?;
        let mut encoded = Vec::new();
        encoded
            .try_reserve_exact(MAX_OUTPUT)
            .map_err(|_| "Complete embedded tactic slot allocation failed")?;
        encoded.resize(MAX_OUTPUT, 0);
        let mut length = 0usize;
        let mut success = 0u32;
        let status = unsafe {
            super::super::tactic_exception::fm27_tactic_encode_slot(
                add(self.scope.base(), 0x4a8d728)? as usize,
                shape.address() as usize as *const c_void,
                encoded.as_mut_ptr(),
                MAX_OUTPUT,
                &mut length,
                &mut success,
            )
        };
        if !completed_output(status, success, length) || length != shape.encoded_length() {
            return Err(
                "The complete embedded tactic slot did not match its native envelope".into(),
            );
        }
        encoded.truncate(length);
        // The writer emits a fixed current version, whereas assignment copies
        // this real scalar. Preserve it separately rather than erase it.
        let version = self.scope.memory().u32(add(address, 0x7b0)?)?;
        Ok(CompleteSlotImage { encoded, version })
    }
    fn model_bytes(
        &mut self,
        shape: &super::model_shape::ModelEnvelopeShape,
    ) -> Result<Vec<u8>, String> {
        self.admission.check(self.scope)?;
        shape.check_frame(self.scope)?;
        super::model_shape::readonly_mode(self.scope)?;
        let mut encoded = Vec::new();
        encoded
            .try_reserve_exact(MAX_OUTPUT)
            .map_err(|_| "Complete tactic model observation allocation failed")?;
        encoded.resize(MAX_OUTPUT, 0);
        let mut length = 0usize;
        let mut success = 0u32;
        let status = unsafe {
            super::super::tactic_exception::fm27_tactic_encode_model(
                add(self.scope.base(), 0x2e4e16c)? as usize,
                shape.address() as usize as *const c_void,
                encoded.as_mut_ptr(),
                MAX_OUTPUT,
                &mut length,
                &mut success,
            )
        };
        if !completed_output(status, success, length) || length != shape.encoded_length() {
            return Err(
                "The full native tactic model did not match its exact bounded envelope".into(),
            );
        }
        encoded.truncate(length);
        Ok(encoded)
    }
    fn encode(&mut self, shape: &EncoderShape) -> Result<CanonicalObservation, String> {
        encode_admitted(self.scope, shape, &self.admission)
    }
    pub(super) fn detached_prediction(
        &mut self,
        source: &SourceSample,
        slot: u8,
        before: &super::NumericState,
        requested: super::TempoChoice,
    ) -> Result<CanonicalObservation, String> {
        let mut copy =
            super::snapshot_clone::OwnedSnapshot::copy(self.scope, source, self.admission)?;
        copy.patch_numeric(slot, before, requested)?;
        let prediction = copy.encode();
        let released = copy.release();
        match (prediction, released) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }
    pub(super) fn authored_source(
        &mut self,
        source: &SourceSample,
    ) -> Result<AuthoredObservation, String> {
        self.authored_prediction(source, None)
    }
    pub(super) fn authored_tempo_prediction(
        &mut self,
        source: &SourceSample,
        slot: u8,
        before: &super::NumericState,
        requested: super::TempoChoice,
    ) -> Result<AuthoredObservation, String> {
        self.authored_prediction(source, Some((slot, before, requested)))
    }
    fn authored_prediction(
        &mut self,
        source: &SourceSample,
        edit: Option<(u8, &super::NumericState, super::TempoChoice)>,
    ) -> Result<AuthoredObservation, String> {
        let mut copy =
            super::snapshot_clone::OwnedSnapshot::copy(self.scope, source, self.admission)?;
        if let Some((slot, before, requested)) = edit {
            copy.patch_numeric(slot, before, requested)?;
        }
        let prediction = copy.encode_authored();
        let released = copy.release();
        match (prediction, released) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }
}

pub(super) fn encode_authored_admitted(
    scope: &mut EngineScope,
    shape: &EncoderShape,
    admission: &EncoderAdmission,
    owner: &super::snapshot_clone::DetachedOwnerSeal,
) -> Result<AuthoredObservation, String> {
    owner.check(scope, shape)?;
    let value = encode_admitted(scope, shape, admission)?;
    if !value.routine_effects.is_normalized() {
        return Err("Authored comparison contains unnormalized routine effects".into());
    }
    Ok(AuthoredObservation(value))
}

pub(super) fn encode_admitted(
    scope: &mut EngineScope,
    shape: &EncoderShape,
    admission: &EncoderAdmission,
) -> Result<CanonicalObservation, String> {
    encode_impl(scope, shape, admission, false)
}
fn encode_impl(
    scope: &mut EngineScope,
    shape: &EncoderShape,
    admission: &EncoderAdmission,
    readonly_phase: bool,
) -> Result<CanonicalObservation, String> {
    admission.check(scope)?;
    shape.check_frame(scope)?;
    scope.check_idle()?;
    let routine_effects = if readonly_phase {
        unsafe { super::set_piece::inspect_readonly(scope, shape) }?
    } else {
        super::set_piece::inspect(scope, shape)?
    };
    let base = scope.base();
    let mut output = Vec::new();
    output
        .try_reserve_exact(MAX_OUTPUT)
        .map_err(|_| "Canonical snapshot allocation failed")?;
    output.resize(MAX_OUTPUT, 0);
    let mut length = 0usize;
    let mut ok = 0u32;
    // The closed own-code sink checks its fixed32KiB cap before memcpy.
    // It consumes only pointers valid during the pinned native encoder's
    // current call, with no Rust callback or growable native stream.
    let boundary = unsafe {
        super::super::tactic_exception::fm27_tactic_encode_snapshot(
            add(base, 0x485d954)? as usize,
            shape.address() as usize as *const c_void,
            output.as_mut_ptr(),
            MAX_OUTPUT,
            &mut length,
            &mut ok,
        )
    };
    if !completed_output(boundary, ok, length) || length != shape.encoded_length() {
        return Err("The bounded native canonical snapshot could not be encoded".into());
    }
    output.truncate(length);
    let mut hash = Sha256::new();
    hash.update(b"fm27-plain-tactic-canonical-v2\0");
    hash.update((output.len() as u32).to_le_bytes());
    hash.update(&output);
    // The native save rounds11b0 to minutes; preserve its exact scalar as
    // separate decoder-owned evidence and gate inverse admission on exact
    // minute alignment. Name is decoded as a logical native string, never
    // a pointer. Null/empty share the ordinary serializer's empty meaning.
    let address = shape.address();
    let memory = scope.memory();
    let time = memory.u64(add(address, 0x11b0)?)? as i64;
    hash.update(time.to_le_bytes());
    let name_pointer = memory.u64(add(address, 0x1088)?)?;
    let name = native_string(memory, name_pointer)?.unwrap_or_default();
    hash.update((name.len() as u32).to_le_bytes());
    hash.update(&name);
    // Both bytes are copied by288d38; the normal save emits only the low
    // signed selector. A reversible subset must preserve the complete pair.
    let selector: [u8; 2] = memory
        .bytes(add(address, 0x1018)?, 2)?
        .try_into()
        .map_err(|_| "Short tactic selector")?;
    hash.update(selector);
    if !readonly_phase && super::set_piece::inspect(scope, shape)? != routine_effects {
        return Err("Normal routine effect values changed across canonical encoding".into());
    }
    // Keep these separately observed bytes in the FULL guard even if a native
    // serializer variant omits them. Nothing here labels them ignorable or
    // asserts that old Tempo alone restores a pre-existing stale score.
    hash.update(routine_effects.digest());
    scope.check_idle()?;
    Ok(CanonicalObservation {
        digest: hash.finalize().into(),
        encoded_length: output.len(),
        minute_aligned: time.rem_euclid(60_000) == 0,
        routine_effects,
        encoded: output,
        exact_time: time,
        name,
        selector,
    })
}

fn completed_output(boundary: u32, native_result: u32, length: usize) -> bool {
    boundary == 0 && native_result == 1 && (1..=MAX_OUTPUT).contains(&length)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_failed_and_oversized_native_streams_never_become_canonical_guards() {
        assert!(completed_output(0, 1, MAX_OUTPUT));
        assert!(!completed_output(0, 1, MAX_OUTPUT + 1));
        assert!(!completed_output(1, 1, 20));
        assert!(!completed_output(3, 1, 20));
        assert!(!completed_output(0, 0, 20));
        assert!(!completed_output(0, 1, 0));
    }
}
