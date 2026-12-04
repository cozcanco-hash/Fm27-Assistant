//! Pure SQLite/adapter-contract fixtures: these tests never contact a game or
//! establish a verified native writer. The accepting callbacks are test doubles.
use fm27_core::{demo_snapshot, edits::*, Error, Source, Store};
use serde_json::json;

fn enable_editor(store: &mut Store) {
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: true,
        })
        .unwrap();
}

fn live_fixture(path: Option<&std::path::Path>) -> Store {
    let mut store = path.map_or_else(Store::memory, Store::open).unwrap();
    let mut snapshot = demo_snapshot();
    snapshot.source = Source::Live;
    snapshot.career_id = None;
    store.replace(snapshot).unwrap();
    enable_editor(&mut store);
    store.initialize_edit_journal().unwrap();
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
fn edit_request(store: &Store) -> EditRequest {
    EditRequest {
        context: context(store),
        field: EditField::KeepHistoryAfterRetirement,
        expected_before: EditValue::Boolean(false),
        requested_after: EditValue::Boolean(true),
    }
}
fn plan(request: EditRequest, before: NativeValue, after: NativeValue) -> VerifiedPlan {
    VerifiedPlan::from_adapter(
        AdapterPlan {
            request,
            native_before: before,
            native_after: after,
        },
        |_| Ok(()),
    )
    .unwrap()
}
fn boolean_plan(request: EditRequest) -> VerifiedPlan {
    let EditValue::Boolean(before) = request.expected_before else {
        panic!("fixture")
    };
    let EditValue::Boolean(after) = request.requested_after else {
        panic!("fixture")
    };
    plan(
        request,
        NativeValue::Boolean(before),
        NativeValue::Boolean(after),
    )
}
fn receipt(
    entry: &JournalEntry,
    outcome: ReadbackOutcome,
    before: Option<NativeValue>,
    after: Option<NativeValue>,
) -> VerifiedReadback {
    VerifiedReadback::from_adapter(
        Readback {
            operation_id: entry.operation_id.clone(),
            context: entry.request.context.clone(),
            field: entry.request.field,
            before,
            after,
            outcome,
        },
        |_| Ok(()),
    )
    .unwrap()
}
fn confirm(store: &mut Store, pending: &PendingEdit) -> JournalEntry {
    let entry = pending.entry();
    store
        .record_edit_readback(&receipt(
            entry,
            ReadbackOutcome::Applied,
            Some(entry.native_before),
            Some(entry.native_after),
        ))
        .unwrap()
}
fn reverse(entry: &JournalEntry) -> EditRequest {
    EditRequest {
        context: entry.request.context.clone(),
        field: entry.request.field,
        expected_before: entry.request.requested_after,
        requested_after: entry.request.expected_before,
    }
}
fn refresh(store: &mut Store) {
    let next = store.snapshot().clone();
    let proof = fm27_core::observation::VerifiedCaptureContinuation::from_adapter(
        fm27_core::observation::CaptureContinuation {
            previous_revision: store.roster_revision(),
            next_captured_at: next.captured_at.clone(),
            session_id: "12".repeat(16),
            context_id: "ab".repeat(32),
        },
        |_| Ok(()),
    )
    .unwrap();
    store.replace_continued(next, &proof).unwrap();
}
fn continued_undo(store: &mut Store, original: &JournalEntry) -> fm27_core::Result<PendingEdit> {
    let mut request = reverse(original);
    request.context.capture_revision = store.roster_revision();
    let plan = boolean_plan(request);
    let proof =
        VerifiedUndoContinuation::from_adapter(original.operation_id.clone(), &plan, |_| Ok(()))?;
    store.prepare_undo_continued(&original.operation_id, &plan, &proof)
}

#[test]
fn disabling_editor_blocks_new_intents_but_preserves_explicit_verified_undo() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let original = confirm(&mut store, &pending);
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: false,
            hidden_information: false,
        })
        .unwrap();
    let request = reverse(&original);
    assert!(store
        .prepare_edit(request.clone(), &boolean_plan(request.clone()))
        .is_err());
    let undo = store
        .prepare_undo(&original.operation_id, &boolean_plan(request))
        .unwrap();
    confirm(&mut store, &undo);
    assert_eq!(
        store
            .game_edit(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Undone
    );
}

