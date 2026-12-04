//! Native context proofs are synthetic here; no game process is contacted.
use fm27_core::{
    assistant::Assistant,
    bridge::{BridgeServer, Descriptor, RosterCapture, WorkspaceContext, WorkspaceContextStatus},
    codex::CodexBridge,
    conversation::Client,
    policy::WorkspacePolicyChange,
    Error, Source, Store,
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

fn fixture(directory: &std::path::Path) -> Arc<Assistant> {
    let mut store = Store::memory().unwrap();
    let mut snapshot = fm27_core::demo_snapshot();
    snapshot.source = Source::Live;
    snapshot.career_id = None;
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
    let scope = store.conversation_scope();
    let id = store
        .begin_conversation_turn("Kadromu hatırla", Client::Game)
        .unwrap();
    store
        .finish_conversation_turn(&scope, id, "Bu kariyere ait konuşma", "complete")
        .unwrap();
    Assistant::new(store, CodexBridge::new(directory.join("unused-codex")))
}

async fn admitted_context(host: &Assistant) -> WorkspaceContextStatus {
    host.read(|store| {
        Ok(WorkspaceContextStatus {
            connection_ready: true,
            unchanged: true,
            captured_at: Some(store.snapshot().captured_at.clone()),
            roster_revision: Some(store.roster_revision()),
        })
    })
    .await
    .unwrap()
}

fn read_descriptor(directory: &std::path::Path) -> Descriptor {
    serde_json::from_slice(&std::fs::read(directory.join("in-game/bridge.json")).unwrap()).unwrap()
}

async fn call(descriptor: &Descriptor, method: &str, params: Value, token: &str) -> Value {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(("127.0.0.1", descriptor.port))
            .await
            .unwrap();
        let mut body = serde_json::to_vec(&json!({
            "protocol":1,"token":token,"method":method,"params":params
        }))
        .unwrap();
        body.push(b'\n');
        stream.write_all(&body).await.unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).await.unwrap();
        serde_json::from_str(&line).unwrap()
    })
    .await
    .expect("synthetic resume request stalled")
}

fn no_capture(calls: Arc<AtomicUsize>) -> RosterCapture {
    Arc::new(move || {
        calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(Error::Invalid("Resume must never capture".into())) })
    })
}

#[tokio::test]
async fn same_world_resume_preserves_roster_permissions_and_conversation_without_capture() {
    let directory = tempfile::tempdir().unwrap();
    let host = fixture(directory.path());
    let proof = admitted_context(&host).await;
    let policy = host.workspace_policy().await.unwrap();
    let chat = host.conversation().await.unwrap();
    let probes = Arc::new(AtomicUsize::new(0));
    let captures = Arc::new(AtomicUsize::new(0));
    let (seen, proven) = (probes.clone(), proof.clone());
    let context: WorkspaceContext = Arc::new(move || {
        seen.fetch_add(1, Ordering::SeqCst);
        let proven = proven.clone();
        Box::pin(async move { Ok(proven) })
    });
    let server = BridgeServer::start_with_workspace_context(
        host.clone(),
        directory.path(),
        Some(no_capture(captures.clone())),
        None,
        Some(context),
    )
    .await
    .unwrap();
    let descriptor = read_descriptor(directory.path());
    // The frontend cannot substitute a world or ask the probe to read a PID.
    for (params, token) in [
        (Value::Null, "0".repeat(64)),
        (
            json!({"rosterRevision":"chosen-by-panel"}),
            descriptor.token.clone(),
        ),
    ] {
        assert_eq!(
            call(&descriptor, "resumeWorkspace", params, &token).await["ok"],
            false
        );
    }
    assert_eq!(probes.load(Ordering::SeqCst), 0);
    for params in [Value::Null, json!({})] {
        let result = call(&descriptor, "resumeWorkspace", params, &descriptor.token).await;
        assert_eq!(result["ok"], true);
        assert_eq!(result["result"]["unchanged"], true);
        assert_eq!(result["result"]["connectionReady"], true);
        assert_eq!(
            result["result"]["rosterRevision"],
            json!(proof.roster_revision)
        );
        assert_eq!(result["result"]["capturedAt"], json!(proof.captured_at));
        assert_eq!(result["result"]["workspacePolicy"], json!(policy));
    }
    assert_eq!(probes.load(Ordering::SeqCst), 2);
    assert_eq!(captures.load(Ordering::SeqCst), 0);
    let current = host.conversation().await.unwrap();
    assert_eq!(current.scope, chat.scope);
    assert_eq!(json!(current.messages), json!(chat.messages));
    assert_eq!(host.workspace_policy().await.unwrap(), policy);
    server.stop().await;
}

#[tokio::test]
async fn delayed_probe_cannot_restore_a_replaced_snapshot_with_same_ids_and_timestamp() {
    let directory = tempfile::tempdir().unwrap();
    let host = fixture(directory.path());
    let proof = admitted_context(&host).await;
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (signal, wait) = (started.clone(), release.clone());
    let context: WorkspaceContext = Arc::new(move || {
        let (signal, wait, proof) = (signal.clone(), wait.clone(), proof.clone());
        Box::pin(async move {
            signal.notify_one();
            wait.notified().await;
            Ok(proof)
        })
    });
    let server = BridgeServer::start_with_workspace_context(
        host.clone(),
        directory.path(),
        None,
        None,
        Some(context),
    )
    .await
    .unwrap();
    let descriptor = Arc::new(read_descriptor(directory.path()));
    let client = descriptor.clone();
    let pending =
        tokio::spawn(
            async move { call(&client, "resumeWorkspace", Value::Null, &client.token).await },
        );
    timeout(Duration::from_secs(2), started.notified())
        .await
        .unwrap();
    host.mutate(|store| store.replace(store.snapshot().clone()))
        .await
        .unwrap();
    release.notify_one();
    let result = pending.await.unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["result"]["unchanged"], false);
    assert_eq!(result["result"]["capturedAt"], Value::Null);
    assert_eq!(result["result"]["rosterRevision"], Value::Null);
    assert_eq!(result["result"]["workspacePolicy"]["editorEnabled"], false);
    assert!(host.conversation().await.unwrap().messages.is_empty());
    server.stop().await;
}

