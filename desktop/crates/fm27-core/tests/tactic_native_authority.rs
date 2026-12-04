//! Synthetic compile-only authored-restore and selected-association fixtures.
//! No native binary, game, interop event or AI request is used.
use fm27_core::{
    edits::{EditState, OperationId, ReadbackOutcome},
    observation::{CaptureContinuation, VerifiedCaptureContinuation},
    tactic_journal::{
        PendingTacticAction, TacticAdmission, TacticJournalEntry, TacticReadback,
        TacticWorkflowReceipt, TacticWorkflowScope, TacticWorkflowUndoScope,
        VerifiedAuthoredTacticUndo, VerifiedTacticReadback, VerifiedTacticUndo,
    },
    tactics::*,
    Error, Source, Store,
};
use serde_json::json;

fn key() -> TacticInstructionKey {
    TacticInstructionKey {
        phase: TacticPhase::InPossession,
        instruction_id: 21,
        phase_id: 0,
    }
}
fn mapped(id: u32) -> MappedTacticChoice {
    MappedTacticChoice {
        choice: TacticChoice {
            instruction: key(),
            option_id: id,
            option_key: format!("Tempo{id}"),
        },
        catalog_ordinal: if id == 10 { 1 } else { 0 },
        native_ordinal: if id == 10 { 0 } else { 1 },
    }
}
fn state(id: u32, workflow: u8) -> TacticAffectedState {
    TacticAffectedState {
        selections: vec![mapped(id)],
        dependency_state: vec![id as u8, workflow],
    }
}
fn evidence() -> TacticWriteEvidence {
    TacticWriteEvidence {
        active_owner_and_slot: true,
        both_phases_observed: true,
        normal_payload: true,
        native_option_order: true,
        selectable_now: true,
        complete_affected_state: true,
        explicit_normal_restore: true,
        runtime_validated: true,
    }
}
fn live() -> Store {
    let mut store = Store::memory().unwrap();
    let mut snapshot = store.snapshot().clone();
    snapshot.source = Source::Live;
    store.replace(snapshot).unwrap();
    store
}
fn context(store: &Store) -> TacticContext {
    TacticContext {
        career_id: store.snapshot().career_id.clone(),
        session_id: "a".repeat(32),
        native_context_id: "b".repeat(64),
        capture_revision: store.roster_revision(),
        club_id: store.snapshot().finances.as_ref().map(|f| f.club_id),
        team_id: store.snapshot().finances.as_ref().map_or(1, |f| f.club_id),
        tactic_id: "c".repeat(64),
        slot: 0,
    }
}
fn plan(
    store: &Store,
    before: u32,
    after: u32,
    old_workflow: u8,
    new_workflow: u8,
) -> TacticAdapterPlan {
    TacticAdapterPlan {
        proposal: TacticProposal {
            context: context(store),
            changes: vec![mapped(after).choice],
            explanation: "Normal authored setting restore fixture".into(),
        },
        before: state(before, old_workflow),
        after: state(after, new_workflow),
        steps: vec![mapped(after)],
        inverse_steps: vec![mapped(before)],
        evidence: evidence(),
    }
}
fn verified(plan: TacticAdapterPlan) -> VerifiedTacticPlan {
    VerifiedTacticPlan::from_adapter(plan, |_| Ok(())).unwrap()
}
fn record(store: &mut Store, pending: &PendingTacticAction) -> TacticJournalEntry {
    let entry = pending.entry();
    let readback = VerifiedTacticReadback::from_adapter(
        TacticReadback {
            operation_id: entry.operation_id.clone(),
            context: entry.proposal.context.clone(),
            before: Some(entry.before.clone()),
            after: Some(entry.after.clone()),
            outcome: ReadbackOutcome::Applied,
            workflow: None,
        },
        |_| Ok(()),
    )
    .unwrap();
    store.record_tactic_readback(&readback).unwrap()
}
fn refresh(store: &mut Store, second: u8) {
    let mut snapshot = store.snapshot().clone();
    snapshot.captured_at = format!("2026-11-08T00:00:{second:02}Z");
    let proof = VerifiedCaptureContinuation::from_adapter(
        CaptureContinuation {
            previous_revision: store.roster_revision(),
            next_captured_at: snapshot.captured_at.clone(),
            session_id: "a".repeat(32),
            context_id: "b".repeat(64),
        },
        |_| Ok(()),
    )
    .unwrap();
    store.replace_continued(snapshot, &proof).unwrap();
}
fn applied(store: &mut Store) -> TacticJournalEntry {
    let pending = store
        .prepare_tactic_action(&verified(plan(store, 10, 20, 1, 2)))
        .unwrap();
    let original = record(store, &pending);
    refresh(store, 1);
    original
}
fn exact_authored(
    original: &TacticJournalEntry,
    plan: &TacticAdapterPlan,
) -> fm27_core::Result<()> {
    // Fixture's native decoder models byte0 as the complete authored image,
    // while byte1 is an actual derived tactic score, never omitted/normalized.
    // Deferred management flags belong in the separate typed workflow receipt.
    if original.after.dependency_state[0] != plan.before.dependency_state[0]
        || original.before.dependency_state[0] != plan.after.dependency_state[0]
    {
        return Err(Error::Invalid("fixture authored image differs".into()));
    }
    Ok(())
}

