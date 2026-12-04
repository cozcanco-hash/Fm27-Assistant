//! Trusted finite Staff scalar orchestration. UI intent is data; only fresh native
//! membership/owner inspections admit one durable, non-replayed model entry.
use super::staff_edit_protocol::{Action as NativeAction, Field, Inspection, Reply as NativeReply};
use super::*;
use fm27_core::{
    edits::{EditDirection, EditState, IndeterminateReason, OperationId, ReadbackOutcome},
    policy::WorkspacePolicy,
    staff::{StaffContext, StaffPersonUid},
    staff_bridge::StaffEditorCommand,
    staff_edits::{
        StaffAbilityPair, StaffAdapterPlan, StaffAdmission, StaffEditRequest, StaffJournalEntry,
        StaffReadback, VerifiedStaffPlan, VerifiedStaffReadback, VerifiedStaffUndo,
    },
    staff_fields::{StaffNativeEndpoints, StaffScalarField, StaffWriteKind},
    Source, Store,
};

fn native_field(field: StaffScalarField) -> Field {
    match field {
        StaffScalarField::CurrentAbility => Field::CurrentAbility,
        StaffScalarField::PotentialAbility => Field::PotentialAbility,
        StaffScalarField::CurrentReputation => Field::CurrentReputation,
        StaffScalarField::HomeReputation => Field::HomeReputation,
        StaffScalarField::WorldReputation => Field::WorldReputation,
        StaffScalarField::CoachingAttacking => Field::CoachingAttacking,
        StaffScalarField::CoachingDefending => Field::CoachingDefending,
        StaffScalarField::CoachingFitness => Field::CoachingFitness,
        StaffScalarField::JudgingPlayerAbility => Field::JudgingPlayerAbility,
        StaffScalarField::JudgingPlayerPotential => Field::JudgingPlayerPotential,
        StaffScalarField::AnalysingData => Field::AnalysingData,
        StaffScalarField::CoachingGoalkeeping => Field::CoachingGoalkeeping,
        StaffScalarField::JudgingStaffAbility => Field::JudgingStaffAbility,
        StaffScalarField::Motivating => Field::Motivating,
        StaffScalarField::PeopleManagement => Field::PeopleManagement,
        StaffScalarField::CoachingPossession => Field::CoachingPossession,
        StaffScalarField::CoachingSetPieces => Field::CoachingSetPieces,
        StaffScalarField::CoachingTactical => Field::CoachingTactical,
        StaffScalarField::CoachingTechnical => Field::CoachingTechnical,
        StaffScalarField::Determination => Field::Determination,
    }
}
fn same_capture(a: &CapturedContext, b: &CapturedContext) -> bool {
    a.peer == b.peer
        && a.session_id == b.session_id
        && a.fingerprint == b.fingerprint
        && a.roster_revision == b.roster_revision
        && a.captured_at == b.captured_at
}
fn invalid(message: &str) -> fm27_core::Error {
    fm27_core::Error::Invalid(message.into())
}
fn pair(current: i16, potential: i16) -> StaffAbilityPair {
    // Native protocol validation already requires both positive 1..=200.
    StaffAbilityPair {
        current_ability: current as u16,
        potential_ability: potential as u16,
    }
}
fn redacted(entry: &StaffJournalEntry) -> Value {
    json!({"operationId":entry.operation_id,"state":entry.state,"direction":entry.direction,
        "undoOf":entry.undo_of,"indeterminateReason":entry.indeterminate_reason,
        "request":{"context":entry.request.context,"personUid":entry.request.person_uid,
        "personName":entry.request.person_name,"field":entry.request.field},"redacted":true,
        "unit":entry.request.field.unit(),"undoScope":entry.request.field.undo_scope(),"undo":null,
        "workflowNote":entry.request.field.workflow_note()})
}

