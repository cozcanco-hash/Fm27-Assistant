//! Callback-local normally owning aggregate copy. It cannot be deserialized,
//! sent to another thread or retained as a receipt. Complete private
//! observations stay separate from this owner's native cleanup obligations.
//! Unclassified copied native words are private comparison-only guards; they
//! are never exposed/persisted as gameplay values or dereferenced from history.
use super::super::{
    tactic_edit as dto, tactic_exception as boundary, tactic_read::OwnedTempoBinding,
};
use super::{
    add,
    allocator::AllocatorShape,
    canonical::{CanonicalFrame, CompleteModelImage, ModelObservation, SourceObservations},
    dependencies,
    model_shape::ModelCopyShape,
    owner::ObservedRouting,
    snapshot_shape::NormalConstructorInputs,
    source::{self, SourceSample},
    EngineScope, NumericState, TempoChoice, VerifiedTacticProjection,
};
use crate::engine_queue::FrameIdentity;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};

static POISONED: AtomicBool = AtomicBool::new(false);
pub(super) fn unresolved() -> bool {
    POISONED.load(Ordering::Acquire)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    relative: u64,
    size: usize,
    sha256: String,
}
fn code(scope: &mut EngineScope) -> Result<(), String> {
    const JSON: &str = include_str!("tactic_model_copy_profile.json");
    if JSON.len() > 128 * 1024 {
        return Err("Complete model copy source profile exceeds its bound".into());
    }
    let rows: Vec<Code> =
        serde_json::from_str(JSON).map_err(|_| "Invalid fixed model copy profile")?;
    if !(199..=512).contains(&rows.len()) {
        return Err("Incomplete native model owning-copy source profile".into());
    }
    let mut seen = BTreeSet::new();
    let mut total = 0usize;
    let base = scope.base();
    for row in rows {
        total = total
            .checked_add(row.size)
            .filter(|n| *n <= 160 * 1024)
            .ok_or("The fixed owning-copy function set exceeds its code bound")?;
        if row.size == 0 || !seen.insert(row.relative) {
            return Err("Invalid owning-copy code span".into());
        }
        scope
            .memory()
            .tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    for entry in [0xcd7d4, 0xcf07c, 0x27cd1c, 0x288bec] {
        if !seen.contains(&entry) {
            return Err("A mandatory own-model lifecycle function is missing".into());
        }
    }
    //2ed3358's70 actual default40-byte rows read this real literal.
    if scope.memory().bytes(add(base, 0x53d09f0)?, 8)? != [0, 0, 200, 194, 0, 0, 0, 0] {
        return Err("The actual model grid default differs from its native constructor".into());
    }
    if scope.memory().bytes(add(base, 0x538a610)?, 16)?
        != [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255]
    {
        return Err("The actual fixed-row model constructor literal changed".into());
    }
    Ok(())
}

fn domain_code(scope: &mut EngineScope) -> Result<(), String> {
    const JSON: &str = include_str!("tactic_synchronous_profile.json");
    if JSON.len() > 64 * 1024 {
        return Err("The synchronous tactic source exceeds its compiled bound".into());
    }
    let rows: Vec<Code> =
        serde_json::from_str(JSON).map_err(|_| "Invalid fixed synchronous tactic source")?;
    if rows.len() != 191 {
        return Err("Incomplete synchronous tactic source plan".into());
    }
    let mut total = 0usize;
    let base = scope.base();
    for row in rows {
        total = total
            .checked_add(row.size)
            .filter(|bytes| *bytes <= 128 * 1024)
            .ok_or("Synchronous tactic function budget exceeded")?;
        scope
            .memory()
            .tactic_code(base, row.relative, row.size, &row.sha256)?;
    }
    Ok(())
}

pub(super) struct CopyInputs<'owner> {
    frame: FrameIdentity,
    source: &'owner SourceSample,
    projection: &'owner VerifiedTacticProjection,
    routing: &'owner ObservedRouting<'owner>,
    allocator: &'owner AllocatorShape,
    binding: &'owner OwnedTempoBinding,
    defaults: NormalConstructorInputs,
    graph: ModelCopyShape,
    before: CompleteModelImage,
}
impl<'owner> CopyInputs<'owner> {
    pub(super) fn observe(
        scope: &mut EngineScope,
        source: &'owner SourceSample,
        projection: &'owner VerifiedTacticProjection,
        routing: &'owner ObservedRouting<'owner>,
        allocator: &'owner AllocatorShape,
        binding: &'owner OwnedTempoBinding,
        observations: (ModelObservation, &SourceObservations),
    ) -> Result<Self, String> {
        if unresolved() {
            return Err("A previous private model cleanup remains unresolved".into());
        }
        scope.check_bound_load_lease()?;
        code(scope)?;
        allocator.check(scope, routing)?;
        binding.check_load(scope)?;
        source.check_frame(scope)?;
        if scope.memory().u64(add(projection.model, 0x5140)?)?
            != scope.memory().u64(add(projection.model, 0x5148)?)?
        {
            return Err(
                "This owning-copy source requires the actual empty named-object vector".into(),
            );
        }
        let (observation, sources) = observations;
        let defaults = NormalConstructorInputs::from_observed_sources(scope, source, sources)?;
        let (before, graph) = observation.into_parts();
        graph.check_root(scope, projection.model)?;
        if let Some(range) = source.named_owned_range(scope)? {
            graph.excludes_foreign_range(scope, range)?;
        }
        graph.independent_of_snapshot(scope, defaults.original())?;
        graph.independent_of_snapshot(scope, defaults.session())?;
        // The planned explicit private secondary sync must not erase an
        // already different source secondary. A later lane can preserve a
        // different authored pair with its own complete inverse contract.
        if !before.bases_equivalent() {
            return Err(
                "The actual primary and secondary tactics differ before private preparation".into(),
            );
        }
        let result = Self {
            frame: scope.frame_identity(),
            source,
            projection,
            routing,
            allocator,
            binding,
            defaults,
            graph,
            before,
        };
        result.recheck(scope)?;
        Ok(result)
    }
    fn recheck(&self, scope: &mut EngineScope) -> Result<(), String> {
        if self.frame != scope.frame_identity() || unresolved() {
            return Err("The complete model inputs belong to another or poisoned callback".into());
        }
        scope.check_bound_load_lease()?;
        self.binding.check_load(scope)?;
        self.routing.check(scope)?;
        self.allocator.check(scope, self.routing)?;
        self.defaults.recheck(scope)?;
        // One source-RO preparation phase under the same actual callback,
        // six queue locks and retained H. The admitted constructor, private
        // owning copy, numeric patch, secondary sync and encoders write no
        // logical source/session/H values or owning headers. Pool/COW retain
        // bookkeeping is separately requalified above. Do not re-traverse
        // unchanged source trees for each private helper. The actual domain
        // boundary still takes a fresh complete source pair. The held H
        // observation remains valid until its sole owning assignment; that
        // assignment is followed by fresh complete H/source readback.
        self.source.check_frame(scope)?;
        Ok(())
    }
    pub(super) fn before(&self) -> &CompleteModelImage {
        &self.before
    }
    pub(super) fn graph(&self) -> &ModelCopyShape {
        &self.graph
    }
}

