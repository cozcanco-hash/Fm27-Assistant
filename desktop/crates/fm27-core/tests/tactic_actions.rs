//! Synthetic fixtures only. No game process, event or native writer is used.
use fm27_core::{
    edits::{EditState, ReadbackOutcome},
    observation::{CaptureContinuation, ObservationState, VerifiedCaptureContinuation},
    tactic_journal::{TacticReadback, VerifiedTacticReadback, VerifiedTacticUndo},
    tactics::*,
    Source, Store,
};
use serde_json::json;

fn choice(id: u32) -> TacticChoice {
    TacticChoice {
        instruction: TacticInstructionKey {
            phase: TacticPhase::InPossession,
            instruction_id: 21,
            phase_id: 0,
        },
        option_id: id,
        option_key: format!("Tempo{id}"),
    }
}
fn mapped(id: u32) -> MappedTacticChoice {
    // The UI order and native allowed-array order are deliberately reversed.
    MappedTacticChoice {
        choice: choice(id),
        catalog_ordinal: if id == 10 { 1 } else { 0 },
        native_ordinal: if id == 10 { 0 } else { 1 },
    }
}
fn state(id: u32, dependency: u8) -> TacticAffectedState {
    TacticAffectedState {
        selections: vec![mapped(id)],
        dependency_state: vec![dependency, 0, 1],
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
fn context(store: &Store) -> TacticContext {
    TacticContext {
        career_id: store.snapshot().career_id.clone(),
        session_id: "a".repeat(32),
        native_context_id: "b".repeat(64),
        capture_revision: store.roster_revision(),
        club_id: store
            .snapshot()
            .finances
            .as_ref()
            .map(|finance| finance.club_id),
        team_id: store
            .snapshot()
            .finances
            .as_ref()
            .map_or(1, |finance| finance.club_id),
        tactic_id: "c".repeat(64),
        slot: 0,
    }
}
fn live(store: &mut Store) {
    let mut snapshot = store.snapshot().clone();
    snapshot.source = Source::Live;
    store.replace(snapshot).unwrap();
}
fn proposal(store: &Store, id: u32) -> TacticProposal {
    TacticProposal {
        context: context(store),
        changes: vec![choice(id)],
        explanation: "Normal oyun talimatı önerisi".into(),
    }
}
fn plan(store: &Store, before: u32, after: u32) -> TacticAdapterPlan {
    TacticAdapterPlan {
        proposal: proposal(store, after),
        before: state(before, before as u8),
        after: state(after, after as u8),
        steps: vec![mapped(after)],
        inverse_steps: vec![mapped(before)],
        evidence: evidence(),
    }
}
fn verified(plan: TacticAdapterPlan) -> VerifiedTacticPlan {
    VerifiedTacticPlan::from_adapter(plan, |_| Ok(())).unwrap()
}
fn record(
    store: &mut Store,
    pending: &fm27_core::tactic_journal::PendingTacticAction,
) -> fm27_core::tactic_journal::TacticJournalEntry {
    let entry = pending.entry();
    let receipt = VerifiedTacticReadback::from_adapter(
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
    store.record_tactic_readback(&receipt).unwrap()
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
fn catalog() -> TacticCatalogView {
    serde_json::from_value(json!({
        "schema":{"schemaVersion":1,"gameBuild":"27.fixture","metadataSha256":"d".repeat(64),
            "groups":[
                {"group":"teamInstruction","gameType":"FM.UI.TacticTeamInstructions","underlyingType":"System.Int32","entries":[{"key":"Tempo","nativeValue":21}]},
                {"group":"instructionPhase","gameType":"FM.UI.TeamInstructionPhaseID","underlyingType":"System.Int32","entries":[{"key":"InPossessionDefault","nativeValue":0}]},
                {"group":"teamInstructionOption","gameType":"FM.UI.TacticTeamInstructionOptions","underlyingType":"System.Int32","entries":[{"key":"Tempo10","nativeValue":10},{"key":"Tempo20","nativeValue":20}]}],
            "runtimeValidated":false,"writeEnabled":false},
        "observed":{"schemaVersion":1,"contextFingerprint":"b".repeat(64),
            "catalogSource":"FM.UI.StaticData.TacticTeamInstructionData","language":"tr",
            "associations":[{"instruction":{"key":"Tempo","nativeValue":21,"label":"Tempo"},"phase":{"key":"InPossessionDefault","nativeValue":0},
                "options":[{"key":"Tempo20","nativeValue":20,"ordinal":0,"label":"Hızlı","description":null},{"key":"Tempo10","nativeValue":10,"ordinal":1,"label":"Yavaş","description":null}],"currentSelectable":true}],
            "sourceObserved":true,"currentSelectabilityVerified":true,"writeEnabled":false},
        "state":"observed","writeEnabled":false
    })).unwrap()
}

#[test]
fn normal_action_is_independent_of_editor_and_requires_full_readback_then_refresh() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    assert!(!store.workspace_policy().editor_enabled);
    let pending = store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .unwrap();
    assert_eq!(
        store.observation_status().state,
        ObservationState::RefreshRequired
    );
    let result = record(&mut store, &pending);
    assert_eq!(result.state, EditState::Confirmed);
    assert!(store.tactic_undo_candidate(&result.operation_id).is_err());
    assert!(store.current_visible_snapshot().is_err());
    refresh(&mut store, 1);
    assert!(store.tactic_undo_candidate(&result.operation_id).is_ok());
    let projection = store.project_tactic_action(&result).unwrap();
    let text = projection.to_string();
    assert!(!text.contains("dependencyState"));
    assert!(!text.contains("nativeOrdinal"));
    assert!(projection["undo"].is_object());
}

#[test]
fn explicit_undo_restores_dependency_state_and_revision_only_continuation() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let pending = store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .unwrap();
    let applied = record(&mut store, &pending);
    refresh(&mut store, 2);
    let inverse = verified(plan(&store, 20, 10));
    let proof =
        VerifiedTacticUndo::from_adapter(applied.operation_id.clone(), &inverse, |_| Ok(()))
            .unwrap();
    let pending = store
        .prepare_tactic_undo(&applied.operation_id, &inverse, &proof)
        .unwrap();
    let receipt = record(&mut store, &pending);
    assert_eq!(receipt.state, EditState::Confirmed);
    assert_eq!(receipt.after, applied.before);
    assert_eq!(
        store
            .tactic_action(&applied.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Undone
    );
}

#[test]
fn unchanged_selected_option_cannot_hide_wrong_dependency_readback() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let pending = store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .unwrap();
    let entry = pending.entry();
    let mut wrong = entry.after.clone();
    wrong.dependency_state[0] ^= 1;
    let receipt = VerifiedTacticReadback::from_adapter(
        TacticReadback {
            operation_id: entry.operation_id.clone(),
            context: entry.proposal.context.clone(),
            before: Some(entry.before.clone()),
            after: Some(wrong),
            outcome: ReadbackOutcome::Applied,
            workflow: None,
        },
        |_| Ok(()),
    )
    .unwrap();
    let result = store.record_tactic_readback(&receipt).unwrap();
    assert_eq!(result.state, EditState::Indeterminate);
    refresh(&mut store, 3);
    assert!(store
        .prepare_tactic_action(&verified(plan(&store, 20, 10)))
        .is_err());
    assert!(store.tactic_undo_candidate(&result.operation_id).is_err());
}

#[test]
fn schema_option_hash_and_catalog_ordinal_are_not_native_ordinals() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let mut evidence = evidence();
    evidence.runtime_validated = false;
    let observation = VerifiedTacticObservation::from_adapter(
        TacticObservation {
            context: context(&store),
            catalog: catalog(),
            state: state(10, 10),
            evidence,
        },
        |_| Ok(()),
    )
    .unwrap();
    let preview = store
        .preview_tactic(&proposal(&store, 20), &observation)
        .unwrap();
    assert!(!preview.write_enabled);
    assert_eq!(preview.changes[0].option_label, "Hızlı");
    assert!(preview
        .blockers
        .iter()
        .any(|blocker| blocker == "runtimeValidated"));
    let body = serde_json::to_value(&preview).unwrap();
    assert!(!body.to_string().contains("Ordinal"));
    let mut unsupported = proposal(&store, 20);
    unsupported.changes[0].option_id = 999;
    assert!(store.preview_tactic(&unsupported, &observation).is_err());
    let mut injected = serde_json::to_value(proposal(&store, 20)).unwrap();
    injected["changes"][0]["nativeOrdinal"] = json!(1);
    assert!(serde_json::from_value::<TacticProposal>(injected).is_err());
}

#[test]
fn missing_runtime_evidence_and_approximate_inverse_are_not_plans() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let mut incomplete = plan(&store, 10, 20);
    incomplete.evidence.runtime_validated = false;
    assert!(VerifiedTacticPlan::from_adapter(incomplete, |_| Ok(())).is_err());
    let mut incomplete = plan(&store, 10, 20);
    incomplete.inverse_steps[0] = mapped(20);
    assert!(VerifiedTacticPlan::from_adapter(incomplete, |_| Ok(())).is_err());
    let mut invalid = plan(&store, 10, 20);
    invalid.proposal.changes[0].instruction.instruction_id = 14;
    assert!(VerifiedTacticPlan::from_adapter(invalid, |_| Ok(())).is_err());
}

