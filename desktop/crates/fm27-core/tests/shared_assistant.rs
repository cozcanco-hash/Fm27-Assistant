use fm27_core::{
    assistant::{Assistant, SendRequest},
    bridge::{BridgeServer, Descriptor, MAX_REQUEST},
    codex::CodexBridge,
    conversation::Client,
    Store,
};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

fn host(directory: &Path) -> Arc<Assistant> {
    Assistant::new(
        Store::open(&directory.join("assistant.sqlite")).unwrap(),
        CodexBridge::with_executable(
            directory.join("codex"),
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-shared-codex.py"),
        ),
    )
}
async fn done(host: &Assistant) -> fm27_core::assistant::Conversation {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let state = host.conversation().await.unwrap();
            if !state.busy {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}
async fn request(descriptor: &Descriptor, method: &str, params: Value, token: &str) -> Value {
    let mut socket = TcpStream::connect(("127.0.0.1", descriptor.port))
        .await
        .unwrap();
    let mut data =
        serde_json::to_vec(&json!({"protocol":1,"token":token,"method":method,"params":params}))
            .unwrap();
    data.push(b'\n');
    socket.write_all(&data).await.unwrap();
    let mut line = String::new();
    BufReader::new(socket).read_line(&mut line).await.unwrap();
    serde_json::from_str(&line).unwrap()
}

#[tokio::test]
async fn actual_prompt_transport_and_history_respect_mode_disclosure() {
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    host.mutate(|store| {
        let mut snapshot = store.snapshot().clone();
        for player in &mut snapshot.players {
            player.current_ability = Some(123);
            player.potential_ability = Some(187);
            player
                .hidden_attributes
                .insert("professionalism".into(), 19);
        }
        store.replace(snapshot)
    })
    .await
    .unwrap();
    let public = host.conversation().await.unwrap();
    host.send(
        SendRequest {
            scope: public.scope.clone(),
            prompt: "Public tactical report".into(),
        },
        Client::Game,
    )
    .await
    .unwrap();
    done(&host).await;
    let context_path = temp.path().join("codex/captured-context.txt");
    let context = std::fs::read_to_string(&context_path).unwrap();
    assert!(!context.contains("\"currentAbility\":123"));
    assert!(!context.contains("\"professionalism\":19"));
    let policy = host.workspace_policy().await.unwrap();
    host.set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
        scope: policy.scope,
        revision: policy.revision,
        editor_enabled: true,
        hidden_information: true,
    })
    .await
    .unwrap();
    let private = host.conversation().await.unwrap();
    assert!(private.messages.is_empty());
    host.send(
        SendRequest {
            scope: private.scope.clone(),
            prompt: "PRIVATE EDITOR FIXTURE".into(),
        },
        Client::Game,
    )
    .await
    .unwrap();
    done(&host).await;
    let context = std::fs::read_to_string(&context_path).unwrap();
    assert!(context.contains("\"currentAbility\":123"));
    let policy = host.workspace_policy().await.unwrap();
    host.set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
        scope: policy.scope,
        revision: policy.revision,
        editor_enabled: false,
        hidden_information: false,
    })
    .await
    .unwrap();
    assert!(host
        .send(
            SendRequest {
                scope: private.scope,
                prompt: "Stale editor request".into()
            },
            Client::Game
        )
        .await
        .is_err());
    host.send(
        SendRequest {
            scope: public.scope,
            prompt: "Public final report".into(),
        },
        Client::Game,
    )
    .await
    .unwrap();
    done(&host).await;
    let context = std::fs::read_to_string(&context_path).unwrap();
    assert!(!context.contains("PRIVATE EDITOR FIXTURE"));
    assert!(!context.contains("\"currentAbility\":123"));
    assert!(!context.contains("\"professionalism\":19"));
    host.shutdown().await;
}

