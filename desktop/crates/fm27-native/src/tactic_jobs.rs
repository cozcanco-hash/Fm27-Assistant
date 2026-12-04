//! Bounded process-lifetime native once/status registry. Durable intent lives
//! in the trusted host journal. A status miss seals the ID before returning;
//! no uncertain mutation is resent or restarted, including after RPC timeout.
use super::{tactic_edit::*, tactic_event, tactic_read, tactic_tempo};
use crate::{
    engine_queue::{self, FrameIdentity},
    record_resolver::VerifiedNativeImage,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    time::Duration,
};

#[derive(Clone)]
struct Recovery {
    inspection: Inspection,
    first_frame: FrameIdentity,
    direction: Direction,
    undo_of: Option<String>,
    model: tactic_tempo::ModelEvidence,
}
struct Entry {
    request: Option<Action>,
    reply: Reply,
    undone: bool,
    context: Option<String>,
    recovery: Option<Recovery>,
    worker_running: bool,
    recovery_attempts: u8,
}
#[derive(Default)]
struct Registry {
    entries: BTreeMap<String, Entry>,
    active: Option<String>,
    latest: BTreeMap<String, Vec<String>>,
    // One unused inverse attempt per admitted Apply. Absent-status seals and
    // later forward actions cannot spend these slots. A consumed failed Undo
    // keeps its own sealed ID; this finite budget never promises unlimited
    // new inverse attempts or recycles an earlier ID.
    reserved_inverses: BTreeSet<String>,
}
static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
fn registry() -> &'static Mutex<Registry> {
    REGISTRY.get_or_init(|| Mutex::new(Registry::default()))
}
fn reason(mut value: String) -> String {
    if value.len() > 1024 {
        let at = value
            .char_indices()
            .map(|(at, _)| at)
            .take_while(|at| *at <= 1024)
            .last()
            .unwrap_or(0);
        value.truncate(at);
    }
    value
}
fn require_capacity(state: &Registry, additional: usize) -> Result<(), String> {
    state
        .entries
        .len()
        .checked_add(state.reserved_inverses.len())
        .and_then(|claimed| claimed.checked_add(additional))
        .filter(|claimed| *claimed <= MAX_OPERATION_IDS)
        .map(|_| ())
        .ok_or_else(|| "Normal tactic history has no unreserved operation capacity; no ID or inverse slot was reused".into())
}
fn status(state: &mut Registry, id: &str) -> Result<Reply, String> {
    if let Some(entry) = state.entries.get(id) {
        return Ok(entry.reply.clone());
    }
    require_capacity(state, 1)?;
    let reply = Reply::Absent {
        operation_id: id.into(),
        sealed: true,
    };
    state.entries.insert(
        id.into(),
        Entry {
            request: None,
            reply: reply.clone(),
            undone: false,
            context: None,
            recovery: None,
            worker_running: false,
            recovery_attempts: 0,
        },
    );
    Ok(reply)
}
fn finish(id: &str, reply: Reply, recovery: Option<Recovery>) {
    let Ok(mut state) = registry().lock() else {
        return;
    };
    if state
        .entries
        .get(id)
        .is_some_and(|entry| matches!(entry.reply, Reply::Confirmed { .. }))
    {
        return;
    }
    if matches!(reply, Reply::RejectedBeforeWrite { .. }) {
        // No target event was entered; this Apply no longer needs an inverse.
        // For Undo the original credit was already consumed at admission.
        state.reserved_inverses.remove(id);
    }
    if let Reply::Confirmed { receipt, .. } = &reply {
        match receipt.direction {
            Direction::Apply => {
                state
                    .latest
                    .entry(receipt.target.tactic_id.clone())
                    .or_default()
                    .push(id.into());
            }
            Direction::Undo => {
                if let Some(original) = receipt.undo_of.as_ref() {
                    if let Some(entry) = state.entries.get_mut(original) {
                        entry.undone = true;
                    }
                    if let Some(stack) = state.latest.get_mut(&receipt.target.tactic_id) {
                        if stack.last() == Some(original) {
                            stack.pop();
                        }
                    }
                }
            }
        }
    }
    // Unknown keeps the mutation gate closed. No new ID is a back door for
    //replaying an unresolved write. Independent status never submits an event.
    if !matches!(reply, Reply::Unknown { .. }) && state.active.as_deref() == Some(id) {
        state.active = None;
    }
    if let Some(entry) = state.entries.get_mut(id) {
        entry.reply = reply;
        entry.worker_running = false;
        entry.recovery = recovery;
    }
}

