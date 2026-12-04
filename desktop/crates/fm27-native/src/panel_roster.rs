//! Project only the current roster's public fields into the owned WebKit panel.
//! No transport credentials, arbitrary future host fields, or game pointers.
use serde::Deserialize;
use serde_json::{json, Map, Value};

const NORMAL: &[&str] = &[
    "acceleration",
    "pace",
    "stamina",
    "strength",
    "agility",
    "balance",
    "jumpingReach",
    "naturalFitness",
    "leftFoot",
    "rightFoot",
    "passing",
    "firstTouch",
    "technique",
    "dribbling",
    "finishing",
    "crossing",
    "tackling",
    "marking",
    "heading",
    "corners",
    "freeKickTaking",
    "longShots",
    "longThrows",
    "penaltyTaking",
    "positioning",
    "anticipation",
    "decisions",
    "vision",
    "offTheBall",
    "teamwork",
    "workRate",
    "composure",
    "concentration",
    "aggression",
    "bravery",
    "determination",
    "flair",
    "leadership",
    "reflexes",
    "handling",
    "aerialReach",
    "oneOnOnes",
    "kicking",
    "commandOfArea",
    "communication",
    "eccentricity",
    "rushingOut",
    "tendencyToPunch",
    "throwing",
];
const HIDDEN: &[&str] = &[
    "consistency",
    "importantMatches",
    "injuryProneness",
    "versatility",
    "professionalism",
    "ambition",
    "pressure",
    "temperament",
    "loyalty",
    "adaptability",
    "sportsmanship",
    "controversy",
    "dirtiness",
];

type Result<T> = std::result::Result<T, String>;
fn invalid() -> String {
    "Kadro yanıtı bu panelle uyumlu değil.".into()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Page {
    captured_at: Option<String>,
    roster_revision: Option<String>,
    search: Option<String>,
    offset: Option<usize>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Selection {
    captured_at: String,
    roster_revision: String,
    id: u32,
}

pub(crate) fn page_request(value: Value) -> Result<Value> {
    let page: Page = serde_json::from_value(value).map_err(|_| invalid())?;
    if page.offset.is_some_and(|offset| offset > 5000)
        || page.search.as_ref().is_some_and(|search| {
            search.chars().count() > 100 || search.chars().any(char::is_control)
        })
        || page
            .captured_at
            .as_ref()
            .is_some_and(|date| !capture_date(date))
        || page
            .roster_revision
            .as_ref()
            .is_some_and(|revision| !valid_revision(revision))
    {
        return Err(invalid());
    }
    Ok(
        json!({"capturedAt":page.captured_at,"rosterRevision":page.roster_revision,"search":page.search,"offset":page.offset}),
    )
}
pub(crate) fn player_request(value: Value) -> Result<Value> {
    let selected: Selection = serde_json::from_value(value).map_err(|_| invalid())?;
    if selected.id == 0
        || !capture_date(&selected.captured_at)
        || !valid_revision(&selected.roster_revision)
    {
        return Err(invalid());
    }
    Ok(
        json!({"capturedAt":selected.captured_at,"rosterRevision":selected.roster_revision,"id":selected.id}),
    )
}
fn valid_revision(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}
fn capture_date(value: &str) -> bool {
    value.len() <= 64 && chrono::DateTime::parse_from_rfc3339(value).is_ok()
}
fn label(value: &Value, field: &str, maximum: usize) -> Result<Value> {
    let text = value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(invalid)?;
    if text.trim().is_empty()
        || text.chars().count() > maximum
        || text.chars().any(char::is_control)
    {
        return Err(invalid());
    }
    Ok(json!(text))
}
fn number(value: &Value, field: &str, minimum: u64, maximum: u64) -> Result<Value> {
    let Some(raw) = value.get(field).filter(|value| !value.is_null()) else {
        return Ok(Value::Null);
    };
    let number = raw
        .as_u64()
        .filter(|number| (minimum..=maximum).contains(number))
        .ok_or_else(invalid)?;
    Ok(json!(number))
}
fn float(value: &Value, field: &str, maximum: f64) -> Result<Value> {
    let Some(raw) = value.get(field).filter(|value| !value.is_null()) else {
        return Ok(Value::Null);
    };
    let number = raw
        .as_f64()
        .filter(|number| number.is_finite() && (0.0..=maximum).contains(number))
        .ok_or_else(invalid)?;
    Ok(json!(number))
}
fn role(value: &Value) -> Result<Value> {
    Ok(json!({"roleName":label(value,"roleName",100)?,
        "score":float(value,"score",100.0)?,"coverage":float(value,"coverage",100.0)?}))
}
fn attributes(value: Option<&Value>, keys: &[&str]) -> Result<Value> {
    let Some(value) = value else {
        return Ok(json!({}));
    };
    let fields = value
        .as_object()
        .filter(|map| map.len() <= keys.len())
        .ok_or_else(invalid)?;
    let mut result = Map::new();
    for (key, value) in fields {
        if !keys.contains(&key.as_str())
            || value
                .as_u64()
                .is_none_or(|number| !(1..=20).contains(&number))
        {
            return Err(invalid());
        }
        result.insert(key.clone(), value.clone());
    }
    Ok(Value::Object(result))
}

fn preferred_moves(value: Option<&Value>) -> Result<Value> {
    let Some(value) = value else {
        return Ok(json!({}));
    };
    let fields = value
        .as_object()
        .filter(|fields| fields.len() <= 61)
        .ok_or_else(invalid)?;
    let mut result = Map::new();
    for (key, value) in fields {
        if crate::preferred_moves::Field::parse_public(key).is_err() || !value.is_boolean() {
            return Err(invalid());
        }
        result.insert(key.clone(), value.clone());
    }
    Ok(Value::Object(result))
}
fn display_fields(value: Option<&Value>, keys: &[&str]) -> Result<Value> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(Value::Null);
    };
    value.as_object().ok_or_else(invalid)?;
    let mut result = Map::new();
    for key in keys {
        if value.get(key).is_some_and(|value| !value.is_null()) {
            result.insert((*key).into(), label(value, key, 200)?);
        }
    }
    if result.is_empty() {
        return Err(invalid());
    }
    Ok(Value::Object(result))
}

