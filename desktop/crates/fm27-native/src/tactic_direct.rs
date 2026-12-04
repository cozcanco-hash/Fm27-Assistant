//! New immediate business-operation lane. It never dispatches the legacy
//! deferred event and never calls its broad property notification pipeline.
use super::super::{
    tactic_edit as dto,
    tactic_event::{EncodedTempoRecord, FixedAttempt},
    tactic_read::OwnedTempoBinding,
};
use super::{
    allocator::AllocatorShape,
    callback,
    canonical::{CanonicalFrame, CompleteModelImage, ModelObservation, SourceObservations},
    channel,
    model_copy::{CopyInputs, ModelEvidence, OwnedModel},
    owner::ObservedRouting,
    source::{self, SourceSample},
    write::{self, ScopeSubmission},
    EngineScope, ObservedTeam, TempoChoice, VerifiedTacticProjection,
};
use sha2::{Digest, Sha256};

pub(in super::super) struct ScopeInspection {
    pub(in super::super) inspection: dto::Inspection,
    pub(in super::super) model: CompleteModelImage,
}

fn observed_source(binding: &OwnedTempoBinding) -> source::ObservedSource {
    source::ObservedSource {
        team_uid: binding.team_uid(),
        team_index: binding.team_index(),
        manager_uid: binding.manager_uid(),
        manager_index: binding.manager_index(),
    }
}
struct SnapshotPair<'frame> {
    before: &'frame super::canonical::CanonicalObservation,
    after: &'frame super::canonical::CanonicalObservation,
    ownership: &'frame super::model_shape::ModelCopyShape,
    sources: &'frame SourceObservations,
}

fn inspection(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    requested: TempoChoice,
    source: &SourceSample,
    projection: &VerifiedTacticProjection,
    before_model: &CompleteModelImage,
    snapshots: SnapshotPair<'_>,
) -> Result<dto::Inspection, String> {
    let stored = source.stored_dependencies(scope, binding.slot())?;
    let current = stored.numeric_choice(requested.kind())?;
    let siblings = source.inspect_current_siblings(
        scope,
        projection,
        snapshots.ownership,
        snapshots.sources,
    )?;
    let settings = siblings.authored_values();
    let (club_id, recruitment_flags) = siblings.workflow_values();
    let after_named = if current == requested {
        stored.clone()
    } else {
        stored.transitioned(requested)?
    };
    let mut result = dto::Inspection {
        target: dto::Target {
            context_fingerprint: binding.context().into(),
            team_id: binding.team_uid(),
            manager_id: binding.manager_uid(),
            tactic_id: source.identity_digest(binding.context(), binding.slot())?,
            slot: binding.slot(),
            instruction_id: requested.kind().selector(),
            phase: dto::Phase::InPossession,
            phase_id: binding.phase_id(),
        },
        guard: String::new(),
        before: dto::AffectedState {
            selection: write::selection(current),
            dependency_state: write::dependency_values(
                &snapshots.before.semantic_bytes()?,
                &stored.canonical_bytes()?,
                &settings,
            )?,
        },
        after: dto::AffectedState {
            selection: write::selection(requested),
            dependency_state: write::dependency_values(
                &snapshots.after.semantic_bytes()?,
                &after_named.canonical_bytes()?,
                &settings,
            )?,
        },
        selectable_options: binding
            .observed_options()
            .iter()
            .copied()
            .map(|id| {
                let value = TempoChoice::from_option_id(id)?;
                if value.kind() != requested.kind() {
                    return Err(
                        "The actual allowed option belongs to another instruction family".into(),
                    );
                }
                Ok(write::selection(value))
            })
            .collect::<Result<Vec<_>, String>>()?,
        workflow_before: dto::WorkflowObservation {
            club_id,
            recruitment_flags,
        },
        supported_subset: dto::SupportedSubset::NoApplicableSetPieceHistory,
        target_scope: dto::TargetScope::CurrentStoredTeamSlot,
        undo_scope: dto::UndoScope::AuthoredTacticSettingsOnly,
    };
    let mut workflow = Sha256::new();
    workflow.update(b"fm27-synchronous-complete-model-guard-v1\0");
    workflow.update(source.workflow_guard());
    workflow.update(before_model.digest());
    result.guard = write::guard(&result, &workflow.finalize().into())?;
    Ok(result)
}

