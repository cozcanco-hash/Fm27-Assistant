//! Synthetic end-to-end policy regressions through the authenticated bridge.
//! Adapter callbacks below never contact a game or establish a native writer.
use fm27_core::{
    assistant::Assistant,
    bridge::{BridgeServer, Descriptor, EditAction, GameEdits},
    codex::CodexBridge,
    edits::{
        AdapterPlan, EditContext, EditField, EditRequest, EditValue, JournalEntry, NativeValue,
        Readback, ReadbackOutcome, VerifiedPlan, VerifiedReadback,
    },
    policy::WorkspacePolicyChange,
    Source, Store,
};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    sync::Notify,
    time::{timeout, Duration},
};

fn fixture() -> Store {
    let mut store = Store::memory().unwrap();
    let mut snapshot = fm27_core::demo_snapshot();
    snapshot.source = Source::Live;
    snapshot.career_id = None;
    snapshot.players[0].current_ability = Some(123);
    snapshot.players[0].potential_ability = Some(187);
    snapshot.players[0].condition = Some(99);
    snapshot.players[0]
        .hidden_attributes
        .insert("professionalism".into(), 19);
    store.replace(snapshot).unwrap();
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .unwrap();
    store
}

fn context(store: &Store) -> EditContext {
    EditContext {
        career_id: None,
        session_id: "12".repeat(16),
        native_context_id: "34".repeat(32),
        capture_revision: store.roster_revision(),
        player_uid: store.snapshot().players[0].id,
        club_id: None,
    }
}

fn confirm(store: &mut Store, entry: &JournalEntry) -> JournalEntry {
    let receipt = VerifiedReadback::from_adapter(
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
    store.record_edit_readback(&receipt).unwrap()
}

fn confirmed_edit(store: &mut Store, hidden: bool) -> JournalEntry {
    let (field, before, after, native_before, native_after) = if hidden {
        (
            EditField::CurrentAbility,
            EditValue::Ability(123),
            EditValue::Ability(124),
            NativeValue::AbilityRaw(123),
            NativeValue::AbilityRaw(124),
        )
    } else {
        (
            EditField::ConditionPercent,
            EditValue::ConditionPercent(99),
            EditValue::ConditionPercent(100),
            NativeValue::ConditionRaw(9900),
            NativeValue::ConditionRaw(10000),
        )
    };
    let request = EditRequest {
        context: context(store),
        field,
        expected_before: before,
        requested_after: after,
    };
    let plan = VerifiedPlan::from_adapter(
        AdapterPlan {
            request: request.clone(),
            native_before,
            native_after,
        },
        |_| Ok(()),
    )
    .unwrap();
    let entry = store.prepare_edit(request, &plan).unwrap().entry().clone();
    let confirmed = confirm(store, &entry);
    refresh(store);
    confirmed
}
fn refresh(store: &mut Store) {
    let snapshot = store.snapshot().clone();
    let proof = fm27_core::observation::VerifiedCaptureContinuation::from_adapter(
        fm27_core::observation::CaptureContinuation {
            previous_revision: store.roster_revision(),
            next_captured_at: snapshot.captured_at.clone(),
            session_id: "12".repeat(16),
            context_id: "ab".repeat(32),
        },
        |_| Ok(()),
    )
    .unwrap();
    store.replace_continued(snapshot, &proof).unwrap();
}

fn descriptor(directory: &std::path::Path) -> Arc<Descriptor> {
    Arc::new(
        serde_json::from_slice(&std::fs::read(directory.join("in-game/bridge.json")).unwrap())
            .unwrap(),
    )
}

async fn call(descriptor: &Descriptor, method: &str, params: Value) -> Value {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(("127.0.0.1", descriptor.port))
            .await
            .unwrap();
        let mut body = serde_json::to_vec(&json!({
            "protocol":1,"token":descriptor.token,"method":method,"params":params
        }))
        .unwrap();
        body.push(b'\n');
        stream.write_all(&body).await.unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).await.unwrap();
        serde_json::from_str(&line).unwrap()
    })
    .await
    .expect("synthetic bridge request stalled")
}

async fn off(descriptor: &Descriptor) {
    let current = call(descriptor, "workspacePolicy", Value::Null).await;
    assert_eq!(current["ok"], true);
    let mut change = current["result"].clone();
    change["editorEnabled"] = json!(false);
    change["hiddenInformation"] = json!(false);
    let response = call(descriptor, "setWorkspacePolicy", change).await;
    assert_eq!(response["ok"], true);
    assert_eq!(response["result"]["editorEnabled"], false);
}

