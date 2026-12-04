//! Synthetic workspace/capability fixtures. No actual game process is used.
use fm27_core::{
    conversation::Client,
    edits::{
        AdapterPlan, EditContext, EditField, EditRequest, EditValue, NativeValue, VerifiedPlan,
    },
    policy::WorkspacePolicyChange,
    scouting::{PlayerQuery, PlayerSort},
    Store,
};

fn select(store: &mut Store, editor: bool, hidden: bool) {
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: editor,
            hidden_information: hidden,
        })
        .unwrap();
}

fn with_private_observations() -> Store {
    let mut store = Store::memory().unwrap();
    let mut snapshot = fm27_core::demo_snapshot();
    for player in &mut snapshot.players {
        player.current_ability = Some(123);
        player.potential_ability = Some(187);
        player
            .hidden_attributes
            .insert("professionalism".into(), 19);
    }
    store.replace(snapshot).unwrap();
    store
}

#[test]
fn default_public_projection_does_not_destroy_or_reveal_private_observations() {
    let mut store = with_private_observations();
    assert!(!store.workspace_policy().editor_enabled);
    assert!(!store.workspace_policy().hidden_information);
    assert!(store.require_editor().is_err());
    let public = store.visible_snapshot();
    assert!(public
        .players
        .iter()
        .all(|player| player.current_ability.is_none()
            && player.potential_ability.is_none()
            && player.hidden_attributes.is_empty()));
    assert!(store
        .dashboard()
        .analysis
        .slots
        .iter()
        .filter_map(|slot| slot.player.as_ref())
        .all(|player| player.current_ability.is_none() && player.potential_ability.is_none()));
    assert_eq!(store.snapshot().players[0].current_ability, Some(123));
    assert!(store
        .players(PlayerQuery {
            min_ca: Some(1),
            ..Default::default()
        })
        .is_err());
    assert!(store
        .players(PlayerQuery {
            sort: PlayerSort::Potential,
            ..Default::default()
        })
        .is_err());
    select(&mut store, true, false);
    assert!(store
        .require_editor_for(EditField::ConditionPercent)
        .is_ok());
    assert!(store.require_editor_for(EditField::CurrentAbility).is_err());
    assert!(store.visible_snapshot().players[0]
        .current_ability
        .is_none());
    select(&mut store, true, true);
    assert!(store.require_editor_for(EditField::CurrentAbility).is_ok());
    assert_eq!(
        store.visible_snapshot().players[0].current_ability,
        Some(123)
    );
    assert!(store
        .players(PlayerQuery {
            min_ca: Some(123),
            ..Default::default()
        })
        .is_ok());
    select(&mut store, false, false);
    assert!(store.visible_snapshot().players[0]
        .current_ability
        .is_none());
}

#[test]
fn stale_mode_commands_cannot_reenable_a_replaced_career_or_override_a_new_selection() {
    let mut store = with_private_observations();
    let old = store.workspace_policy();
    select(&mut store, true, true);
    assert!(store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: old.scope,
            revision: old.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .is_err());
    let old = store.workspace_policy();
    let mut next = store.snapshot().clone();
    next.club = "Another fixture club".into();
    next.career_id = Some("another-fixture-career".into());
    next.source = fm27_core::Source::Manual;
    store.replace(next).unwrap();
    assert!(!store.workspace_policy().editor_enabled);
    assert!(store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: old.scope,
            revision: old.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .is_err());
    let now = store.workspace_policy();
    assert!(store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: now.scope,
            revision: now.revision,
            editor_enabled: false,
            hidden_information: true,
        })
        .is_err());
}

