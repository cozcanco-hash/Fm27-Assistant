//! Synthetic contracts only. Accepting adapter closures below are fixtures,
//! never native writer admission or evidence that a game setter has run.
use fm27_core::{
    demo_snapshot,
    edits::*,
    model::ATTRIBUTES,
    policy::{hidden_field, WorkspacePolicyChange},
    Source, Store,
};
use serde_json::json;

fn fields() -> Vec<EditField> {
    ATTRIBUTES
        .iter()
        .copied()
        .chain([
            "consistency",
            "dirtiness",
            "importantMatches",
            "injuryProneness",
            "versatility",
            "adaptability",
            "ambition",
            "loyalty",
            "pressure",
            "professionalism",
            "sportsmanship",
            "temperament",
            "controversy",
        ])
        .map(|key| serde_json::from_value(json!(key)).unwrap())
        .collect()
}
fn fixture() -> Store {
    let mut store = Store::memory().unwrap();
    let mut snapshot = demo_snapshot();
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
    store.initialize_edit_journal().unwrap();
    store
}
fn request(store: &Store, field: EditField, before: u8, after: u8) -> EditRequest {
    EditRequest {
        context: EditContext {
            career_id: None,
            session_id: "12".repeat(16),
            native_context_id: "34".repeat(32),
            capture_revision: store.roster_revision(),
            player_uid: store.snapshot().players[0].id,
            club_id: None,
        },
        field,
        expected_before: EditValue::Attribute(before),
        requested_after: EditValue::Attribute(after),
    }
}
fn plan(request: EditRequest, before: i16, after: i16) -> VerifiedPlan {
    VerifiedPlan::from_adapter(
        AdapterPlan {
            request,
            native_before: NativeValue::AttributeRaw(before),
            native_after: NativeValue::AttributeRaw(after),
        },
        |_| Ok(()),
    )
    .unwrap()
}
fn confirm(store: &mut Store, pending: &PendingEdit) -> JournalEntry {
    let entry = pending.entry();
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
#[test]
fn all_fixed_attribute_fields_keep_exact_units_endpoints_and_durable_undo() {
    let fields = fields();
    assert_eq!(fields.len(), 62);
    for field in fields {
        assert!(field.is_attribute());
        assert!(!field.is_club());
        assert_eq!(field.unit(), "attribute");
        assert_eq!(serde_json::to_value(field).unwrap(), json!(field.name()));
        for value in [1, 20] {
            assert!(field.validate(EditValue::Attribute(value)).is_ok());
        }
        for value in [0, 21, 200] {
            assert!(field.validate(EditValue::Attribute(value)).is_err());
        }
        for value in [-32768, -1, 0, 21, 200, 32767] {
            assert!(field.display(NativeValue::AttributeRaw(value)).is_err());
        }
        assert!(field.validate(EditValue::Ability(15)).is_err());
        assert!(field.display(NativeValue::AbilityRaw(15)).is_err());
        assert!(field.display(NativeValue::ConditionRaw(1500)).is_err());
        let mut store = fixture();
        let intent = request(&store, field, 14, 15);
        let pending = store
            .prepare_edit(intent.clone(), &plan(intent, 14, 15))
            .unwrap();
        let confirmed = confirm(&mut store, &pending);
        let undo = request(&store, field, 15, 14);
        let pending = store
            .prepare_undo(&confirmed.operation_id, &plan(undo, 15, 14))
            .unwrap();
        let undone = confirm(&mut store, &pending);
        assert_eq!(undone.native_before, NativeValue::AttributeRaw(15));
        assert_eq!(undone.native_after, NativeValue::AttributeRaw(14));
        assert_eq!(
            store
                .game_edit(&confirmed.operation_id)
                .unwrap()
                .unwrap()
                .state,
            EditState::Undone
        );
    }
}
#[test]
fn thirteen_hidden_attribute_writes_require_hidden_permission_and_receipts_redact_after_off() {
    for field in fields().into_iter().filter(|field| hidden_field(*field)) {
        let mut store = fixture();
        let intent = request(&store, field, 14, 15);
        let pending = store
            .prepare_edit(intent.clone(), &plan(intent, 14, 15))
            .unwrap();
        let confirmed = confirm(&mut store, &pending);
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        let projected = store.project_edit_receipt(&confirmed).unwrap();
        assert_eq!(projected["redacted"], true);
        for key in ["nativeBefore", "nativeAfter", "readback"] {
            assert!(projected.get(key).is_none());
        }
        assert!(projected["request"].get("expectedBefore").is_none());
        let intent = request(&store, field, 15, 16);
        assert!(store
            .prepare_edit(intent.clone(), &plan(intent, 15, 16))
            .is_err());
        // Explicit verified undo remains permitted; it discloses no private endpoints.
        let intent = request(&store, field, 15, 14);
        assert!(store
            .prepare_undo(&confirmed.operation_id, &plan(intent, 15, 14))
            .is_ok());
    }
    for key in [
        "professionalism",
        "ambition",
        "pressure",
        "temperament",
        "loyalty",
        "adaptability",
        "sportsmanship",
        "controversy",
    ] {
        let field = serde_json::from_value::<EditField>(json!(key)).unwrap();
        assert!(hidden_field(field));
        assert!(field.is_attribute());
    }
}