fn finances(value: Option<&Value>) -> Result<Value> {
    let mut result = display_fields(
        value,
        &[
            "balanceDisplay",
            "transferBudgetDisplay",
            "totalDebtDisplay",
            "remainingWageBudgetDisplay",
            "currentWageSpendingDisplay",
        ],
    )?;
    if !result.is_null() {
        let uid = number(value.ok_or_else(invalid)?, "clubId", 1, u64::from(u32::MAX))?;
        if uid.is_null() {
            return Err(invalid());
        }
        result["clubId"] = uid;
    }
    Ok(result)
}
fn player(value: &Value, detailed: bool) -> Result<Value> {
    let id = number(value, "id", 1, u64::from(u32::MAX))?;
    if id.is_null() {
        return Err(invalid());
    }
    let positions = value
        .get("positions")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    if positions.is_empty()
        || positions.len() > 10
        || positions.iter().any(|position| {
            !matches!(
                position.as_str(),
                Some("GK" | "DC" | "DL" | "DR" | "DM" | "MC" | "AML" | "AMR" | "AMC" | "ST")
            )
        })
    {
        return Err(invalid());
    }
    let injured = value.get("injured").cloned().unwrap_or(Value::Null);
    if !injured.is_null() && !injured.is_boolean() {
        return Err(invalid());
    }
    let mut result = json!({"id":id,"name":label(value,"name",100)?,
        "age":number(value,"age",14,60)?,"positions":positions,
        "condition":number(value,"condition",0,100)?,"form":float(value,"form",10.0)?,
        "injured":injured,"currentAbility":number(value,"currentAbility",1,200)?,
        "potentialAbility":number(value,"potentialAbility",1,200)?});
    if detailed {
        let foot = value.get("foot").cloned().unwrap_or(Value::Null);
        if !foot.is_null() && !matches!(foot.as_str(), Some("left" | "right" | "both")) {
            return Err(invalid());
        }
        result["foot"] = foot;
        result["morale"] = number(value, "morale", 1, 20)?;
        result["minutes"] = number(value, "minutes", 0, 100_000)?;
        result["attributes"] = attributes(value.get("attributes"), NORMAL)?;
        result["hiddenAttributes"] = attributes(value.get("hiddenAttributes"), HIDDEN)?;
        result["preferredMoves"] = preferred_moves(value.get("preferredMoves"))?;
        result["contract"] = display_fields(
            value.get("contract"),
            &["wageDisplay", "endDateDisplay", "timeRemainingDisplay"],
        )?;
    } else {
        result["role"] = value
            .get("role")
            .filter(|value| !value.is_null())
            .map(role)
            .transpose()?
            .unwrap_or(Value::Null);
    }
    Ok(result)
}