/// Lock order matches public Staff reading: Store -> admission -> capture.
/// These short synchronous guards never cross native or async work.
fn current_fence(shared: &Shared, captured: &CapturedContext) -> fm27_core::Result<()> {
    with_current_fence(shared, captured, || Ok(()))
}
fn with_current_fence<T>(
    shared: &Shared,
    captured: &CapturedContext,
    action: impl FnOnce() -> fm27_core::Result<T>,
) -> fm27_core::Result<T> {
    let admission = shared
        .admission
        .lock()
        .map_err(|_| invalid("Oyun oturumu kullanılamıyor."))?;
    if admission.as_ref().is_none_or(|active| {
        active.peer != captured.peer || active.session_id != captured.session_id
    }) {
        return Err(invalid("Personel işleminin oyun bağlantısı değişti."));
    }
    let current = shared
        .captured_context
        .lock()
        .map_err(|_| invalid("Kadro bağlamı kullanılamıyor."))?;
    if current
        .as_ref()
        .is_none_or(|value| !same_capture(value, captured))
    {
        return Err(invalid("Personel işleminin kadro bağlamı değişti."));
    }
    action()
}

fn project(
    store: &Store,
    shared: &Shared,
    host: &str,
    entry: &StaffJournalEntry,
) -> fm27_core::Result<Value> {
    let admission = shared
        .admission
        .lock()
        .map_err(|_| invalid("Oyun oturumu kullanılamıyor."))?;
    let current = shared
        .captured_context
        .lock()
        .map_err(|_| invalid("Kadro bağlamı kullanılamıyor."))?;
    let context = &entry.request.context;
    let actual = current.as_ref().is_some_and(|capture| {
        context.host_instance == host
            && context.session_id == session_digest(&capture.session_id)
            && context.context_fingerprint == capture.fingerprint
            && store.snapshot().source == Source::Live
            && store.roster_revision() == capture.roster_revision
            && store.snapshot().captured_at == capture.captured_at
            && admission.as_ref().is_some_and(|active| {
                active.peer == capture.peer && active.session_id == capture.session_id
            })
    });
    let mut value = if actual {
        store.project_staff_edit(entry)?
    } else {
        redacted(entry)
    };
    value["undo"] = Value::Null;
    if actual {
        if let Some(capture) = current.as_ref() {
            // The original owner IDs are not inferred anew. Candidate checks
            // exact same world plus the Store's authenticated capture lineage;
            // this is advisory only, never native mutation authority.
            let mut context = entry.request.context.clone();
            context.capture_revision = capture.roster_revision.clone();
            context.workspace_scope = store.workspace_policy().scope;
            if store
                .staff_undo_candidate(&entry.operation_id, &context)
                .is_ok()
            {
                value["undo"] = json!({"operationId":entry.operation_id,"personUid":entry.request.person_uid,"rosterRevision":capture.roster_revision});
            }
        }
    }
    Ok(value)
}

struct Prepared {
    plan: VerifiedStaffPlan,
    captured: CapturedContext,
}

impl LiveGame {
    async fn exchange_staff_edit(
        &self,
        action: &NativeAction,
        captured: &CapturedContext,
    ) -> Result<NativeReply> {
        // Do not publish a new command using a capture already revoked by the
        // host. The IPC worker additionally binds Work to the exact session;
        // the native model still revalidates its own pinned load/owner guard.
        current_fence(&self.shared, captured).map_err(|error| error.to_string())?;
        let reply = self
            .enqueue_captured_request(action.request()?, captured)
            .await?;
        if reply.peer != captured.peer || reply.session_id != captured.session_id {
            return Err("Personel yanıtı farklı bir oyun bağlantısına ait.".into());
        }
        current_fence(&self.shared, captured).map_err(|error| error.to_string())?;
        let bytes = self
            .unwrap_response(&reply)
            .map_err(|error| {
                self.record_error(&error);
                "Personel işlemi bu oyun durumunda tamamlanamadı. Yeni bir değişiklik göndermeden durumunu kontrol et.".to_owned()
            })?
            .ok_or("Personel yanıtı bulunamadı.")?;
        NativeReply::parse(bytes)
    }