#[test]
fn only_verified_callback_plans_can_prepare_and_units_are_explicit() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let result = VerifiedPlan::from_adapter(
        AdapterPlan {
            request: request.clone(),
            native_before: NativeValue::Boolean(false),
            native_after: NativeValue::Boolean(true),
        },
        |_| Err(Error::Invalid("adapter is not verified".into())),
    );
    assert!(result.is_err());
    assert!(store.game_edits(100).unwrap().is_empty());
    let mut condition = request.clone();
    condition.field = EditField::ConditionPercent;
    condition.expected_before = EditValue::ConditionPercent(87);
    condition.requested_after = EditValue::ConditionPercent(100);
    assert!(VerifiedPlan::from_adapter(
        AdapterPlan {
            request: condition.clone(),
            native_before: NativeValue::ConditionRaw(8700),
            native_after: NativeValue::ConditionRaw(100)
        },
        |_| Ok(())
    )
    .is_err());
    let verified = plan(
        condition.clone(),
        NativeValue::ConditionRaw(8749),
        NativeValue::ConditionRaw(10000),
    );
    assert!(store.prepare_edit(condition, &verified).is_ok());
    let mut invalid = request;
    invalid.field = EditField::CurrentAbility;
    assert!(VerifiedPlan::from_adapter(
        AdapterPlan {
            request: invalid,
            native_before: NativeValue::Boolean(false),
            native_after: NativeValue::Boolean(true)
        },
        |_| Ok(())
    )
    .is_err());
}

#[test]
fn prepare_is_durable_and_never_changes_the_roster_or_claims_live_success() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("journal.sqlite");
    let mut store = live_fixture(Some(&path));
    let request = edit_request(&store);
    let revision = store.roster_revision();
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    assert_eq!(pending.entry().state, EditState::Pending);
    assert_eq!(
        store.game_edit(pending.id()).unwrap().unwrap().state,
        EditState::Pending
    );
    assert_eq!(store.roster_revision(), revision);
    // Opening a Store is a restart/recovery boundary. Use a read-only SQLite
    // observer here to test durability without intentionally recovering it.
    let other =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    assert_eq!(
        other
            .query_row(
                "SELECT state FROM game_edit_journal WHERE operation_id=?",
                [pending.id().as_str()],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
        "pending"
    );
    let body = serde_json::to_string(pending.entry()).unwrap();
    assert!(!body.contains("token"));
    assert!(!body.contains("pointer"));
    assert!(!body.contains("address"));
    assert!(!body.contains("confirmed"));
    assert_eq!(pending.id().as_str().len(), 32);
}

#[test]
fn manual_missing_player_stale_revision_and_foreign_career_cannot_prepare() {
    let mut store = Store::memory().unwrap();
    store.initialize_edit_journal().unwrap();
    let request = edit_request(&store);
    assert!(store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .is_err());
    let mut store = live_fixture(None);
    for change in [0, 1] {
        let mut request = edit_request(&store);
        if change == 0 {
            request.context.player_uid = u32::MAX;
        } else {
            request.context.capture_revision = "stale".into();
        }
        assert!(VerifiedPlan::from_adapter(
            AdapterPlan {
                request: request.clone(),
                native_before: NativeValue::Boolean(false),
                native_after: NativeValue::Boolean(true)
            },
            |_| Ok(())
        )
        .and_then(|p| store.prepare_edit(request, &p))
        .is_err());
    }
    let mut snapshot = store.snapshot().clone();
    snapshot.career_id = Some("real-fixture-career".into());
    store.replace(snapshot).unwrap();
    enable_editor(&mut store);
    let request = edit_request(&store);
    assert!(store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .is_err());
}

