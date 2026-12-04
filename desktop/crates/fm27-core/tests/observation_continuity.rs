//! Synthetic Store/admission fixtures; no game, native writer or AI is run.
use fm27_core::{
    assistant::{Assistant, SendRequest},
    codex::CodexBridge,
    conversation::Client,
    edits::*,
    observation::*,
    policy::WorkspacePolicyChange,
    Source, Store,
};
use serde_json::json;

fn fixture(path: Option<&std::path::Path>) -> Store {
    let mut store = path.map_or_else(Store::memory, Store::open).unwrap();
    let mut snapshot = fm27_core::demo_snapshot();
    snapshot.source = Source::Live;
    snapshot.career_id = None;
    snapshot.players[0].current_ability = Some(120);
    snapshot.players[0].potential_ability = Some(180);
    store.replace(snapshot).unwrap();
    mode(&mut store, true);
    store
}
fn mode(store: &mut Store, enabled: bool) {
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: enabled,
            hidden_information: enabled,
        })
        .unwrap();
}
fn request(store: &Store) -> EditRequest {
    EditRequest {
        context: EditContext {
            career_id: None,
            session_id: "12".repeat(16),
            native_context_id: "34".repeat(32),
            capture_revision: store.roster_revision(),
            player_uid: store.snapshot().players[0].id,
            club_id: None,
        },
        field: EditField::CurrentAbility,
        expected_before: EditValue::Ability(120),
        requested_after: EditValue::Ability(121),
    }
}
fn plan(request: EditRequest, before: i16, after: i16) -> VerifiedPlan {
    VerifiedPlan::from_adapter(
        AdapterPlan {
            request,
            native_before: NativeValue::AbilityRaw(before),
            native_after: NativeValue::AbilityRaw(after),
        },
        |_| Ok(()),
    )
    .unwrap()
}
fn confirmed(store: &mut Store) -> JournalEntry {
    let request = request(store);
    let verified = plan(request.clone(), 120, 121);
    let entry = store
        .prepare_edit(request, &verified)
        .unwrap()
        .entry()
        .clone();
    let readback = VerifiedReadback::from_adapter(
        Readback {
            operation_id: entry.operation_id.clone(),
            context: entry.request.context.clone(),
            field: entry.request.field,
            before: Some(entry.native_before),
            after: Some(entry.native_after),
            outcome: ReadbackOutcome::Applied,
        },
        |_| Ok(()),
    )
    .unwrap();
    store.record_edit_readback(&readback).unwrap()
}
fn proof(store: &Store, snapshot: &fm27_core::Snapshot) -> VerifiedCaptureContinuation {
    VerifiedCaptureContinuation::from_adapter(
        CaptureContinuation {
            previous_revision: store.roster_revision(),
            next_captured_at: snapshot.captured_at.clone(),
            session_id: "12".repeat(16),
            context_id: "ab".repeat(32),
        },
        |_| Ok(()),
    )
    .unwrap()
}
fn refresh(store: &mut Store) {
    let mut snapshot = store.snapshot().clone();
    snapshot.players[0].current_ability = Some(121);
    let proof = proof(store, &snapshot);
    store.replace_continued(snapshot, &proof).unwrap();
}

