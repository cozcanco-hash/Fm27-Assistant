use chrono::{DateTime, Duration, Utc};
use fm27_core::{
    live::{
        read_frame, Architecture, GameIdentity, GameStore, LiveSession, ObservedPeer,
        MAX_FRAME_BYTES,
    },
    Error, Source, Store,
};
use serde_json::{json, Value};
use std::io::{Cursor, Read};

// These are deliberately synthetic admission tests, not real FM extraction.
fn fixture() -> (LiveSession, Value, ObservedPeer, DateTime<Utc>) {
    let now = DateTime::parse_from_rfc3339("2026-11-06T20:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let expected = GameIdentity {
        bundle_id: "com.SportsInteractive.FootballManager27".into(),
        build: "27.0.0.2493426".into(),
        architecture: Architecture::Arm64,
        store: GameStore::Steam,
        image_sha256: "11".repeat(32),
    };
    let peer = ObservedPeer {
        process_id: 42,
        user_id: 501,
    };
    let snapshot = fm27_core::demo_snapshot();
    let frame = json!({
        "protocol":1,"sessionId":"01".repeat(16),"token":"ab".repeat(32),
        "sequence":1,"processId":42,"game":expected,
        "roster":{"club":snapshot.club,"season":snapshot.season,"capturedAt":now.to_rfc3339(),
          "careerId":"synthetic-admission-fixture","gameDate":"2026-06-29","players":snapshot.players}
    });
    let session = LiveSession::new(expected, peer, "01".repeat(16), "ab".repeat(32)).unwrap();
    (session, frame, peer, now)
}

fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

#[test]
fn authenticated_capture_preserves_optional_display_observations_without_numeric_units() {
    let (mut session, mut frame, peer, now) = fixture();
    frame["roster"]["finances"] = json!({"clubId":1234,"balanceDisplay":"8,5 milyon ₺"});
    frame["roster"]["players"][0]["contract"] =
        json!({"wageDisplay":"75 bin ₺ aylık","endDateDisplay":"30/6/2032"});
    let mut store = Store::memory().unwrap();
    session
        .ingest(&bytes(&frame), peer, now, |capture| {
            store.replace(capture.into_snapshot())
        })
        .unwrap();
    assert_eq!(store.snapshot().source, Source::Live);
    assert_eq!(
        store
            .dashboard()
            .finances
            .unwrap()
            .balance_display
            .as_deref(),
        Some("8,5 milyon ₺")
    );
    assert_eq!(
        store.snapshot().players[0]
            .contract
            .as_ref()
            .unwrap()
            .end_date_display
            .as_deref(),
        Some("30/6/2032")
    );
    assert!(store.snapshot().players[1].contract.is_none());
}

#[test]
fn malformed_live_display_fields_never_reach_persistence_or_consume_sequence() {
    let (_, frame, peer, now) = fixture();
    for (finances, contract) in [
        (json!({"clubId":1234}), Value::Null),
        (
            json!({"clubId":1234,"balanceDisplay":"8 ₺","wageBudget":2395158}),
            Value::Null,
        ),
        (Value::Null, json!({"wageDisplay":""})),
        (Value::Null, json!({"wageDisplay":"75 ₺","rawWage":2395158})),
    ] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        bad["roster"]["finances"] = finances;
        bad["roster"]["players"][0]["contract"] = contract;
        let mut persisted = false;
        assert!(session
            .ingest(&bytes(&bad), peer, now, |_| {
                persisted = true;
                Ok(())
            })
            .is_err());
        assert!(!persisted);
        assert_eq!(session.last_sequence(), 0);
    }
}

#[test]
fn only_the_matching_peer_session_image_and_valid_roster_are_admitted() {
    let (_, frame, peer, now) = fixture();
    for (field, value) in [
        ("protocol", json!(2)),
        ("sessionId", json!("02".repeat(16))),
        ("token", json!("cd".repeat(32))),
        ("processId", json!(43)),
        ("sequence", json!(0)),
    ] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        bad[field] = value;
        let mut persisted = false;
        assert!(session
            .ingest(&bytes(&bad), peer, now, |_| {
                persisted = true;
                Ok(())
            })
            .is_err());
        assert!(!persisted);
        assert_eq!(session.last_sequence(), 0);
    }
    for changed in [
        ObservedPeer {
            process_id: 43,
            ..peer
        },
        ObservedPeer {
            user_id: 502,
            ..peer
        },
    ] {
        let (mut session, _, _, _) = fixture();
        assert!(session
            .ingest(&bytes(&frame), changed, now, |_| Ok(()))
            .is_err());
    }
    for field in ["build", "imageSha256"] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        bad["game"][field] = if field == "build" {
            json!("27.0.0.2486716")
        } else {
            json!("22".repeat(32))
        };
        assert!(session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err());
    }
    for missing in ["id", "name", "positions", "attributes"] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        bad["roster"]["players"][0]
            .as_object_mut()
            .unwrap()
            .remove(missing);
        assert!(
            session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err(),
            "missing {missing}"
        );
    }
    let (mut session, _, _, _) = fixture();
    let count = session
        .ingest(&bytes(&frame), peer, now, |capture| {
            assert_eq!(capture.process_id(), 42);
            assert_eq!(capture.sequence(), 1);
            assert_eq!(capture.session_id(), "01".repeat(16));
            assert_eq!(capture.game().build, "27.0.0.2493426");
            Ok(capture.roster().players.len())
        })
        .unwrap();
    assert_eq!(count, 24);
    assert_eq!(session.last_sequence(), 1);
    assert!(!format!("{session:?}").contains(&"ab".repeat(32)));
}

