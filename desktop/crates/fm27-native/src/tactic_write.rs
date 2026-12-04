//! Private first-subset engine-frame preparation. All live values are copied
//! independently from stored source and owned projection before an opaque
//! callback-local plan can exist. No request can deserialize this authority.
use super::super::{tactic_edit as dto, tactic_read::OwnedTempoBinding};
use super::*;

fn section(output: &mut Vec<u8>, bytes: &[u8]) {
    output.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    output.extend_from_slice(bytes);
}
pub(super) fn dependency_values(
    snapshot: &[u8],
    named: &[u8],
    settings: &[u8],
) -> Result<Vec<u8>, String> {
    let size = [snapshot, named, settings]
        .iter()
        .try_fold(4usize, |size, bytes| size.checked_add(2 + bytes.len()))
        .filter(|size| *size <= dto::MAX_DEPENDENCY_BYTES)
        .ok_or("The complete affected tactic values exceed their4096-byte journal bound")?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| "Affected tactic value allocation failed")?;
    output.extend_from_slice(b"FTP1");
    for bytes in [snapshot, named, settings] {
        section(&mut output, bytes);
    }
    Ok(output)
}
pub(super) fn selection(choice: TempoChoice) -> dto::Selection {
    dto::Selection {
        option_id: choice.option_id(),
        option_key: choice.option_key().into(),
        native_ordinal: choice.native_ordinal(),
    }
}
pub(super) fn guard(
    inspection: &dto::Inspection,
    owner_workflow: &[u8; 32],
) -> Result<String, String> {
    let mut hash = Sha256::new();
    hash.update(b"fm27-first-normal-tempo-current-full-guard-v1\0");
    let target =
        serde_json::to_vec(&inspection.target).map_err(|_| "Cannot bind normal Tempo target")?;
    hash.update((target.len() as u32).to_le_bytes());
    hash.update(target);
    hash.update(inspection.after.selection.option_id.to_le_bytes());
    for option in &inspection.selectable_options {
        hash.update(option.option_id.to_le_bytes());
        hash.update([option.native_ordinal]);
    }
    hash.update((inspection.before.dependency_state.len() as u32).to_le_bytes());
    hash.update(&inspection.before.dependency_state);
    hash.update(inspection.workflow_before.club_id.to_le_bytes());
    hash.update(inspection.workflow_before.recruitment_flags.to_le_bytes());
    hash.update(owner_workflow);
    Ok(format!("{:x}", hash.finalize()))
}

/// Non-Send, non-serializable authority. It cannot outlive the exact retained
///source, projection and routing observations within this engine callback.
struct FramePreflight<'frame> {
    census: &'frame census::PassiveNormalCensus,
    envelope: &'frame model_shape::ModelEnvelopeShape,
    allocator: &'frame allocator::AllocatorShape,
}
struct TempoObservation<'frame> {
    frame: FrameIdentity,
    source: &'frame source::SourceSample,
    projection: &'frame VerifiedTacticProjection,
    routing: &'frame owner::ObservedRouting<'frame>,
    preflight: FramePreflight<'frame>,
    binding: &'frame OwnedTempoBinding,
    requested: TempoChoice,
    pub(super) inspection: dto::Inspection,
    _local: PhantomData<Rc<()>>,
}