#[test]
fn hidden_context_and_conversation_history_are_isolated_from_the_public_mode() {
    let mut store = with_private_observations();
    let public_scope = store.conversation_scope();
    let id = store
        .begin_conversation_turn("Public report", Client::Game)
        .unwrap();
    store
        .finish_conversation_turn(&public_scope, id, "Public answer", "complete")
        .unwrap();
    select(&mut store, true, true);
    let private_scope = store.conversation_scope();
    assert_ne!(private_scope, public_scope);
    assert!(store.conversation().unwrap().is_empty());
    let id = store
        .begin_conversation_turn("Hidden request", Client::Game)
        .unwrap();
    store
        .finish_conversation_turn(
            &private_scope,
            id,
            "PRIVATE FIXTURE CA 123 PA 187",
            "complete",
        )
        .unwrap();
    let private_context =
        fm27_core::analysis::prompt_context(&store.visible_snapshot(), store.formation());
    assert!(private_context.contains("\"currentAbility\":123"));
    select(&mut store, false, false);
    let public_context =
        fm27_core::analysis::prompt_context(&store.visible_snapshot(), store.formation());
    assert!(!public_context.contains("\"currentAbility\":123"));
    assert!(!public_context.contains("\"potentialAbility\":187"));
    assert!(!public_context.contains("\"professionalism\":19"));
    assert!(store
        .conversation_history()
        .unwrap()
        .iter()
        .all(|message| !message.text.contains("PRIVATE FIXTURE")));
    assert_eq!(store.conversation().unwrap().len(), 2);
}

#[test]
fn disabled_editor_denies_intent_even_if_a_caller_supplies_a_verified_adapter_plan() {
    let mut store = with_private_observations();
    let mut snapshot = store.snapshot().clone();
    snapshot.source = fm27_core::Source::Live;
    snapshot.career_id = None;
    store.replace(snapshot).unwrap();
    let request = EditRequest {
        context: EditContext {
            career_id: None,
            session_id: "12".repeat(16),
            native_context_id: "34".repeat(32),
            capture_revision: store.roster_revision(),
            player_uid: store.snapshot().players[0].id,
            club_id: None,
        },
        field: EditField::ConditionPercent,
        expected_before: EditValue::ConditionPercent(99),
        requested_after: EditValue::ConditionPercent(100),
    };
    let plan = VerifiedPlan::from_adapter(
        AdapterPlan {
            request: request.clone(),
            native_before: NativeValue::ConditionRaw(9900),
            native_after: NativeValue::ConditionRaw(10000),
        },
        |_| Ok(()),
    )
    .unwrap();
    assert!(store.prepare_edit(request.clone(), &plan).is_err());
    assert!(store.game_edits(100).unwrap().is_empty());
    select(&mut store, true, false);
    assert!(store.prepare_edit(request, &plan).is_ok());
}

#[test]
fn editor_selection_never_survives_a_host_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("policy.sqlite");
    let mut store = Store::open(&path).unwrap();
    select(&mut store, true, true);
    drop(store);
    let restored = Store::open(&path).unwrap();
    assert!(!restored.workspace_policy().editor_enabled);
    assert!(!restored.workspace_policy().hidden_information);
}