#[test]
fn same_target_conflicts_across_connections_and_indeterminate_stays_blocked() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("journal.sqlite");
    let mut first = live_fixture(Some(&path));
    let mut second = Store::open(&path).unwrap();
    enable_editor(&mut second);
    let request = edit_request(&first);
    let pending = first
        .prepare_edit(request.clone(), &boolean_plan(request.clone()))
        .unwrap();
    assert!(second
        .prepare_edit(request.clone(), &boolean_plan(request.clone()))
        .is_err());
    first
        .mark_edit_indeterminate(pending.id(), IndeterminateReason::Timeout)
        .unwrap();
    assert!(second
        .prepare_edit(request.clone(), &boolean_plan(request))
        .is_err());
    assert_eq!(first.game_edits(100).unwrap().len(), 1);
}

#[test]
fn restart_converts_pending_to_indeterminate_without_reapplying_or_retrying() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("journal.sqlite");
    let mut store = live_fixture(Some(&path));
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let id = pending.id().clone();
    drop(store);
    let mut restored = Store::open(&path).unwrap();
    // Store::open already recovered pending work without dispatching it.
    assert_eq!(restored.initialize_edit_journal().unwrap(), 0);
    let entry = restored.game_edit(&id).unwrap().unwrap();
    assert_eq!(entry.state, EditState::Indeterminate);
    assert_eq!(
        entry.indeterminate_reason,
        Some(IndeterminateReason::Restart)
    );
    assert_eq!(restored.initialize_edit_journal().unwrap(), 0);
    assert_eq!(restored.game_edits(100).unwrap().len(), 1);
    assert!(restored
        .prepare_undo(&id, &boolean_plan(reverse(&entry)))
        .is_err());
}

#[test]
fn confirmation_requires_exact_authenticated_before_after_and_identity() {
    for case in 0..4 {
        let mut store = live_fixture(None);
        let request = edit_request(&store);
        let pending = store
            .prepare_edit(request.clone(), &boolean_plan(request))
            .unwrap();
        let mut data = Readback {
            operation_id: pending.id().clone(),
            context: pending.entry().request.context.clone(),
            field: EditField::KeepHistoryAfterRetirement,
            before: Some(NativeValue::Boolean(false)),
            after: Some(NativeValue::Boolean(true)),
            outcome: ReadbackOutcome::Applied,
        };
        match case {
            0 => {}
            1 => data.after = None,
            2 => data.before = Some(NativeValue::Boolean(true)),
            _ => data.context.session_id = "56".repeat(16),
        }
        let verified = VerifiedReadback::from_adapter(data, |_| Ok(())).unwrap();
        let entry = store.record_edit_readback(&verified).unwrap();
        assert_eq!(
            entry.state,
            if case == 0 {
                EditState::Confirmed
            } else {
                EditState::Indeterminate
            }
        );
        assert!(entry.readback.is_some());
        if case == 0 {
            assert!(store.record_edit_readback(&verified).is_err());
        }
    }
}