#[tokio::test]
async fn disabling_editor_interrupts_an_active_private_turn_and_keeps_public_context_clean() {
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    host.mutate(|store| {
        let mut snapshot = store.snapshot().clone();
        for player in &mut snapshot.players {
            player.current_ability = Some(123);
            player.potential_ability = Some(187);
            player
                .hidden_attributes
                .insert("professionalism".into(), 19);
        }
        store.replace(snapshot)
    })
    .await
    .unwrap();
    let policy = host.workspace_policy().await.unwrap();
    host.set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
        scope: policy.scope,
        revision: policy.revision,
        editor_enabled: true,
        hidden_information: true,
    })
    .await
    .unwrap();
    let private = host.conversation().await.unwrap();
    host.send(
        SendRequest {
            scope: private.scope.clone(),
            prompt: "TEST_HOLD_UNTIL_INTERRUPT PRIVATE ACTIVE FIXTURE".into(),
        },
        Client::Game,
    )
    .await
    .unwrap();
    let context_path = temp.path().join("codex/captured-context.txt");
    tokio::time::timeout(Duration::from_secs(5), async {
        while !context_path.is_file() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(host.conversation().await.unwrap().busy);
    assert!(std::fs::read_to_string(&context_path)
        .unwrap()
        .contains("\"currentAbility\":123"));

    // The fixture deliberately cannot finish naturally. OFF must succeed
    // while its AI permit is held and send the real cancellation message.
    let policy = host.workspace_policy().await.unwrap();
    let off = tokio::time::timeout(
        Duration::from_secs(1),
        host.set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: false,
            hidden_information: false,
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!off.editor_enabled && !off.hidden_information);
    let public = host.conversation().await.unwrap();
    assert!(public.messages.is_empty());
    assert!(public.live.is_empty());
    assert_ne!(public.scope, private.scope);
    assert!(host
        .require_editor_for(fm27_core::edits::EditField::ConditionPercent)
        .await
        .is_err());
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if temp.path().join("codex/captured-interrupt.txt").is_file() {
                if let Ok(permit) = host.game_edit_permit() {
                    drop(permit);
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(host
        .send(
            SendRequest {
                scope: private.scope,
                prompt: "Stale private request".into(),
            },
            Client::Game
        )
        .await
        .is_err());
    host.send(
        SendRequest {
            scope: public.scope,
            prompt: "Public after revocation".into(),
        },
        Client::Game,
    )
    .await
    .unwrap();
    done(&host).await;
    let context = std::fs::read_to_string(&context_path).unwrap();
    assert!(!context.contains("PRIVATE ACTIVE FIXTURE"));
    assert!(!context.contains("\"currentAbility\":123"));
    assert!(!context.contains("\"potentialAbility\":187"));
    assert!(!context.contains("\"professionalism\":19"));
    host.shutdown().await;
}

#[test]
fn conversation_persists_isolates_careers_and_recovers_interrupted_turns() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("state.sqlite");
    let mut store = Store::open(&path).unwrap();
    let scope = store.conversation_scope();
    store
        .set_conversation_model(Some("chosen-model".into()))
        .unwrap();
    let id = store
        .begin_conversation_turn("Merhaba", Client::Game)
        .unwrap();
    store
        .finish_conversation_turn(&scope, id, "Birinci yanıt", "complete")
        .unwrap();
    let pending = store
        .begin_conversation_turn("Bekleyen", Client::Desktop)
        .unwrap();
    drop(store);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(
        store.conversation_model().unwrap().as_deref(),
        Some("chosen-model")
    );
    assert_eq!(
        store.conversation().unwrap().last().unwrap().state,
        "interrupted"
    );
    assert!(store
        .finish_conversation_turn(&scope, pending, "Geç yanıt", "complete")
        .is_err());
    let mut manual = fm27_core::demo_snapshot();
    manual.source = fm27_core::Source::Manual;
    manual.career_id = Some("other-career".into());
    store.replace(manual).unwrap();
    assert!(store.conversation().unwrap().is_empty());
    assert!(store.conversation_model().unwrap().is_none());
    store.reset_demo().unwrap();
    assert_eq!(store.conversation().unwrap().len(), 4);
    assert_eq!(store.conversation_history().unwrap().len(), 2);
}

#[test]
fn retention_is_bounded_and_utf8_history_never_cuts_a_character() {
    let mut store = Store::memory().unwrap();
    let scope = store.conversation_scope();
    for _ in 0..24 {
        let id = store
            .begin_conversation_turn("İstanbul", Client::Desktop)
            .unwrap();
        store
            .finish_conversation_turn(&scope, id, &"ş".repeat(60_000), "complete")
            .unwrap();
    }
    let messages = store.conversation().unwrap();
    assert!(messages.len() <= 40);
    assert!(messages.iter().map(|m| m.text.len()).sum::<usize>() <= 256 * 1024);
    assert!(store
        .conversation_history()
        .unwrap()
        .iter()
        .all(|m| m.text.len() <= 3500));
    assert!(store
        .begin_conversation_turn(&"x".repeat(8001), Client::Game)
        .is_err());
}

#[tokio::test]
async fn one_rust_host_owns_the_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let first = Assistant::open(temp.path()).unwrap();
    assert!(Assistant::open(temp.path()).is_err());
    drop(first);
    assert!(Assistant::open(temp.path()).is_ok());
}

#[tokio::test]
async fn game_and_desktop_share_history_model_busy_state_and_cancellation() {
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    let server = BridgeServer::start(host.clone(), temp.path())
        .await
        .unwrap();
    let descriptor: Descriptor =
        serde_json::from_slice(&std::fs::read(temp.path().join("in-game/bridge.json")).unwrap())
            .unwrap();
    let scope = host.conversation().await.unwrap().scope;
    host.set_model(scope.clone(), Some("protocol-test".into()))
        .await
        .unwrap();
    let response = request(
        &descriptor,
        "send",
        json!({"scope":scope,"prompt":"Oyundan ilk mesaj"}),
        &descriptor.token,
    )
    .await;
    assert_eq!(response["ok"], true);
    assert_eq!(response["result"]["model"], "protocol-test");
    let state = host.conversation().await.unwrap();
    assert!(state.busy);
    assert_eq!(state.messages[0].client, Client::Game);
    assert!(host
        .send(
            SendRequest {
                scope: scope.clone(),
                prompt: "Aynı anda ikinci".into()
            },
            Client::Desktop
        )
        .await
        .is_err());
    assert!(host.mutate(|s| s.reset_demo()).await.is_err());
    let state = done(&host).await;
    assert_eq!(state.messages.last().unwrap().text, "TEST: first answer");
    host.send(
        SendRequest {
            scope: scope.clone(),
            prompt: "Masaüstünden devam".into(),
        },
        Client::Desktop,
    )
    .await
    .unwrap();
    let state = done(&host).await;
    assert_eq!(
        state.messages.last().unwrap().text,
        "TEST: shared conversation received"
    );
    let capture = std::fs::read_to_string(temp.path().join("codex/captured-context.txt")).unwrap();
    assert!(capture.contains("Oyundan ilk mesaj"));
    let state = request(&descriptor, "state", Value::Null, &descriptor.token).await;
    assert_eq!(state["result"]["messages"].as_array().unwrap().len(), 4);
    let state = host
        .send(
            SendRequest {
                scope: scope.clone(),
                prompt: "Durdur".into(),
            },
            Client::Desktop,
        )
        .await
        .unwrap();
    assert!(request(
        &descriptor,
        "cancel",
        json!({"turnId":state.active_turn_id.unwrap()}),
        &descriptor.token
    )
    .await["ok"]
        .as_bool()
        .unwrap());
    assert_eq!(
        done(&host).await.messages.last().unwrap().state,
        "interrupted"
    );
    // A late cancel from the other interface must not stop a newer turn.
    assert!(host.cancel(state.active_turn_id.unwrap()).is_err());
    assert!(host
        .send(
            SendRequest {
                scope: "old-career".into(),
                prompt: "Eski görünüm".into()
            },
            Client::Game
        )
        .await
        .is_err());
    server.stop().await;
    host.shutdown().await;
}

#[tokio::test]
async fn bridge_authentication_limits_and_discovery_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    let server = BridgeServer::start(host.clone(), temp.path())
        .await
        .unwrap();
    let path = temp.path().join("in-game/bridge.json");
    let descriptor: Descriptor = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(descriptor.address, "127.0.0.1");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let refused = request(&descriptor, "state", Value::Null, &"0".repeat(64)).await;
    assert_eq!(refused["ok"], false);
    assert!(refused.get("result").is_none());
    assert_eq!(
        request(
            &descriptor,
            "runCommand",
            json!({"command":"no"}),
            &descriptor.token
        )
        .await["ok"],
        false
    );
    let mut socket = TcpStream::connect(("127.0.0.1", descriptor.port))
        .await
        .unwrap();
    socket
        .write_all(&vec![b'x'; MAX_REQUEST + 1])
        .await
        .unwrap();
    socket.write_all(b"\n").await.unwrap();
    let mut line = String::new();
    let closed = tokio::time::timeout(
        Duration::from_secs(2),
        BufReader::new(socket).read_line(&mut line),
    )
    .await
    .unwrap();
    assert!(closed.is_err() || closed.unwrap() == 0);
    assert!(BridgeServer::start(host.clone(), temp.path())
        .await
        .is_err());
    server.stop().await;
    assert!(!path.exists());
    let second = BridgeServer::start(host.clone(), temp.path())
        .await
        .unwrap();
    let fresh: Descriptor = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_ne!(descriptor.token, fresh.token);
    assert_eq!(
        request(&fresh, "state", Value::Null, &descriptor.token).await["ok"],
        false
    );
    second.stop().await;
}