    async fn inspect_staff_pair(
        &self,
        person: StaffPersonUid,
        field: StaffScalarField,
        captured: &CapturedContext,
    ) -> Result<Inspection> {
        let before = self.probe_context().await?;
        if !captured.matches(&before) {
            return Err("Personel okunmadan önce kariyer veya takım değişti.".into());
        }
        let action = NativeAction::Inspect {
            person_uid: person.get(),
            field: native_field(field),
        };
        let NativeReply::Inspected {
            inspection: first, ..
        } = self.exchange_staff_edit(&action, captured).await?
        else {
            return Err("Bu personelin alanları bu oyun durumunda doğrulanamadı.".into());
        };
        let NativeReply::Inspected {
            inspection: second, ..
        } = self.exchange_staff_edit(&action, captured).await?
        else {
            return Err("Personelin ikinci bağımsız okuması tamamlanamadı.".into());
        };
        let after = self.probe_context().await?;
        if first != second
            || !captured.matches(&after)
            || second.context_fingerprint != captured.fingerprint
            || second.person_uid != person.get()
            || second.field != native_field(field)
            || !second.can_edit
        {
            return Err(
                "Personelin tam durumu veya kulüp bağları bağımsız okumalar arasında değişti."
                    .into(),
            );
        }
        second.validate()?;
        Ok(*second)
    }

    async fn staff_policy(
        &self,
        captured: &CapturedContext,
        forward: bool,
    ) -> Result<WorkspacePolicy> {
        let expected = captured.clone();
        let shared = self.shared.clone();
        self.assistant
            .read(move |store| {
                with_current_fence(&shared, &expected, || {
                    store.require_current_observation()?;
                    if forward {
                        store.require_staff_scalar_editor()?;
                    }
                    if store.snapshot().source != Source::Live
                        || store.roster_revision() != expected.roster_revision
                        || store.snapshot().captured_at != expected.captured_at
                    {
                        return Err(invalid(
                            "Personel düzenlemesi için güncel canlı oyun kadrosu gerekli.",
                        ));
                    }
                    Ok(store.workspace_policy())
                })
            })
            .await
            .map_err(|error| error.to_string())
    }

    fn staff_context(
        &self,
        captured: &CapturedContext,
        policy: &WorkspacePolicy,
        inspection: &Inspection,
    ) -> StaffContext {
        StaffContext {
            host_instance: self.host_instance.clone(),
            session_id: session_digest(&captured.session_id),
            context_fingerprint: inspection.context_fingerprint.clone(),
            capture_revision: captured.roster_revision.clone(),
            workspace_scope: policy.scope.clone(),
            manager_uid: inspection.manager_uid,
            team_uid: inspection.team_uid,
            club_uid: inspection.club_uid,
        }
    }

    async fn staff_public_status(&self, id: OperationId, seal: bool) -> Result<Value> {
        let shared = self.shared.clone();
        let host = self.host_instance.clone();
        self.assistant
            .read(move |store| {
                let entry = if seal {
                    store.lookup_staff_edit_or_seal(&id)?
                } else {
                    store.staff_edit(&id)?
                };
                match entry {
                    Some(entry) => Ok(json!({"entry":project(store,&shared,&host,&entry)?})),
                    None => Ok(json!({"state":"absent","operationId":id,"sealed":seal})),
                }
            })
            .await
            .map_err(|error| error.to_string())
    }

