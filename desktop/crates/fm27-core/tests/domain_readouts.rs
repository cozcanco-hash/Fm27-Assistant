use fm27_core::{
    demo_snapshot,
    export::{roster_csv, roster_csv_selected},
    parse_snapshot, PlayerContract, Store,
};
use serde_json::{json, Value};

fn legacy() -> Value {
    let mut snapshot = demo_snapshot();
    snapshot.players.truncate(2);
    serde_json::to_value(snapshot).unwrap()
}

fn observed() -> Value {
    let mut value = legacy();
    value["players"][0]["contract"] = json!({
        "wageDisplay":"75\u{00a0}bin ₺ aylık",
        "endDateDisplay":"30/6/2032",
        "timeRemainingDisplay":"2 yıl, 1 gün"
    });
    value["finances"] =
        json!({"clubId":1234,"balanceDisplay":"-20 bin ₺","transferBudgetDisplay":"8,5 milyon ₺"});
    value
}

fn parse(value: &Value) -> fm27_core::Result<fm27_core::Snapshot> {
    parse_snapshot(&serde_json::to_vec(value).unwrap())
}

#[test]
fn older_imports_and_database_rows_stay_compatible_and_absent_fields_stay_absent() {
    let value = legacy();
    let snapshot = parse(&value).unwrap();
    assert!(snapshot.finances.is_none());
    assert!(snapshot
        .players
        .iter()
        .all(|player| player.contract.is_none()));
    let encoded = serde_json::to_value(&snapshot).unwrap();
    assert!(encoded.get("finances").is_none());
    assert!(encoded["players"][0].get("contract").is_none());

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("readout-compatibility.sqlite");
    {
        let mut store = Store::open(&path).unwrap();
        store.replace(snapshot).unwrap();
    }
    {
        let mut store = Store::open(&path).unwrap();
        assert!(store.dashboard().finances.is_none());
        store.replace(parse(&observed()).unwrap()).unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store
            .dashboard()
            .finances
            .unwrap()
            .balance_display
            .as_deref(),
        Some("-20 bin ₺")
    );
    assert_eq!(
        store.snapshot().players[0]
            .contract
            .as_ref()
            .unwrap()
            .wage_display
            .as_deref(),
        Some("75\u{00a0}bin ₺ aylık")
    );
}

#[test]
fn only_nonempty_bounded_display_observations_are_admitted() {
    for bad in [
        json!({}),
        json!({"wageDisplay":null}),
        json!({"wageDisplay":"  "}),
        json!({"wageDisplay":2}),
        json!({"wageDisplay":"75\n₺"}),
        json!({"wageDisplay":"x\u{7f}"}),
        json!({"wageDisplay":"₺".repeat(201)}),
        json!({"wageDisplay":"75 ₺","rawWage":2395158}),
    ] {
        let mut value = legacy();
        value["players"][0]["contract"] = bad;
        assert!(parse(&value).is_err(), "invalid contract: {value}");
    }
    for bad in [
        json!({}),
        json!({"clubId":1234}),
        json!({"clubId":0,"balanceDisplay":"0 ₺"}),
        json!({"clubId":-1,"balanceDisplay":"0 ₺"}),
        json!({"balanceDisplay":"0 ₺"}),
        json!({"clubId":1234,"balanceDisplay":""}),
        json!({"clubId":1234,"balanceDisplay":"0\t₺"}),
        json!({"clubId":1234,"balanceDisplay":"₺".repeat(201)}),
        json!({"clubId":1234,"balanceDisplay":"0 ₺","wageBudget":2395158}),
    ] {
        let mut value = legacy();
        value["finances"] = bad;
        assert!(parse(&value).is_err(), "invalid finances: {value}");
    }
    let mut value = observed();
    value["players"][0]["contract"] = json!({"wageDisplay":"₺".repeat(200)});
    assert!(
        parse(&value).is_ok(),
        "limit counts Unicode characters, not UTF-8 bytes"
    );
    let snapshot = parse(&observed()).unwrap();
    assert_eq!(
        serde_json::to_value(&snapshot).unwrap()["players"][0]["contract"],
        observed()["players"][0]["contract"]
    );
    let mut claimed_live = observed();
    claimed_live["source"] = json!("live");
    claimed_live["gameDate"] = json!("2026-06-29");
    assert!(
        parse(&claimed_live).is_err(),
        "display fields do not confer live provenance"
    );
}

#[test]
fn csv_appends_contract_columns_preserves_text_and_keeps_unknowns_blank() {
    let snapshot = parse(&observed()).unwrap();
    let full_csv = String::from_utf8(roster_csv(&snapshot).unwrap()).unwrap();
    assert!(full_csv.split("\r\n").next().unwrap().contains(
        "\"contract.wageDisplay\",\"contract.endDateDisplay\",\"contract.timeRemainingDisplay\""
    ));
    let columns = [
        "contract.wageDisplay",
        "contract.endDateDisplay",
        "contract.timeRemainingDisplay",
    ]
    .map(str::to_owned);
    let csv =
        String::from_utf8(roster_csv_selected(&snapshot, Some(&columns), None).unwrap()).unwrap();
    let rows: Vec<_> = csv.split("\r\n").collect();
    assert!(rows[0].ends_with(
        "\"contract.wageDisplay\",\"contract.endDateDisplay\",\"contract.timeRemainingDisplay\""
    ));
    assert!(rows[1].ends_with("\"75\u{00a0}bin ₺ aylık\",\"30/6/2032\",\"2 yıl, 1 gün\""));
    assert!(rows[2].ends_with("\"\",\"\",\"\""));

    let mut formula = snapshot;
    formula.players[0].contract = Some(PlayerContract {
        wage_display: Some("  =SUM(A1,A2)".into()),
        end_date_display: Some("+DATE(2032,6,30)".into()),
        time_remaining_display: Some("@formula".into()),
    });
    let csv =
        String::from_utf8(roster_csv_selected(&formula, Some(&columns), None).unwrap()).unwrap();
    assert!(csv
        .split("\r\n")
        .nth(1)
        .unwrap()
        .ends_with("\"'  =SUM(A1,A2)\",\"'+DATE(2032,6,30)\",\"'@formula\""));
}