#[test]
fn derived_tactic_refresh_requires_authored_authority_and_keeps_full_readback() {
    let mut store = live();
    let original = applied(&mut store);
    let inverse = verified(plan(&store, 20, 10, 6, 7));
    let strict =
        VerifiedTacticUndo::from_adapter(original.operation_id.clone(), &inverse, |_| Ok(()))
            .unwrap();
    assert!(store
        .prepare_tactic_undo(&original.operation_id, &inverse, &strict)
        .is_err());
    let authority =
        VerifiedAuthoredTacticUndo::from_adapter(&original, &inverse, exact_authored).unwrap();
    let pending = store
        .prepare_tactic_authored_undo(&original.operation_id, &inverse, &authority)
        .unwrap();
    assert_eq!(pending.entry().before.dependency_state, vec![20, 6]);
    assert_eq!(pending.entry().after.dependency_state, vec![10, 7]);
    let receipt = record(&mut store, &pending);
    assert_eq!(receipt.state, EditState::Confirmed);
    assert_ne!(receipt.after, original.before);
    assert_eq!(
        store
            .tactic_action(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Undone
    );
    let serialized = serde_json::to_value(&receipt).unwrap();
    assert_eq!(
        serialized["authoredRestore"]["scope"],
        "authoredTacticSettings"
    );
    assert_eq!(
        serialized["authoredRestore"]["authority"],
        "nativeExactAuthoredComparison"
    );
    let public = store.project_tactic_action(&receipt).unwrap().to_string();
    assert!(!public.contains("dependencyState"));
    assert!(!public.contains("authoredRestore"));
}

#[test]
fn authored_witness_cannot_move_to_another_original_plan_session_or_failed_callback() {
    let mut store = live();
    let original = applied(&mut store);
    let inverse = verified(plan(&store, 20, 10, 6, 7));
    assert!(
        VerifiedAuthoredTacticUndo::from_adapter(&original, &inverse, |_, _| Err(Error::Invalid(
            "native proof failed".into()
        )))
        .is_err()
    );
    let authority =
        VerifiedAuthoredTacticUndo::from_adapter(&original, &inverse, exact_authored).unwrap();
    let changed = verified(plan(&store, 20, 10, 6, 8));
    assert!(store
        .prepare_tactic_authored_undo(&original.operation_id, &changed, &authority)
        .is_err());
    let mut other = original.clone();
    other.operation_id = OperationId::parse(&"e".repeat(32)).unwrap();
    let wrong = VerifiedAuthoredTacticUndo::from_adapter(&other, &inverse, exact_authored).unwrap();
    assert!(store
        .prepare_tactic_authored_undo(&original.operation_id, &inverse, &wrong)
        .is_err());
    let mut other_session = plan(&store, 20, 10, 6, 7);
    other_session.proposal.context.session_id = "d".repeat(32);
    assert!(VerifiedAuthoredTacticUndo::from_adapter(
        &original,
        &verified(other_session),
        exact_authored
    )
    .is_err());
    let mut not_authored = plan(&store, 20, 10, 6, 7);
    not_authored.after.dependency_state[0] = 99;
    assert!(VerifiedAuthoredTacticUndo::from_adapter(
        &original,
        &verified(not_authored),
        exact_authored
    )
    .is_err());
    assert_eq!(store.tactic_actions(10).unwrap().len(), 1);
}

#[test]
fn authored_undo_keeps_lifo_stale_scope_and_sealed_client_rules() {
    let mut store = live();
    let original = applied(&mut store);
    let inverse = verified(plan(&store, 20, 10, 6, 7));
    let authority =
        VerifiedAuthoredTacticUndo::from_adapter(&original, &inverse, exact_authored).unwrap();
    let id = OperationId::parse(&"f".repeat(32)).unwrap();
    store.tactic_request_status(&id).unwrap();
    let request = TacticClientRequest::Undo {
        operation_id: id,
        undo_of: original.operation_id.clone(),
        capture_revision: store.roster_revision(),
    };
    assert!(store
        .prepare_tactic_authored_undo_once(request, &inverse, &authority)
        .is_err());
    let pending = store
        .prepare_tactic_action(&verified(plan(&store, 20, 10, 2, 3)))
        .unwrap();
    record(&mut store, &pending);
    refresh(&mut store, 2);
    assert!(store
        .prepare_tactic_authored_undo(&original.operation_id, &inverse, &authority)
        .is_err());
    let mut store = live();
    let original = applied(&mut store);
    let inverse = verified(plan(&store, 20, 10, 6, 7));
    let authority =
        VerifiedAuthoredTacticUndo::from_adapter(&original, &inverse, exact_authored).unwrap();
    store.replace(store.snapshot().clone()).unwrap();
    assert!(store
        .prepare_tactic_authored_undo(&original.operation_id, &inverse, &authority)
        .is_err());
}

#[test]
fn unknown_or_unpredicted_full_tactic_readback_never_confirms_authored_restore() {
    for outcome in [ReadbackOutcome::Applied, ReadbackOutcome::Unknown] {
        let mut store = live();
        let original = applied(&mut store);
        let inverse = verified(plan(&store, 20, 10, 6, 7));
        let authority =
            VerifiedAuthoredTacticUndo::from_adapter(&original, &inverse, exact_authored).unwrap();
        let id = OperationId::parse(&"e".repeat(32)).unwrap();
        let request = TacticClientRequest::Undo {
            operation_id: id,
            undo_of: original.operation_id.clone(),
            capture_revision: store.roster_revision(),
        };
        let TacticAdmission::Fresh(pending) = store
            .prepare_tactic_authored_undo_once(request.clone(), &inverse, &authority)
            .unwrap()
        else {
            panic!("fresh")
        };
        let entry = pending.entry();
        let mut actual = entry.after.clone();
        actual.dependency_state[1] ^= 1;
        let readback = VerifiedTacticReadback::from_adapter(
            TacticReadback {
                operation_id: entry.operation_id.clone(),
                context: entry.proposal.context.clone(),
                before: Some(entry.before.clone()),
                after: Some(actual),
                outcome,
                workflow: None,
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(
            store.record_tactic_readback(&readback).unwrap().state,
            EditState::Indeterminate
        );
        assert_eq!(
            store
                .tactic_action(&original.operation_id)
                .unwrap()
                .unwrap()
                .state,
            EditState::Confirmed
        );
        assert!(matches!(
            store
                .prepare_tactic_authored_undo_once(request, &inverse, &authority)
                .unwrap(),
            TacticAdmission::Existing(_)
        ));
        assert!(store.tactic_undo_candidate(&original.operation_id).is_err());
    }
}

fn catalog() -> TacticCatalogView {
    serde_json::from_value(json!({
        "schema":{"schemaVersion":1,"gameBuild":"27.fixture","metadataSha256":"d".repeat(64),
            "groups":[
                {"group":"teamInstruction","gameType":"FM.UI.TacticTeamInstructions","underlyingType":"System.Int32","entries":[{"key":"Tempo","nativeValue":21},{"key":"Width","nativeValue":22}]},
                {"group":"instructionPhase","gameType":"FM.UI.TeamInstructionPhaseID","underlyingType":"System.Int32","entries":[{"key":"Phase","nativeValue":0}]},
                {"group":"teamInstructionOption","gameType":"FM.UI.TacticTeamInstructionOptions","underlyingType":"System.Int32","entries":[{"key":"Tempo10","nativeValue":10},{"key":"Tempo20","nativeValue":20}]}],
            "runtimeValidated":false,"writeEnabled":false},
        "observed":{"schemaVersion":1,"contextFingerprint":"b".repeat(64),"catalogSource":"FM.UI.StaticData.TacticTeamInstructionData",
            "nativeOrderSource":{"nativeImageSha256":"e".repeat(64),"staticMappingVerified":true,"runtimeValidated":false},
            "associations":[
                {"instruction":{"key":"Tempo","nativeValue":21},"phase":{"key":"Phase","nativeValue":0},"options":[{"key":"Tempo20","nativeValue":20,"ordinal":0},{"key":"Tempo10","nativeValue":10,"ordinal":1}],"currentSelectable":null},
                {"instruction":{"key":"Width","nativeValue":22},"phase":{"key":"Phase","nativeValue":0},"options":[{"key":"Tempo20","nativeValue":20,"ordinal":0},{"key":"Tempo10","nativeValue":10,"ordinal":1}],"currentSelectable":null}],
            "sourceObserved":true,"currentSelectabilityVerified":false,"writeEnabled":false},"state":"observed","writeEnabled":false
    })).unwrap()
}
fn observation(store: &Store) -> TacticObservation {
    let mut state = state(10, 1);
    let mut other = mapped(10);
    other.choice.instruction.phase = TacticPhase::OutOfPossession;
    state.selections.push(other);
    let mut other = mapped(10);
    other.choice.instruction.instruction_id = 22;
    state.selections.push(other);
    TacticObservation {
        context: context(store),
        catalog: catalog(),
        state,
        evidence: evidence(),
    }
}
#[test]
fn selected_native_association_authority_cannot_promote_another_phase_or_static_flags() {
    let store = live();
    let source = observation(&store);
    let unchanged = source.catalog.clone();
    let verified = VerifiedTacticObservation::from_selectable_association_adapter(
        source,
        &key(),
        &[mapped(10), mapped(20)],
        |_, _| Ok(()),
    )
    .unwrap();
    let proposal = plan(&store, 10, 20, 1, 2).proposal;
    assert!(
        store
            .preview_tactic(&proposal, &verified)
            .unwrap()
            .write_enabled
    );
    let mut other = proposal.clone();
    other.changes[0].instruction.phase = TacticPhase::OutOfPossession;
    assert!(
        !store
            .preview_tactic(&other, &verified)
            .unwrap()
            .write_enabled
    );
    other = proposal;
    other.changes[0].instruction.instruction_id = 22;
    assert!(
        !store
            .preview_tactic(&other, &verified)
            .unwrap()
            .write_enabled
    );
    assert!(!unchanged.schema.runtime_validated);
    assert!(!unchanged.write_enabled);
    let observed = unchanged.observed.unwrap();
    assert!(!observed.current_selectability_verified);
    assert!(!observed.native_order_source.unwrap().runtime_validated);
    assert!(observed
        .associations
        .iter()
        .all(|a| a.current_selectable.is_none()));
}
#[test]
fn selected_association_rejects_incomplete_duplicate_mismapped_current_or_pre_promoted_data() {
    let store = live();
    let mut duplicate = vec![mapped(10), mapped(20)];
    duplicate[1].native_ordinal = duplicate[0].native_ordinal;
    let mut wrong_key = vec![mapped(10), mapped(20)];
    wrong_key[1].choice.option_key = "invented".into();
    let mut wrong_catalog = vec![mapped(10), mapped(20)];
    wrong_catalog[1].catalog_ordinal = 1;
    let mut wrong_current = vec![mapped(10), mapped(20)];
    wrong_current[0].native_ordinal = 5;
    let mut wrong_association = vec![mapped(10), mapped(20)];
    wrong_association[1].choice.instruction.instruction_id = 22;
    for choices in [
        vec![mapped(10)],
        duplicate,
        wrong_key,
        wrong_catalog,
        wrong_current,
        wrong_association,
    ] {
        assert!(
            VerifiedTacticObservation::from_selectable_association_adapter(
                observation(&store),
                &key(),
                &choices,
                |_, _| Ok(())
            )
            .is_err()
        );
    }
    let mut promoted = observation(&store);
    promoted
        .catalog
        .observed
        .as_mut()
        .unwrap()
        .current_selectability_verified = true;
    promoted.catalog.observed.as_mut().unwrap().associations[1].current_selectable = Some(true);
    assert!(
        VerifiedTacticObservation::from_selectable_association_adapter(
            promoted,
            &key(),
            &[mapped(10), mapped(20)],
            |_, _| Ok(())
        )
        .is_err()
    );
    assert!(
        VerifiedTacticObservation::from_selectable_association_adapter(
            observation(&store),
            &key(),
            &[mapped(10), mapped(20)],
            |_, _| Err(Error::Invalid("fresh native proof failed".into()))
        )
        .is_err()
    );
    let mut missing_source = observation(&store);
    missing_source
        .catalog
        .observed
        .as_mut()
        .unwrap()
        .native_order_source = None;
    assert!(
        VerifiedTacticObservation::from_selectable_association_adapter(
            missing_source,
            &key(),
            &[mapped(10), mapped(20)],
            |_, _| Ok(())
        )
        .is_err()
    );
}

fn workflow(club_id: u32, before: u64, after: u64) -> TacticWorkflowReceipt {
    TacticWorkflowReceipt {
        scope: TacticWorkflowScope::OrdinaryManagementRefresh,
        club_id,
        before_recruitment_flags: before,
        after_recruitment_flags: after,
        undo_scope: TacticWorkflowUndoScope::AuthoredTacticSettingsOnly,
    }
}
fn record_workflow(
    store: &mut Store,
    pending: &PendingTacticAction,
    before: u64,
    after: u64,
) -> TacticJournalEntry {
    let entry = pending.entry();
    let readback = VerifiedTacticReadback::from_adapter(
        TacticReadback {
            operation_id: entry.operation_id.clone(),
            context: entry.proposal.context.clone(),
            before: Some(entry.before.clone()),
            after: Some(entry.after.clone()),
            outcome: ReadbackOutcome::Applied,
            workflow: Some(workflow(7, before, after)),
        },
        |value| {
            assert_eq!(
                value.workflow.as_ref().unwrap().club_id,
                value.context.club_id.unwrap()
            );
            Ok(())
        },
    )
    .unwrap();
    store.record_tactic_readback(&readback).unwrap()
}
#[test]
fn deferred_management_values_are_recorded_without_weakening_exact_tactic_or_strict_undo() {
    let mut store = live();
    let mut forward = plan(&store, 10, 20, 1, 2);
    forward.proposal.context.club_id = Some(7);
    let pending = store.prepare_tactic_action(&verified(forward)).unwrap();
    let original = record_workflow(&mut store, &pending, 0x20000, 0);
    assert_eq!(original.state, EditState::Confirmed);
    assert_eq!(
        original
            .readback
            .as_ref()
            .unwrap()
            .workflow
            .as_ref()
            .unwrap()
            .after_recruitment_flags,
        0
    );
    refresh(&mut store, 1);
    let mut inverse = plan(&store, 20, 10, 2, 1);
    inverse.proposal.context.club_id = Some(7);
    let inverse = verified(inverse);
    let strict =
        VerifiedTacticUndo::from_adapter(original.operation_id.clone(), &inverse, |_| Ok(()))
            .unwrap();
    let pending = store
        .prepare_tactic_undo(&original.operation_id, &inverse, &strict)
        .unwrap();
    let restored = record_workflow(&mut store, &pending, 3, 9);
    assert_eq!(restored.state, EditState::Confirmed);
    assert_eq!(restored.after, original.before);
    let public = store.project_tactic_action(&restored).unwrap();
    assert_eq!(public["workflowScope"], "ordinaryManagementRefresh");
    assert_eq!(public["undoScope"], "authoredTacticSettingsOnly");
    assert!(!public.to_string().contains("RecruitmentFlags"));
    let mut legacy = serde_json::to_value(&restored).unwrap();
    legacy["readback"]
        .as_object_mut()
        .unwrap()
        .remove("workflow");
    let legacy: TacticJournalEntry = serde_json::from_value(legacy).unwrap();
    assert!(legacy.readback.unwrap().workflow.is_none());
}
#[test]
fn workflow_receipt_requires_exact_context_club_and_native_callback() {
    let mut store = live();
    let mut forward = plan(&store, 10, 20, 1, 2);
    forward.proposal.context.club_id = Some(7);
    let pending = store.prepare_tactic_action(&verified(forward)).unwrap();
    let entry = pending.entry();
    let mut value = TacticReadback {
        operation_id: entry.operation_id.clone(),
        context: entry.proposal.context.clone(),
        before: Some(entry.before.clone()),
        after: Some(entry.after.clone()),
        outcome: ReadbackOutcome::Applied,
        workflow: Some(workflow(8, 1, 2)),
    };
    assert!(VerifiedTacticReadback::from_adapter(value.clone(), |_| Ok(())).is_err());
    value.workflow = Some(workflow(7, u64::MAX, 0));
    assert!(
        VerifiedTacticReadback::from_adapter(value, |_| Err(Error::Invalid(
            "native workflow owner proof failed".into()
        )))
        .is_err()
    );
    let mut raw = serde_json::to_value(workflow(7, 1, 2)).unwrap();
    raw["scope"] = json!("arbitraryRefresh");
    assert!(serde_json::from_value::<TacticWorkflowReceipt>(raw).is_err());
}