#[test]
fn confirmed_undo_is_a_new_durable_operation_and_restores_only_the_exact_native_value() {
    let mut store = live_fixture(None);
    let mut request = edit_request(&store);
    request.field = EditField::ConditionPercent;
    request.expected_before = EditValue::ConditionPercent(87);
    request.requested_after = EditValue::ConditionPercent(100);
    let verified = plan(
        request.clone(),
        NativeValue::ConditionRaw(8749),
        NativeValue::ConditionRaw(10000),
    );
    let pending = store.prepare_edit(request, &verified).unwrap();
    let original = confirm(&mut store, &pending);
    let reverse = reverse(&original);
    let rounded = plan(
        reverse.clone(),
        NativeValue::ConditionRaw(10000),
        NativeValue::ConditionRaw(8700),
    );
    assert!(store
        .prepare_undo(&original.operation_id, &rounded)
        .is_err());
    let exact = plan(
        reverse,
        NativeValue::ConditionRaw(10000),
        NativeValue::ConditionRaw(8749),
    );
    let undo = store.prepare_undo(&original.operation_id, &exact).unwrap();
    assert_ne!(undo.id(), &original.operation_id);
    assert_eq!(undo.entry().state, EditState::Pending);
    assert_eq!(
        store
            .game_edit(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Confirmed
    );
    confirm(&mut store, &undo);
    assert_eq!(
        store
            .game_edit(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Undone
    );
    assert!(store.prepare_undo(&original.operation_id, &exact).is_err());
}

#[test]
fn undo_rejects_changed_session_epoch_uid_revision_or_last_confirmed_edit() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let original = confirm(&mut store, &pending);
    for case in 0..5 {
        let mut request = reverse(&original);
        match case {
            0 => request.context.session_id = "56".repeat(16),
            1 => request.context.native_context_id = "78".repeat(32),
            2 => request.context.player_uid = 999,
            3 => request.context.capture_revision = "stale".into(),
            _ => request.context.career_id = Some("other-career".into()),
        }
        assert!(store
            .prepare_undo(&original.operation_id, &boolean_plan(request))
            .is_err());
    }
    refresh(&mut store);
    let mut later_request = reverse(&original);
    later_request.context.capture_revision = store.roster_revision();
    let later = store
        .prepare_edit(later_request.clone(), &boolean_plan(later_request))
        .unwrap();
    confirm(&mut store, &later);
    assert!(store
        .prepare_undo(&original.operation_id, &boolean_plan(reverse(&original)))
        .is_err());
}

#[test]
fn rejected_before_write_is_not_confirmation_and_unknown_outcome_is_not_retried() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request.clone()))
        .unwrap();
    let rejected = store
        .record_edit_readback(&receipt(
            pending.entry(),
            ReadbackOutcome::RejectedBeforeWrite,
            Some(NativeValue::Boolean(true)),
            Some(NativeValue::Boolean(true)),
        ))
        .unwrap();
    assert_eq!(rejected.state, EditState::Rejected);
    refresh(&mut store);
    let mut request = request;
    request.context.capture_revision = store.roster_revision();
    let next = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let unknown = store
        .record_edit_readback(&receipt(next.entry(), ReadbackOutcome::Unknown, None, None))
        .unwrap();
    assert_eq!(unknown.state, EditState::Indeterminate);
    assert_eq!(
        unknown.indeterminate_reason,
        Some(IndeterminateReason::UnknownNativeOutcome)
    );
}

#[test]
fn failed_pending_commit_cannot_publish_an_operation_and_failed_undo_commit_is_atomic() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("journal.sqlite");
    let mut store = live_fixture(Some(&path));
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_pending BEFORE INSERT ON game_edit_journal BEGIN SELECT RAISE(FAIL,'fixture persist failure'); END;").unwrap();
    let request = edit_request(&store);
    assert!(store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .is_err());
    assert!(store.game_edits(100).unwrap().is_empty());
    db.execute_batch("DROP TRIGGER fail_pending;").unwrap();
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let original = confirm(&mut store, &pending);
    let undo = store
        .prepare_undo(&original.operation_id, &boolean_plan(reverse(&original)))
        .unwrap();
    db.execute_batch("CREATE TRIGGER fail_undo BEFORE UPDATE ON game_edit_journal WHEN NEW.direction='undo' BEGIN SELECT RAISE(FAIL,'fixture receipt failure'); END;").unwrap();
    assert!(store
        .record_edit_readback(&receipt(
            undo.entry(),
            ReadbackOutcome::Applied,
            Some(undo.entry().native_before),
            Some(undo.entry().native_after)
        ))
        .is_err());
    assert_eq!(
        store
            .game_edit(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Confirmed
    );
    assert_eq!(
        store.game_edit(undo.id()).unwrap().unwrap().state,
        EditState::Pending
    );
}

#[test]
fn field_whitelist_values_and_messages_never_admit_pointer_token_or_unknown_units() {
    let store = live_fixture(None);
    let request = edit_request(&store);
    let mut value = serde_json::to_value(&request).unwrap();
    value["address"] = json!(123);
    assert!(serde_json::from_value::<EditRequest>(value).is_err());
    let mut value = serde_json::to_value(&request).unwrap();
    value["field"] = json!("nickname");
    assert!(serde_json::from_value::<EditRequest>(value).is_err());
    let mut value = serde_json::to_value(&request).unwrap();
    value["context"]["token"] = json!("secret");
    assert!(serde_json::from_value::<EditRequest>(value).is_err());
    assert!(OperationId::parse("pointer").is_err());
    assert!(store.game_edits(0).is_err());
    assert!(store.game_edits(101).is_err());
}