    pub async fn staff_edit_action(self: &Arc<Self>, command: StaffEditorCommand) -> Result<Value> {
        command.validate().map_err(|error| error.to_string())?;
        match command {
            StaffEditorCommand::Status { operation_id } => {
                self.staff_public_status(operation_id, true).await
            }
            StaffEditorCommand::Journal {
                roster_revision,
                person_uid,
            } => {
                let shared = self.shared.clone();
                let host = self.host_instance.clone();
                self.assistant
                    .read(move |store| {
                        let captured = shared
                            .captured_context
                            .lock()
                            .map_err(|_| invalid("Kadro bağlamı kullanılamıyor."))?
                            .clone()
                            .ok_or_else(|| invalid("Önce Load Game ile güncel kariyeri oku."))?;
                        current_fence(&shared, &captured)?;
                        if store.snapshot().source != Source::Live
                            || captured.roster_revision != roster_revision
                            || store.roster_revision() != roster_revision
                            || store.snapshot().captured_at != captured.captured_at
                        {
                            return Err(invalid("Personel günlüğü güncel kadroyla eşleşmiyor."));
                        }
                        let entries = store
                            .staff_edits(100)?
                            .iter()
                            .filter(|entry| {
                                let context = &entry.request.context;
                                entry.request.person_uid == person_uid
                                    && context.host_instance == host
                                    && context.session_id == session_digest(&captured.session_id)
                                    && context.context_fingerprint == captured.fingerprint
                                    && context.workspace_scope == store.workspace_policy().scope
                            })
                            .map(|entry| project(store, &shared, &host, entry))
                            .collect::<fm27_core::Result<Vec<_>>>()?;
                        Ok(json!({"entries":entries}))
                    })
                    .await
                    .map_err(|error| error.to_string())
            }
            StaffEditorCommand::Inspect {
                roster_revision,
                person_uid,
                field,
            } => {
                let _operation = self.operation.lock().await;
                let _busy = Busy::new(&self.shared.busy);
                let _roster = self
                    .assistant
                    .game_edit_permit()
                    .map_err(|error| error.to_string())?;
                let captured = self.edit_capture_context()?;
                if captured.roster_revision != roster_revision {
                    return Err("Kadro yenilendi; personeli yeniden incele.".into());
                }
                let policy = self.staff_policy(&captured, true).await?;
                let inspection = self
                    .inspect_staff_pair(person_uid, field, &captured)
                    .await?;
                let context = self.staff_context(&captured, &policy, &inspection);
                context.validate().map_err(|error| error.to_string())?;
                let shared = self.shared.clone();
                self.assistant.read(move|store|with_current_fence(&shared,&captured,||{
                    store.require_current_observation()?;store.require_staff_scalar_editor()?;
                    if store.workspace_policy()!=policy || store.roster_revision()!=context.capture_revision
                        || store.snapshot().finances.as_ref().is_some_and(|finance|finance.club_id!=context.club_uid) {
                        return Err(invalid("Personel okunurken kadro veya bilgi tercihleri değişti."));
                    }
                    Ok(json!({"state":"inspected","inspection":{"context":context,"personUid":person_uid,
                        "personName":inspection.person_name,"field":field,"guard":inspection.guard,"value":inspection.value,
                        "currentAbility":inspection.current_ability,"potentialAbility":inspection.potential_ability,
                        "unit":field.unit(),"min":field.minimum(),"max":field.maximum(),"canEdit":true}}))
                })).await.map_err(|error|error.to_string())
            }
            command @ (StaffEditorCommand::Apply { .. } | StaffEditorCommand::Undo { .. }) => {
                if let Some(value) = self.staff_duplicate(&command).await? {
                    return Ok(value);
                }
                let game = self.clone();
                let (send, receive) = tokio::sync::oneshot::channel();
                tokio::spawn(async move {
                    game.staff_mutation_worker(command, send).await;
                });
                receive.await.map_err(|_|"Personel isteğinin durumu okunamadı; aynı isteği tekrar uygulama, durumunu kontrol et.".to_owned())?
            }
        }
    }

