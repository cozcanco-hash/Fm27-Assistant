//! Synthetic observation/projection fixtures only, for the deferred test gate.
//! No capture, game mutation, native API, file export or AI request is executed.
use fm27_core::{
    analysis::prompt_context,
    edit_templates::{PlanObservation, TemplateValue},
    edits::{EditField, EditValue},
    export::{column_options, private_column, roster_csv_selected, MAX_ROSTER_EXPORT_COLUMNS},
    model::{demo_snapshot, Snapshot},
    policy::WorkspacePolicyChange,
    preferred_moves::FIELDS,
    scouting::HistoryPoint,
    Store,
};
use serde_json::{json, Value};

fn editor(store: &mut Store, hidden: bool) {
    let policy = store.workspace_policy();
    store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: policy.scope,
            revision: policy.revision,
            editor_enabled: true,
            hidden_information: hidden,
        })
        .unwrap();
}
fn with_observations() -> Snapshot {
    let mut snapshot = demo_snapshot();
    let observed = &mut snapshot.players[0].preferred_moves;
    observed.insert(EditField::TraitRunsWithBallOften.name().into(), false);
    observed.insert(EditField::TraitDemandsToTakeFreeKicks.name().into(), true);
    observed.insert(EditField::TraitDemandsToTakePenalties.name().into(), false);
    snapshot
}

#[test]
fn legacy_demo_stays_unobserved_and_finite_maps_keep_false_as_actual_boolean() {
    let mut snapshot = demo_snapshot();
    assert!(snapshot
        .players
        .iter()
        .all(|player| player.preferred_moves.is_empty()));
    let legacy = serde_json::to_value(&snapshot).unwrap();
    assert!(legacy["players"][0].get("preferredMoves").is_none());
    for (index, entry) in FIELDS.iter().enumerate() {
        snapshot.players[0]
            .preferred_moves
            .insert(entry.field.name().into(), index % 2 == 0);
    }
    snapshot.validate().unwrap();
    let wire = serde_json::to_value(&snapshot).unwrap();
    let restored: Snapshot = serde_json::from_value(wire.clone()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        restored.players[0].preferred_moves,
        snapshot.players[0].preferred_moves
    );
    assert!(wire["players"][0]["preferredMoves"]
        .as_object()
        .unwrap()
        .values()
        .all(Value::is_boolean));
    let mut bad = wire.clone();
    bad["players"][0]["preferredMoves"][FIELDS[0].field.name()] = json!(0);
    assert!(serde_json::from_value::<Snapshot>(bad).is_err());
    let mut bad = wire;
    bad["players"][0]["preferredMoves"][FIELDS[0].field.name()] = Value::Null;
    assert!(serde_json::from_value::<Snapshot>(bad).is_err());
    for key in ["PMro", "preferredMovesMask", "traitUnknown", "pace"] {
        let mut unknown = demo_snapshot();
        unknown.players[0].preferred_moves.insert(key.into(), false);
        assert!(unknown.validate().is_err());
    }
}

#[test]
fn public_projection_retains_ordinary_false_but_removes_exact_two_private_keys() {
    let snapshot = with_observations();
    let original = serde_json::to_value(&snapshot).unwrap();
    let mut store = Store::memory().unwrap();
    store.replace(snapshot).unwrap();
    let public = store.visible_snapshot();
    assert_eq!(public.players[0].preferred_moves.len(), 1);
    assert_eq!(
        public.players[0]
            .preferred_moves
            .get(EditField::TraitRunsWithBallOften.name()),
        Some(&false)
    );
    let prompt = prompt_context(&public, store.formation());
    assert!(prompt.contains("\"traitRunsWithBallOften\":false"));
    assert!(
        !prompt.contains("traitDemandsToTakeFreeKicks")
            && !prompt.contains("traitDemandsToTakePenalties")
    );
    editor(&mut store, true);
    assert_eq!(store.visible_snapshot().players[0].preferred_moves.len(), 3);
    editor(&mut store, false);
    assert_eq!(store.visible_snapshot().players[0].preferred_moves.len(), 1);
    assert_eq!(serde_json::to_value(store.snapshot()).unwrap(), original);
    // Development history remains its deliberately narrower explicit schema.
    let history = HistoryPoint::from_player(&store.snapshot().players[0], store.snapshot());
    assert!(serde_json::to_value(history)
        .unwrap()
        .get("preferredMoves")
        .is_none());
}