#[test]
fn local_lists_follow_only_a_proved_workspace_continuation() {
    let mut store = fixture(None);
    let uid = store.snapshot().players[0].id;
    let lists = store.create_shortlist("Devam eden kariyer").unwrap();
    let list_id = lists
        .iter()
        .find(|list| list.name == "Devam eden kariyer")
        .unwrap()
        .id;
    store.set_shortlisted(list_id, uid, true).unwrap();
    let old_revision = store.roster_revision();
    refresh(&mut store);
    assert_ne!(store.roster_revision(), old_revision);
    let lists = store.shortlists().unwrap();
    let kept = lists.iter().find(|list| list.id == list_id).unwrap();
    assert_eq!(kept.entries.len(), 1);
    assert_eq!(kept.entries[0].player_id, uid);
    assert!(kept.entries[0].available);
    // Same IDs/names/dates are not proof of another imported/reloaded career.
    let snapshot = store.snapshot().clone();
    store.replace(snapshot).unwrap();
    assert!(!store
        .shortlists()
        .unwrap()
        .iter()
        .any(|list| list.id == list_id));
    assert!(store.set_shortlisted(list_id, uid, true).is_err());
}
fn undo_plan(store: &Store, entry: &JournalEntry) -> VerifiedPlan {
    let mut context = entry.request.context.clone();
    context.capture_revision = store.roster_revision();
    plan(
        EditRequest {
            context,
            field: entry.request.field,
            expected_before: entry.request.requested_after,
            requested_after: entry.request.expected_before,
        },
        121,
        120,
    )
}

#[test]
fn dirty_intent_is_durable_and_restart_never_restores_current_data_or_replays_it() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("observation.sqlite");
    let mut store = fixture(Some(&path));
    let request = request(&store);
    let pending = store
        .prepare_edit(request.clone(), &plan(request.clone(), 120, 121))
        .unwrap();
    let id = pending.id().clone();
    assert_eq!(
        store.observation_status().state,
        ObservationState::RefreshRequired
    );
    assert_eq!(store.observation_status().operation_id, Some(id.clone()));
    assert!(store.current_dashboard().is_err());
    assert!(store.current_visible_snapshot().is_err());
    assert!(store.players(Default::default()).is_err());
    assert!(store
        .prepare_edit(request.clone(), &plan(request, 120, 121))
        .is_err());
    drop(store);
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.observation_status().state,
        ObservationState::RefreshRequired
    );
    assert_eq!(
        store.game_edit(&id).unwrap().unwrap().state,
        EditState::Indeterminate
    );
    assert!(store.require_current_observation().is_err());
    assert!(!store.workspace_policy().editor_enabled);
}

#[test]
fn continued_capture_preserves_current_off_and_mode_isolated_chat_but_not_old_view_revision() {
    let mut store = fixture(None);
    let original_scope = store.workspace_policy().scope;
    let private_scope = store.conversation_scope();
    let id = store
        .begin_conversation_turn("Private turn", Client::Game)
        .unwrap();
    store
        .finish_conversation_turn(&private_scope, id, "Private CA answer", "complete")
        .unwrap();
    let entry = confirmed(&mut store);
    mode(&mut store, false);
    let before = store.workspace_policy();
    let old_revision = store.roster_revision();
    refresh(&mut store);
    assert_eq!(store.workspace_policy().scope, original_scope);
    assert!(!store.workspace_policy().editor_enabled);
    assert!(!store.workspace_policy().hidden_information);
    assert!(store.workspace_policy().revision > before.revision);
    assert_ne!(store.roster_revision(), old_revision);
    assert_eq!(store.observation_status().state, ObservationState::Ready);
    assert!(store.conversation().unwrap().is_empty());
    assert_eq!(
        store.current_visible_snapshot().unwrap().players[0].current_ability,
        None
    );
    assert!(store.undo_candidate(&entry.operation_id).is_ok());
    mode(&mut store, true);
    assert_eq!(store.conversation_scope(), private_scope);
    assert_eq!(store.conversation().unwrap()[1].text, "Private CA answer");
    let snapshot = store.snapshot().clone();
    store.replace(snapshot).unwrap();
    assert_ne!(store.workspace_policy().scope, original_scope);
    assert!(!store.workspace_policy().editor_enabled);
    assert!(store.conversation().unwrap().is_empty());
    assert!(store.undo_candidate(&entry.operation_id).is_err());
}