    async fn staff_duplicate(&self, command: &StaffEditorCommand) -> Result<Option<Value>> {
        let command = command.clone();
        let shared = self.shared.clone();
        let host = self.host_instance.clone();
        self.assistant
            .read(move |store| {
                let id = match &command {
                    StaffEditorCommand::Apply { operation_id, .. }
                    | StaffEditorCommand::Undo { operation_id, .. } => operation_id,
                    _ => return Ok(None),
                };
                let Some(entry) = store.staff_edit(id)? else {
                    return Ok(None);
                };
                let same = match &command {
                    StaffEditorCommand::Apply { request, guard, .. } => {
                        entry.direction == EditDirection::Apply
                            && entry.request == **request
                            && entry.guard == *guard
                    }
                    StaffEditorCommand::Undo {
                        undo_of,
                        roster_revision,
                        person_uid,
                        ..
                    } => {
                        entry.direction == EditDirection::Undo
                            && entry.undo_of.as_ref() == Some(undo_of)
                            && entry.request.person_uid == *person_uid
                            && entry.request.context.capture_revision == *roster_revision
                    }
                    _ => false,
                };
                if !same {
                    return Err(invalid(
                        "Bu personel işlem kimliği başka bir isteğe ait; tekrar gönderilmedi.",
                    ));
                }
                Ok(Some(json!({"entry":project(store,&shared,&host,&entry)?})))
            })
            .await
            .map_err(|error| error.to_string())
    }

    async fn prepare_staff_mutation(
        &self,
        command: &StaffEditorCommand,
    ) -> Result<(Prepared, Option<OperationId>, OperationId)> {
        let captured = self.edit_capture_context()?;
        let forward = matches!(command, StaffEditorCommand::Apply { .. });
        let policy = self.staff_policy(&captured, forward).await?;
        let (id, person, field, requested, requested_raw, undo_of, client) = match command {
            StaffEditorCommand::Apply {
                operation_id,
                request,
                guard,
            } => {
                if request.context.capture_revision != captured.roster_revision {
                    return Err("Kadro yenilendi; personeli yeniden incele.".into());
                }
                (
                    operation_id.clone(),
                    request.person_uid,
                    request.field,
                    request.requested_after,
                    None,
                    None,
                    Some((request.clone(), guard.clone())),
                )
            }
            StaffEditorCommand::Undo {
                operation_id,
                undo_of,
                roster_revision,
                person_uid,
            } => {
                if *roster_revision != captured.roster_revision {
                    return Err("Kadro yenilendi; geri alma geçmişini yeniden aç.".into());
                }
                let original_id = undo_of.clone();
                let original = self
                    .assistant
                    .read(move |store| {
                        store
                            .staff_edit(&original_id)?
                            .ok_or_else(|| invalid("Personel geri alma kaynağı bulunamadı."))
                    })
                    .await
                    .map_err(|error| error.to_string())?;
                if original.request.person_uid != *person_uid {
                    return Err("Geri alma seçilen personele ait değil.".into());
                }
                let original_raw = original
                    .readback
                    .as_ref()
                    .and_then(|actual| actual.native_before)
                    .ok_or("Özgün personel işleminin kesin başlangıç değeri bulunamadı.")?;
                (
                    operation_id.clone(),
                    *person_uid,
                    original.request.field,
                    original.request.expected_before,
                    Some(original_raw),
                    Some(undo_of.clone()),
                    None,
                )
            }
            _ => return Err("Personel değişikliği bekleniyordu.".into()),
        };
        let inspection = self.inspect_staff_pair(person, field, &captured).await?;
        let context = self.staff_context(&captured, &policy, &inspection);
        let before = pair(inspection.current_ability, inspection.potential_ability);
        let mut after = before;
        match field {
            StaffScalarField::CurrentAbility => after.current_ability = requested,
            StaffScalarField::PotentialAbility => after.potential_ability = requested,
            StaffScalarField::CurrentReputation
            | StaffScalarField::HomeReputation
            | StaffScalarField::WorldReputation
            | StaffScalarField::CoachingAttacking
            | StaffScalarField::CoachingDefending
            | StaffScalarField::CoachingFitness
            | StaffScalarField::JudgingPlayerAbility
            | StaffScalarField::JudgingPlayerPotential
            | StaffScalarField::AnalysingData
            | StaffScalarField::CoachingGoalkeeping
            | StaffScalarField::JudgingStaffAbility
            | StaffScalarField::Motivating
            | StaffScalarField::PeopleManagement
            | StaffScalarField::CoachingPossession
            | StaffScalarField::CoachingSetPieces
            | StaffScalarField::CoachingTactical
            | StaffScalarField::CoachingTechnical
            | StaffScalarField::Determination => {}
        }
        let request = StaffEditRequest {
            context,
            person_uid: person,
            person_name: inspection.person_name,
            field,
            expected_before: inspection.value as u16,
            requested_after: requested,
        };
        let after_raw = match requested_raw {
            Some(raw) => raw,
            None => field
                .encode_native(requested)
                .map_err(|error| error.to_string())?,
        };
        let write_kind = if inspection.codec.is_some() && after_raw % 5 != 0 {
            StaffWriteKind::OriginalAttributeByte
        } else {
            StaffWriteKind::NormalModelSetter
        };
        let native_endpoints = if let Some(codec) = inspection.codec {
            Some(StaffNativeEndpoints {
                codec,
                before: inspection.native_value,
                after: after_raw,
                write_kind,
            })
        } else {
            if field.encode_native(request.expected_before).ok() != Some(inspection.native_value)
                || field.encode_native(requested).ok() != Some(after_raw)
            {
                return Err("Personelin özgün yerel değeri kayıpsız geri alınamıyor.".into());
            }
            None
        };
        if client
            .as_ref()
            .is_some_and(|(expected, guard)| **expected != request || *guard != inspection.guard)
        {
            return Err(
                "Personel incelemesinden sonra değerler veya hedef değişti; yeniden incele.".into(),
            );
        }
        let plan = StaffAdapterPlan {
            request,
            policy,
            guard: inspection.guard,
            before_pair: before,
            after_pair: after,
            native_endpoints,
        };
        // Actual 2x native inspections + authenticated context above mint this
        // non-deserializable capability; no caller or historical row does so.
        let verified =
            VerifiedStaffPlan::from_adapter(plan, |_| Ok(())).map_err(|error| error.to_string())?;
        Ok((
            Prepared {
                plan: verified,
                captured,
            },
            undo_of,
            id,
        ))
    }

