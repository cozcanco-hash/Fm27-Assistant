//! Synthetic callback/transport fixtures; no native game or writer is used.
use fm27_core::{
    assistant::Assistant,
    bridge::{BridgeServer, Descriptor, EditAction, GameEdits, MAX_REQUEST},
    codex::CodexBridge,
    Store,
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
fn host(dir: &std::path::Path) -> Arc<Assistant> {
    let mut store = Store::memory().unwrap();
    let mut snapshot = fm27_core::demo_snapshot();
    snapshot.source = fm27_core::Source::Live;
    snapshot.career_id = None;
    store.replace(snapshot).unwrap();
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .unwrap();
    Assistant::new(store, CodexBridge::new(dir.join("unused-codex")))
}
fn descriptor(dir: &std::path::Path) -> Descriptor {
    serde_json::from_slice(&std::fs::read(dir.join("in-game/bridge.json")).unwrap()).unwrap()
}
async fn call(d: &Descriptor, params: Value, token: &str) -> Value {
    let mut stream = TcpStream::connect(("127.0.0.1", d.port)).await.unwrap();
    let mut body = serde_json::to_vec(
        &json!({"protocol":1,"token":token,"method":"gameEdits","params":params}),
    )
    .unwrap();
    body.push(b'\n');
    stream.write_all(&body).await.unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).await.unwrap();
    serde_json::from_str(&line).unwrap()
}
fn context(uid: u32) -> Value {
    json!({"careerId":null,"sessionId":"12".repeat(16),"nativeContextId":"34".repeat(32),"captureRevision":"fixture:1","playerUid":uid})
}
fn entry(uid: u32, state: &str) -> Value {
    json!({"operationId":"56".repeat(16),"request":{"context":context(uid),"field":"keepHistoryAfterRetirement","expectedBefore":{"unit":"boolean","value":false},"requestedAfter":{"unit":"boolean","value":true}},"nativeBefore":{"unit":"boolean","value":false},"nativeAfter":{"unit":"boolean","value":true},"direction":"apply","undoOf":null,"state":state,"indeterminateReason":null,"readback":{"before":{"unit":"boolean","value":false},"after":{"unit":"boolean","value":true},"outcome":"applied"}})
}
#[tokio::test]
async fn old_constructor_has_no_fake_edit_transport() {
    let dir = tempfile::tempdir().unwrap();
    let server = BridgeServer::start_with_capture(host(dir.path()), dir.path(), None)
        .await
        .unwrap();
    let d = descriptor(dir.path());
    let response = call(&d, json!({"action":"inspect","playerId":1}), &d.token).await;
    assert_eq!(response["ok"], false);
    assert!(response["error"].as_str().unwrap().contains("hazır değil"));
    server.stop().await;
}
#[tokio::test]
async fn edit_transport_is_authenticated_closed_bounded_and_filters_other_players() {
    let dir = tempfile::tempdir().unwrap();
    let current_host = host(dir.path());
    let revision = current_host
        .read(|store| Ok(store.roster_revision()))
        .await
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let edits: GameEdits = Arc::new(move |action| {
        seen.fetch_add(1, Ordering::Relaxed);
        let revision = revision.clone();
        Box::pin(async move {
            Ok(match action {
                EditAction::Inspect { player_id, .. } => {
                    json!({"field":"keepHistoryAfterRetirement","playerId":player_id,"playerName":"Fixture player","value":false,"canEdit":false,"context":context(player_id),"message":"Fixture only"})
                }
                EditAction::Journal { .. } => {
                    let mut first = entry(1, "confirmed");
                    first["request"]["context"]["captureRevision"] = json!(revision);
                    json!([first, entry(2, "confirmed")])
                }
                EditAction::Apply { .. } => entry(1, "pending"),
                EditAction::Undo { .. } => Value::Null,
            })
        })
    });
    let server = BridgeServer::start_with_game_edits(current_host, dir.path(), None, Some(edits))
        .await
        .unwrap();
    let d = descriptor(dir.path());
    assert_eq!(
        call(
            &d,
            json!({"action":"inspect","playerId":1}),
            &"0".repeat(64)
        )
        .await["ok"],
        false
    );
    for malformed in [
        json!({"action":"inspect","playerId":0}),
        json!({"action":"inspect","playerId":1,"address":123}),
        json!({"action":"set","method":"anything"}),
        json!({"action":"undo","operationId":"0x123"}),
    ] {
        assert_eq!(call(&d, malformed, &d.token).await["ok"], false);
    }
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    let result = call(&d, json!({"action":"inspect","playerId":1}), &d.token).await;
    assert_eq!(result["ok"], true);
    assert_eq!(result["result"]["canEdit"], false);
    assert!(result["result"].get("token").is_none());
    let history = call(&d, json!({"action":"journal","playerId":1}), &d.token).await;
    assert_eq!(history["result"].as_array().unwrap().len(), 1);
    assert_eq!(history["result"][0]["request"]["context"]["playerUid"], 1);
    let apply = call(
        &d,
        json!({"action":"apply","request":entry(1,"pending")["request"]}),
        &d.token,
    )
    .await;
    assert_eq!(apply["ok"], false); // Pending must never become a success receipt.
    let before = calls.load(Ordering::Relaxed);
    let mut stream = TcpStream::connect(("127.0.0.1", d.port)).await.unwrap();
    stream
        .write_all(&vec![b'x'; MAX_REQUEST + 1])
        .await
        .unwrap();
    stream.shutdown().await.unwrap();
    let mut line = String::new();
    let _ = BufReader::new(stream).read_line(&mut line).await;
    assert!(line.is_empty());
    assert_eq!(calls.load(Ordering::Relaxed), before);
    server.stop().await;
}