#[test]
fn normal_reload_and_different_tactic_slot_deny_old_undo() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let pending = store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .unwrap();
    let entry = record(&mut store, &pending);
    refresh(&mut store, 4);
    let mut inverse = plan(&store, 20, 10);
    inverse.proposal.context.slot = 1;
    let inverse = verified(inverse);
    let proof =
        VerifiedTacticUndo::from_adapter(entry.operation_id.clone(), &inverse, |_| Ok(())).unwrap();
    assert!(store
        .prepare_tactic_undo(&entry.operation_id, &inverse, &proof)
        .is_err());
    store.replace(store.snapshot().clone()).unwrap();
    assert!(store.tactic_undo_candidate(&entry.operation_id).is_err());
}

#[test]
fn pending_action_is_interrupted_on_restart_without_replay() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("normal-tactics.sqlite");
    let mut store = Store::open(&path).unwrap();
    live(&mut store);
    let pending = store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .unwrap();
    let id = pending.id().clone();
    drop(store);
    let store = Store::open(&path).unwrap();
    let entry = store.tactic_action(&id).unwrap().unwrap();
    assert_eq!(entry.state, EditState::Indeterminate);
    assert!(entry.readback.is_none());
    assert!(store.current_visible_snapshot().is_err());
}

#[test]
fn failed_intent_commit_does_not_publish_dirty_state_or_pending_token() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("normal-tactics.sqlite");
    let mut store = Store::open(&path).unwrap();
    live(&mut store);
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TRIGGER reject_tactic BEFORE INSERT ON tactic_action_journal BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .is_err());
    assert_eq!(store.observation_status().state, ObservationState::Ready);
    assert!(store.tactic_actions(10).unwrap().is_empty());
}