    async fn staff_mutation_worker(
        self: Arc<Self>,
        command: StaffEditorCommand,
        send: tokio::sync::oneshot::Sender<Result<Value>>,
    ) {
        let _operation = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let _roster = match self.assistant.game_edit_permit() {
            Ok(permit) => permit,
            Err(error) => {
                let _ = send.send(Err(error.to_string()));
                return;
            }
        };
        // A duplicate queued behind another worker still never enters Native.
        match self.staff_duplicate(&command).await {
            Ok(Some(value)) => {
                let _ = send.send(Ok(value));
                return;
            }
            Err(error) => {
                let _ = send.send(Err(error));
                return;
            }
            Ok(None) => {}
        }
        let (prepared, undo_of, id) = match self.prepare_staff_mutation(&command).await {
            Ok(value) => value,
            Err(error) => {
                let _ = send.send(Err(error));
                return;
            }
        };
        let captured = prepared.captured.clone();
        let shared = self.shared.clone();
        let host = self.host_instance.clone();
        let prepare_capture = captured.clone();
        let admission = self
            .assistant
            .read(move |store| {
                let (entry, fresh) = with_current_fence(&shared, &prepare_capture, || {
                    if store.workspace_policy() != prepared.plan.plan().policy {
                        return Err(invalid("Personel izinleri değişti; yeniden incele."));
                    }
                    let admitted = if let Some(original) = undo_of {
                        let undo = VerifiedStaffUndo::from_adapter(
                            original.clone(),
                            &prepared.plan,
                            |_| Ok(()),
                        )?;
                        store.prepare_staff_undo_once(id, &original, &prepared.plan, &undo)?
                    } else {
                        store.prepare_staff_edit_once(id, &prepared.plan)?
                    };
                    Ok(match admitted {
                        StaffAdmission::Fresh(pending) => (pending.entry().clone(), true),
                        StaffAdmission::Existing(entry) => (*entry, false),
                    })
                })?;
                // A publication failure after COMMIT must not strand a fresh
                // durable intent before the worker can reconcile its outcome.
                // Reveal only opaque/public metadata if privacy projection is
                // unavailable; the native path below still checks admission.
                let public = json!({"entry":project(store,&shared,&host,&entry).unwrap_or_else(|_|redacted(&entry))});
                Ok((entry, fresh, public))
            })
            .await
            .map_err(|error| error.to_string());
        let (entry, fresh, public) = match admission {
            Ok(value) => value,
            Err(error) => {
                let _ = send.send(Err(error));
                return;
            }
        };
        let _ = send.send(Ok(public));
        if !fresh {
            return;
        }
        let operation_id = entry.operation_id.clone();
        let outcome = self.run_staff_native(entry, captured).await;
        if let Err(error) = outcome {
            self.record_error(&error);
            let _ = self
                .assistant
                .read(move |store| {
                    // Every failure after durable admission is conservative. A lost
                    // network response never grants permission to call Apply again.
                    if store.staff_edit(&operation_id)?.is_some_and(|entry| {
                        matches!(entry.state, EditState::Pending | EditState::Indeterminate)
                    }) {
                        store.mark_staff_edit_indeterminate(
                            &operation_id,
                            IndeterminateReason::UnknownNativeOutcome,
                        )?;
                    }
                    Ok(())
                })
                .await;
        }
    }

