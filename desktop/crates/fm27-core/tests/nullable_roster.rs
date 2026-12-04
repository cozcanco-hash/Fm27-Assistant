use fm27_core::{
    analyze, demo_snapshot,
    model::Foot,
    parse_snapshot,
    scouting::{query_players, PlayerQuery, PlayerSort},
    Formation,
};

#[test]
fn optional_observations_remain_unknown_and_old_values_still_parse() {
    let original = demo_snapshot();
    assert!(original.players[0].age.is_some());
    assert!(original.players[0].foot.is_some());
    assert!(original.players[0].morale.is_some());
    assert!(original.players[0].condition.is_some());
    assert!(original.players[0].minutes.is_some());
    assert!(original.players[0].injured.is_some());
    let mut value = serde_json::to_value(original).unwrap();
    for field in ["age", "foot", "condition", "morale", "minutes", "injured"] {
        value["players"][0].as_object_mut().unwrap().remove(field);
    }
    let parsed = parse_snapshot(&serde_json::to_vec(&value).unwrap()).unwrap();
    let unknown = &parsed.players[0];
    assert_eq!(unknown.age, None);
    assert_eq!(unknown.foot, None);
    assert_eq!(unknown.morale, None);
    assert_eq!(unknown.condition, None);
    assert_eq!(unknown.minutes, None);
    assert_eq!(unknown.injured, None);
    let serialized = serde_json::to_value(unknown).unwrap();
    for field in ["age", "foot", "condition", "morale", "minutes", "injured"] {
        assert!(serialized[field].is_null(), "{field}");
    }
    for (field, invalid) in [
        ("age", 13),
        ("condition", 101),
        ("minutes", 100_001),
        ("condition", -1),
        ("morale", 0),
        ("morale", 21),
    ] {
        let mut bad = value.clone();
        bad["players"][0][field] = serde_json::json!(invalid);
        assert!(
            parse_snapshot(&serde_json::to_vec(&bad).unwrap()).is_err(),
            "{field}={invalid}"
        );
    }
}

#[test]
fn full_attribute_profile_round_trips_without_filling_absent_observations() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("full-profile.sqlite");
    let mut profile = demo_snapshot();
    profile.source = fm27_core::Source::Manual;
    profile.players.truncate(2);
    profile.players[0].attributes = fm27_core::model::ATTRIBUTES
        .iter()
        .enumerate()
        .map(|(i, key)| ((*key).to_owned(), (i % 20 + 1) as u8))
        .collect();
    profile.players[1].attributes.clear();
    {
        let mut store = fm27_core::Store::open(&path).unwrap();
        store
            .import(&serde_json::to_vec(&profile).unwrap())
            .unwrap();
        // A malformed extended field rejects the entire replacement, retaining
        // both the complete first profile and the explicitly unknown second.
        let mut bad = profile.clone();
        bad.players[0].attributes.insert("longThrows".into(), 21);
        assert!(store.import(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
    let restored = fm27_core::Store::open(&path).unwrap();
    assert_eq!(
        restored.snapshot().players[0].attributes,
        profile.players[0].attributes
    );
    assert!(restored.snapshot().players[1].attributes.is_empty());
    let detail = fm27_core::player_detail(&restored.snapshot().players[1]);
    assert!(detail.roles.iter().all(|role| role.score.is_none()));
}

#[test]
fn unknown_readiness_is_never_assumed_fit_but_unrelated_unknowns_do_not_block_selection() {
    let mut snapshot = demo_snapshot();
    for player in &mut snapshot.players {
        player.age = None;
        player.foot = None;
        player.minutes = None;
        player.injured = Some(false);
        player.condition = Some(100);
    }
    assert_eq!(analyze(&snapshot, Formation::FourThreeThree).filled, 11);
    for player in &mut snapshot.players {
        player.condition = None;
    }
    let result = analyze(&snapshot, Formation::FourThreeThree);
    assert_eq!(result.filled, 0);
    assert_eq!(result.available, 0);
    assert_eq!(result.score, None);
    assert!(result
        .insights
        .iter()
        .any(|insight| insight.title.contains("maça uygunluğu bilinmiyor")));
    for player in &mut snapshot.players {
        player.condition = Some(100);
        player.injured = None;
    }
    let result = analyze(&snapshot, Formation::FourThreeThree);
    assert_eq!(result.filled, 0);
    assert_eq!(result.available, 0);
    let context = fm27_core::analysis::prompt_context(&snapshot, Formation::FourThreeThree);
    assert!(context.contains("sakat bilinmiyor"));
    assert!(!context.contains("sakat hayır"));
    for player in &mut snapshot.players {
        player.injured = Some(false);
        player.condition = Some(70);
    }
    let result = analyze(&snapshot, Formation::FourThreeThree);
    assert_eq!(result.filled, 11);
    assert_eq!(result.available, 0);
}

#[test]
fn filters_exclude_unobserved_values_and_both_sort_directions_keep_them_last() {
    let mut snapshot = demo_snapshot();
    snapshot.players.truncate(3);
    for (index, player) in snapshot.players.iter_mut().enumerate() {
        player.age = Some(18 + index as u8 * 5);
        player.condition = Some(90 + index as u8);
        player.foot = Some(Foot::Left);
        player.injured = Some(false);
    }
    let unknown = &mut snapshot.players[1];
    unknown.age = None;
    unknown.condition = None;
    unknown.foot = None;
    unknown.injured = None;
    for query in [
        PlayerQuery {
            min_age: Some(14),
            ..Default::default()
        },
        PlayerQuery {
            max_age: Some(60),
            ..Default::default()
        },
        PlayerQuery {
            min_condition: Some(0),
            ..Default::default()
        },
        PlayerQuery {
            foot: Some(Foot::Left),
            ..Default::default()
        },
        PlayerQuery {
            available_only: true,
            ..Default::default()
        },
    ] {
        let page = query_players(&snapshot, query, None).unwrap();
        assert_eq!(
            page.players
                .iter()
                .map(|player| player.id)
                .collect::<Vec<_>>(),
            [1, 3]
        );
    }
    for descending in [false, true] {
        for sort in [PlayerSort::Age, PlayerSort::Condition] {
            let page = query_players(
                &snapshot,
                PlayerQuery {
                    sort,
                    descending,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
            assert_eq!(page.players.last().unwrap().id, 2);
        }
    }
    assert_eq!(
        query_players(&snapshot, PlayerQuery::default(), None)
            .unwrap()
            .total,
        3
    );
}