#[test]
fn static_native_order_mapping_keeps_selectability_and_runtime_unknown() {
    let mut value = serde_json::to_value(catalog()).unwrap();
    value["observed"]["nativeOrderSource"] = json!({"nativeImageSha256":"e".repeat(64),"staticMappingVerified":true,"runtimeValidated":false});
    value["observed"]["currentSelectabilityVerified"] = json!(false);
    value["observed"]["associations"][0]["currentSelectable"] = serde_json::Value::Null;
    for (index, native) in [1, 0].into_iter().enumerate() {
        value["observed"]["associations"][0]["options"][index]["catalogOrdinal"] = json!(index);
        value["observed"]["associations"][0]["options"][index]["nativeOrdinal"] = json!(native);
    }
    validate_game_view(GameViewKind::TacticCatalog, &value).unwrap();
    assert_eq!(value["writeEnabled"], false);
    value["observed"]["associations"][0]["options"][0]["catalogOrdinal"] = json!(1);
    assert!(validate_game_view(GameViewKind::TacticCatalog, &value).is_err());
}

#[test]
fn full_boolean_candidate_and_static_events_cannot_be_promoted_to_active_or_writer() {
    let candidates = [false,true].into_iter().flat_map(|full| [false,true].into_iter().map(move |possession| {
        json!({"contexts":{"Boolean":full,"InPossession":possession},
            "phase":if possession {"inPossession"} else {"outOfPossession"},
            "referenceKind":if full {"fullTactic"} else {"nonFullTactic"},"ownerVerified":true,
            "tactic":{"class":"FM.UI.TacticReference","identityDigest":"f".repeat(64),"fullTactic":full},
            "teamSelectionTactic":null,"teamSelectionOwnerVerified":false,"hasTactic":true,"slot":null,
            "slotName":"","formation":null,"formationName":null,"mentality":null,"mentalityName":null,
            "teamInstructions":{"tempo":null,"passingDirectness":null,"defensiveLine":null},
            "instructionObservations":[{"key":"Tempo10","nativeValue":10,"optionId":10,"instructionId":21,"nativeOrdinal":0,"source":"observedOptionHashScalar"}]})
    })).collect::<Vec<_>>();
    let mut snapshot = json!({"schemaVersion":1,"state":"runtimeVerificationRequired","contextFingerprint":"b".repeat(64),
        "ownerVerified":true,"rootRemoved":true,"activeSelectionVerified":false,"active":null,"candidates":candidates,"writeEnabled":false,
        "readiness":{"owner":"explicitManagedTeam","slot":"observedPerCandidate","ipOop":"explicitBooleanContexts","activeSelection":"unverified","roles":"notObserved","instructionSelectability":"notObserved"}});
    validate_game_view(GameViewKind::TacticSnapshot, &snapshot).unwrap();
    snapshot["stored"] = json!({"state":"observedStoredSelection","teamId":1871,"managerId":42,"tacticId":"e".repeat(64),"slot":0,"contextFingerprint":"b".repeat(64),"tempo":{"instruction":{"phase":"inPossession","instructionId":21,"phaseId":0},"optionId":1496610426u32,"optionKey":"TempoNone"},"nativeOrdinal":2,"source":"verifiedCurrentHumanTeamStorage","writeEnabled":false});
    validate_game_view(GameViewKind::TacticSnapshot, &snapshot).unwrap();
    snapshot["stored"]["nativeOrdinal"] = json!(0);
    assert!(validate_game_view(GameViewKind::TacticSnapshot, &snapshot).is_err());
    snapshot["stored"]["nativeOrdinal"] = json!(2);
    snapshot["stored"]["contextFingerprint"] = json!("c".repeat(64));
    assert!(validate_game_view(GameViewKind::TacticSnapshot, &snapshot).is_err());
    snapshot["stored"] = json!(null);
    snapshot["activeSelectionVerified"] = json!(true);
    assert!(validate_game_view(GameViewKind::TacticSnapshot, &snapshot).is_err());
    let mut readiness = json!({"schemaVersion":1,"writeEnabled":false,"normalGameActions":true,"state":"runtimeVerificationRequired","verifiedInverse":false,
        "normalInstructionEvent":{"name":"EventFmxSetTacticTeamInstruction","payload":{"unid":"instructionSelector","ptvl":"nativeAllowedOptionOrdinal"},
            "restore":"sameFixedEventWithPreviousOrdinal","allowedOrderVerified":false,"allowedOrderSourceVerified":true,"incrementDecrementAreUndo":false},
        "requirements":["activeTacticAndSlot","readbackAndExactInverse"],"operations":[{"kind":"setTeamInstruction","enabled":false},{"kind":"setMentality","enabled":false},{"kind":"setFormation","enabled":false},{"kind":"setPlayerRole","enabled":false}]});
    validate_game_view(GameViewKind::TacticWriteReadiness, &readiness).unwrap();
    readiness["writeEnabled"] = json!(true);
    assert!(validate_game_view(GameViewKind::TacticWriteReadiness, &readiness).is_err());
}