#[tokio::test]
async fn hidden_inspection_finishing_after_off_cannot_publish_its_value() {
    let directory = tempfile::tempdir().unwrap();
    let store = fixture();
    let selected = context(&store);
    let uid = selected.player_uid;
    let name = store.snapshot().players[0].name.clone();
    let host = Assistant::new(
        store,
        CodexBridge::new(directory.path().join("unused-codex")),
    );
    let started = Arc::new(Notify::new());
    let released = Arc::new(Notify::new());
    let (signal, wait) = (started.clone(), released.clone());
    let edits: GameEdits = Arc::new(move |action| {
        assert!(matches!(
            action,
            EditAction::Inspect {
                field: EditField::CurrentAbility,
                ..
            }
        ));
        let (signal, wait, selected, name) =
            (signal.clone(), wait.clone(), selected.clone(), name.clone());
        Box::pin(async move {
            signal.notify_one();
            wait.notified().await;
            Ok(
                json!({"field":"currentAbility","unit":"ability","playerId":uid,
                "playerName":name,"value":123,"canEdit":true,"context":selected,
                "message":"Synthetic delayed inspection"}),
            )
        })
    });
    let server =
        BridgeServer::start_with_game_edits(host.clone(), directory.path(), None, Some(edits))
            .await
            .unwrap();
    let descriptor = descriptor(directory.path());
    let client = descriptor.clone();
    let inspection = tokio::spawn(async move {
        call(
            &client,
            "gameEdits",
            json!({"action":"inspect","playerId":uid,"field":"currentAbility"}),
        )
        .await
    });
    timeout(Duration::from_secs(2), started.notified())
        .await
        .unwrap();
    off(&descriptor).await;
    released.notify_one();
    let response = inspection.await.unwrap();
    assert_eq!(response["ok"], false);
    assert!(response.get("result").is_none());
    assert!(!response.to_string().contains("123"));
    server.stop().await;
    host.shutdown().await;
}

#[tokio::test]
async fn hidden_undo_remains_available_off_with_a_redacted_ack_and_durable_journal() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = fixture();
    let original = confirmed_edit(&mut store, true);
    let uid = original.request.context.player_uid;
    let id = original.operation_id.clone();
    let host = Assistant::new(
        store,
        CodexBridge::new(directory.path().join("unused-codex")),
    );
    let callback_host = host.clone();
    let edits: GameEdits = Arc::new(move |action| {
        let host = callback_host.clone();
        Box::pin(async move {
            host.read(move |store| match action {
                EditAction::Undo { operation_id } => {
                    let original = store.game_edit(&operation_id)?.unwrap();
                    let mut request = EditRequest {
                        context: original.request.context.clone(),
                        field: original.request.field,
                        expected_before: original.request.requested_after,
                        requested_after: original.request.expected_before,
                    };
                    request.context.capture_revision = store.roster_revision();
                    let plan = VerifiedPlan::from_adapter(
                        AdapterPlan {
                            request,
                            native_before: original.native_after,
                            native_after: original.native_before,
                        },
                        |_| Ok(()),
                    )?;
                    let proof = fm27_core::edits::VerifiedUndoContinuation::from_adapter(
                        operation_id.clone(),
                        &plan,
                        |_| Ok(()),
                    )?;
                    let pending = store
                        .prepare_undo_continued(&operation_id, &plan, &proof)?
                        .entry()
                        .clone();
                    let entry = confirm(store, &pending);
                    refresh(store);
                    Ok(serde_json::to_value(fm27_core::edits::EditCompletion {
                        entry,
                        refresh: fm27_core::edits::EditRefresh {
                            state: fm27_core::edits::EditRefreshState::Refreshed,
                            same_workspace: true,
                            captured_at: Some(store.snapshot().captured_at.clone()),
                            roster_revision: Some(store.roster_revision()),
                            message: "Synthetic refresh".into(),
                        },
                        undo: None,
                    })?)
                }
                // Deliberately return the trusted store's raw entries. The
                // public bridge boundary must project, regardless of callback.
                EditAction::Journal { .. } => Ok(serde_json::to_value(store.game_edits(100)?)?),
                _ => panic!("unexpected synthetic edit action"),
            })
            .await
        })
    });
    let server =
        BridgeServer::start_with_game_edits(host.clone(), directory.path(), None, Some(edits))
            .await
            .unwrap();
    let descriptor = descriptor(directory.path());
    off(&descriptor).await;
    let response = call(
        &descriptor,
        "gameEdits",
        json!({"action":"undo","operationId":id}),
    )
    .await;
    assert_eq!(response["ok"], true);
    let receipt = &response["result"];
    assert_eq!(receipt["redacted"], true);
    assert_eq!(receipt["state"], "confirmed");
    assert_eq!(receipt["direction"], "undo");
    assert_eq!(receipt["undoOf"], json!(id));
    assert_eq!(receipt["request"]["context"]["playerUid"], uid);
    for key in ["nativeBefore", "nativeAfter", "readback"] {
        assert!(receipt.get(key).is_none(), "revealed {key}");
    }
    for key in ["expectedBefore", "requestedAfter"] {
        assert!(receipt["request"].get(key).is_none(), "revealed {key}");
    }
    assert_eq!(receipt["request"]["context"].as_object().unwrap().len(), 2);
    let journal = call(
        &descriptor,
        "gameEdits",
        json!({"action":"journal","playerId":uid}),
    )
    .await;
    assert_eq!(journal["result"], json!([]));
    host.read(move |store| {
        assert_eq!(
            store.game_edit(&id)?.unwrap().state,
            fm27_core::edits::EditState::Undone
        );
        assert_eq!(store.game_edits(100)?.len(), 2);
        assert!(!store.workspace_policy().editor_enabled);
        Ok(())
    })
    .await
    .unwrap();
    server.stop().await;
    host.shutdown().await;
}

