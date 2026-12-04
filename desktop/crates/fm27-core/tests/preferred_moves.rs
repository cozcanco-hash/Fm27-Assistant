//! Synthetic source-schema/privacy fixtures for the deferred test gate.
//! Nothing here observes or changes a game, runs AI, or enables native writes.
use fm27_core::{
    ai_edits::{AiEditChange, AiEditDraft, MAX_EDIT_DRAFT_BYTES},
    edit_templates::{PlanObservation, TemplateDraft, TemplateValue, MAX_PLAN_CSV},
    edits::{EditField, EditValue, NativeValue},
    policy::{hidden_field, WorkspacePolicyChange},
    preferred_moves::{self, FIELDS},
    Store,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn editor(store: &mut Store, enabled: bool, hidden: bool) {
    let current = store.workspace_policy();
    store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: current.scope,
            revision: current.revision,
            editor_enabled: enabled,
            hidden_information: hidden,
        })
        .unwrap();
}

#[test]
fn finite_public_trait_fields_match_all_exact_native_labels_and_two_hidden_kinds() {
    let source: Value = serde_json::from_str(include_str!(
        "../../fm27-native/src/preferred_moves_registry.json"
    ))
    .unwrap();
    let moves = source["moves"].as_array().unwrap();
    assert_eq!(FIELDS.len(), 61);
    assert_eq!(moves.len(), FIELDS.len());
    let mut names = BTreeSet::new();
    let mut native = BTreeSet::new();
    for (entry, actual) in FIELDS.iter().zip(moves) {
        assert!(entry.field.is_preferred_move());
        assert!(!entry.field.is_attribute() && !entry.field.is_club());
        assert_eq!(entry.field.unit(), "boolean");
        assert_eq!(
            preferred_moves::native_key(entry.field),
            actual["key"].as_str()
        );
        assert_eq!(entry.label, actual["label"].as_str().unwrap());
        assert_eq!(entry.field.name(), actual["publicField"].as_str().unwrap());
        assert_eq!(
            entry.requires_hidden_information,
            actual["ordinaryKind"] == 8
        );
        assert_eq!(hidden_field(entry.field), entry.requires_hidden_information);
        assert_eq!(
            serde_json::to_value(entry.field).unwrap(),
            entry.field.name()
        );
        assert_eq!(
            serde_json::from_value::<EditField>(json!(entry.field.name())).unwrap(),
            entry.field
        );
        assert!(entry.field.name().starts_with("trait"));
        assert!(names.insert(entry.field.name()));
        assert!(native.insert(preferred_moves::native_key(entry.field).unwrap()));
    }
    let hidden: Vec<_> = FIELDS
        .iter()
        .filter(|entry| entry.requires_hidden_information)
        .map(|entry| preferred_moves::native_key(entry.field).unwrap())
        .collect();
    assert_eq!(hidden, ["PMdf", "PMdp"]);
    assert!(preferred_moves::for_field(EditField::Pace).is_none());
    assert!(preferred_moves::native_key(EditField::KeepHistoryAfterRetirement).is_none());
    for unknown in ["PMrl", "traitUnknown", "preferredMovesMask", "1347252844"] {
        assert!(serde_json::from_value::<EditField>(json!(unknown)).is_err());
    }
}

#[test]
fn trait_false_is_valid_membership_and_numeric_or_cross_unit_coercion_is_denied() {
    for entry in FIELDS {
        for value in [false, true] {
            assert!(entry
                .field
                .validate_requested(EditValue::Boolean(value))
                .is_ok());
            assert_eq!(
                entry.field.parse_display(&json!(value)).unwrap(),
                EditValue::Boolean(value)
            );
            assert_eq!(
                entry.field.display(NativeValue::Boolean(value)).unwrap(),
                EditValue::Boolean(value)
            );
        }
        for bad in [json!(0), json!(1), json!("false"), Value::Null] {
            assert!(entry.field.parse_display(&bad).is_err());
        }
        assert!(entry
            .field
            .validate_requested(EditValue::Attribute(1))
            .is_err());
        assert!(entry.field.display(NativeValue::AttributeRaw(1)).is_err());
    }
    assert!(EditField::Pace
        .validate_requested(EditValue::Boolean(false))
        .is_err());
}