#[test]
fn draft_review_checks_real_catalog_membership_without_inventing_an_active_context() {
    let draft = TacticDraft {
        changes: vec![choice(20)],
        explanation: "Daha hızlı paslaşma".into(),
    };
    let reviewed = draft
        .clone()
        .review(&catalog(), "revision".into(), 0)
        .unwrap();
    assert_eq!(reviewed.state, "blocked");
    assert!(!reviewed.write_enabled);
    assert!(reviewed.normal_game_action);
    assert_eq!(reviewed.changes[0].option_label, "Hızlı");
    let value = serde_json::to_value(reviewed).unwrap();
    assert!(value["proposal"].get("context").is_none());
    for mutation in ["key", "id", "instruction", "phaseId"] {
        let mut changed = draft.clone();
        match mutation {
            "key" => changed.changes[0].option_key = "Other".into(),
            "id" => changed.changes[0].option_id = 19,
            "instruction" => changed.changes[0].instruction.instruction_id = 1,
            _ => changed.changes[0].instruction.phase_id = 1,
        }
        assert!(changed.review(&catalog(), "revision".into(), 0).is_err());
    }
    let mut duplicate = draft.clone();
    duplicate.changes.push(draft.changes[0].clone());
    assert!(duplicate.review(&catalog(), "revision".into(), 0).is_err());
}