#[tokio::test]
async fn unchanged_probe_returns_current_revocation_instead_of_restoring_cached_permissions() {
    let directory = tempfile::tempdir().unwrap();
    let host = fixture(directory.path());
    let proof = admitted_context(&host).await;
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (signal, wait) = (started.clone(), release.clone());
    let context: WorkspaceContext = Arc::new(move || {
        let (signal, wait, proof) = (signal.clone(), wait.clone(), proof.clone());
        Box::pin(async move {
            signal.notify_one();
            wait.notified().await;
            Ok(proof)
        })
    });
    let server = BridgeServer::start_with_workspace_context(
        host.clone(),
        directory.path(),
        None,
        None,
        Some(context),
    )
    .await
    .unwrap();
    let descriptor = Arc::new(read_descriptor(directory.path()));
    let client = descriptor.clone();
    let pending =
        tokio::spawn(
            async move { call(&client, "resumeWorkspace", Value::Null, &client.token).await },
        );
    timeout(Duration::from_secs(2), started.notified())
        .await
        .unwrap();
    let current = host.workspace_policy().await.unwrap();
    let revoked = host
        .set_workspace_policy(WorkspacePolicyChange {
            scope: current.scope,
            revision: current.revision,
            editor_enabled: false,
            hidden_information: false,
        })
        .await
        .unwrap();
    release.notify_one();
    let result = pending.await.unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["result"]["unchanged"], true);
    assert_eq!(result["result"]["workspacePolicy"], json!(revoked));
    assert!(host.conversation().await.unwrap().messages.is_empty());
    server.stop().await;
}

#[tokio::test]
async fn failed_or_disconnected_validation_never_falls_back_to_a_capture() {
    for mode in 0..4 {
        let directory = tempfile::tempdir().unwrap();
        let host = fixture(directory.path());
        let captures = Arc::new(AtomicUsize::new(0));
        let context: WorkspaceContext = Arc::new(move || {
            Box::pin(async move {
                match mode {
                    0 => Err(Error::Invalid("Context unknown".into())),
                    1 => Ok(WorkspaceContextStatus {
                        connection_ready: false,
                        unchanged: false,
                        captured_at: Some("stale".into()),
                        roster_revision: Some("stale".into()),
                    }),
                    2 => Ok(WorkspaceContextStatus {
                        connection_ready: false,
                        unchanged: true,
                        captured_at: None,
                        roster_revision: None,
                    }),
                    _ => Ok(WorkspaceContextStatus {
                        connection_ready: true,
                        unchanged: true,
                        captured_at: None,
                        roster_revision: None,
                    }),
                }
            })
        });
        let server = BridgeServer::start_with_workspace_context(
            host,
            directory.path(),
            Some(no_capture(captures.clone())),
            None,
            Some(context),
        )
        .await
        .unwrap();
        let descriptor = read_descriptor(directory.path());
        let result = call(
            &descriptor,
            "resumeWorkspace",
            Value::Null,
            &descriptor.token,
        )
        .await;
        assert_eq!(result["ok"], mode == 1);
        if mode == 1 {
            assert_eq!(result["result"]["connectionReady"], false);
            assert_eq!(result["result"]["unchanged"], false);
            assert_eq!(result["result"]["capturedAt"], Value::Null);
            assert_eq!(result["result"]["rosterRevision"], Value::Null);
        }
        assert_eq!(captures.load(Ordering::SeqCst), 0);
        server.stop().await;
    }
}

#[tokio::test]
async fn legacy_constructor_and_demo_snapshot_cannot_claim_a_verified_live_resume() {
    let directory = tempfile::tempdir().unwrap();
    let host = fixture(directory.path());
    let server = BridgeServer::start(host.clone(), directory.path())
        .await
        .unwrap();
    let descriptor = read_descriptor(directory.path());
    assert_eq!(
        call(
            &descriptor,
            "resumeWorkspace",
            Value::Null,
            &descriptor.token
        )
        .await["ok"],
        false
    );
    server.stop().await;
    host.mutate(|store| store.replace(fm27_core::demo_snapshot()))
        .await
        .unwrap();
    let proof = admitted_context(&host).await;
    let context: WorkspaceContext = Arc::new(move || {
        let proof = proof.clone();
        Box::pin(async move { Ok(proof) })
    });
    let server = BridgeServer::start_with_workspace_context(
        host,
        directory.path(),
        None,
        None,
        Some(context),
    )
    .await
    .unwrap();
    let descriptor = read_descriptor(directory.path());
    let result = call(
        &descriptor,
        "resumeWorkspace",
        Value::Null,
        &descriptor.token,
    )
    .await;
    assert_eq!(result["ok"], true);
    assert_eq!(result["result"]["unchanged"], false);
    server.stop().await;
}