#[test]
fn confirmed_apply_history_can_be_undone_in_lifo_order_once_each() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let first = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let first = confirm(&mut store, &first);
    refresh(&mut store);
    let mut request = reverse(&first);
    request.context.capture_revision = store.roster_revision();
    let second = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let second = confirm(&mut store, &second);
    refresh(&mut store);
    assert!(continued_undo(&mut store, &first).is_err());
    let undo_second = continued_undo(&mut store, &second).unwrap();
    confirm(&mut store, &undo_second);
    refresh(&mut store);
    assert_eq!(
        store
            .game_edit(&second.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Undone
    );
    let undo_first = continued_undo(&mut store, &first).unwrap();
    confirm(&mut store, &undo_first);
    assert_eq!(
        store.game_edit(&first.operation_id).unwrap().unwrap().state,
        EditState::Undone
    );
    assert!(store
        .record_edit_readback(&receipt(
            undo_first.entry(),
            ReadbackOutcome::Applied,
            Some(undo_first.entry().native_before),
            Some(undo_first.entry().native_after)
        ))
        .is_err());
    assert_eq!(store.game_edits(100).unwrap().len(), 4);
}

#[test]
fn rejected_undo_is_not_replayed_but_a_fresh_verified_undo_can_be_prepared() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let original = confirm(&mut store, &pending);
    let plan = boolean_plan(reverse(&original));
    let undo = store.prepare_undo(&original.operation_id, &plan).unwrap();
    let rejected = receipt(
        undo.entry(),
        ReadbackOutcome::RejectedBeforeWrite,
        Some(NativeValue::Boolean(true)),
        Some(NativeValue::Boolean(true)),
    );
    assert_eq!(
        store.record_edit_readback(&rejected).unwrap().state,
        EditState::Rejected
    );
    assert!(store.record_edit_readback(&rejected).is_err());
    assert!(store
        .record_edit_readback(&receipt(
            undo.entry(),
            ReadbackOutcome::Applied,
            Some(undo.entry().native_before),
            Some(undo.entry().native_after)
        ))
        .is_err());
    assert_eq!(
        store
            .game_edit(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Confirmed
    );
    let retry = store.prepare_undo(&original.operation_id, &plan).unwrap();
    assert_ne!(retry.id(), undo.id());
    confirm(&mut store, &retry);
    assert_eq!(
        store
            .game_edit(&original.operation_id)
            .unwrap()
            .unwrap()
            .state,
        EditState::Undone
    );
}

#[test]
fn recapture_does_not_bypass_an_unknown_field_lock_or_confirm_a_stale_context() {
    let mut store = live_fixture(None);
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let new_snapshot = store.snapshot().clone();
    store.replace(new_snapshot).unwrap();
    enable_editor(&mut store);
    let current = edit_request(&store);
    assert_ne!(
        current.context.capture_revision,
        pending.entry().request.context.capture_revision
    );
    assert!(store
        .prepare_edit(current.clone(), &boolean_plan(current))
        .is_err());
    let stale = receipt(
        pending.entry(),
        ReadbackOutcome::Applied,
        Some(pending.entry().native_before),
        Some(pending.entry().native_after),
    );
    let result = store.record_edit_readback(&stale).unwrap();
    assert_eq!(result.state, EditState::Indeterminate);
    assert_eq!(
        result.indeterminate_reason,
        Some(IndeterminateReason::IdentityConflict)
    );
    let current = edit_request(&store);
    assert!(store
        .prepare_edit(current.clone(), &boolean_plan(current))
        .is_err());
}

fn with_finances(mut store: Store) -> Store {
    let mut snapshot = store.snapshot().clone();
    snapshot.finances = Some(fm27_core::ClubFinances {
        club_id: 1871,
        balance_display: Some("4,95MR ₺".into()),
        transfer_budget_display: None,
        total_debt_display: None,
        remaining_wage_budget_display: None,
        current_wage_spending_display: None,
    });
    store.replace(snapshot).unwrap();
    enable_editor(&mut store);
    store
}

fn finance_request(
    store: &Store,
    field: EditField,
    before: EditValue,
    after: EditValue,
) -> EditRequest {
    let mut current = context(store);
    current.club_id = Some(1871);
    EditRequest {
        context: current,
        field,
        expected_before: before,
        requested_after: after,
    }
}