#[test]
fn rejects_fabricated_source_flags_invalid_player_data_and_oversized_json() {
    let (_, frame, peer, now) = fixture();
    for place in ["envelope", "roster"] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        if place == "envelope" {
            bad["source"] = json!("live");
        } else {
            bad["roster"]["source"] = json!("live");
        }
        assert!(session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err());
    }
    for field in ["careerId", "gameDate"] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        bad["roster"][field] = json!("");
        assert!(session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err());
    }
    let (mut session, _, _, _) = fixture();
    let mut bad = frame.clone();
    bad["roster"]["players"][1]["id"] = bad["roster"]["players"][0]["id"].clone();
    assert!(session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err());
    let (mut session, _, _, _) = fixture();
    let mut bad = frame;
    bad["roster"]["players"][0]["attributes"]["unknownAttribute"] = json!(12);
    assert!(session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err());
    assert!(session
        .ingest(&vec![b' '; MAX_FRAME_BYTES + 1], peer, now, |_| Ok(()))
        .is_err());
}

#[test]
fn freshness_and_sequence_are_checked_before_persistence() {
    let (_, frame, peer, now) = fixture();
    for delta in [-61, 6] {
        let (mut session, _, _, _) = fixture();
        let mut bad = frame.clone();
        bad["roster"]["capturedAt"] = json!((now + Duration::seconds(delta)).to_rfc3339());
        assert!(session.ingest(&bytes(&bad), peer, now, |_| Ok(())).is_err());
    }
    let (mut session, _, _, _) = fixture();
    session
        .ingest(&bytes(&frame), peer, now, |_| Ok(()))
        .unwrap();
    assert!(session
        .ingest(&bytes(&frame), peer, now, |_| Ok(()))
        .is_err());
    let mut next = frame.clone();
    next["sequence"] = json!(2);
    next["roster"]["capturedAt"] = json!((now - Duration::seconds(1)).to_rfc3339());
    assert!(session
        .ingest(&bytes(&next), peer, now, |_| Ok(()))
        .is_err());
    assert_eq!(session.last_sequence(), 1);
    next["roster"]["capturedAt"] = json!((now + Duration::seconds(1)).to_rfc3339());
    session
        .ingest(&bytes(&next), peer, now + Duration::seconds(1), |_| Ok(()))
        .unwrap();
    assert_eq!(session.last_sequence(), 2);
}

#[test]
fn failed_database_commit_preserves_roster_and_does_not_consume_sequence() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("assistant.sqlite");
    let mut store = Store::open(&db).unwrap();
    let previous = store.snapshot().captured_at.clone();
    let second = rusqlite::Connection::open(&db).unwrap();
    second.execute_batch("CREATE TRIGGER fail_live BEFORE INSERT ON snapshots BEGIN SELECT RAISE(ABORT, 'test storage failure'); END;").unwrap();
    let (mut session, frame, peer, now) = fixture();
    let persist = |capture: fm27_core::live::ValidatedCapture, store: &mut Store| {
        store.replace(capture.into_snapshot())
    };
    assert!(session
        .ingest(&bytes(&frame), peer, now, |capture| persist(
            capture, &mut store
        ))
        .is_err());
    assert_eq!(session.last_sequence(), 0);
    assert_eq!(store.snapshot().captured_at, previous);
    second.execute_batch("DROP TRIGGER fail_live;").unwrap();
    session
        .ingest(&bytes(&frame), peer, now, |capture| {
            persist(capture, &mut store)
        })
        .unwrap();
    assert_eq!(session.last_sequence(), 1);
    assert_eq!(store.snapshot().captured_at, now.to_rfc3339());
    assert_eq!(store.snapshot().source, Source::Live);
    drop(store);
    let restored = Store::open(&db).unwrap();
    assert_eq!(restored.snapshot().source, Source::Live);
    assert_eq!(restored.snapshot().captured_at, now.to_rfc3339());
    assert_eq!(restored.snapshot().game_date.as_deref(), Some("2026-06-29"));
    assert_eq!(restored.scope(), "career:synthetic-admission-fixture");
}