/// The lexical queue guard and passive recipient/context census are source
/// implementations. Combined model serializer, allocator/transport and budget
/// admission still need their complete join before any native channel is owned
/// or any prediction/event runs. A finite numeric inverse alone is insufficient.
fn require_closed_notification_source() -> Result<(), String> {
    Err(
        "Normal taktik uygulaması bu oyun sürümünde henüz kullanılamıyor. Taktik taslağın korunur."
            .into(),
    )
}
impl<'frame> TempoObservation<'frame> {
    fn build(
        scope: &mut EngineScope,
        source: &'frame source::SourceSample,
        projection: &'frame VerifiedTacticProjection,
        routing: &'frame owner::ObservedRouting<'frame>,
        preflight: FramePreflight<'frame>,
        binding: &'frame OwnedTempoBinding,
        requested: TempoChoice,
    ) -> Result<Self, String> {
        source.check_frame(scope)?;
        routing.check(scope)?;
        preflight
            .census
            .check_preparation(scope, binding, projection, routing)?;
        preflight.envelope.check(scope, projection, routing)?;
        preflight.allocator.check(scope, routing)?;
        if binding.kind() != requested.kind() {
            return Err("The retained binding belongs to a different normal instruction".into());
        }
        if binding.slot() != 0 || source.stored.selector != 0 || source.stored.slots.len() != 1 {
            return Err("The first normal Tempo subset requires one current stored slot0".into());
        }
        let observed = ObservedTeam {
            uid: binding.team_uid(),
            index: binding.team_index(),
            current_slot: binding.slot(),
            tempo_option_id: binding.option_id(),
        };
        let projected = inspect(scope, observed, projection)?;
        let stored = source.stored_dependencies(scope, binding.slot())?;
        let before_named = stored.canonical_bytes()?;
        if before_named != projected.dependencies.canonical_bytes()? {
            return Err("Owned UI and independently stored named/slot values differ".into());
        }
        let siblings = source.inspect_siblings(scope, projection)?;
        let settings = siblings.authored_values();
        let (club_id, recruitment_flags) = siblings.workflow_values();
        let current = stored.numeric_choice(requested.kind())?;
        if current.option_id() != binding.option_id() {
            return Err("The current stored Tempo differs from the owned game binding".into());
        }
        let mut encoder = canonical::CanonicalFrame::begin(scope)?;
        let before_snapshot = encoder.stored(source)?;
        let session_snapshot = encoder.session(source)?;
        if before_snapshot.semantic_bytes()? != session_snapshot.semantic_bytes()? {
            return Err(
                "The complete existing edit session differs from current stored tactic values"
                    .into(),
            );
        }
        // SAFETY: caller holds the exact intrusive channel owner on its
        //registered native thread. The frame-local routing seal is rechecked
        //on both sides of this fixed bounded foreign traversal.
        let projected_snapshot = unsafe { encoder.projection(projection, routing, source)? };
        if before_snapshot.semantic_bytes()? != projected_snapshot.semantic_bytes()? {
            return Err("Complete stored and owned projection tactic values differ".into());
        }
        if !before_snapshot.minute_aligned() {
            return Err(
                "The stored tactic time cannot round-trip through the normal transport".into(),
            );
        }
        // Observation of the already-selected option does not simulate or
        //admit an event. Recovery can compare two exact actual snapshots.
        let (predicted, after_named) = if current == requested {
            (before_snapshot.clone(), before_named.clone())
        } else {
            (
                encoder.detached_prediction(
                    source,
                    binding.slot(),
                    &projected.numeric,
                    requested,
                )?,
                stored.transitioned(requested)?.canonical_bytes()?,
            )
        };
        let before = dto::AffectedState {
            selection: selection(current),
            dependency_state: dependency_values(
                &before_snapshot.semantic_bytes()?,
                &before_named,
                &settings,
            )?,
        };
        let after = dto::AffectedState {
            selection: selection(requested),
            dependency_state: dependency_values(
                &predicted.semantic_bytes()?,
                &after_named,
                &settings,
            )?,
        };
        let target = dto::Target {
            context_fingerprint: binding.context().into(),
            team_id: binding.team_uid(),
            manager_id: binding.manager_uid(),
            tactic_id: source.identity_digest(binding.context(), binding.slot())?,
            slot: binding.slot(),
            instruction_id: requested.kind().selector(),
            phase: dto::Phase::InPossession,
            phase_id: binding.phase_id(),
        };
        // Preserve the ACTUAL loaded association order; nativeOrdinal is the
        //separately revalidated fixed native allowed-array position.
        let selectable_options = binding
            .observed_options()
            .iter()
            .copied()
            .map(|id| TempoChoice::from_option_id(id).map(selection))
            .collect::<Result<Vec<_>, _>>()?;
        let mut inspection = dto::Inspection {
            target,
            guard: String::new(),
            before,
            after,
            selectable_options,
            workflow_before: dto::WorkflowObservation {
                club_id,
                recruitment_flags,
            },
            supported_subset: dto::SupportedSubset::NoApplicableSetPieceHistory,
            target_scope: dto::TargetScope::CurrentStoredTeamSlot,
            undo_scope: dto::UndoScope::AuthoredTacticSettingsOnly,
        };
        inspection.guard = guard(&inspection, &source.workflow_guard())?;
        let result = Self {
            frame: scope.frame_identity(),
            source,
            projection,
            routing,
            preflight,
            binding,
            requested,
            inspection,
            _local: PhantomData,
        };
        result.recheck(scope)?;
        Ok(result)
    }