#[tokio::test]
async fn panel_summary_and_capture_use_the_host_without_accepting_roster_input() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let callback_host = host.clone();
    let server = BridgeServer::start_with_capture(
        host.clone(),
        temp.path(),
        Some(Arc::new(move || {
            let counter = counter.clone();
            let host = callback_host.clone();
            Box::pin(async move {
                counter.fetch_add(1, Ordering::SeqCst);
                // This protocol test returns the existing demo dashboard; it never
                // constructs live provenance or talks to the real game/provider.
                host.read(|store| Ok(store.dashboard())).await
            })
        })),
    )
    .await
    .unwrap();
    let descriptor: Descriptor =
        serde_json::from_slice(&std::fs::read(temp.path().join("in-game/bridge.json")).unwrap())
            .unwrap();
    let summary = request(&descriptor, "summary", Value::Null, &descriptor.token).await;
    assert_eq!(summary["result"]["source"], "demo");
    assert_eq!(summary["result"]["playerCount"], 24);
    assert!(summary["result"].get("token").is_none());
    assert_eq!(
        request(&descriptor, "captureRoster", Value::Null, &"0".repeat(64)).await["ok"],
        false
    );
    assert_eq!(
        request(
            &descriptor,
            "captureRoster",
            json!({"source":"live","players":[]}),
            &descriptor.token
        )
        .await["ok"],
        false
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let result = request(&descriptor, "captureRoster", Value::Null, &descriptor.token).await;
    assert_eq!(result["ok"], true);
    assert_eq!(result["result"]["source"], "demo");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(host.conversation().await.unwrap().messages.is_empty());
    server.stop().await;
    host.shutdown().await;
}