pub(crate) fn project(value: Value, detailed: bool) -> Result<Value> {
    let mut result = super::overlay::public_summary(&value).ok_or_else(invalid)?;
    result["finances"] = finances(value.get("finances"))?;
    if !capture_date(result["capturedAt"].as_str().ok_or_else(invalid)?) {
        return Err(invalid());
    }
    if !result["rosterRevision"]
        .as_str()
        .is_some_and(valid_revision)
    {
        return Err(invalid());
    }
    if detailed {
        let detail = value.get("detail").ok_or_else(invalid)?;
        let roles = detail
            .get("roles")
            .and_then(Value::as_array)
            .filter(|roles| roles.len() <= 64)
            .ok_or_else(invalid)?;
        result["detail"] = json!({"player":player(detail.get("player").ok_or_else(invalid)?,true)?,
            "roles":roles.iter().map(role).collect::<Result<Vec<_>>>()?});
    } else {
        let page = value.get("page").ok_or_else(invalid)?;
        let players = page
            .get("players")
            .and_then(Value::as_array)
            .filter(|players| players.len() <= 25)
            .ok_or_else(invalid)?;
        let total = number(page, "total", 0, 5000)?;
        let offset = number(page, "offset", 0, 5000)?;
        if total.is_null() || offset.is_null() {
            return Err(invalid());
        }
        result["page"] = json!({"players":players.iter().map(|value|player(value,false)).collect::<Result<Vec<_>>>()?,"total":total,"offset":offset});
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_projection_keeps_only_verified_contract_and_finance_fields() {
        let contract=display_fields(Some(&json!({"wageDisplay":"10M ₺ aylık","endDateDisplay":"30/6/2029","token":"secret","address":"0x100"})),&["wageDisplay","endDateDisplay","timeRemainingDisplay"]).unwrap();
        assert_eq!(
            contract,
            json!({"wageDisplay":"10M ₺ aylık","endDateDisplay":"30/6/2029"})
        );
        assert!(
            display_fields(Some(&json!({"wageDisplay":"bad\ntext"})), &["wageDisplay"]).is_err()
        );
        assert!(finances(Some(&json!({"clubId":0,"balanceDisplay":"1M ₺"}))).is_err());
        assert_eq!(finances(None).unwrap(), Value::Null);
    }
    #[test]
    fn projects_real_core_types_without_extra_host_fields_or_unknown_defaults() {
        assert_eq!(NORMAL, fm27_core::model::ATTRIBUTES);
        assert_eq!(HIDDEN, fm27_core::model::HIDDEN_ATTRIBUTES);
        let mut snapshot = fm27_core::demo_snapshot();
        snapshot.players[0].age = None;
        snapshot.players[0].attributes.clear();
        let mut reply = json!({"club":snapshot.club,"source":"demo","playerCount":snapshot.players.len(),
            "capturedAt":snapshot.captured_at,"gameDate":snapshot.game_date,"rosterRevision":"fixture:1",
            "detail":fm27_core::analysis::player_detail(&snapshot.players[0]),"token":"secret","directory":"/private/path"});
        reply["detail"]["player"]["token"] = json!("secret");
        let projected = project(reply, true).unwrap();
        assert!(!projected.to_string().contains("secret"));
        assert!(!projected.to_string().contains("/private/path"));
        assert_eq!(projected["detail"]["player"]["attributes"], json!({}));
        assert!(projected["detail"]["player"]["age"].is_null());
        let mut invalid = projected;
        invalid["detail"]["player"]["attributes"] = json!({"pace":0});
        assert!(project(invalid, true).is_err());
    }
    #[test]
    fn roster_requests_cannot_supply_memory_parameters_or_a_new_snapshot() {
        assert!(page_request(json!({"offset":5001})).is_err());
        assert!(page_request(json!({"search":"x".repeat(101)})).is_err());
        assert!(page_request(json!({"roster":{"source":"live"}})).is_err());
        assert!(
            player_request(json!({"capturedAt":"2026-11-07T00:00:00Z","id":1,"address":123}))
                .is_err()
        );
        assert!(player_request(json!({"capturedAt":"invalid","id":1})).is_err());
        assert!(player_request(json!({"capturedAt":"2026-11-07T00:00:00Z","id":0})).is_err());
    }
}

#[cfg(test)]
mod preferred_move_projection_tests {
    use super::*;
    #[test]
    fn finite_known_bool_projection_keeps_false_and_never_supplies_missing_defaults() {
        let key = "traitRunsWithBallDownLeft";
        assert_eq!(preferred_moves(None).unwrap(), json!({}));
        assert_eq!(
            preferred_moves(Some(&json!({key:false}))).unwrap(),
            json!({key:false})
        );
        assert_eq!(
            preferred_moves(Some(&json!({key:true}))).unwrap(),
            json!({key:true})
        );
        for value in [
            Value::Null,
            json!(0),
            json!("false"),
            json!({key:null}),
            json!({key:0}),
            json!({key:"false"}),
            json!({"PMrl":false}),
            json!({"traitUnknown":true}),
        ] {
            assert!(preferred_moves(Some(&value)).is_err());
        }
        let mut snapshot = fm27_core::demo_snapshot();
        snapshot.players[0]
            .preferred_moves
            .insert(key.into(), false);
        let reply = json!({"club":snapshot.club,"source":"demo","playerCount":snapshot.players.len(),"capturedAt":snapshot.captured_at,"gameDate":snapshot.game_date,"rosterRevision":"fixture:1","detail":fm27_core::analysis::player_detail(&snapshot.players[0])});
        assert_eq!(
            project(reply, true).unwrap()["detail"]["player"]["preferredMoves"],
            json!({key:false})
        );
    }
}