    fn recheck(&self, scope: &mut EngineScope) -> Result<(), String> {
        scope.check_bound_load_lease()?;
        if self.frame != scope.frame_identity() {
            return Err("Normal Tempo admission belongs to another callback".into());
        }
        self.binding.check_load(scope)?;
        self.routing.check(scope)?;
        let current = source::inspect(
            scope,
            source::ObservedSource {
                team_uid: self.binding.team_uid(),
                team_index: self.binding.team_index(),
                manager_uid: self.binding.manager_uid(),
                manager_index: self.binding.manager_index(),
            },
        )?;
        if current != *self.source {
            return Err("Stored tactic owner/session changed before normal submission".into());
        }
        let siblings = current.inspect_siblings(scope, self.projection)?;
        let named = current
            .stored_dependencies(scope, self.binding.slot())?
            .canonical_bytes()?;
        let mut frame = canonical::CanonicalFrame::begin(scope)?;
        let snapshot = frame.stored(&current)?.semantic_bytes()?;
        if frame.session(&current)?.semantic_bytes()? != snapshot {
            return Err(
                "The complete normal edit-session destination changed before submission".into(),
            );
        }
        let actual = dependency_values(&snapshot, &named, &siblings.authored_values())?;
        let (club_id, flags) = siblings.workflow_values();
        if actual != self.inspection.before.dependency_state
            || club_id != self.inspection.workflow_before.club_id
            || flags != self.inspection.workflow_before.recruitment_flags
        {
            return Err(
                "The exact full current tactic/workflow guard changed before submission".into(),
            );
        }
        scope.check_idle()
    }
}

/// The write capability is deliberately distinct from an observation. A
///current-choice Inspect never constructs it, even when every owner guard is
///valid. Only a non-noop exact observation can mint this callback-local seal.
pub(in super::super) struct VerifiedTempoPlan<'frame> {
    observation: &'frame TempoObservation<'frame>,
}
impl<'frame> VerifiedTempoPlan<'frame> {
    fn from_observation(observation: &'frame TempoObservation<'frame>) -> Result<Self, String> {
        if observation.inspection.before == observation.inspection.after {
            return Err(
                "The requested normal Tempo is already selected; no event was submitted".into(),
            );
        }
        Ok(Self { observation })
    }
    pub(in super::super) fn checked_target(
        &self,
        scope: &mut EngineScope,
    ) -> Result<(u64, TempoChoice), String> {
        self.observation.recheck(scope)?;
        self.observation.preflight.census.consume_before_dispatch(
            scope,
            self.observation.binding,
            self.observation.projection,
            self.observation.routing,
        )?;
        self.observation.preflight.envelope.check(
            scope,
            self.observation.projection,
            self.observation.routing,
        )?;
        self.observation
            .preflight
            .allocator
            .check(scope, self.observation.routing)?;
        Ok((
            self.observation.projection.handler,
            self.observation.requested,
        ))
    }
}