// Conservative aligned capacity, not a fabricated native sizeof. Normal
// destructorcf07c releases members only; Rust continues to own this outer box.
#[repr(align(16))]
struct Storage([u8; 0x51b0]);
#[derive(Clone)]
struct NumericPatch {
    slot: u8,
    before: dependencies::State,
    after: dependencies::State,
}
/// Process-private complete guard fingerprints, minted ONLY from the actual
/// prepared images below. Affected gameplay values remain in the full typed
/// journal states; these fingerprints bind unchanged model fields without
/// retaining hundreds of copies of the entire native model. No wire decoder
/// or public hash constructor can mint this evidence.
#[derive(Clone)]
pub(in super::super) struct ModelEvidence {
    before: [u8; 32],
    after: [u8; 32],
    workflow: Option<dto::WorkflowReceipt>,
}
pub(super) struct PreparedModelEvidence {
    before: CompleteModelImage,
    after: CompleteModelImage,
    workflow: Option<dto::WorkflowReceipt>,
}
impl ModelEvidence {
    pub(in super::super) fn workflow(&self) -> Option<&dto::WorkflowReceipt> {
        self.workflow.as_ref()
    }
    pub(super) fn verifies_prepared_inverse(&self, inverse: &PreparedModelEvidence) -> bool {
        self.after == inverse.before.digest() && self.before == inverse.after.digest()
    }
    pub(in super::super) fn confirms(&self, actual: &CompleteModelImage) -> bool {
        self.after == actual.digest()
    }
}
impl PreparedModelEvidence {
    pub(super) fn history(&self) -> ModelEvidence {
        ModelEvidence {
            before: self.before.digest(),
            after: self.after.digest(),
            workflow: self.workflow.clone(),
        }
    }
}
pub(super) struct OwnedModel<'scope, 'owner> {
    scope: &'scope mut EngineScope,
    inputs: &'owner CopyInputs<'owner>,
    storage: Option<Box<Storage>>,
    constructed: bool,
    release_entered: bool,
    failed_release: bool,
    patch: Option<NumericPatch>,
    commit_attempted: bool,
    observation: Option<ModelObservation>,
}
impl<'scope, 'owner> OwnedModel<'scope, 'owner> {
    pub(super) fn frame(&self) -> FrameIdentity {
        self.scope.frame_identity()
    }
    pub(super) fn with_scope<T>(
        &mut self,
        action: impl FnOnce(&mut EngineScope) -> Result<T, String>,
    ) -> Result<T, String> {
        if !self.constructed || self.release_entered || self.commit_attempted {
            return Err("The private model is not a complete current owner".into());
        }
        self.inputs.recheck(self.scope)?;
        action(self.scope)
    }
    pub(super) fn copy(
        scope: &'scope mut EngineScope,
        inputs: &'owner CopyInputs<'owner>,
    ) -> Result<Self, String> {
        inputs.recheck(scope)?;
        let mut result = Self {
            scope,
            inputs,
            storage: Some(Box::new(Storage([0; 0x51b0]))),
            constructed: false,
            release_entered: false,
            failed_release: false,
            patch: None,
            commit_attempted: false,
            observation: None,
        };
        let base = result.scope.base();
        let target = result.address()?;
        let mut constructed = 0u32;
        let status = unsafe {
            boundary::fm27_tactic_construct_model(
                add(base, 0xcd7d4)? as usize,
                target as usize as *mut c_void,
                &mut constructed,
            )
        };
        result.constructed = constructed == 1;
        if status != 0 || !result.constructed {
            return Err("The complete private model constructor did not return normally".into());
        }
        inputs.recheck(result.scope)?;
        let mut entered = 0u32;
        let status = unsafe {
            boundary::fm27_tactic_assign_model(
                add(base, 0x27cd1c)? as usize,
                target as usize as *mut c_void,
                inputs.projection.model as usize as *const c_void,
                &mut entered,
            )
        };
        if status != 0 || entered != 1 {
            return Err("The complete private model assignment did not finish".into());
        }
        result.check_independent()?;
        if result.image()? != inputs.before {
            return Err(
                "The complete private model did not preserve all observed authored values".into(),
            );
        }
        inputs.recheck(result.scope)?;
        // The closed constructor/copy writes only its private destination and
        // ordinary pool/COW-reference bookkeeping. It invokes no source/H
        // logical mutator or callback. H's same-object read phase continues
        // under the retained guard until its sole assignment; the post-copy
        // full H image is an independent fresh observation.
        Ok(result)
    }
    fn address(&self) -> Result<u64, String> {
        self.storage
            .as_ref()
            .map(|value| value.0.as_ptr() as usize as u64)
            .ok_or("The complete private model owner has been released".into())
    }
    fn check_independent(&mut self) -> Result<(), String> {
        if !self.constructed || self.release_entered {
            return Err("The private model is not a complete live owner".into());
        }
        self.observe_current()?;
        let graph = self
            .observation
            .as_ref()
            .ok_or("No private model observation")?
            .ownership();
        graph.independent_of(self.scope, &self.inputs.graph)?;
        graph.independent_of_snapshot(self.scope, self.inputs.defaults.original())?;
        graph.independent_of_snapshot(self.scope, self.inputs.defaults.session())
    }
    fn observe_current(&mut self) -> Result<(), String> {
        if self.observation.is_none() {
            let root = self.address()?;
            self.observation = Some(unsafe {
                CanonicalFrame::begin(self.scope)?.observe_detached_model(self.inputs.source, root)
            }?);
        }
        Ok(())
    }
    pub(super) fn image(&mut self) -> Result<CompleteModelImage, String> {
        self.observe_current()?;
        Ok(self
            .observation
            .as_ref()
            .ok_or("No private model observation")?
            .image()
            .clone())
    }
    pub(super) fn plain_image(&mut self) -> Result<super::canonical::CanonicalObservation, String> {
        Ok(self.image()?.plain().clone())
    }
    pub(super) fn evidence(&mut self) -> Result<PreparedModelEvidence, String> {
        Ok(PreparedModelEvidence {
            before: self.inputs.before.clone(),
            after: self.image()?,
            workflow: None,
        })
    }
    fn current_source(&mut self) -> Result<SourceSample, String> {
        let binding = self.inputs.binding;
        binding.check_load(self.scope)?;
        self.scope.check_bound_load_lease()?;
        let actual = source::inspect(
            self.scope,
            source::ObservedSource {
                team_uid: binding.team_uid(),
                team_index: binding.team_index(),
                manager_uid: binding.manager_uid(),
                manager_index: binding.manager_index(),
            },
        )?;
        if !actual.same_session(self.inputs.source)
            || actual.identity_digest(binding.context(), binding.slot())?
                != self
                    .inputs
                    .source
                    .identity_digest(binding.context(), binding.slot())?
        {
            return Err(
                "The actual current tactic target changed during its synchronous operation".into(),
            );
        }
        Ok(actual)
    }
    fn confirm_stored(
        &mut self,
        actual: &SourceSample,
        evidence: &PreparedModelEvidence,
        patch: &NumericPatch,
    ) -> Result<SourceObservations, String> {
        let mut canonical = CanonicalFrame::begin(self.scope)?;
        let sources = canonical.observe_sources(actual)?;
        if sources.stored() != evidence.after.plain()
            || sources.session() != sources.stored()
            || actual.stored_dependencies(self.scope, patch.slot)? != patch.after
        {
            return Err("The independent complete Stored/session/named values do not match the planned tactic".into());
        }
        Ok(sources)
    }
    /// One genuine immediate business commit followed by actual Stored
    /// confirmation and one owning H-model assignment. The caller still owes
    /// private/retained/queue cleanup before publishing a terminal receipt.
    /// Every failure AFTER domain entry remains Unknown and is never replayed.
    pub(super) fn commit(
        &mut self,
        evidence: &mut PreparedModelEvidence,
    ) -> Result<super::super::tactic_event::FixedAttempt, String> {
        if self.commit_attempted {
            return Ok(super::super::tactic_event::FixedAttempt::Unknown("This private model's synchronous attempt is already sealed; it will not be replayed".into()));
        }
        let patch = self
            .patch
            .clone()
            .ok_or("No finite private tactic change was prepared")?;
        if patch.before == patch.after {
            return Err("The tactic is already selected; no native mutation was entered".into());
        }
        domain_code(self.scope)?;
        self.inputs.recheck(self.scope)?;
        if self.image()? != evidence.after || self.inputs.before != evidence.before {
            return Err("The complete private prepared tactic changed before entry".into());
        }
        let source = self.current_source()?;
        let sources_before = CanonicalFrame::begin(self.scope)?.observe_sources(&source)?;
        // The original H remains under its real retained owner and six locks.
        // All admitted preparation helpers write only the independent A and
        // pool/COW accounting. Reuse that object's complete read phase rather
        // than rewalking its unchanged graph. The live-source pair above is
        // fresh; the final H read below is a genuinely new actual observation.
        let h_graph = &self.inputs.graph;
        let before_siblings = source.inspect_current_siblings(
            self.scope,
            self.inputs.projection,
            h_graph,
            &sources_before,
        )?;
        h_graph.require_writable(self.scope)?;
        if sources_before.stored() != evidence.before.plain()
            || sources_before.session() != sources_before.stored()
            || source.stored_dependencies(self.scope, patch.slot)? != patch.before
        {
            return Err(
                "Actual Stored/session/named before-values changed before the synchronous commit"
                    .into(),
            );
        }
        self.inputs.routing.check(self.scope)?;
        self.inputs
            .allocator
            .check(self.scope, self.inputs.routing)?;
        let root = self.address()?;
        let human = source.domain_human(self.scope)?;
        self.inputs.binding.check_load(self.scope)?;
        self.scope.check_idle()?;
        self.scope.check_bound_load_lease()?;
        let mut entered = 0u32;
        self.commit_attempted = true;
        // Exact00/domestic/existing-session/no-history business closure uses
        // A only as a source and never obtains/notifies H. Its only logical
        // destinations are distinct Stored/session/profile/workflow owners.
        // Thus the exclusive A-after and held H-before object read phases
        // continue until their own mutations, while Source must be refreshed.
        let status = unsafe {
            boundary::fm27_tactic_apply_model(
                add(self.scope.base(), 0x2ecd4f0)? as usize,
                root as usize as *mut c_void,
                human as usize as *mut c_void,
                &mut entered,
            )
        };
        if entered != 1 {
            return Err(
                "The fixed synchronous tactic boundary rejected its arguments before native entry"
                    .into(),
            );
        }
        let completed = (|| -> Result<dto::WorkflowReceipt, String> {
            if status != 0 {
                return Err(
                    "The synchronous native tactic operation did not return normally".into(),
                );
            }
            let stored_after = self.current_source()?;
            let sources_after = self.confirm_stored(&stored_after, evidence, &patch)?;
            self.inputs.routing.check(self.scope)?;
            self.inputs
                .allocator
                .check(self.scope, self.inputs.routing)?;
            let own_graph = self
                .observation
                .as_ref()
                .ok_or("No post-domain private model observation")?
                .ownership();
            own_graph.independent_of(self.scope, h_graph)?;
            // Fresh domain destinations can have new allocations. Qualify
            // both preserved graphs against those actual new owners before
            // the single H assignment, without freezing old source addresses.
            for shape in sources_after.shapes() {
                own_graph.independent_of_snapshot(self.scope, shape)?;
                h_graph.independent_of_snapshot(self.scope, shape)?;
            }
            if let Some(range) = stored_after.named_owned_range(self.scope)? {
                own_graph.excludes_foreign_range(self.scope, range)?;
                h_graph.excludes_foreign_range(self.scope, range)?;
            }
            h_graph.require_writable(self.scope)?;
            self.inputs.binding.check_load(self.scope)?;
            self.scope.check_idle()?;
            self.scope.check_bound_load_lease()?;
            let mut copy_entered = 0u32;
            let copied = unsafe {
                boundary::fm27_tactic_assign_model(
                    add(self.scope.base(), 0x27cd1c)? as usize,
                    self.inputs.projection.model as usize as *mut c_void,
                    root as usize as *const c_void,
                    &mut copy_entered,
                )
            };
            if copied != 0 || copy_entered != 1 {
                return Err("The once-only actual H model assignment did not finish; the business operation will not be repeated".into());
            }
            let final_source = self.current_source()?;
            let sources_final = self.confirm_stored(&final_source, evidence, &patch)?;
            let actual_h_after = unsafe {
                CanonicalFrame::begin(self.scope)?.observe_projection_model(
                    &final_source,
                    self.inputs.projection,
                    self.inputs.routing,
                )
            }?;
            if *actual_h_after.image() != evidence.after {
                return Err(
                    "The independently read complete actual H model differs after assignment"
                        .into(),
                );
            }
            let after_siblings = final_source.inspect_current_siblings(
                self.scope,
                self.inputs.projection,
                actual_h_after.ownership(),
                &sources_final,
            )?;
            if before_siblings.authored_values() != after_siblings.authored_values() {
                return Err(
                    "The normal operation changed an unplanned authored sibling setting".into(),
                );
            }
            let (club_before, flags_before) = before_siblings.workflow_values();
            let (club_after, flags_after) = after_siblings.workflow_values();
            if club_before != club_after
                || (flags_after != flags_before && flags_after != (flags_before | 0x20000))
            {
                return Err(
                    "The actual ordinary management refresh differs from its admitted workflow"
                        .into(),
                );
            }
            self.inputs.routing.check(self.scope)?;
            self.inputs
                .allocator
                .check(self.scope, self.inputs.routing)?;
            self.scope.check_bound_load_lease()?;
            Ok(dto::WorkflowReceipt {
                scope: dto::WorkflowScope::OrdinaryManagementRefresh,
                club_id: club_after,
                before_recruitment_flags: flags_before,
                after_recruitment_flags: flags_after,
                undo_scope: dto::UndoScope::AuthoredTacticSettingsOnly,
            })
        })();
        Ok(match completed {
            Ok(workflow) => {
                evidence.workflow = Some(workflow);
                super::super::tactic_event::FixedAttempt::Submitted
            }
            Err(error) => super::super::tactic_event::FixedAttempt::Unknown(error),
        })
    }
    /// Exact private equivalent of the source-qualified2e50464 exact-name
    /// numeric branch. Only two proven own21-byte destinations are written;
    /// neither source/shared COW strings nor live model/Team data is touched.
    pub(super) fn patch_numeric(
        &mut self,
        slot: u8,
        before: &dependencies::State,
        requested: TempoChoice,
    ) -> Result<(), String> {
        if self.patch.is_some()
            || slot != self.inputs.binding.slot()
            || requested.kind() != self.inputs.binding.kind()
            || !self
                .inputs
                .binding
                .observed_options()
                .contains(&requested.option_id())
        {
            return Err(
                "The private numeric patch has no unique current owned instruction binding".into(),
            );
        }
        self.check_independent()?;
        let root = self.address()?;
        let target = self
            .observation
            .as_ref()
            .ok_or("No exclusive private model observation")?
            .slot(slot)?;
        let field = add(target, 0xe0)?;
        let actual_numeric = NumericState(
            self.scope
                .memory()
                .bytes(field, 21)?
                .try_into()
                .map_err(|_| "Short private NumericState")?,
        );
        if dependencies::read(self.scope.memory(), root, target, &actual_numeric)? != *before {
            return Err(
                "The complete private named values differ before numeric preparation".into(),
            );
        }
        let predicted = before.transitioned(requested)?;
        let index = before.matched_record()?;
        let begin = self.scope.memory().u64(add(root, 0x11c0)?)?;
        let named_field = add(begin, index as u64 * 0x38)?;
        self.observation = None; // Invalidate BEFORE any own scalar/shape mutation.
        for address in [field, named_field] {
            self.scope.memory().writable(address, 21)?;
        }
        for address in [field, named_field] {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    predicted.numeric().bytes().as_ptr(),
                    address as usize as *mut u8,
                    21,
                );
            }
        }
        if dependencies::read(self.scope.memory(), root, target, predicted.numeric())? != predicted
        {
            return Err(
                "Private numeric/named-value preparation failed its complete readback".into(),
            );
        }
        let mut entered = 0u32;
        let status = unsafe {
            boundary::fm27_tactic_assign_model(
                add(self.scope.base(), 0x288bec)? as usize,
                add(root, 0x20f0)? as usize as *mut c_void,
                root as usize as *const c_void,
                &mut entered,
            )
        };
        if status != 0 || entered != 1 {
            return Err("Private secondary base synchronization did not complete".into());
        }
        self.check_independent()?;
        if !self.image()?.bases_equivalent() {
            return Err("The prepared private model's complete bases differ".into());
        }
        self.inputs.recheck(self.scope)?;
        self.patch = Some(NumericPatch {
            slot,
            before: before.clone(),
            after: predicted,
        });
        Ok(())
    }
    pub(super) fn release(&mut self) -> Result<(), String> {
        self.observation = None;
        if self.storage.is_none() {
            return if self.failed_release {
                Err("The private native model cleanup remains quarantined".into())
            } else {
                Ok(())
            };
        }
        if self.constructed && !self.release_entered {
            self.release_entered = true; // Consume BEFORE any native destructor.
            let address = self.address()?;
            let status = unsafe {
                boundary::fm27_tactic_destroy_value(
                    add(self.scope.base(), 0xcf07c)? as usize,
                    address as usize as *mut c_void,
                )
            };
            self.failed_release = status != 0;
        }
        self.constructed = false;
        if self.failed_release {
            POISONED.store(true, Ordering::Release);
            if let Some(storage) = self.storage.take() {
                let _ = Box::leak(storage);
            }
            return Err(
                "The complete private model cleanup is unresolved; its single owner is quarantined"
                    .into(),
            );
        }
        self.storage.take();
        Ok(())
    }
}
impl Drop for OwnedModel<'_, '_> {
    fn drop(&mut self) {
        let _ = self.release();
    }
}