#[tokio::test]
async fn numeric_previews_preserve_field_units_and_reject_private_or_mismatched_responses() {
    use fm27_core::edits::EditField;
    let dir = tempfile::tempdir().unwrap();
    let edits: GameEdits = Arc::new(|action| {
        Box::pin(async move {
            let EditAction::Inspect { player_id, field } = action else {
                return Ok(Value::Null);
            };
            let mut result = json!({"field":field,"playerId":player_id,"playerName":"Fixture player","value":165,"unit":"ability","canEdit":true,"context":context(player_id),"message":"Synthetic callback only"});
            match field {
                EditField::PotentialAbility => result["field"] = json!("currentAbility"),
                EditField::ConditionPercent => {
                    result["value"] = json!(97);
                    result["unit"] = json!("conditionPercent");
                    result["nativeValue"] = json!(9740);
                }
                EditField::ClubBalance => {
                    result["value"] = json!(-12345);
                    result["unit"] = json!("moneyGbp");
                    result["context"]["clubId"] = json!(1871);
                }
                EditField::ClubWeeklyWageBudget => {
                    result["unit"] = json!("moneyGbp");
                    result["context"]["clubId"] = json!(1871);
                }
                _ => {}
            }
            Ok(result)
        })
    });
    let server =
        BridgeServer::start_with_game_edits(host(dir.path()), dir.path(), None, Some(edits))
            .await
            .unwrap();
    let d = descriptor(dir.path());
    for field in ["currentAbility", "clubBalance"] {
        let r = call(
            &d,
            json!({"action":"inspect","playerId":1,"field":field}),
            &d.token,
        )
        .await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["result"]["field"], field);
    }
    for field in [
        "potentialAbility",
        "conditionPercent",
        "clubWeeklyWageBudget",
        "Any.Property",
    ] {
        let r = call(
            &d,
            json!({"action":"inspect","playerId":1,"field":field}),
            &d.token,
        )
        .await;
        assert_eq!(r["ok"], false, "{r}");
    }
    server.stop().await;
}