fn owned_frame<T>(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    requested: TempoChoice,
    action: impl FnOnce(&mut EngineScope, &TempoObservation<'_>) -> Result<T, String>,
    finish: impl FnOnce(T, Result<(), String>) -> Result<T, String>,
) -> Result<T, String> {
    require_closed_notification_source()?;
    scope.check_bound_load_lease()?;
    scope.admit_tempo_profile_budget()?;
    binding.check_load(scope)?;
    let source = source::inspect(
        scope,
        source::ObservedSource {
            team_uid: binding.team_uid(),
            team_index: binding.team_index(),
            manager_uid: binding.manager_uid(),
            manager_index: binding.manager_index(),
        },
    )?;
    callback::with_guard(
        scope,
        |scope, callback_guard| {
            let routing = owner::ObservedRouting::verify(scope, callback_guard)?;
            let passive = channel::observe(scope, binding, &source)?;
            let census =
                census::PassiveNormalCensus::observe(scope, binding, &source, &passive, &routing)?;
            let envelope =
                model_shape::ModelEnvelopeShape::observe(scope, &source, &passive, &routing)?;
            let allocator = allocator::AllocatorShape::observe(scope, &routing)?;
            // SAFETY: the actual constructed dispatcher is guarded against
            // both queued and already-detached deliveries. The existing
            // normal routes belong uniquely to this APP pthread; the exact
            // projection is retained only inside this lexical guard.
            let mut owner = unsafe {
                channel::OwnedProjection::hold_after_owner_verified(
                    scope, binding, &source, &routing,
                )?
            };
            let result = owner.with_scope(|scope, projection| {
                let plan = TempoObservation::build(
                    scope,
                    &source,
                    projection,
                    &routing,
                    FramePreflight {
                        census: &census,
                        envelope: &envelope,
                        allocator: &allocator,
                    },
                    binding,
                    requested,
                )?;
                action(scope, &plan)
            });
            let released = owner.release();
            match result {
                Ok(value) => Ok((value, released)),
                Err(error) => match released {
                    Ok(()) => Err(error),
                    Err(cleanup) => Err(format!("{error}; {cleanup}")),
                },
            }
        },
        |(value, projection_release), callback_release| {
            // Both resource classes finish before publishing a receipt. A
            // submitted native event becomes Unknown if either release fails.
            let released = projection_release.and(callback_release);
            finish(value, released)
        },
    )
}

pub(in super::super) fn inspect_scope(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    requested: TempoChoice,
) -> Result<dto::Inspection, String> {
    owned_frame(
        scope,
        binding,
        requested,
        |_, plan| Ok(plan.inspection.clone()),
        |value, released| released.map(|_| value),
    )
}

pub(in super::super) struct ScopeSubmission {
    pub(in super::super) frame: FrameIdentity,
    pub(in super::super) inspection: dto::Inspection,
    pub(in super::super) attempt: super::super::tactic_event::FixedAttempt,
    pub(in super::super) evidence: Option<super::model_copy::ModelEvidence>,
}
pub(in super::super) fn submit_scope(
    scope: &mut EngineScope,
    binding: &OwnedTempoBinding,
    encoded: &super::super::tactic_event::EncodedTempoRecord,
    expected_guard: &str,
    original: Option<&dto::Receipt>,
) -> Result<ScopeSubmission, String> {
    owned_frame(
        scope,
        binding,
        encoded.requested(),
        |scope, plan| {
            if plan.inspection.guard != expected_guard {
                return Err(
                    "The complete current tactic/workflow guard differs from the inspected draft"
                        .into(),
                );
            }
            if let Some(original) = original {
                if original.direction != dto::Direction::Apply
                    || original.target != plan.inspection.target
                    || original.after != plan.inspection.before
                    || original.before != plan.inspection.after
                {
                    return Err("Normal Tempo Undo no longer matches the original complete before/after tactic values".into());
                }
            }
            let admitted = VerifiedTempoPlan::from_observation(plan)?;
            let attempt =
                super::super::tactic_event::submit_verified_plan(scope, &admitted, encoded)?;
            Ok(ScopeSubmission {
                frame: scope.frame_identity(),
                inspection: plan.inspection.clone(),
                attempt,
                evidence: None,
            })
        },
        |mut submitted, released| {
            if let Err(error) = released {
                // Native entry already happened. Resource cleanup cannot convert
                //a sent mutation into a misleading before-write rejection.
                submitted.attempt = super::super::tactic_event::FixedAttempt::Unknown(error);
            }
            Ok(submitted)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn affected_value_payload_keeps_actual_values_and_bounds_before_allocation() {
        let values = dependency_values(&[1, 2], &[3, 4], &[5]).unwrap();
        assert_eq!(&values[..4], b"FTP1");
        assert!(values.windows(2).any(|value| value == [1, 2]));
        assert_ne!(values, dependency_values(&[1, 3], &[3, 4], &[5]).unwrap());
        assert!(dependency_values(&vec![0; dto::MAX_DEPENDENCY_BYTES], &[], &[]).is_err());
    }
}