#[test]
fn finance_requires_current_roster_club_identity_and_explicit_money_units() {
    let mut store = with_finances(live_fixture(None));
    let request = finance_request(
        &store,
        EditField::ClubBalance,
        EditValue::MoneyGbp(-123),
        EditValue::MoneyGbp(456),
    );
    for club in [None, Some(0), Some(999)] {
        let mut changed = request.clone();
        changed.context.club_id = club;
        let candidate = VerifiedPlan::from_adapter(
            AdapterPlan {
                request: changed.clone(),
                native_before: NativeValue::MoneyGbpRaw(-123),
                native_after: NativeValue::MoneyGbpRaw(456),
            },
            |_| Ok(()),
        );
        assert!(candidate
            .and_then(|p| store.prepare_edit(changed, &p))
            .is_err());
    }
    let mut player_with_club = edit_request(&store);
    player_with_club.context.club_id = Some(1871);
    assert!(VerifiedPlan::from_adapter(
        AdapterPlan {
            request: player_with_club,
            native_before: NativeValue::Boolean(false),
            native_after: NativeValue::Boolean(true),
        },
        |_| Ok(())
    )
    .is_err());
    let no_finances = live_fixture(None);
    let missing = finance_request(
        &no_finances,
        EditField::ClubBalance,
        EditValue::MoneyGbp(1),
        EditValue::MoneyGbp(2),
    );
    let candidate = plan(
        missing.clone(),
        NativeValue::MoneyGbpRaw(1),
        NativeValue::MoneyGbpRaw(2),
    );
    let mut no_finances = no_finances;
    assert!(no_finances.prepare_edit(missing, &candidate).is_err());
    assert!(store.game_edits(100).unwrap().is_empty());
}

#[test]
fn currency_display_text_and_weekly_money_cannot_be_reinterpreted_as_each_other() {
    assert_eq!(
        EditField::ClubBalance
            .parse_display(&json!(-1234567))
            .unwrap(),
        EditValue::MoneyGbp(-1234567)
    );
    for value in [
        json!("4,95MR ₺"),
        json!("123 GBP"),
        json!(1.25),
        json!(true),
        json!(2147483648i64),
    ] {
        assert!(EditField::ClubBalance.parse_display(&value).is_err());
    }
    assert!(EditField::ClubTransferBudget
        .validate(EditValue::MoneyGbp(-1))
        .is_err());
    for amount in [1, 499] {
        assert!(EditField::ClubTransferBudget
            .validate(EditValue::MoneyGbp(amount))
            .is_err());
    }
    for amount in [0, 500, 2147483647] {
        assert!(EditField::ClubTransferBudget
            .validate(EditValue::MoneyGbp(amount))
            .is_ok());
    }
    assert!(EditField::ClubWeeklyWageBudget
        .validate(EditValue::WeeklyWageGbp(-1))
        .is_err());
    assert!(EditField::ClubWeeklyWageBudget
        .validate(EditValue::MoneyGbp(1200))
        .is_err());
    assert!(EditField::ClubBalance
        .validate(EditValue::WeeklyWageGbp(1200))
        .is_err());
    assert!(EditField::ClubWeeklyWageBudget
        .display(NativeValue::MoneyGbpRaw(1200))
        .is_err());
    assert!(EditField::ClubBalance
        .display(NativeValue::WeeklyWageGbpRaw(1200))
        .is_err());
    assert!(EditField::CurrentAbility
        .display(NativeValue::MoneyGbpRaw(165))
        .is_err());
    assert!(EditField::ClubBalance
        .display(NativeValue::AbilityRaw(165))
        .is_err());
}