#[tokio::test]
async fn a_bounded_slow_roster_capture_returns_its_receipt_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    let counter = Arc::new(AtomicUsize::new(0));
    let calls = counter.clone();
    let callback_host = host.clone();
    let server = BridgeServer::start_with_capture(
        host.clone(),
        temp.path(),
        Some(Arc::new(move || {
            let calls = calls.clone();
            let host = callback_host.clone();
            Box::pin(async move {
                calls.fetch_add(1, Ordering::SeqCst);
                // Real native read/cleanup outlived the former 10s connection
                // limit. This delayed protocol fixture keeps demo provenance.
                tokio::time::sleep(Duration::from_millis(10_250)).await;
                host.read(|store| Ok(store.dashboard())).await
            })
        })),
    )
    .await
    .unwrap();
    let descriptor: Descriptor =
        serde_json::from_slice(&std::fs::read(temp.path().join("in-game/bridge.json")).unwrap())
            .unwrap();
    let response = tokio::time::timeout(
        Duration::from_secs(15),
        request(&descriptor, "captureRoster", Value::Null, &descriptor.token),
    )
    .await
    .unwrap();
    assert_eq!(response["ok"], true);
    assert_eq!(response["result"]["source"], "demo");
    assert_eq!(counter.load(Ordering::SeqCst), 1);
    server.stop().await;
    host.shutdown().await;
}