    async fn run_staff_native(
        &self,
        entry: StaffJournalEntry,
        captured: CapturedContext,
    ) -> Result<()> {
        let plan = entry.plan();
        plan.validate().map_err(|error| error.to_string())?;
        let expected_native = plan.native_before().map_err(|error| error.to_string())?;
        let requested_native = plan.native_after().map_err(|error| error.to_string())?;
        let action = if plan.write_kind() == StaffWriteKind::OriginalAttributeByte {
            NativeAction::RestoreOriginalAttribute {
                operation_id: entry.operation_id.clone(),
                undo_of: entry
                    .undo_of
                    .clone()
                    .ok_or("Personel geri almasının özgün işlemi eksik.")?,
                guard: entry.guard.clone(),
            }
        } else {
            NativeAction::Apply {
                operation_id: entry.operation_id.clone(),
                person_uid: entry.request.person_uid.get(),
                field: native_field(entry.request.field),
                guard: entry.guard.clone(),
                expected_native,
                requested_native,
                codec: plan.codec(),
                undo_of: entry.undo_of.clone(),
            }
        };
        // This is the sole Apply. All later exchanges carry only Status.
        let mut reply = self.exchange_staff_edit(&action, &captured).await?;
        let deadline = Instant::now() + Duration::from_secs(75);
        while matches!(reply, NativeReply::Pending { .. }) && Instant::now() < deadline {
            if reply.operation_id() != Some(&entry.operation_id) {
                return Err("Personel işlem kimliği eşleşmiyor.".into());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            reply = self
                .exchange_staff_edit(
                    &NativeAction::Status {
                        operation_id: entry.operation_id.clone(),
                        undo_of: entry.undo_of.clone(),
                    },
                    &captured,
                )
                .await?;
        }
        if reply.operation_id() != Some(&entry.operation_id) {
            return Err("Personel alındısı farklı bir işlem kimliğine ait.".into());
        }
        if reply.undo_of() != entry.undo_of.as_ref()
            || reply
                .write_kind()
                .is_some_and(|kind| kind != plan.write_kind())
        {
            return Err(
                "Personel alındısının geri alma kaynağı veya yazma yolu eşleşmiyor.".into(),
            );
        }
        let readback=match reply {
            NativeReply::Confirmed{receipt,..}=>{
                if receipt.person_uid!=entry.request.person_uid.get() || receipt.person_name!=entry.request.person_name
                    || receipt.field!=native_field(entry.request.field) || receipt.guard!=entry.guard
                    || receipt.context_fingerprint!=entry.request.context.context_fingerprint
                    || receipt.manager_uid!=entry.request.context.manager_uid || receipt.team_uid!=entry.request.context.team_uid
                    || receipt.club_uid!=entry.request.context.club_uid || receipt.before!=entry.request.expected_before as i16
                    || receipt.after!=entry.request.requested_after as i16
                    || receipt.native_before!=expected_native
                    || receipt.native_after!=requested_native || receipt.codec!=plan.codec()
                    || pair(receipt.current_ability_before,receipt.potential_ability_before)!=entry.before_pair
                    || pair(receipt.current_ability_after,receipt.potential_ability_after)!=entry.after_pair {
                    return Err("Personel alındısı özgün tam değişiklikle eşleşmiyor.".into());
                }
                StaffReadback{operation_id:entry.operation_id.clone(),context:entry.request.context.clone(),
                    person_uid:entry.request.person_uid,person_name:receipt.person_name,field:entry.request.field,guard:receipt.guard,
                    before:Some(receipt.before as u16),after:Some(receipt.after as u16),native_before:Some(receipt.native_before),
                    native_after:Some(receipt.native_after),before_pair:Some(pair(receipt.current_ability_before,receipt.potential_ability_before)),
                    codec:receipt.codec,write_kind:plan.write_kind(),
                    after_pair:Some(pair(receipt.current_ability_after,receipt.potential_ability_after)),independent_readback:true,
                    undo_scope:entry.request.field.undo_scope(),outcome:ReadbackOutcome::Applied}
            }
            NativeReply::RejectedBeforeWrite{root_removed:true,..}|NativeReply::Absent{sealed:true,..}=>{
                // No baseline is invented from the journal. These actual fresh
                // native inspections must independently show the unchanged pair.
                let observed=self.inspect_staff_pair(entry.request.person_uid,entry.request.field,&captured).await?;
                if observed.person_name!=entry.request.person_name || observed.manager_uid!=entry.request.context.manager_uid
                    || observed.team_uid!=entry.request.context.team_uid || observed.club_uid!=entry.request.context.club_uid
                    || observed.guard!=entry.guard || pair(observed.current_ability,observed.potential_ability)!=entry.before_pair
                    || observed.value!=entry.request.expected_before as i16
                    || observed.native_value!=expected_native || observed.codec!=plan.codec() {
                    return Err("Yazma öncesi ret sonrasında personelin tam başlangıç durumu doğrulanamadı.".into());
                }
                let actual_pair=pair(observed.current_ability,observed.potential_ability);
                StaffReadback{operation_id:entry.operation_id.clone(),context:entry.request.context.clone(),person_uid:entry.request.person_uid,
                    person_name:observed.person_name,field:entry.request.field,guard:observed.guard,before:Some(observed.value as u16),
                    after:Some(observed.value as u16),native_before:Some(observed.native_value),native_after:Some(observed.native_value),
                    codec:observed.codec,write_kind:plan.write_kind(),
                    before_pair:Some(actual_pair),after_pair:Some(actual_pair),independent_readback:true,
                    undo_scope:entry.request.field.undo_scope(),outcome:ReadbackOutcome::RejectedBeforeWrite}
            }
            _=>return Err("Personel işleminin yerel sonucu kesinleşmedi. İstek tekrar gönderilmedi; FM27 tamamen yeniden açılana kadar yeni düzenleme yapma.".into()),
        };
        let after = self.probe_context().await?;
        if !captured.matches(&after) {
            return Err("Personel sonucu doğrulanırken kariyer veya takım değişti.".into());
        }
        let current = entry.request.context.clone();
        let verified = VerifiedStaffReadback::from_adapter(readback, &current, |_| Ok(()))
            .map_err(|error| error.to_string())?;
        let shared = self.shared.clone();
        let expected = captured.clone();
        let confirmed = self
            .assistant
            .read(move |store| {
                with_current_fence(&shared, &expected, || {
                    store.record_staff_edit_readback(&verified)
                })
            })
            .await
            .map_err(|error| error.to_string())?;
        if matches!(confirmed.state, EditState::Confirmed | EditState::Rejected) {
            self.shared
                .status
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .last_capture = None;
            // The actual authoritative capture is the only way to clear Dirty.
            // It never substitutes receipt values for a game snapshot.
            if let Err(error) = self.capture_locked(Some(captured), true).await {
                self.record_error(&error);
            }
        }
        Ok(())
    }
}