#[test]
fn exact_signed_money_and_weekly_wage_undo_remain_durable_and_distinct() {
    for (field, before, after, native_before, native_after) in [
        (
            EditField::ClubBalance,
            EditValue::MoneyGbp(-1234567),
            EditValue::MoneyGbp(2345678),
            NativeValue::MoneyGbpRaw(-1234567),
            NativeValue::MoneyGbpRaw(2345678),
        ),
        (
            EditField::ClubTransferBudget,
            EditValue::MoneyGbp(1234567),
            EditValue::MoneyGbp(2345678),
            NativeValue::MoneyGbpRaw(1234567),
            NativeValue::MoneyGbpRaw(2345678),
        ),
        (
            EditField::ClubWeeklyWageBudget,
            EditValue::WeeklyWageGbp(123457),
            EditValue::WeeklyWageGbp(234569),
            NativeValue::WeeklyWageGbpRaw(123457),
            NativeValue::WeeklyWageGbpRaw(234569),
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("finance.sqlite");
        let mut store = with_finances(live_fixture(Some(&path)));
        let request = finance_request(&store, field, before, after);
        let pending = store
            .prepare_edit(request.clone(), &plan(request, native_before, native_after))
            .unwrap();
        let original = confirm(&mut store, &pending);
        let undo_request = reverse(&original);
        let undo = store
            .prepare_undo(
                &original.operation_id,
                &plan(undo_request, native_after, native_before),
            )
            .unwrap();
        assert_eq!(undo.entry().native_after, native_before);
        assert_eq!(undo.entry().request.requested_after, before);
        let undo = confirm(&mut store, &undo);
        let undo_id = undo.operation_id.clone();
        let original_id = original.operation_id.clone();
        assert_eq!(
            store
                .snapshot()
                .finances
                .as_ref()
                .unwrap()
                .balance_display
                .as_deref(),
            Some("4,95MR ₺")
        );
        drop(store);
        let restored = Store::open(&path).unwrap();
        assert_eq!(
            restored.game_edit(&undo_id).unwrap().unwrap().native_after,
            native_before
        );
        assert_eq!(
            restored.game_edit(&original_id).unwrap().unwrap().state,
            EditState::Undone
        );
        assert_eq!(
            restored.game_edit(&undo_id).unwrap().unwrap().state,
            EditState::Confirmed
        );
    }
}

#[test]
fn one_pending_club_target_blocks_another_roster_player_in_the_same_club() {
    let mut store = with_finances(live_fixture(None));
    let first = finance_request(
        &store,
        EditField::ClubBalance,
        EditValue::MoneyGbp(100),
        EditValue::MoneyGbp(200),
    );
    let first_plan = plan(
        first.clone(),
        NativeValue::MoneyGbpRaw(100),
        NativeValue::MoneyGbpRaw(200),
    );
    let pending = store.prepare_edit(first, &first_plan).unwrap();
    let mut second = finance_request(
        &store,
        EditField::ClubBalance,
        EditValue::MoneyGbp(100),
        EditValue::MoneyGbp(300),
    );
    second.context.player_uid = store.snapshot().players[1].id;
    let second_plan = plan(
        second.clone(),
        NativeValue::MoneyGbpRaw(100),
        NativeValue::MoneyGbpRaw(300),
    );
    assert!(store.prepare_edit(second.clone(), &second_plan).is_err());
    store
        .mark_edit_indeterminate(pending.id(), IndeterminateReason::Timeout)
        .unwrap();
    assert!(store.prepare_edit(second, &second_plan).is_err());
    assert_eq!(store.game_edits(100).unwrap().len(), 1);
}

#[test]
fn legacy_history_journal_without_club_id_loads_after_numeric_extension() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.sqlite");
    let mut store = live_fixture(Some(&path));
    let request = edit_request(&store);
    let pending = store
        .prepare_edit(request.clone(), &boolean_plan(request))
        .unwrap();
    let original = confirm(&mut store, &pending);
    let id = original.operation_id.clone();
    let json = serde_json::to_value(&original).unwrap();
    assert!(json["request"]["context"].get("clubId").is_none());
    let decoded: JournalEntry = serde_json::from_value(json).unwrap();
    assert_eq!(decoded, original);
    assert_eq!(decoded.request.context.club_id, None);
    drop(store);
    let mut restored = Store::open(&path).unwrap();
    let old = restored.game_edit(&id).unwrap().unwrap();
    assert_eq!(old, original);
    let undo = restored
        .prepare_undo(&id, &boolean_plan(reverse(&old)))
        .unwrap();
    assert_eq!(undo.entry().native_after, NativeValue::Boolean(false));
}