fn bind_context(id: &str, context: &str) -> Result<(), String> {
    let mut state = registry()
        .lock()
        .map_err(|_| "Normal Tempo registry is unavailable")?;
    if state.active.as_deref() != Some(id) {
        return Err("Normal Tempo operation is no longer the active once-only admission".into());
    }
    let entry = state
        .entries
        .get_mut(id)
        .ok_or("Normal Tempo admission is missing")?;
    if entry
        .context
        .as_deref()
        .is_some_and(|value| value != context)
    {
        return Err("Normal Tempo operation changed its authenticated world context".into());
    }
    entry.context = Some(context.into());
    Ok(())
}

/// Called only with two equal actual current-anchor observations, never a
///wire-supplied context. Missing callback handoffs or a running worker cannot
///be retired merely because the host lost its own capture context.
pub(super) fn observe_context(context: &str) -> Result<(), String> {
    let mut state = registry().lock().map_err(|_| "normalTacticUnresolved")?;
    let retire = state
        .active
        .as_ref()
        .and_then(|id| state.entries.get(id))
        .is_some_and(|entry| {
            retirement_allowed(
                entry.worker_running,
                entry.recovery.is_some(),
                matches!(entry.reply, Reply::Unknown { .. }),
                entry.context.as_deref(),
                context,
            )
        });
    if retire {
        state.active = None;
    }
    Ok(())
}
fn retirement_allowed(
    worker_running: bool,
    typed_callback_complete: bool,
    unknown: bool,
    previous: Option<&str>,
    current: &str,
) -> bool {
    !worker_running
        && typed_callback_complete
        && unknown
        && previous.is_some_and(|old| old != current)
}

/// Capture remains provisional while a once-only mutation is pending or
///unresolved. Generic context and current-choice inspection stay available.
pub(super) fn capture_allowed() -> Result<(), String> {
    if super::tactic_tempo::resources_unresolved() {
        return Err("normalTacticUnresolved".into());
    }
    let state = registry().lock().map_err(|_| "normalTacticUnresolved")?;
    if state.active.is_some() {
        Err("normalTacticUnresolved".into())
    } else {
        Ok(())
    }
}

fn recover_status(id: &str) -> Result<Reply, String> {
    let mut state = registry()
        .lock()
        .map_err(|_| "Normal Tempo registry is unavailable")?;
    let reply = status(&mut state, id)?;
    let current_operation = state.active.as_deref() == Some(id);
    let recovery = state.entries.get_mut(id).and_then(|entry| {
        if !current_operation
            || entry.worker_running
            || entry.recovery_attempts >= 3
            || !matches!(entry.reply, Reply::Unknown { .. })
        {
            return None;
        }
        let recovery = entry.recovery.clone()?;
        entry.worker_running = true;
        entry.recovery_attempts += 1;
        Some(recovery)
    });
    drop(state);
    if let Some(recovery) = recovery {
        let worker_id = id.to_owned();
        let spawn = std::thread::Builder::new().name("fm27-normal-tempo-readback".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                readback(&recovery.inspection, recovery.first_frame, recovery.direction, recovery.undo_of.clone(), &recovery.model)
            }));
            let reply = match result {
                Ok(Ok(receipt)) => Reply::Confirmed { operation_id: worker_id.clone(), receipt },
                Ok(Err(error)) => Reply::Unknown { operation_id: worker_id.clone(), reason: reason(error) },
                Err(_) => Reply::Unknown { operation_id: worker_id.clone(), reason: "Independent normal Tempo readback did not complete; no event was replayed".into() },
            };
            finish(&worker_id, reply, Some(recovery));
        });
        if spawn.is_err() {
            if let Ok(mut state) = registry().lock() {
                if let Some(entry) = state.entries.get_mut(id) {
                    entry.worker_running = false;
                }
            }
        }
    }
    Ok(reply)
}

fn acquire_capture(
    requested: tactic_tempo::TempoChoice,
) -> Result<(Inspection, FrameIdentity, tactic_tempo::CompleteModelImage), String> {
    let mut lease = tactic_read::edit_lease(requested)?;
    let binding = lease.prepared.binding.clone();
    let load_lease = lease.prepared.load_lease.clone();
    let (reply, receiver) = mpsc::sync_channel(1);
    let image = VerifiedNativeImage::current()?;
    let result = engine_queue::call(image, move |scope| {
        scope.bind_load_lease(load_lease)?;
        let result = tactic_tempo::inspect_scope_with_model(scope, &binding, requested)
            .map(|value| (value.inspection, scope.frame_identity(), value.model));
        let _ = reply.send(result);
        Ok(json!({"normalTempoReadCompleted":true}))
    });
    let released = lease.release();
    result?;
    let value = receiver
        .recv_timeout(Duration::from_secs(1))
        .map_err(|_| "Normal Tempo capture handoff is unavailable")??;
    released?;
    Ok(value)
}