#[test]
fn continuation_only_relaxes_capture_revision_and_still_requires_exact_guard_and_endpoints() {
    let mut store = fixture(None);
    let entry = confirmed(&mut store);
    assert!(store.undo_candidate(&entry.operation_id).is_err());
    refresh(&mut store);
    let verified = undo_plan(&store, &entry);
    assert!(store.prepare_undo(&entry.operation_id, &verified).is_err());
    for altered in 0..4 {
        let mut request = verified_request(&store, &entry);
        match altered {
            0 => request.context.session_id = "56".repeat(16),
            1 => request.context.native_context_id = "78".repeat(32),
            2 => request.context.career_id = Some("different".into()),
            _ => request.requested_after = EditValue::Ability(119),
        }
        let after = if altered == 3 { 119 } else { 120 };
        let bad = plan(request, 121, after);
        let proof =
            VerifiedUndoContinuation::from_adapter(entry.operation_id.clone(), &bad, |_| Ok(()))
                .unwrap();
        assert!(store
            .prepare_undo_continued(&entry.operation_id, &bad, &proof)
            .is_err());
    }
    let proof =
        VerifiedUndoContinuation::from_adapter(entry.operation_id.clone(), &verified, |_| Ok(()))
            .unwrap();
    let undo = store
        .prepare_undo_continued(&entry.operation_id, &verified, &proof)
        .unwrap();
    assert_eq!(
        undo.entry().request.context.capture_revision,
        store.roster_revision()
    );
    assert_ne!(
        undo.entry().request.context.capture_revision,
        entry.request.context.capture_revision
    );
    assert_eq!(
        store
            .game_edit(&entry.operation_id)
            .unwrap()
            .unwrap()
            .request,
        entry.request
    );
}
fn verified_request(store: &Store, entry: &JournalEntry) -> EditRequest {
    let mut context = entry.request.context.clone();
    context.capture_revision = store.roster_revision();
    EditRequest {
        context,
        field: entry.request.field,
        expected_before: entry.request.requested_after,
        requested_after: entry.request.expected_before,
    }
}

#[test]
fn failed_snapshot_commit_keeps_dirty_state_policy_and_lineage_unpublished() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("failure.sqlite");
    let mut store = fixture(Some(&path));
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_dirty BEFORE UPDATE ON observation_status WHEN NEW.state='refreshRequired' BEGIN SELECT RAISE(FAIL,'synthetic intent failure'); END;").unwrap();
    let request = request(&store);
    assert!(store
        .prepare_edit(request.clone(), &plan(request, 120, 121))
        .is_err());
    assert!(store.game_edits(100).unwrap().is_empty());
    assert_eq!(store.observation_status().state, ObservationState::Ready);
    db.execute_batch("DROP TRIGGER fail_dirty").unwrap();
    let entry = confirmed(&mut store);
    let before_revision = store.roster_revision();
    let before_policy = store.workspace_policy();
    db.execute_batch("CREATE TRIGGER fail_ready BEFORE UPDATE ON observation_status WHEN NEW.state='ready' BEGIN SELECT RAISE(FAIL,'synthetic publication failure'); END;").unwrap();
    let next = store.snapshot().clone();
    let proof = proof(&store, &next);
    assert!(store.replace_continued(next, &proof).is_err());
    assert_eq!(store.roster_revision(), before_revision);
    assert_eq!(store.workspace_policy(), before_policy);
    assert_eq!(
        store.observation_status().state,
        ObservationState::RefreshRequired
    );
    assert_eq!(
        store.game_edit(&entry.operation_id).unwrap().unwrap().state,
        EditState::Confirmed
    );
    db.execute_batch("DROP TRIGGER fail_ready").unwrap();
    refresh(&mut store);
    assert!(store.undo_candidate(&entry.operation_id).is_ok());
}