#[test]
fn manual_files_cannot_claim_live_origin_or_replace_the_current_roster() {
    let mut store = Store::memory().unwrap();
    let (mut session, frame, peer, now) = fixture();
    let capture = session
        .ingest(&bytes(&frame), peer, now, Ok)
        .unwrap()
        .into_snapshot();
    let claimed_live = serde_json::to_vec(&capture).unwrap();
    assert!(fm27_core::parse_snapshot(&claimed_live).is_err());
    assert!(store.import(&claimed_live).is_err());
    assert_eq!(store.snapshot().source, Source::Demo);
    assert_ne!(store.snapshot().captured_at, capture.captured_at);

    let mut manual = capture.clone().imported();
    assert_eq!(manual.source, Source::Manual);
    manual.club = "Synthetic file-import club".into();
    store.import(&serde_json::to_vec(&manual).unwrap()).unwrap();
    assert_eq!(store.snapshot().source, Source::Manual);
    assert_eq!(store.snapshot().club, "Synthetic file-import club");

    let context =
        fm27_core::analysis::prompt_context(&capture, fm27_core::Formation::FourThreeThree);
    assert!(context.contains("VERİ KAYNAĞI: Live"));
    assert!(context.contains("doğrulanmış son kadro alımı"));
    assert!(context.contains("2026-06-29"));
    assert!(!context.contains("Canlı bağlantı YOK"));
    assert!(context.contains("şu an oyuna bağlı olunduğunu"));
}

#[test]
fn missing_date_in_persisted_live_data_is_rejected_without_resetting_the_database() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("assistant.sqlite");
    let mut store = Store::open(&db).unwrap();
    let (mut session, frame, peer, now) = fixture();
    let valid = session
        .ingest(&bytes(&frame), peer, now, Ok)
        .unwrap()
        .into_snapshot();
    let mut incomplete = valid.clone();
    incomplete.game_date = None;
    assert!(store.replace(incomplete).is_err());
    assert_eq!(store.snapshot().source, Source::Demo);
    drop(store);
    let connection = rusqlite::Connection::open(&db).unwrap();
    let mut corrupted = valid;
    corrupted.game_date = None;
    let body = serde_json::to_string(&corrupted).unwrap();
    connection
        .execute("UPDATE snapshots SET body=?", [&body])
        .unwrap();
    assert!(Store::open(&db).is_err());
    let retained: String = connection
        .query_row("SELECT body FROM snapshots", [], |row| row.get(0))
        .unwrap();
    assert_eq!(retained, body);
}

#[test]
fn unidentified_live_captures_keep_unknowns_and_isolate_career_scopes() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("assistant.sqlite");
    let mut store = Store::open(&db).unwrap();
    let (mut session, mut frame, peer, now) = fixture();
    frame["roster"].as_object_mut().unwrap().remove("careerId");
    for field in ["age", "foot", "condition", "morale", "minutes", "injured"] {
        frame["roster"]["players"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
    }
    session
        .ingest(&bytes(&frame), peer, now, |capture| {
            store.replace(capture.into_snapshot())
        })
        .unwrap();
    let previous_scope = store.scope();
    assert_eq!(store.snapshot().source, Source::Live);
    assert_eq!(store.snapshot().career_id, None);
    let player = &store.snapshot().players[0];
    assert_eq!(player.age, None);
    assert_eq!(player.foot, None);
    assert_eq!(player.condition, None);
    assert_eq!(player.morale, None);
    assert_eq!(player.minutes, None);
    assert_eq!(player.injured, None);
    let player_id = player.id;
    let list = store
        .create_shortlist("First unidentified capture")
        .unwrap();
    let list_id = list
        .iter()
        .find(|list| list.name == "First unidentified capture")
        .unwrap()
        .id;
    store.set_shortlisted(list_id, player_id, true).unwrap();
    assert!(store.player_history(1).unwrap().points.is_empty());
    frame["sequence"] = json!(2);
    session
        .ingest(&bytes(&frame), peer, now, |capture| {
            store.replace(capture.into_snapshot())
        })
        .unwrap();
    assert_ne!(store.scope(), previous_scope);
    assert!(!store
        .shortlists()
        .unwrap()
        .iter()
        .any(|list| list.id == list_id));
    assert!(store.player_history(1).unwrap().points.is_empty());
    drop(store);
    assert_eq!(Store::open(&db).unwrap().snapshot().source, Source::Live);
}

#[test]
fn framing_is_bounded_before_body_read_and_never_eats_the_next_message() {
    struct HeaderOnly(Cursor<Vec<u8>>);
    impl Read for HeaderOnly {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            assert!(
                (self.0.position() as usize) < self.0.get_ref().len(),
                "attempted body read for oversize frame"
            );
            self.0.read(out)
        }
    }
    let mut oversized = HeaderOnly(Cursor::new(
        ((MAX_FRAME_BYTES + 1) as u32).to_le_bytes().to_vec(),
    ));
    assert!(matches!(read_frame(&mut oversized), Err(Error::Invalid(_))));
    assert!(read_frame(&mut Cursor::new(0u32.to_le_bytes())).is_err());
    assert!(read_frame(&mut Cursor::new([1u8, 0])).is_err());
    assert!(read_frame(&mut Cursor::new([2u8, 0, 0, 0, b'x'])).is_err());
    let mut bytes = Vec::new();
    for body in [b"first".as_slice(), b"second".as_slice()] {
        bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(body);
    }
    let mut stream = Cursor::new(bytes);
    assert_eq!(read_frame(&mut stream).unwrap(), b"first");
    assert_eq!(read_frame(&mut stream).unwrap(), b"second");
}