fn readback(
    submitted: &Inspection,
    first_frame: FrameIdentity,
    direction: Direction,
    undo_of: Option<String>,
    model: &tactic_tempo::ModelEvidence,
) -> Result<Receipt, String> {
    let requested = tactic_tempo::TempoChoice::from_option_id(submitted.after.selection.option_id)?;
    let mut last = "Normal tactic storage has not yet confirmed the submitted values".to_owned();
    // Fixed read-only polling after the once-only event. Every attempt opens
    //a fresh owned binding and a distinct engine callback; no roster capture
    //or mutation is repeated.
    for attempt in 0..5 {
        match acquire_capture(requested) {
            Ok((observed, frame, actual_model)) => {
                if frame == first_frame {
                    return Err("Normal Tempo readback reused its submission callback".into());
                }
                if observed.target != submitted.target
                    || observed.selectable_options != submitted.selectable_options
                    || observed.workflow_before.club_id != submitted.workflow_before.club_id
                {
                    return Err(
                        "Normal Tempo target/world/Club changed before independent stored readback"
                            .into(),
                    );
                }
                if observed.before == submitted.after {
                    if !model.confirms(&actual_model) {
                        return Err("The independently observed complete actual H model differs from the original prepared after-state".into());
                    }
                    let workflow = model.workflow().cloned().ok_or(
                        "The native operation has no complete admitted immediate workflow proof; later authored equality cannot repair that missing postcondition",
                    )?;
                    return Ok(Receipt {
                        target: observed.target,
                        direction,
                        undo_of,
                        before: submitted.before.clone(),
                        after: observed.before,
                        before_guard: submitted.guard.clone(),
                        after_guard: observed.guard,
                        workflow,
                        supported_subset: SupportedSubset::NoApplicableSetPieceHistory,
                        target_scope: TargetScope::CurrentStoredTeamSlot,
                        undo_scope: UndoScope::AuthoredTacticSettingsOnly,
                        readback_source: ReadbackSource::IndependentStoredSource,
                        fresh_engine_frame: true,
                    });
                }
                if observed.before != submitted.before {
                    return Err(
                        "Independent stored readback contains unrelated or partial tactic changes"
                            .into(),
                    );
                }
            }
            Err(error) => last = error,
        }
        if attempt != 4 {
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    Err(last)
}

fn execute_mutation(
    action: Action,
    original: Option<(Receipt, tactic_tempo::ModelEvidence)>,
    recovery: &mut Option<Recovery>,
) -> Reply {
    let (id, guard, option, direction, undo_of) = match action {
        Action::Apply {
            operation_id,
            guard,
            requested_option_id,
        } => (
            operation_id,
            guard,
            requested_option_id,
            Direction::Apply,
            None,
        ),
        Action::Undo {
            operation_id,
            undo_of,
            guard,
            requested_option_id,
        } => (
            operation_id,
            guard,
            requested_option_id,
            Direction::Undo,
            Some(undo_of),
        ),
        _ => unreachable!(),
    };
    let requested = match tactic_tempo::TempoChoice::from_option_id(option) {
        Ok(value) => value,
        Err(error) => {
            return Reply::RejectedBeforeWrite {
                operation_id: id,
                reason: reason(error),
            }
        }
    };
    let mut lease = match tactic_read::edit_lease(requested) {
        Ok(value) => value,
        Err(error) => {
            return Reply::RejectedBeforeWrite {
                operation_id: id,
                reason: reason(error),
            }
        }
    };
    if let Err(error) = bind_context(&id, lease.prepared.binding.context()) {
        return Reply::RejectedBeforeWrite {
            operation_id: id,
            reason: reason(error),
        };
    }
    let prepared = &lease.prepared;
    let binding = prepared.binding.clone();
    let encoded = prepared.encoded.clone();
    let load_lease = prepared.load_lease.clone();
    let image = match VerifiedNativeImage::current() {
        Ok(image) => image,
        Err(error) => {
            return Reply::RejectedBeforeWrite {
                operation_id: id,
                reason: reason(error),
            }
        }
    };
    let (reply, receiver) = mpsc::sync_channel(1);
    let started = Arc::new(AtomicBool::new(false));
    let callback_started = started.clone();
    let queued = engine_queue::call(image, move |scope| {
        callback_started.store(true, Ordering::Release);
        let result = scope.bind_load_lease(load_lease).and_then(|()| {
            tactic_tempo::submit_scope(
                scope,
                &binding,
                &encoded,
                &guard,
                original.as_ref().map(|(receipt, _)| receipt),
                original.as_ref().map(|(_, model)| model),
            )
        });
        let _ = reply.send(result);
        Ok(json!({"normalTempoCallbackCompleted":true}))
    });
    // Callback result is a typed once-only handoff. An outer deadline cannot
    //turn a still-running callback into another submission. Waiting here is
    //on the detached worker, never on native/main or the status RPC thread.
    let result = receiver.recv_timeout(Duration::from_secs(45));
    let released = lease.release();
    let submitted = match result {
        Ok(Ok(submitted)) => submitted,
        Ok(Err(error)) => return Reply::RejectedBeforeWrite { operation_id: id, reason: reason(error) },
        Err(mpsc::RecvTimeoutError::Disconnected) if !started.load(Ordering::Acquire) => return Reply::RejectedBeforeWrite { operation_id: id, reason: "The once-only callback was retired before execution; no normal tactic event was entered".into() },
        Err(_) => return Reply::Unknown { operation_id: id, reason: "The native callback outcome is unavailable; this operation will never be replayed".into() },
    };
    // Only a typed completed callback handoff admits later read-only
    //recovery/explicit-world retirement. Missing handoffs remain closed.
    let model = match submitted.evidence {
        Some(model) => model,
        None => return Reply::Unknown { operation_id: id, reason: "The completed callback omitted its private complete-model evidence; no mutation will be replayed".into() },
    };
    *recovery = Some(Recovery {
        inspection: submitted.inspection.clone(),
        first_frame: submitted.frame,
        direction,
        undo_of: undo_of.clone(),
        model: model.clone(),
    });
    if let Err(error) = queued {
        return Reply::Unknown {
            operation_id: id,
            reason: reason(error),
        };
    }
    if let Err(error) = released {
        return Reply::Unknown {
            operation_id: id,
            reason: reason(error),
        };
    }
    let uncertain = match &submitted.attempt {
        tactic_event::FixedAttempt::Submitted => None,
        tactic_event::FixedAttempt::Unknown(error) => Some(error.clone()),
    };
    match readback(
        &submitted.inspection,
        submitted.frame,
        direction,
        undo_of,
        &model,
    ) {
        Ok(receipt) => Reply::Confirmed {
            operation_id: id,
            receipt,
        },
        Err(error) => Reply::Unknown {
            operation_id: id,
            reason: reason(
                uncertain.map_or(error.clone(), |earlier| format!("{earlier}; {error}")),
            ),
        },
    }
}

fn start(action: Action) -> Result<Reply, String> {
    let (id, undo_of) = match &action {
        Action::Apply { operation_id, .. } => (operation_id.clone(), None),
        Action::Undo {
            operation_id,
            undo_of,
            ..
        } => (operation_id.clone(), Some(undo_of)),
        _ => return Err("Not a normal Tempo mutation".into()),
    };
    let mut state = registry()
        .lock()
        .map_err(|_| "Normal Tempo registry is unavailable")?;
    if let Some(entry) = state.entries.get(&id) {
        if entry.request.as_ref() != Some(&action) {
            return Err(
                "Normal Tempo operation ID is sealed or belongs to another exact request".into(),
            );
        }
        return Ok(entry.reply.clone());
    }
    let mut rejection = state
        .active
        .as_ref()
        .map(|_| "Another normal tactic operation is pending or unresolved".to_owned());
    let original = if let Some(original_id) = undo_of {
        match state.entries.get(original_id) {
            Some(Entry {
                reply: Reply::Confirmed { receipt, .. },
                undone: false,
                recovery: Some(recovered),
                ..
            }) if receipt.direction == Direction::Apply
                && state
                    .latest
                    .get(&receipt.target.tactic_id)
                    .and_then(|stack| stack.last())
                    == Some(original_id) =>
            {
                Some((receipt.clone(), recovered.model.clone()))
            }
            _ => {
                rejection = Some("Normal Tempo Undo requires the latest confirmed native Apply for this stored tactic".into());
                None
            }
        }
    } else {
        None
    };
    let reply = match rejection {
        Some(error) => Reply::RejectedBeforeWrite {
            operation_id: id.clone(),
            reason: error,
        },
        None => Reply::Pending {
            operation_id: id.clone(),
        },
    };
    let pending = matches!(reply, Reply::Pending { .. });
    let spend_inverse =
        pending && undo_of.is_some_and(|original| state.reserved_inverses.contains(original));
    let additional = if pending && undo_of.is_none() {
        2 // This actual Apply ID and one original-bound future inverse attempt.
    } else if spend_inverse {
        0 // Exchange the reserved credit for this once-only Undo ID.
    } else {
        1
    };
    require_capacity(&state, additional)?;
    if spend_inverse {
        state
            .reserved_inverses
            .remove(undo_of.expect("Bound inverse credit"));
    } else if pending && undo_of.is_none() {
        state.reserved_inverses.insert(id.clone());
    }
    state.entries.insert(
        id.clone(),
        Entry {
            request: Some(action.clone()),
            reply: reply.clone(),
            undone: false,
            context: None,
            recovery: None,
            worker_running: pending,
            recovery_attempts: 0,
        },
    );
    if !pending {
        return Ok(reply);
    }
    state.active = Some(id.clone());
    drop(state);
    let worker_id = id.clone();
    if let Err(error) = std::thread::Builder::new().name("fm27-normal-tempo-once".into()).spawn(move || {
        let mut recovery = None;
        let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute_mutation(action, original, &mut recovery)))
            .unwrap_or_else(|_| Reply::Unknown { operation_id: worker_id.clone(), reason: "The normal tactic worker did not complete; the reserved operation will never be replayed".into() });
        finish(&worker_id, reply, recovery);
    }) {
        let failed = Reply::RejectedBeforeWrite { operation_id: id.clone(), reason: reason(format!("Cannot start normal Tempo worker: {error}")) };
        finish(&id, failed.clone(), None);
        return Ok(failed);
    }
    Ok(reply)
}

pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    let action = super::tactic_edit::parse(request)?;
    let reply = match action {
        Action::Inspect {
            requested_option_id,
        } => {
            let requested = tactic_tempo::TempoChoice::from_option_id(requested_option_id)?;
            let unresolved = registry()
                .lock()
                .map_err(|_| "Normal Tempo registry is unavailable")?
                .active
                .is_some();
            let inspection = acquire_capture(requested)?.0;
            if unresolved && inspection.before != inspection.after {
                return Err("Only a current-choice read-only observation is available while a normal tactic operation is unresolved".into());
            }
            Reply::Inspected { inspection }
        }
        Action::Status { operation_id } => recover_status(&operation_id)?,
        mutation => start(mutation)?,
    };
    serde_json::to_value(reply).map_err(|_| "Cannot encode the bounded normal Tempo result".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn status_miss_seals_id_before_any_late_admission_and_never_reuses_it() {
        let mut registry = Registry::default();
        assert!(matches!(
            status(&mut registry, "known-id").unwrap(),
            Reply::Absent { sealed: true, .. }
        ));
        assert!(registry.entries["known-id"].request.is_none());
        let before = registry.entries.len();
        assert_eq!(
            status(&mut registry, "known-id").unwrap(),
            status(&mut registry, "known-id").unwrap()
        );
        assert_eq!(registry.entries.len(), before);
    }
    #[test]
    fn world_change_cannot_retire_a_running_or_unobserved_native_entry() {
        assert!(retirement_allowed(false, true, true, Some("old"), "new"));
        assert!(!retirement_allowed(true, true, true, Some("old"), "new"));
        assert!(!retirement_allowed(false, false, true, Some("old"), "new"));
        assert!(!retirement_allowed(false, true, false, Some("old"), "new"));
        assert!(!retirement_allowed(false, true, true, Some("same"), "same"));
        assert!(!retirement_allowed(false, true, true, None, "new"));
    }
    #[test]
    fn sealed_status_budget_is_finite_and_does_not_reuse_old_ids() {
        let mut state = Registry::default();
        for index in 0..MAX_OPERATION_IDS {
            status(&mut state, &format!("id-{index}")).unwrap();
        }
        assert!(status(&mut state, "one-too-many").is_err());
        assert!(matches!(
            status(&mut state, "id-0").unwrap(),
            Reply::Absent { sealed: true, .. }
        ));
        assert_eq!(state.entries.len(), MAX_OPERATION_IDS);
    }
    #[test]
    fn missing_status_cannot_spend_a_reserved_inverse_attempt() {
        let mut state = Registry::default();
        state.reserved_inverses.insert("original-apply".into());
        for index in 0..MAX_OPERATION_IDS - 1 {
            status(&mut state, &format!("sealed-{index}")).unwrap();
        }
        assert!(status(&mut state, "cannot-take-inverse").is_err());
        assert!(require_capacity(&state, 2).is_err());
        assert!(require_capacity(&state, 0).is_ok());
        // Spending the original-bound credit, once, leaves exactly the one
        // reserved row available; a prior failed attempt is never evicted.
        assert!(state.reserved_inverses.remove("original-apply"));
        assert!(require_capacity(&state, 1).is_ok());
    }
}