fn preflight(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    requested: TempoChoice,
    source: &SourceSample,
    projection: &VerifiedTacticProjection,
    routing: &ObservedRouting<'_>,
) -> Result<
    (
        super::dependencies::State,
        SourceObservations,
        ModelObservation,
    ),
    String,
> {
    if requested.kind() != binding.kind()
        || !binding.observed_options().contains(&requested.option_id())
        || binding.slot() != 0
        || source.stored.selector != 0
        || source.stored.slots.len() != 1
        || scope.memory().u8(super::add(projection.model, 0x5198)?)? != 0
    {
        return Err("The first synchronous tactic lane requires its current single full/IP slot and actual finite choice".into());
    }
    let stored = source.stored_dependencies(scope, binding.slot())?;
    let current = stored.numeric_choice(requested.kind())?;
    // The real independent Stored value is current authority. A managed
    // property's old cached selected label is not silently used as that value.
    let projected = super::inspect(
        scope,
        ObservedTeam {
            uid: binding.team_uid(),
            index: binding.team_index(),
            current_slot: binding.slot(),
            tempo_option_id: current.option_id(),
        },
        projection,
    )?;
    if projected.dependencies != stored {
        return Err("Actual current H and independent Stored named values differ".into());
    }
    let mut canonical = CanonicalFrame::begin(scope)?;
    let sources = canonical.observe_sources(source)?;
    if sources.session() != sources.stored() {
        return Err("The real existing session differs from the complete Stored tactic".into());
    }
    let model = unsafe { canonical.observe_projection_model(source, projection, routing) }?;
    if model.image().plain() != sources.stored() || !model.image().bases_equivalent() {
        return Err("Actual complete H/Stored/secondary authored before values differ".into());
    }
    Ok((stored, sources, model))
}

fn owned_frame<T>(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    action: impl FnOnce(
        &mut EngineScope,
        &SourceSample,
        &VerifiedTacticProjection,
        &ObservedRouting<'_>,
        &AllocatorShape,
    ) -> Result<T, String>,
    finish: impl FnOnce(T, Result<(), String>) -> Result<T, String>,
) -> Result<T, String> {
    require_complete_resource_admission()?;
    if super::resources_unresolved() {
        return Err("A native tactic resource remains unresolved".into());
    }
    scope.check_bound_load_lease()?;
    scope.admit_tempo_profile_budget()?;
    binding.check_load(scope)?;
    callback::with_guard(
        scope,
        |scope, guard| {
            let routing = ObservedRouting::verify(scope, guard)?;
            let source = source::inspect(scope, observed_source(binding))?;
            let allocator = AllocatorShape::observe(scope, &routing)?;
            // Observe/hold only the actual current H. No all-recipient census is
            // needed to invoke a lane that publishes no property notification.
            channel::observe(scope, binding, &source)?;
            let mut owned = unsafe {
                channel::OwnedProjection::hold_after_owner_verified(
                    scope, binding, &source, &routing,
                )
            }?;
            let result = owned.with_scope(|scope, projection| {
                action(scope, &source, projection, &routing, &allocator)
            });
            let release = owned.release();
            match result {
                Ok(value) => Ok((value, release)),
                Err(error) => match release {
                    Ok(()) => Err(error),
                    Err(cleanup) => Err(format!("{error}; {cleanup}")),
                },
            }
        },
        |(value, projection_release), callback_release| {
            let mut release = projection_release.and(callback_release);
            if release.is_ok() && super::resources_unresolved() {
                release = Err("A native routing/model resource cleanup remains unresolved".into());
            }
            finish(value, release)
        },
    )
}

// Source integration is still in progress. Compilation and per-read limits
// alone do not reserve a complete post-entry confirmation/cleanup budget.
// Keep the new public route before ownership/native preparation until that
// joined admission is proved; the old deferred-event route stays held too.
fn require_complete_resource_admission() -> Result<(), String> {
    Err("Taktik uygulama ve geri alma bağlantısı henüz hazır değil; taslağın korunur.".into())
}