#[tokio::test]
async fn journal_and_undo_do_not_follow_a_same_uid_into_a_replaced_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = fixture();
    let original = confirmed_edit(&mut store, false);
    let uid = original.request.context.player_uid;
    let id = original.operation_id.clone();
    let host = Assistant::new(
        store,
        CodexBridge::new(directory.path().join("unused-codex")),
    );
    let callback_host = host.clone();
    let undo_calls = Arc::new(AtomicUsize::new(0));
    let counter = undo_calls.clone();
    let edits: GameEdits = Arc::new(move |action| {
        let host = callback_host.clone();
        let counter = counter.clone();
        Box::pin(async move {
            match action {
                EditAction::Journal { .. } => {
                    host.read(|store| Ok(serde_json::to_value(store.game_edits(100)?)?))
                        .await
                }
                EditAction::Undo { .. } => {
                    counter.fetch_add(1, Ordering::SeqCst);
                    panic!("stale undo must be rejected before invoking the adapter")
                }
                _ => panic!("unexpected synthetic edit action"),
            }
        })
    });
    let server =
        BridgeServer::start_with_game_edits(host.clone(), directory.path(), None, Some(edits))
            .await
            .unwrap();
    let descriptor = descriptor(directory.path());
    let journal = call(
        &descriptor,
        "gameEdits",
        json!({"action":"journal","playerId":uid}),
    )
    .await;
    assert_eq!(journal["result"].as_array().unwrap().len(), 1);
    host.mutate(move |store| {
        let mut next = store.snapshot().clone();
        next.club = "Different synthetic career".into();
        next.career_id = Some("different-fixture-career".into());
        // Reuse player UID and capturedAt: the committed revision, rather than
        // either plausible scalar alone, must invalidate old operation scope.
        store.replace(next)?;
        assert!(store
            .snapshot()
            .players
            .iter()
            .any(|player| player.id == uid));
        assert!(!store.workspace_policy().editor_enabled);
        Ok(())
    })
    .await
    .unwrap();
    let journal = call(
        &descriptor,
        "gameEdits",
        json!({"action":"journal","playerId":uid}),
    )
    .await;
    assert_eq!(journal["result"], json!([]));
    let undo = call(
        &descriptor,
        "gameEdits",
        json!({"action":"undo","operationId":id}),
    )
    .await;
    assert_eq!(undo["ok"], false);
    assert_eq!(undo_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        host.read(|store| Ok(store.game_edits(100)?.len()))
            .await
            .unwrap(),
        1
    );
    server.stop().await;
    host.shutdown().await;
}