#[test]
fn actual_false_unlocks_known_preview_and_clone_but_missing_membership_stays_unknown() {
    let mut store = Store::memory().unwrap();
    store.replace(with_observations()).unwrap();
    editor(&mut store, false);
    let source = store.snapshot().players[0].id;
    let target = store.snapshot().players[1].id;
    let field = EditField::TraitRunsWithBallOften;
    let unchanged = store
        .preview_template_values(
            &[TemplateValue {
                field,
                value: EditValue::Boolean(false),
            }],
            &[source],
        )
        .unwrap();
    assert_eq!(unchanged.items[0].before, Some(EditValue::Boolean(false)));
    assert_eq!(unchanged.items[0].observation, PlanObservation::Unchanged);
    let changed = store
        .preview_template_values(
            &[TemplateValue {
                field,
                value: EditValue::Boolean(true),
            }],
            &[source],
        )
        .unwrap();
    assert_eq!(changed.items[0].observation, PlanObservation::Change);
    let cloned = store
        .preview_player_clone(source, &[target], &[field])
        .unwrap();
    assert_eq!(cloned.items[0].after, EditValue::Boolean(false));
    assert_eq!(cloned.items[0].before, None);
    assert_eq!(cloned.items[0].observation, PlanObservation::Unobserved);
    assert!(store
        .preview_player_clone(target, &[source], &[field])
        .is_err());
    assert!(store
        .preview_player_clone(source, &[target], &[EditField::TraitDemandsToTakeFreeKicks])
        .is_err());
    assert!(cloned.requires_inspection && unchanged.requires_inspection);
    assert_eq!(
        store.snapshot().players[0]
            .preferred_moves
            .get(field.name()),
        Some(&false)
    );
}

#[test]
fn csv_columns_are_finite_private_only_for_two_and_unknown_cells_never_become_false() {
    let snapshot = with_observations();
    let id = snapshot.players[0].id;
    let columns = vec![
        "preferredMoves.traitRunsWithBallOften".into(),
        "preferredMoves.traitRunsWithBallRarely".into(),
        "preferredMoves.traitDemandsToTakeFreeKicks".into(),
        "preferredMoves.traitDemandsToTakePenalties".into(),
    ];
    let csv =
        String::from_utf8(roster_csv_selected(&snapshot, Some(&columns), Some(&[id])).unwrap())
            .unwrap();
    assert_eq!(
        csv.split("\r\n").nth(1).unwrap(),
        "\"false\",\"\",\"true\",\"false\""
    );
    assert_eq!(MAX_ROSTER_EXPORT_COLUMNS, 143);
    assert_eq!(column_options(true).len(), MAX_ROSTER_EXPORT_COLUMNS);
    let public = column_options(false);
    let trait_columns: Vec<_> = public
        .iter()
        .filter(|column| column.key.starts_with("preferredMoves."))
        .collect();
    assert_eq!(trait_columns.len(), 59);
    assert!(trait_columns.iter().all(|column| !column.private));
    assert!(!private_column(&columns[0]) && !private_column(&columns[1]));
    assert!(private_column(&columns[2]) && private_column(&columns[3]));
    assert!(roster_csv_selected(&snapshot, Some(&["preferredMoves.PMro".into()]), None).is_err());
    assert!(roster_csv_selected(&snapshot, Some(&["preferredMoves.mask".into()]), None).is_err());
    let mut store = Store::memory().unwrap();
    store.replace(snapshot).unwrap();
    let public_csv = String::from_utf8(
        roster_csv_selected(&store.visible_snapshot(), Some(&columns), Some(&[id])).unwrap(),
    )
    .unwrap();
    assert_eq!(
        public_csv.split("\r\n").nth(1).unwrap(),
        "\"false\",\"\",\"\",\"\""
    );
}