#[test]
fn projected_success_stays_confirmed_after_refresh_becomes_stale_and_hidden_values_stay_private() {
    let mut store = fixture(None);
    let entry = confirmed(&mut store);
    refresh(&mut store);
    mode(&mut store, false);
    let completion = EditCompletion {
        undo: store.undo_availability(&entry.operation_id).unwrap(),
        entry,
        refresh: EditRefresh {
            state: EditRefreshState::Refreshed,
            same_workspace: true,
            captured_at: Some(store.snapshot().captured_at.clone()),
            roster_revision: Some(store.roster_revision()),
            message: "Synthetic refresh".into(),
        },
    };
    let current = store.project_edit_completion(&completion).unwrap();
    assert_eq!(current["state"], "confirmed");
    assert_eq!(current["redacted"], true);
    assert_eq!(current["refresh"]["state"], "refreshed");
    assert_eq!(
        current["undo"]["captureRevision"],
        json!(store.roster_revision())
    );
    assert!(current.get("nativeBefore").is_none());
    store.replace(store.snapshot().clone()).unwrap();
    let stale = store.project_edit_completion(&completion).unwrap();
    assert_eq!(stale["state"], "confirmed");
    assert_eq!(stale["refresh"]["state"], "required");
    assert_eq!(stale["undo"], serde_json::Value::Null);
}

#[test]
fn bounded_lineage_expires_old_undo_and_rejects_changed_world_proofs() {
    let mut store = fixture(None);
    let entry = confirmed(&mut store);
    let old_policy = store.workspace_policy();
    let mut changed = store.snapshot().clone();
    changed.club = "Other synthetic club".into();
    let proof = proof(&store, &changed);
    assert!(store.replace_continued(changed, &proof).is_err());
    assert_eq!(store.workspace_policy(), old_policy);
    for _ in 0..MAX_CONTINUED_REVISIONS {
        refresh(&mut store);
    }
    assert!(store.undo_candidate(&entry.operation_id).is_err());
}

#[test]
fn optional_undo_lookup_failure_does_not_erase_a_confirmed_completion() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("optional-undo.sqlite");
    let mut store = fixture(Some(&path));
    let entry = confirmed(&mut store);
    refresh(&mut store);
    let completion = EditCompletion {
        undo: store.undo_availability(&entry.operation_id).unwrap(),
        entry,
        refresh: EditRefresh {
            state: EditRefreshState::Refreshed,
            same_workspace: true,
            captured_at: Some(store.snapshot().captured_at.clone()),
            roster_revision: Some(store.roster_revision()),
            message: "Synthetic refresh".into(),
        },
    };
    // Model a later optional journal failure, after the host has already
    // independently verified and returned the mutation's typed receipt.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("DROP TABLE game_edit_journal")
        .unwrap();
    let projected = store.project_edit_completion(&completion).unwrap();
    assert_eq!(projected["state"], "confirmed");
    assert_eq!(projected["refresh"]["state"], "refreshed");
    assert_eq!(projected["undo"], serde_json::Value::Null);
}

#[tokio::test]
async fn dirty_observation_blocks_ai_before_starting_a_provider_turn_and_disconnect_revokes_lineage(
) {
    let mut store = fixture(None);
    let entry = confirmed(&mut store);
    let host = Assistant::new(
        store,
        CodexBridge::new(std::path::PathBuf::from("unused-synthetic-codex")),
    );
    let scope = host.conversation().await.unwrap().scope;
    assert!(host
        .send(
            SendRequest {
                scope,
                prompt: "Analyse current squad".into()
            },
            Client::Game
        )
        .await
        .is_err());
    host.read(|store| {
        refresh(store);
        Ok(())
    })
    .await
    .unwrap();
    assert!(host
        .read(move |store| Ok(store.undo_candidate(&entry.operation_id).is_ok()))
        .await
        .unwrap());
    host.reset_workspace_policy_now().unwrap();
    host.read(|store| {
        assert_eq!(
            store.observation_status().state,
            ObservationState::Unavailable
        );
        assert!(!store.workspace_policy().editor_enabled);
        assert!(store.require_current_observation().is_err());
        Ok(())
    })
    .await
    .unwrap();
}