#[tokio::test]
async fn game_roster_reads_share_rust_analysis_and_reject_stale_player_identity() {
    let temp = tempfile::tempdir().unwrap();
    let host = host(temp.path());
    let mut snapshot = fm27_core::demo_snapshot();
    snapshot.source = fm27_core::Source::Manual;
    snapshot.players[0].age = None;
    snapshot.players[0].attributes.clear();
    snapshot.players[0].hidden_attributes.clear();
    let selected_id = snapshot.players[0].id;
    let captured_at = snapshot.captured_at.clone();
    let mut public_player = snapshot.players[0].clone();
    public_player.current_ability = None;
    public_player.potential_ability = None;
    let expected =
        serde_json::to_value(fm27_core::analysis::player_detail(&public_player)).unwrap();
    for offset in 0..4 {
        let mut extra = snapshot.players[1].clone();
        extra.id = 3_000 + offset;
        extra.name = format!("ZZZ Protocol Fixture {offset}");
        snapshot.players.push(extra);
    }
    host.mutate(|store| store.replace(snapshot)).await.unwrap();
    let server = BridgeServer::start(host.clone(), temp.path())
        .await
        .unwrap();
    let descriptor: Descriptor =
        serde_json::from_slice(&std::fs::read(temp.path().join("in-game/bridge.json")).unwrap())
            .unwrap();
    let page = request(
        &descriptor,
        "rosterPage",
        json!({"capturedAt":captured_at}),
        &descriptor.token,
    )
    .await;
    assert_eq!(page["ok"], true);
    assert_eq!(page["result"]["source"], "manual");
    assert_eq!(page["result"]["page"]["total"], 28);
    let revision = page["result"]["rosterRevision"].clone();
    assert!(revision.as_str().is_some_and(|value| !value.is_empty()));
    assert_eq!(
        page["result"]["page"]["players"].as_array().unwrap().len(),
        25
    );
    let last = request(
        &descriptor,
        "rosterPage",
        json!({"offset":25}),
        &descriptor.token,
    )
    .await;
    assert_eq!(
        last["result"]["page"]["players"].as_array().unwrap().len(),
        3
    );
    let detail = request(
        &descriptor,
        "rosterPlayer",
        json!({"capturedAt":captured_at,"rosterRevision":revision,"id":selected_id}),
        &descriptor.token,
    )
    .await;
    assert_eq!(detail["ok"], true);
    assert_eq!(detail["result"]["detail"], expected);
    assert!(detail["result"]["detail"]["player"]["age"].is_null());
    assert_eq!(
        detail["result"]["detail"]["player"]["attributes"],
        json!({})
    );
    for params in [
        json!({"id":selected_id}),
        json!({"capturedAt":captured_at,"rosterRevision":revision,"id":0}),
        json!({"capturedAt":captured_at,"rosterRevision":revision,"id":selected_id,"source":"live"}),
    ] {
        assert_eq!(
            request(&descriptor, "rosterPlayer", params, &descriptor.token).await["ok"],
            false
        );
    }
    assert_eq!(
        request(
            &descriptor,
            "rosterPage",
            json!({"offset":5001}),
            &descriptor.token
        )
        .await["ok"],
        false
    );
    let mut next = host
        .read(|store| Ok(store.snapshot().clone()))
        .await
        .unwrap();
    // Reuse the timestamp and ID in a different committed roster. Timestamp
    // equality alone must not authorize an old row's player-detail request.
    next.players[0].name = "Replacement Protocol Fixture".into();
    host.mutate(|store| store.replace(next)).await.unwrap();
    assert_eq!(
        request(
            &descriptor,
            "rosterPlayer",
            json!({"capturedAt":captured_at,"rosterRevision":revision,"id":selected_id}),
            &descriptor.token
        )
        .await["ok"],
        false
    );
    assert_eq!(
        request(
            &descriptor,
            "rosterPage",
            json!({"capturedAt":captured_at,"rosterRevision":revision}),
            &descriptor.token
        )
        .await["ok"],
        false
    );
    assert!(host.conversation().await.unwrap().messages.is_empty());
    server.stop().await;
    host.shutdown().await;
}