#[test]
fn ai_context_is_observed_options_not_native_dispatch_authority() {
    let mut source = serde_json::to_value(catalog()).unwrap();
    source["observed"]["nativeOrderSource"] = json!({"nativeImageSha256":"c".repeat(64),"staticMappingVerified":true,"runtimeValidated":false});
    // The generic journal fixture deliberately uses two synthetic option IDs.
    // AI intent requires a complete supported instruction catalogue instead.
    let options = fm27_core::normal_instructions::NormalInstruction::Tempo.options();
    source["schema"]["groups"][2]["entries"] = json!(options
        .iter()
        .map(|(id, key)| json!({"key":key,"nativeValue":id}))
        .collect::<Vec<_>>());
    source["observed"]["associations"][0]["options"] = json!(options.iter().enumerate().map(|(ordinal,(id,key))| json!({"key":key,"nativeValue":id,"ordinal":ordinal,"nativeOrdinal":ordinal,"label":key,"description":null})).collect::<Vec<_>>());
    let catalog: TacticCatalogView = serde_json::from_value(source).unwrap();
    assert!(TacticPromptContext::from_catalog(&catalog, "revision".into()).is_ok());
    let mut schema_only = catalog;
    schema_only.observed = None;
    schema_only.state = TacticCatalogState::SchemaOnly;
    assert!(TacticPromptContext::from_catalog(&schema_only, "revision".into()).is_err());
}

#[test]
fn keyed_tactic_absence_is_a_durable_seal_against_late_intent() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let id = fm27_core::edits::OperationId::parse(&"e".repeat(32)).unwrap();
    assert_eq!(store.tactic_request_status(&id).unwrap()["state"], "absent");
    let plan = plan(&store, 10, 20);
    let request = TacticClientRequest::Apply {
        operation_id: id.clone(),
        proposal: plan.proposal.clone(),
        guard: "f".repeat(64),
        policy_revision: store.workspace_policy().revision,
    };
    assert!(store
        .prepare_tactic_action_once(request, &verified(plan))
        .is_err());
    assert!(store.tactic_action(&id).unwrap().is_none());
    assert_eq!(store.observation_status().state, ObservationState::Ready);
}

#[test]
fn keyed_tactic_duplicates_return_the_existing_pending_row_and_never_new_authority() {
    use fm27_core::tactic_journal::TacticAdmission;
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let plan = plan(&store, 10, 20);
    let id = fm27_core::edits::OperationId::parse(&"e".repeat(32)).unwrap();
    let request = TacticClientRequest::Apply {
        operation_id: id.clone(),
        proposal: plan.proposal.clone(),
        guard: "f".repeat(64),
        policy_revision: store.workspace_policy().revision,
    };
    let proof = verified(plan);
    assert!(matches!(
        store
            .prepare_tactic_action_once(request.clone(), &proof)
            .unwrap(),
        TacticAdmission::Fresh(_)
    ));
    assert!(matches!(
        store
            .prepare_tactic_action_once(request.clone(), &proof)
            .unwrap(),
        TacticAdmission::Existing(_)
    ));
    let mut changed = request;
    let TacticClientRequest::Apply { guard, .. } = &mut changed else {
        panic!()
    };
    *guard = "a".repeat(64);
    assert!(store.prepare_tactic_action_once(changed, &proof).is_err());
    assert_eq!(store.tactic_actions(100).unwrap().len(), 1);
    let status = store.tactic_request_status(&id).unwrap();
    assert_eq!(status["state"], "pending");
    assert_eq!(status["sealed"], true);
    assert!(!status.to_string().contains("dependencyState"));
    assert!(!status.to_string().contains("nativeOrdinal"));
    assert!(!status.to_string().contains("guard"));
}