#[test]
fn editor_is_off_by_default_and_only_two_trait_intents_need_hidden_permission() {
    let mut store = Store::memory().unwrap();
    assert!(FIELDS
        .iter()
        .all(|entry| store.require_editor_for(entry.field).is_err()));
    editor(&mut store, true, false);
    for entry in FIELDS {
        assert_eq!(
            store.require_editor_for(entry.field).is_ok(),
            !entry.requires_hidden_information
        );
    }
    editor(&mut store, true, true);
    assert!(FIELDS
        .iter()
        .all(|entry| store.require_editor_for(entry.field).is_ok()));
    editor(&mut store, false, false);
    assert!(FIELDS
        .iter()
        .all(|entry| store.require_editor_for(entry.field).is_err()));
}

#[test]
fn template_csv_and_ai_trait_previews_leave_unknown_before_values_and_never_mutate() {
    let mut store = Store::memory().unwrap();
    editor(&mut store, true, false);
    let source = store.snapshot().players[0].id;
    let target = store.snapshot().players[1].id;
    let before = serde_json::to_value(store.snapshot()).unwrap();
    let revision = store.roster_revision();
    let field = EditField::TraitRunsWithBallOften;
    let values = [TemplateValue {
        field,
        value: EditValue::Boolean(false),
    }];
    let plan = store.preview_template_values(&values, &[target]).unwrap();
    assert!(plan.requires_inspection);
    assert_eq!(plan.items[0].before, None);
    assert_eq!(plan.items[0].observation, PlanObservation::Unobserved);
    assert_eq!(plan.items[0].after, EditValue::Boolean(false));
    assert!(store
        .preview_player_clone(source, &[target], &[field])
        .is_err());
    let csv = format!(
        "playerId,field,unit,value\n{target},{},boolean,false",
        field.name()
    );
    let csv_plan = store.preview_edit_csv(&csv).unwrap();
    assert_eq!(csv_plan.items[0].before, None);
    assert_eq!(csv_plan.items[0].observation, PlanObservation::Unobserved);
    assert!(store
        .preview_edit_csv(&csv.replace(",boolean,false", ",boolean,0"))
        .is_err());
    assert!(store
        .preview_edit_csv(&csv.replace(field.name(), "PMro"))
        .is_err());
    let ai = store
        .review_ai_edit_draft(AiEditDraft {
            changes: vec![AiEditChange {
                player_id: target,
                field,
                value: EditValue::Boolean(false),
            }],
            explanation: "Yalnız gözlenmemiş özellik üyeliği niyeti".into(),
        })
        .unwrap();
    assert!(!ai.write_enabled && ai.requires_inspection);
    assert_eq!(ai.plan.items[0].before, None);
    assert_eq!(ai.plan.items[0].observation, PlanObservation::Unobserved);
    assert_eq!(serde_json::to_value(store.snapshot()).unwrap(), before);
    assert_eq!(store.roster_revision(), revision);
    assert_eq!(MAX_PLAN_CSV, 12 * 1024);
    assert_eq!(MAX_EDIT_DRAFT_BYTES, 12 * 1024);
}

#[test]
fn trait_templates_preserve_false_and_hide_private_intent_on_revocation() {
    let mut store = Store::memory().unwrap();
    editor(&mut store, true, true);
    let template = store
        .save_edit_template(
            None,
            TemplateDraft {
                name: "Özel sabit niyet".into(),
                category: "Oyuncu özellikleri".into(),
                values: vec![TemplateValue {
                    field: EditField::TraitDemandsToTakeFreeKicks,
                    value: EditValue::Boolean(false),
                }],
            },
        )
        .unwrap();
    assert_eq!(template.values[0].value, EditValue::Boolean(false));
    editor(&mut store, true, false);
    assert!(store.edit_templates().unwrap().is_empty());
    assert!(store.delete_edit_template(&template.id).is_err());
    let player = store.snapshot().players[0].id;
    assert!(store
        .preview_template_values(&template.values, &[player])
        .is_err());
}