#[tokio::test]
async fn off_does_not_wait_for_the_edit_permit_and_preserves_already_prepared_work() {
    use fm27_core::{assistant::Assistant, codex::CodexBridge};
    let dir = tempfile::tempdir().unwrap();
    let mut store = with_private_observations();
    let mut snapshot = store.snapshot().clone();
    snapshot.source = fm27_core::Source::Live;
    snapshot.career_id = None;
    store.replace(snapshot).unwrap();
    select(&mut store, true, false);
    let request = EditRequest {
        context: EditContext {
            career_id: None,
            session_id: "12".repeat(16),
            native_context_id: "34".repeat(32),
            capture_revision: store.roster_revision(),
            player_uid: store.snapshot().players[0].id,
            club_id: None,
        },
        field: EditField::ConditionPercent,
        expected_before: EditValue::ConditionPercent(99),
        requested_after: EditValue::ConditionPercent(100),
    };
    let plan = VerifiedPlan::from_adapter(
        AdapterPlan {
            request: request.clone(),
            native_before: NativeValue::ConditionRaw(9900),
            native_after: NativeValue::ConditionRaw(10000),
        },
        |_| Ok(()),
    )
    .unwrap();
    let prepared = store.prepare_edit(request.clone(), &plan).unwrap();
    let before = serde_json::to_value(prepared.entry()).unwrap();
    let host = Assistant::new(store, CodexBridge::new(dir.path().join("unused-codex")));
    let permit = host.game_edit_permit().unwrap();
    let policy = host.workspace_policy().await.unwrap();
    // Expanding to hidden information is still blocked beneath active work.
    assert!(host
        .set_workspace_policy(WorkspacePolicyChange {
            scope: policy.scope.clone(),
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .await
        .is_err());
    let off = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        host.set_workspace_policy(WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: false,
            hidden_information: false,
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!off.editor_enabled);
    let id = prepared.id().clone();
    host.read(move |store| {
        assert_eq!(
            serde_json::to_value(store.game_edit(&id)?.unwrap()).unwrap(),
            before
        );
        let error = store.prepare_edit(request, &plan).unwrap_err().to_string();
        assert!(error.contains("Editör / Hile özellikleri kapalı"));
        assert_eq!(store.game_edits(100)?.len(), 1);
        Ok(())
    })
    .await
    .unwrap();
    drop(permit);
    host.shutdown().await;
}

#[tokio::test]
async fn bridge_policy_cannot_be_bypassed_by_direct_edit_or_private_roster_calls() {
    use fm27_core::{
        assistant::Assistant,
        bridge::{BridgeServer, Descriptor, GameEdits},
        codex::CodexBridge,
    };
    use serde_json::{json, Value};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpStream,
    };
    async fn call(d: &Descriptor, method: &str, params: Value) -> Value {
        let mut stream = TcpStream::connect(("127.0.0.1", d.port)).await.unwrap();
        let mut body = serde_json::to_vec(
            &json!({"protocol":1,"token":d.token,"method":method,"params":params}),
        )
        .unwrap();
        body.push(b'\n');
        stream.write_all(&body).await.unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).await.unwrap();
        serde_json::from_str(&line).unwrap()
    }
    let dir = tempfile::tempdir().unwrap();
    let host = Assistant::new(
        with_private_observations(),
        CodexBridge::new(dir.path().join("unused-codex")),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let edits: GameEdits = Arc::new(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(Value::Null) })
    });
    let server = BridgeServer::start_with_game_edits(host.clone(), dir.path(), None, Some(edits))
        .await
        .unwrap();
    let d: Descriptor =
        serde_json::from_slice(&std::fs::read(dir.path().join("in-game/bridge.json")).unwrap())
            .unwrap();
    let policy = call(&d, "workspacePolicy", Value::Null).await["result"].clone();
    assert_eq!(policy["editorEnabled"], false);
    assert_eq!(
        call(&d, "gameEdits", json!({"action":"inspect","playerId":1})).await["ok"],
        false
    );
    assert_eq!(
        call(
            &d,
            "gameEdits",
            json!({"action":"undo","operationId":"12".repeat(16)})
        )
        .await["ok"],
        false
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let page = call(&d, "rosterPage", json!({})).await;
    assert!(page["result"]["page"]["players"]
        .as_array()
        .unwrap()
        .iter()
        .all(|player| player["currentAbility"].is_null() && player["potentialAbility"].is_null()));
    let detail = call(&d,"rosterPlayer",json!({"id":1,"capturedAt":page["result"]["capturedAt"],"rosterRevision":page["result"]["rosterRevision"]})).await;
    assert!(detail["result"]["detail"]["player"]
        .get("hiddenAttributes")
        .is_none());
    let mut change = policy.clone();
    change["editorEnabled"] = json!(true);
    change["hiddenInformation"] = json!(true);
    let enabled = call(&d, "setWorkspacePolicy", change.clone()).await;
    assert_eq!(enabled["ok"], true);
    assert_eq!(call(&d, "setWorkspacePolicy", change).await["ok"], false);
    let page = call(&d, "rosterPage", json!({})).await;
    assert_eq!(page["result"]["page"]["players"][0]["currentAbility"], 123);
    let mut off = enabled["result"].clone();
    off["editorEnabled"] = json!(false);
    off["hiddenInformation"] = json!(false);
    assert_eq!(call(&d, "setWorkspacePolicy", off).await["ok"], true);
    let dashboard = call(&d, "dashboard", Value::Null).await;
    assert!(dashboard["result"]["analysis"]["slots"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|slot| slot.get("player").filter(|p| !p.is_null()))
        .all(|p| p["currentAbility"].is_null()));
    server.stop().await;
    host.shutdown().await;
}