#[test]
fn normal_tactic_status_survives_editor_off_without_disclosing_private_explanation() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .unwrap();
    let mut plan = plan(&store, 10, 20);
    plan.proposal.explanation = "PRIVATE CURRENT ABILITY 180".into();
    let pending = store.prepare_tactic_action(&verified(plan)).unwrap();
    let id = pending.id().clone();
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: false,
            hidden_information: false,
        })
        .unwrap();
    let status = store.tactic_request_status(&id).unwrap();
    assert_eq!(status["state"], "pending");
    assert!(!status.to_string().contains("PRIVATE CURRENT ABILITY 180"));
}

#[test]
fn keyed_undo_is_exact_normal_inverse_with_a_distinct_once_only_id() {
    use fm27_core::tactic_journal::TacticAdmission;
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let original = store
        .prepare_tactic_action(&verified(plan(&store, 10, 20)))
        .unwrap();
    record(&mut store, &original);
    refresh(&mut store, 1);
    let undo_plan = verified(plan(&store, 20, 10));
    let proof =
        VerifiedTacticUndo::from_adapter(original.id().clone(), &undo_plan, |_| Ok(())).unwrap();
    let request = TacticClientRequest::Undo {
        operation_id: fm27_core::edits::OperationId::parse(&"e".repeat(32)).unwrap(),
        undo_of: original.id().clone(),
        capture_revision: store.roster_revision(),
    };
    assert!(matches!(
        store
            .prepare_tactic_undo_once(request.clone(), &undo_plan, &proof)
            .unwrap(),
        TacticAdmission::Fresh(_)
    ));
    assert!(matches!(
        store
            .prepare_tactic_undo_once(request, &undo_plan, &proof)
            .unwrap(),
        TacticAdmission::Existing(_)
    ));
    assert_eq!(store.tactic_actions(100).unwrap().len(), 2);
}

#[test]
fn private_preview_cannot_be_admitted_under_a_later_public_policy_revision() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .unwrap();
    let mut plan = plan(&store, 10, 20);
    plan.proposal.explanation = "PRIVATE 180".into();
    let id = fm27_core::edits::OperationId::parse(&"e".repeat(32)).unwrap();
    let request = TacticClientRequest::Apply {
        operation_id: id.clone(),
        proposal: plan.proposal.clone(),
        guard: "f".repeat(64),
        policy_revision: store.workspace_policy().revision,
    };
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: false,
            hidden_information: false,
        })
        .unwrap();
    assert!(store
        .prepare_tactic_action_once(request, &verified(plan))
        .is_err());
    assert!(store.tactic_action(&id).unwrap().is_none());
    assert_eq!(store.observation_status().state, ObservationState::Ready);
}

#[test]
fn keyed_private_explanation_is_redacted_after_revocation_and_old_world_status_retires() {
    let mut store = Store::memory().unwrap();
    live(&mut store);
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .unwrap();
    let mut plan = plan(&store, 10, 20);
    plan.proposal.explanation = "PRIVATE 180".into();
    let id = fm27_core::edits::OperationId::parse(&"e".repeat(32)).unwrap();
    let request = TacticClientRequest::Apply {
        operation_id: id.clone(),
        proposal: plan.proposal.clone(),
        guard: "f".repeat(64),
        policy_revision: store.workspace_policy().revision,
    };
    store
        .prepare_tactic_action_once(request, &verified(plan))
        .unwrap();
    assert!(store
        .tactic_request_status(&id)
        .unwrap()
        .to_string()
        .contains("PRIVATE 180"));
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: false,
            hidden_information: false,
        })
        .unwrap();
    let status = store.tactic_request_status(&id).unwrap();
    assert_eq!(status["state"], "pending");
    assert!(!status.to_string().contains("PRIVATE 180"));
    let mut new = store.snapshot().clone();
    new.career_id = Some("new-career".into());
    store.replace(new).unwrap();
    let status = store.tactic_request_status(&id).unwrap();
    assert_eq!(status["state"], "retired");
    assert!(status.get("entry").is_none());
}