pub(in super::super) fn inspect_scope(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    requested: TempoChoice,
) -> Result<ScopeInspection, String> {
    owned_frame(
        scope,
        binding,
        |scope, source, projection, routing, allocator| {
            let (before_named, sources, observation) =
                preflight(scope, binding, requested, source, projection, routing)?;
            let before_snapshot = sources.stored().clone();
            let before_model = observation.image().clone();
            let current = before_named.numeric_choice(requested.kind())?;
            if current == requested {
                return Ok(ScopeInspection {
                    inspection: inspection(
                        scope,
                        binding,
                        requested,
                        source,
                        projection,
                        &before_model,
                        SnapshotPair {
                            before: &before_snapshot,
                            after: &before_snapshot,
                            ownership: observation.ownership(),
                            sources: &sources,
                        },
                    )?,
                    model: before_model,
                });
            }
            let inputs = CopyInputs::observe(
                scope,
                source,
                projection,
                routing,
                allocator,
                binding,
                (observation, &sources),
            )?;
            if *inputs.before() != before_model {
                return Err("Complete H values changed while preparing the private model".into());
            }
            let mut model = OwnedModel::copy(scope, &inputs)?;
            let result = (|| {
                model.patch_numeric(binding.slot(), &before_named, requested)?;
                model.plain_image()
            })();
            let released = model.release();
            drop(model);
            let after_snapshot = result?;
            released?;
            Ok(ScopeInspection {
                inspection: inspection(
                    scope,
                    binding,
                    requested,
                    source,
                    projection,
                    &before_model,
                    SnapshotPair {
                        before: &before_snapshot,
                        after: &after_snapshot,
                        ownership: inputs.graph(),
                        sources: &sources,
                    },
                )?,
                model: before_model,
            })
        },
        |value, release| {
            release?;
            Ok(value)
        },
    )
}

pub(in super::super) fn submit_scope(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    encoded: &EncodedTempoRecord,
    expected_guard: &str,
    original: Option<&dto::Receipt>,
    original_model: Option<&ModelEvidence>,
) -> Result<ScopeSubmission, String> {
    let requested = encoded.requested();
    owned_frame(
        scope,
        binding,
        |scope, source, projection, routing, allocator| {
            let (before_named, sources, observation) =
                preflight(scope, binding, requested, source, projection, routing)?;
            let before_snapshot = sources.stored().clone();
            let before_model = observation.image().clone();
            if before_named.numeric_choice(requested.kind())? == requested {
                return Err("The requested instruction is already selected; no native operation was entered".into());
            }
            let inputs = CopyInputs::observe(
                scope,
                source,
                projection,
                routing,
                allocator,
                binding,
                (observation, &sources),
            )?;
            if *inputs.before() != before_model {
                return Err("Complete H values changed before the private mutation plan".into());
            }
            let mut model = OwnedModel::copy(scope, &inputs)?;
            let prepared = (|| {
                model.patch_numeric(binding.slot(), &before_named, requested)?;
                Ok::<_, String>((model.plain_image()?, model.evidence()?))
            })();
            let (after_snapshot, mut evidence) = match prepared {
                Ok(value) => value,
                Err(error) => {
                    let released = model.release();
                    return Err(match released {
                        Ok(()) => error,
                        Err(cleanup) => format!("{error}; {cleanup}"),
                    });
                }
            };
            // Build the entire external inspection before native entry. Reborrow
            // the callback through the owner without exposing its native address.
            let checked = model.with_scope(|scope| {
                inspection(
                    scope,
                    binding,
                    requested,
                    source,
                    projection,
                    &before_model,
                    SnapshotPair {
                        before: &before_snapshot,
                        after: &after_snapshot,
                        ownership: inputs.graph(),
                        sources: &sources,
                    },
                )
            });
            let inspection = checked?;
            if inspection.guard != expected_guard {
                return Err(
                    "The complete current tactic guard differs from the reviewed plan".into(),
                );
            }
            match (original, original_model) {
            (None, None) => (),
            (Some(receipt), Some(full)) if receipt.direction == dto::Direction::Apply
                && receipt.target == inspection.target && receipt.after == inspection.before
                && receipt.before == inspection.after && full.verifies_prepared_inverse(&evidence) => (),
            _ => return Err("Undo no longer matches its exact original complete model and authored before/after values".into()),
        }
            let frame = model.frame();
            let attempt = model.commit(&mut evidence);
            let released = model.release();
            let mut attempt = attempt?;
            if let Err(error) = released {
                attempt = FixedAttempt::Unknown(error);
            }
            Ok(ScopeSubmission {
                frame,
                inspection,
                attempt,
                evidence: Some(evidence.history()),
            })
        },
        |mut submitted, release| {
            if let Err(error) = release {
                submitted.attempt = FixedAttempt::Unknown(error);
            }
            Ok(submitted)
        },
    )
}
