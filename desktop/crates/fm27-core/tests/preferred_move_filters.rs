//! Bounded read-only synthetic query fixtures. No game, AI or native call runs.
use fm27_core::{
    edits::EditField,
    model::demo_snapshot,
    policy::WorkspacePolicyChange,
    preferred_moves::FIELDS,
    scouting::{PlayerQuery, MAX_PREFERRED_MOVE_FILTERS},
    Store,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn query(values: &[(&str, bool)]) -> PlayerQuery {
    PlayerQuery {
        preferred_moves: values
            .iter()
            .map(|(key, value)| (key.to_string(), *value))
            .collect(),
        ..Default::default()
    }
}
fn editor(store: &mut Store, hidden: bool) {
    let current = store.workspace_policy();
    store
        .set_workspace_policy(WorkspacePolicyChange {
            scope: current.scope,
            revision: current.revision,
            editor_enabled: hidden,
            hidden_information: hidden,
        })
        .unwrap();
}
fn known_unknown() -> Store {
    let mut snapshot = demo_snapshot();
    snapshot.players.truncate(4);
    for player in &mut snapshot.players {
        player.preferred_moves.clear();
    }
    let first = EditField::TraitRunsWithBallOften.name();
    let second = EditField::TraitRunsWithBallRarely.name();
    snapshot.players[0].preferred_moves =
        BTreeMap::from([(first.into(), true), (second.into(), false)]);
    snapshot.players[1].preferred_moves =
        BTreeMap::from([(first.into(), false), (second.into(), false)]);
    // player2 has no observation of either trait.
    snapshot.players[3].preferred_moves =
        BTreeMap::from([(first.into(), false), (second.into(), true)]);
    let mut store = Store::memory().unwrap();
    store.replace(snapshot).unwrap();
    store
}
fn ids(store: &Store, query: PlayerQuery) -> Vec<u32> {
    let mut ids: Vec<_> = store
        .players(query)
        .unwrap()
        .players
        .into_iter()
        .map(|p| p.id)
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn actual_false_matches_false_only_and_missing_never_matches_either_boolean() {
    let store = known_unknown();
    let before = serde_json::to_value(store.snapshot()).unwrap();
    let revision = store.roster_revision();
    let first = EditField::TraitRunsWithBallOften.name();
    let second = EditField::TraitRunsWithBallRarely.name();
    assert!(!store.workspace_policy().editor_enabled);
    assert_eq!(
        ids(&store, query(&[(first, true)])),
        vec![store.snapshot().players[0].id]
    );
    let mut false_ids = vec![
        store.snapshot().players[1].id,
        store.snapshot().players[3].id,
    ];
    false_ids.sort_unstable();
    assert_eq!(ids(&store, query(&[(first, false)])), false_ids);
    assert_eq!(
        ids(&store, query(&[(first, false), (second, false)])),
        vec![store.snapshot().players[1].id]
    );
    assert_eq!(
        ids(&store, query(&[(first, false), (second, true)])),
        vec![store.snapshot().players[3].id]
    );
    assert!(ids(&store, query(&[(first, true), (second, true)])).is_empty());
    assert_eq!(store.roster_revision(), revision);
    assert_eq!(serde_json::to_value(store.snapshot()).unwrap(), before);
}

#[test]
fn finite_boolean_query_protocol_has_sixteen_condition_cap_and_legacy_default() {
    let legacy: PlayerQuery = serde_json::from_value(json!({})).unwrap();
    assert!(legacy.preferred_moves.is_empty());
    assert!(serde_json::to_value(legacy)
        .unwrap()
        .get("preferredMoves")
        .is_none());
    assert_eq!(MAX_PREFERRED_MOVE_FILTERS, 16);
    let sixteen: BTreeMap<_, _> = FIELDS
        .iter()
        .take(16)
        .map(|entry| (entry.field.name().into(), false))
        .collect();
    let mut bounded = PlayerQuery {
        preferred_moves: sixteen,
        ..Default::default()
    };
    bounded.validate().unwrap();
    bounded
        .preferred_moves
        .insert(FIELDS[16].field.name().into(), true);
    assert!(bounded.validate().is_err());
    for key in [
        "PMro",
        "traitUnknown",
        "1347252847",
        "preferredMovesMask",
        "pace",
    ] {
        assert!(query(&[(key, false)]).validate().is_err());
    }
    let field = EditField::TraitRunsWithBallOften.name();
    for value in [json!(0), json!(1), json!("false"), Value::Null] {
        let mut wire = json!({"preferredMoves":{}});
        wire["preferredMoves"][field] = value;
        assert!(serde_json::from_value::<PlayerQuery>(wire).is_err());
    }
}

#[test]
fn all_finite_traits_use_fixed_visibility_without_a_caller_hidden_flag() {
    let mut snapshot = demo_snapshot();
    snapshot.players.truncate(3);
    for player in &mut snapshot.players {
        player.preferred_moves.clear();
    }
    for entry in FIELDS {
        snapshot.players[0]
            .preferred_moves
            .insert(entry.field.name().into(), true);
        snapshot.players[1]
            .preferred_moves
            .insert(entry.field.name().into(), false);
    }
    let mut store = Store::memory().unwrap();
    store.replace(snapshot).unwrap();
    let true_id = store.snapshot().players[0].id;
    let false_id = store.snapshot().players[1].id;
    for entry in FIELDS {
        let filter = query(&[(entry.field.name(), false)]);
        assert_eq!(
            filter.requires_hidden_information(),
            entry.requires_hidden_information
        );
        if entry.requires_hidden_information {
            assert!(store.players(filter).is_err());
            assert!(store.players(query(&[(entry.field.name(), true)])).is_err());
        } else {
            assert_eq!(ids(&store, filter), vec![false_id]);
            assert_eq!(
                ids(&store, query(&[(entry.field.name(), true)])),
                vec![true_id]
            );
        }
    }
    editor(&mut store, true);
    for entry in FIELDS {
        assert_eq!(
            ids(&store, query(&[(entry.field.name(), false)])),
            vec![false_id]
        );
        assert_eq!(
            ids(&store, query(&[(entry.field.name(), true)])),
            vec![true_id]
        );
    }
}

#[test]
fn saved_trait_filters_keep_false_and_private_intent_is_hidden_after_revocation() {
    let mut store = known_unknown();
    let public_key = EditField::TraitRunsWithBallOften.name();
    let public = store
        .save_player_filter(None, "Sıradan özellik yok", query(&[(public_key, false)]))
        .unwrap();
    let saved = store.saved_player_filters().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].query.preferred_moves.get(public_key), Some(&false));
    assert_eq!(
        store.run_saved_player_filter(&public.id, 0).unwrap().total,
        2
    );
    let hidden_key = EditField::TraitDemandsToTakeFreeKicks.name();
    assert!(store
        .save_player_filter(None, "Gizli", query(&[(hidden_key, false)]))
        .is_err());
    editor(&mut store, true);
    let hidden = store
        .save_player_filter(
            None,
            "Özel tercih",
            query(&[(public_key, false), (hidden_key, false)]),
        )
        .unwrap();
    assert_eq!(store.saved_player_filters().unwrap().len(), 2);
    editor(&mut store, false);
    let visible = store.saved_player_filters().unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].id, public.id);
    assert!(store.run_saved_player_filter(&hidden.id, 0).is_err());
    assert!(store.delete_player_filter(&hidden.id).is_err());
    assert!(store
        .save_player_filter(Some(hidden.id), "Açık değişiklik", PlayerQuery::default())
        .is_err());
    assert_eq!(store.saved_player_filters().unwrap().len(), 1);
}
