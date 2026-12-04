//! Assemble a first-team snapshot from current native binding observations.
//! The prefetch module owns ordinary read requests and their cleanup. This
//! module reads the current cache, checks identity, and admits validated values.
use super::{Runtime, P};
use chrono::{NaiveDate, Utc};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub(super) type Identity = (String, i64);
pub(super) type Properties = HashMap<Identity, HashMap<String, Value>>;
const PROPERTIES: &[&str] = &[
    "Name",
    "UniqueId",
    "Age",
    "PositionCombinedString",
    "Condition",
    "Morale",
    "Minutes",
    "IsInjured",
    "AverageRating",
    "PlayerCurrentAbility",
    "PlayerPotentialAbility",
];

// Exact PersonReference property spellings from this build's descriptors.
// AttributeMovement -> native Potb -> shipped Off The Ball field is verified
// for this build. Evidence: fm27-live-analysis/attribute-model/README.md.
pub(super) const NORMAL_ATTRIBUTES: &[(&str, &str)] = &[
    ("acceleration", "AttributeAcceleration"),
    ("pace", "AttributePace"),
    ("stamina", "AttributeStamina"),
    ("strength", "AttributeStrength"),
    ("agility", "AttributeAgility"),
    ("balance", "AttributeBalance"),
    ("jumpingReach", "AttributeJumpingReach"),
    ("naturalFitness", "AttributeNaturalFitness"),
    ("passing", "AttributePassing"),
    ("firstTouch", "AttributeFirstTouch"),
    ("technique", "AttributeTechnique"),
    ("dribbling", "AttributeDribbling"),
    ("finishing", "AttributeFinishing"),
    ("crossing", "AttributeCrossing"),
    ("tackling", "AttributeTackling"),
    ("marking", "AttributeMarking"),
    ("heading", "AttributeHeading"),
    ("corners", "AttributeCorners"),
    ("freeKickTaking", "AttributeFreeKicks"),
    ("longShots", "AttributeLongShots"),
    ("longThrows", "AttributeLongThrows"),
    ("penaltyTaking", "AttributePenaltyTaking"),
    ("positioning", "AttributePositioning"),
    ("offTheBall", "AttributeMovement"),
    ("anticipation", "AttributeAnticipation"),
    ("decisions", "AttributeDecisions"),
    ("vision", "AttributeVision"),
    ("teamwork", "AttributeTeamwork"),
    ("workRate", "AttributeWorkRate"),
    ("composure", "AttributeComposure"),
    ("concentration", "AttributeConcentration"),
    ("aggression", "AttributeAggression"),
    ("bravery", "AttributeBravery"),
    ("determination", "AttributeDetermination"),
    ("flair", "AttributeFlair"),
    ("leadership", "AttributeLeadership"),
    ("reflexes", "AttributeReflexes"),
    ("handling", "AttributeHandling"),
    ("aerialReach", "AttributeAerialReach"),
    ("oneOnOnes", "AttributeOneOnOnes"),
    ("kicking", "AttributeKicking"),
    ("commandOfArea", "AttributeCommandOfArea"),
    ("communication", "AttributeCommunication"),
    ("eccentricity", "AttributeEccentricity"),
    ("rushingOut", "AttributeRushingOut"),
    ("tendencyToPunch", "AttributeTendencyToPunch"),
    ("throwing", "AttributeThrowing"),
];
pub(super) const HIDDEN_ATTRIBUTES: &[(&str, &str)] = &[
    ("consistency", "Consistency"),
    ("importantMatches", "ImportantMatches"),
    ("injuryProneness", "InjuryProneness"),
    ("versatility", "Versatility"),
    ("professionalism", "AttributeProfessionalism"),
    ("ambition", "AttributeAmbition"),
    ("pressure", "AttributePressure"),
    ("temperament", "AttributeTemperament"),
    ("loyalty", "AttributeLoyalty"),
    ("adaptability", "AttributeAdaptability"),
    ("sportsmanship", "AttributeSportsmanship"),
    ("controversy", "AttributeControversy"),
    ("dirtiness", "Dirtiness"),
];

fn exact_attribute(fields: &HashMap<String, Value>, property: &str) -> Option<u8> {
    let minimum = fields
        .get(&format!("{property}.AttributeMinValue"))?
        .as_u64()?;
    let maximum = fields
        .get(&format!("{property}.AttributeMaxValue"))?
        .as_u64()?;
    (minimum == maximum && (1..=20).contains(&minimum)).then_some(minimum as u8)
}

fn attributes(fields: &HashMap<String, Value>, mapping: &[(&str, &str)]) -> BTreeMap<String, u8> {
    mapping
        .iter()
        .filter_map(|(name, property)| {
            exact_attribute(fields, property).map(|value| ((*name).to_owned(), value))
        })
        .collect()
}

fn observed_foot(fields: &HashMap<String, Value>) -> Option<&'static str> {
    // The native PreferredFoot switch and its exact localization IDs establish
    // the enum independently of locale or foot-strength presentation. See the
    // attribute-model evidence; live Sané/Osimhen probes corroborate 1 and 3.
    match fields.get("Footedness.PreferredFoot")?.as_u64()? {
        0 | 1 => Some("left"),
        2 | 3 => Some("right"),
        4 => Some("both"),
        _ => None,
    }
}

pub(crate) fn display_text(value: &str) -> Result<String, String> {
    // FM's observed link encoding is SOH + metadata + STX + visible text + SOH.
    let visible = if let Some((_, tail)) = value.split_once('\u{2}') {
        tail.split_once('\u{1}')
            .ok_or("Incomplete FM linked text")?
            .0
    } else {
        value
    };
    if visible.is_empty() || visible.chars().count() > 100 || visible.chars().any(char::is_control)
    {
        return Err("Invalid visible game text".into());
    }
    Ok(visible.to_owned())
}

fn display_observation(fields: &HashMap<String, Value>, path: &str) -> Option<String> {
    fields
        .get(path)?
        .as_str()
        .filter(|text| {
            !text.trim().is_empty()
                && text.chars().count() <= 200
                && !text.chars().any(char::is_control)
        })
        .map(str::to_owned)
}

fn observed_contract(fields: &HashMap<String, Value>) -> Option<Value> {
    if fields.get("FullContract.IsValid").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let mut contract = serde_json::Map::new();
    if fields.get("FullContract.HasWage").and_then(Value::as_bool) == Some(true) {
        if let Some(value) = display_observation(fields, "FullContract.Wage.DisplayValue") {
            contract.insert("wageDisplay".into(), json!(value));
        }
    }
    if fields
        .get("FullContract.HasEndDate")
        .and_then(Value::as_bool)
        == Some(true)
    {
        for (key, path) in [
            ("endDateDisplay", "FullContract.EndDateShortText"),
            (
                "timeRemainingDisplay",
                "FullContract.ContractTimeRemainingDecription",
            ),
        ] {
            if let Some(value) = display_observation(fields, path) {
                contract.insert(key.into(), json!(value));
            }
        }
    }
    (!contract.is_empty()).then_some(Value::Object(contract))
}

fn observed_finances(fields: &HashMap<String, Value>) -> Option<Value> {
    let uid = fields
        .get("Club.UniqueId")?
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|uid| *uid > 0)?;
    let mut finances = serde_json::Map::new();
    for (key, path) in [
        ("balanceDisplay", "Club.OverallBalance.Formatted"),
        ("transferBudgetDisplay", "Club.TransferBudget.Formatted"),
        ("totalDebtDisplay", "Club.TotalDebt.Formatted"),
        (
            "remainingWageBudgetDisplay",
            "Club.RemainingWageBudgetWithText",
        ),
        (
            "currentWageSpendingDisplay",
            "Club.CurrentWageSpendingWithText",
        ),
    ] {
        if let Some(value) = display_observation(fields, path) {
            finances.insert(key.into(), json!(value));
        }
    }
    if finances.is_empty() {
        return None;
    }
    finances.insert("clubId".into(), json!(uid));
    Some(Value::Object(finances))
}

fn positions(value: &str) -> Result<Vec<&'static str>, String> {
    let mut result = BTreeSet::new();
    for part in value.split(',').map(str::trim) {
        if matches!(part, "KL" | "GK") {
            result.insert("GK");
            continue;
        }
        let (roles, sides) = if let Some((roles, sides)) = part.split_once('(') {
            (
                roles.trim(),
                sides.strip_suffix(')').ok_or("Malformed game position")?,
            )
        } else {
            (part, "")
        };
        for role in roles.split('/') {
            match role.trim() {
                "DOS" | "DM" => {
                    result.insert("DM");
                }
                "D" => {
                    if sides.contains("Sğ") || sides.contains('R') {
                        result.insert("DR");
                    }
                    if sides.contains("Sl") || sides.contains('L') {
                        result.insert("DL");
                    }
                    if sides.contains('M') || sides.contains('C') {
                        result.insert("DC");
                    }
                }
                "OS" | "M" => {
                    if sides.contains('M') || sides.contains('C') {
                        result.insert("MC");
                    }
                }
                "OOS" | "AM" => {
                    if sides.contains("Sğ") || sides.contains('R') {
                        result.insert("AMR");
                    }
                    if sides.contains("Sl") || sides.contains('L') {
                        result.insert("AML");
                    }
                    if sides.contains('M') || sides.contains('C') {
                        result.insert("AMC");
                    }
                }
                "ST" => {
                    result.insert("ST");
                }
                // The app currently has no WBL/WBR/ML/MR role. Do not silently
                // turn a wing-back-only position into a natural full-back.
                "KB" | "WB" => {}
                _ => return Err(format!("Unsupported game position category: {role}")),
            }
        }
    }
    if result.is_empty() {
        return Err("No supported position was read from the game".into());
    }
    Ok(result.into_iter().collect())
}

fn game_date(packed: u32) -> Result<String, String> {
    // Corroborated from this build's GameDate.ToDateTime implementation.
    let year = packed >> 17;
    let day = (packed >> 8) & 0x1ff;
    if !(1..=9999).contains(&year) {
        return Err("Invalid game date year".into());
    }
    NaiveDate::from_yo_opt(year as i32, day)
        .map(|date| date.format("%Y-%m-%d").to_string())
        .ok_or_else(|| "Invalid game date ordinal".into())
}

impl Runtime {
    pub(super) fn identity(&mut self, object: P) -> Option<Identity> {
        if object.is_null() {
            return None;
        }
        let class = self.class_name(unsafe { (self.api.object_class)(object) });
        let index = self.field(object, "m_index").ok()?;
        Some((class, self.value(index).as_i64()?))
    }

    pub(super) fn payload(&self, object: P) -> Result<P, String> {
        if object.is_null() {
            return Ok(object);
        }
        let name = self.class_name(unsafe { (self.api.object_class)(object) });
        if name == "SI.Core.ReferenceTypedValue" || name.starts_with("SI.Core.TypedValue`1") {
            self.field(object, "m_value")
        } else {
            Ok(object)
        }
    }

    pub(super) fn data_payload(&mut self, system: P, key: u64) -> Result<P, String> {
        let data = self.field(system, "m_data")?;
        let entry = self.list_item(data, (key & 0xffff_ffff) as usize)?;
        let entry_key = self.field(entry, "key")?;
        let entry_key = self.field(entry_key, "m_key")?;
        if self.number(entry_key)? != key {
            return Err("Binding data changed during capture".into());
        }
        let value = self.field(entry, "m_value")?;
        self.payload(value)
    }

    pub(super) fn node_payload(&mut self, system: P, node: P) -> Result<P, String> {
        let key = self.field(node, "m_dataKey")?;
        let key = self.field(key, "m_key")?;
        let key = self.number(key)?;
        self.data_payload(system, key)
    }

    pub(super) fn child_node(&mut self, parent: P, wanted: &str) -> Result<P, String> {
        let mut node = self.field(parent, "m_firstChild")?;
        let mut seen = HashSet::new();
        while !node.is_null() && seen.len() < 20_000 && seen.insert(node as usize) {
            let name = self.field(node, "m_name")?;
            if self.value(name).as_str() == Some(wanted) {
                return Ok(node);
            }
            node = self.field(node, "m_nextSibling")?;
        }
        Err(format!("Game binding {wanted} is not cached"))
    }

    pub(super) fn path_node(&mut self, mut node: P, path: &str) -> Result<P, String> {
        for component in path.split('.') {
            node = self.child_node(node, component)?;
        }
        Ok(node)
    }

    pub(super) fn passive_properties(
        &mut self,
        system: P,
        wanted: &BTreeSet<Identity>,
    ) -> Result<Properties, String> {
        let mapping = self.field(system, "m_contextMapping")?;
        let version = self.field(mapping, "_version")?;
        let version = self.value(version);
        let count = self.field(mapping, "_count")?;
        let count = self.number(count)?;
        if count > 100_000 {
            return Err("Binding context count exceeds capture limit".into());
        }
        let entries = self.field(mapping, "_entries")?;
        let mut properties = Properties::new();
        for index in 0..count as usize {
            let entry = self.array_item(entries, index)?;
            let next = self.field(entry, "next")?;
            if self.value(next).as_i64().is_some_and(|v| v < -1) {
                continue;
            }
            let key = self.field(entry, "key")?;
            let prop = self.field(key, "prop")?;
            let prop = self.value(prop);
            let Some(prop) = prop.as_str().filter(|prop| PROPERTIES.contains(prop)) else {
                continue;
            };
            let source = self.field(key, "value")?;
            let source = self.payload(source)?;
            let Some(identity) = self.identity(source) else {
                continue;
            };
            if !wanted.contains(&identity) {
                continue;
            }
            let mapping = self.field(entry, "value")?;
            let data_key = self.field(mapping, "key")?;
            let data_key = self.field(data_key, "m_key")?;
            let data_key = self.number(data_key)?;
            let mut value = self.data_value(system, data_key)?;
            if prop == "Name" {
                let Some(raw) = value.as_str() else {
                    continue;
                };
                value = json!(display_text(raw)?);
            }
            if value.is_null() || value.is_object() || value.is_array() {
                continue;
            }
            let fields = properties.entry(identity).or_default();
            if let Some(previous) = fields.get(prop) {
                if previous != &value {
                    return Err(format!("Conflicting cached game field {prop}"));
                }
            } else {
                fields.insert(prop.to_owned(), value);
            }
        }
        let final_version = self.field(mapping, "_version")?;
        if self.value(final_version) != version {
            return Err("Game bindings changed during capture; retry".into());
        }
        Ok(properties)
    }

    pub(super) fn capture(&mut self, observations: &Properties) -> Result<Value, String> {
        let system = self.binding_system()?;
        let root = self.field(system, "m_root")?;
        let current_manager = self.path_node(root, "game.GameCurrentManager")?;
        let manager_object = self.node_payload(system, current_manager)?;
        let current_manager = self
            .identity(manager_object)
            .ok_or("Current manager is unavailable")?;
        let current_team = self.path_node(root, "game.GameCurrentManagerClubTeam")?;
        let team_object = self.node_payload(system, current_team)?;
        let current_team = self
            .identity(team_object)
            .ok_or("Current club team is unavailable")?;
        for path in ["game.GameProcessing", "game.GameSaving"] {
            let node = self.path_node(root, path)?;
            if self.node_value(system, node)? != json!(false) {
                return Err("Wait until the game is paused and saving has finished".into());
            }
        }
        let date_node = self.path_node(root, "game.CurrentGameDate")?;
        let date_object = self.node_payload(system, date_node)?;
        let packed_date = self.field(date_object, "m_packedDate")?;
        let packed_date =
            u32::try_from(self.number(packed_date)?).map_err(|_| "Game date exceeds bounds")?;
        let year_node = self.path_node(root, "game.CurrentGameYear")?;
        let year = self
            .node_value(system, year_node)?
            .as_u64()
            .ok_or("Current game year is unavailable")?;
        if year != (packed_date >> 17) as u64 {
            return Err("Game date and year disagree".into());
        }

        let mut candidate = self.field(root, "m_firstChild")?;
        let mut seen = HashSet::new();
        let mut sources = Vec::new();
        while !candidate.is_null() && seen.len() < 20_000 && seen.insert(candidate as usize) {
            let name = self.field(candidate, "m_name")?;
            if self
                .value(name)
                .as_str()
                .is_some_and(|name| name.starts_with("GameStateCache"))
            {
                if let (Ok(manager), Ok(team), Ok(players)) = (
                    self.path_node(candidate, "Manager"),
                    self.path_node(candidate, "Manager.Club.MainTeam"),
                    self.path_node(candidate, "Manager.Club.MainTeam.Players"),
                ) {
                    let manager = self.node_payload(system, manager)?;
                    let team = self.node_payload(system, team)?;
                    if self.identity(manager).as_ref() == Some(&current_manager)
                        && self.identity(team).as_ref() == Some(&current_team)
                    {
                        sources.push((players, self.node_payload(system, players)?));
                    }
                }
            }
            candidate = self.field(candidate, "m_nextSibling")?;
        }
        if !candidate.is_null() {
            return Err("Current-team capture root search was truncated or cyclic".into());
        }
        if sources.len() != 1 {
            return Err("Exactly one current first-team player source is required".into());
        }
        let (source_node, source) = sources[0];
        let size = self.field(source, "_size")?;
        let size = self.number(size)?;
        if !(1..=500).contains(&size) {
            return Err("First-team roster size is outside capture bounds".into());
        }
        let version = self.field(source, "_version")?;
        let version = self.value(version);
        let mut members = BTreeSet::new();
        for index in 0..size as usize {
            let member = self.list_item(source, index)?;
            let member = self.payload(member)?;
            let identity = self
                .identity(member)
                .ok_or("Invalid first-team player reference")?;
            if identity.0 != "FM.UI.PersonReference" || !members.insert(identity) {
                return Err("Duplicate or unsupported first-team player reference".into());
            }
        }
        let mut wanted = members.clone();
        wanted.insert(current_team.clone());
        let mut cache = self.passive_properties(system, &wanted)?;
        for (identity, observed) in observations {
            if !wanted.contains(identity) {
                return Err("Native observations contain a player outside the current team".into());
            }
            let fields = cache.entry(identity.clone()).or_default();
            for (path, value) in observed {
                if value.is_null() || value.is_object() || value.is_array() {
                    return Err("Native observation is not a primitive game value".into());
                }
                let value = if path == "Name" {
                    let raw = value.as_str().ok_or("Native player name is not text")?;
                    json!(display_text(raw)?)
                } else {
                    value.clone()
                };
                fields.insert(path.clone(), value);
            }
        }
        let club = cache
            .get(&current_team)
            .and_then(|props| props.get("Name"))
            .and_then(Value::as_str)
            .ok_or("The game did not return the current club name")?;
        let mut players = Vec::new();
        let mut identifiers = BTreeSet::new();
        for member in &members {
            let fields = cache
                .get(member)
                .ok_or("The game did not return the complete current-team player data")?;
            let id = fields
                .get("UniqueId")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v > 0)
                .ok_or("A stable player UID is missing from the game cache")?;
            if !identifiers.insert(id) {
                return Err("Duplicate player UID in game roster".into());
            }
            let name = fields
                .get("Name")
                .and_then(Value::as_str)
                .ok_or("The game did not return a current-team player name")?;
            let position_text = fields
                .get("PositionCombinedString")
                .and_then(Value::as_str)
                .ok_or("The game did not return a current-team player position")?;
            let condition = fields
                .get("Condition")
                .and_then(Value::as_u64)
                .filter(|v| *v <= 100);
            let morale = fields
                .get("Morale")
                .and_then(Value::as_u64)
                .filter(|v| (1..=20).contains(v));
            let age = fields
                .get("Age")
                .and_then(Value::as_u64)
                .filter(|v| (14..=60).contains(v));
            let minutes = fields
                .get("Minutes")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok());
            let injured = fields.get("IsInjured").and_then(Value::as_bool);
            let form = fields
                .get("AverageRating")
                .and_then(Value::as_f64)
                .filter(|v| *v > 0.0 && *v <= 10.0);
            let mut normal = attributes(fields, NORMAL_ATTRIBUTES);
            for (name, path) in [
                ("leftFoot", "Footedness.LeftFootedness"),
                ("rightFoot", "Footedness.RightFootedness"),
            ] {
                if let Some(value) = fields
                    .get(path)
                    .and_then(Value::as_u64)
                    .filter(|value| (1..=20).contains(value))
                {
                    normal.insert(name.to_owned(), value as u8);
                }
            }
            let hidden = attributes(fields, HIDDEN_ATTRIBUTES);
            let foot = observed_foot(fields);
            let current_ability = fields
                .get("PlayerCurrentAbility")
                .and_then(Value::as_u64)
                .filter(|value| (1..=200).contains(value));
            let potential_ability = fields
                .get("PlayerPotentialAbility")
                .and_then(Value::as_u64)
                .filter(|value| (1..=200).contains(value));
            players.push(json!({"id":id,"name":name,"age":age,"positions":positions(position_text)?,"foot":foot,"condition":condition,"morale":morale,"form":form,"minutes":minutes,"injured":injured,"attributes":normal,"currentAbility":current_ability,"potentialAbility":potential_ability,"hiddenAttributes":hidden,"contract":observed_contract(fields)}));
        }
        let final_size = self.field(source, "_size")?;
        let final_version = self.field(source, "_version")?;
        let final_date = self.node_payload(system, date_node)?;
        let final_date = self.field(final_date, "m_packedDate")?;
        let final_manager = self.path_node(root, "game.GameCurrentManager")?;
        let final_manager = self.node_payload(system, final_manager)?;
        let final_team = self.path_node(root, "game.GameCurrentManagerClubTeam")?;
        let final_team = self.node_payload(system, final_team)?;
        if self.number(final_size)? != size
            || self.value(final_version) != version
            || self.number(final_date)? != packed_date as u64
            || final_manager != manager_object
            || self.identity(final_manager).as_ref() != Some(&current_manager)
            || final_team != team_object
            || self.identity(final_team).as_ref() != Some(&current_team)
            || self.node_payload(system, source_node)? != source
        {
            return Err("Game roster changed during capture; retry".into());
        }
        for path in ["game.GameProcessing", "game.GameSaving"] {
            let node = self.path_node(root, path)?;
            if self.node_value(system, node)? != json!(false) {
                return Err("Game state changed during capture; retry".into());
            }
        }
        Ok(
            json!({"club":club,"season":year.to_string(),"capturedAt":Utc::now().to_rfc3339(),"careerId":null,"gameDate":game_date(packed_date)?,"players":players,"finances":cache.get(&current_team).and_then(observed_finances)}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contracts_require_real_validity_flags_and_keep_the_game_display_units() {
        let mut fields:HashMap<String,Value>=serde_json::from_value(json!({
            "FullContract.IsValid":true,"FullContract.HasWage":true,"FullContract.HasEndDate":true,
            "FullContract.Wage.DisplayValue":"122M ₺ aylık","FullContract.Wage.SortValue":433646,
            "FullContract.EndDateShortText":"30/6/2029","FullContract.ContractTimeRemainingDecription":"3 yıl, 1 gün"
        })).unwrap();
        let contract = observed_contract(&fields).unwrap();
        assert_eq!(
            contract,
            json!({"wageDisplay":"122M ₺ aylık","endDateDisplay":"30/6/2029","timeRemainingDisplay":"3 yıl, 1 gün"})
        );
        fields.insert("FullContract.IsValid".into(), json!(false));
        assert!(observed_contract(&fields).is_none());
        fields.insert("FullContract.IsValid".into(), json!(true));
        fields.insert("FullContract.HasEndDate".into(), json!(false));
        fields.insert("FullContract.HasWage".into(), json!(false));
        assert!(observed_contract(&fields).is_none());
    }

    #[test]
    fn club_finance_never_admits_raw_money_or_guesses_a_period() {
        let mut fields: HashMap<String, Value> = serde_json::from_value(
            json!({"Club.UniqueId":1871,"Club.TransferBudget":8590319,"Club.WageBudget":2395158}),
        )
        .unwrap();
        assert!(observed_finances(&fields).is_none());
        fields.insert("Club.TransferBudget.Formatted".into(), json!("559M ₺"));
        fields.insert(
            "Club.CurrentWageSpendingWithText".into(),
            json!("675M ₺ aylık ödeniyor"),
        );
        assert_eq!(
            observed_finances(&fields).unwrap(),
            json!({"clubId":1871,"transferBudgetDisplay":"559M ₺","currentWageSpendingDisplay":"675M ₺ aylık ödeniyor"})
        );
        fields.insert("Club.UniqueId".into(), json!(0));
        assert!(observed_finances(&fields).is_none());
        fields.insert("Club.UniqueId".into(), json!(1871));
        fields.insert(
            "Club.TransferBudget.Formatted".into(),
            json!("\u{1}metadata"),
        );
        fields.insert("Club.CurrentWageSpendingWithText".into(), json!(""));
        assert!(observed_finances(&fields).is_none());
    }
    #[test]
    fn decodes_observed_fm_link_without_metadata() {
        assert_eq!(
            display_text("\u{1}metadata\u{2}Uğurcan Çakır\u{1}").unwrap(),
            "Uğurcan Çakır"
        );
        assert!(display_text("\u{1}metadata\u{2}truncated").is_err());
    }
    #[test]
    fn decodes_corroborated_game_date_and_rejects_drift() {
        assert_eq!(game_date(265597965).unwrap(), "2026-06-29");
        assert!(game_date(2026 << 17).is_err());
        assert!(game_date((2026 << 17) | (367 << 8)).is_err());
    }
    #[test]
    fn imports_only_explicit_supported_positions() {
        assert_eq!(positions("D (Sğ), KB (SğSl)").unwrap(), vec!["DR"]);
        assert_eq!(positions("D/KB/OS/OOS (Sğ)").unwrap(), vec!["AMR", "DR"]);
        assert_eq!(
            positions("DOS, OS/OOS (M)").unwrap(),
            vec!["AMC", "DM", "MC"]
        );
        assert_eq!(
            positions("OOS (SğSl), ST (M)").unwrap(),
            vec!["AML", "AMR", "ST"]
        );
        assert!(positions("KB (Sl)").is_err());
    }

    #[test]
    fn admits_only_exact_positive_attribute_ranges() {
        let mut fields = HashMap::from([
            ("AttributePace.AttributeMinValue".into(), json!(18)),
            ("AttributePace.AttributeMaxValue".into(), json!(18)),
            ("Consistency.AttributeMinValue".into(), json!(0)),
            ("Consistency.AttributeMaxValue".into(), json!(0)),
        ]);
        assert_eq!(exact_attribute(&fields, "AttributePace"), Some(18));
        assert_eq!(exact_attribute(&fields, "Consistency"), None);
        fields.insert("AttributePace.AttributeMaxValue".into(), json!(19));
        assert_eq!(exact_attribute(&fields, "AttributePace"), None);
        fields.insert("AttributePace.AttributeMinValue".into(), json!(21));
        fields.insert("AttributePace.AttributeMaxValue".into(), json!(21));
        assert_eq!(exact_attribute(&fields, "AttributePace"), None);
        assert!(NORMAL_ATTRIBUTES.contains(&("offTheBall", "AttributeMovement")));
    }

    #[test]
    fn verified_native_foot_enum_deserializes_in_the_consumer_schema() {
        use fm27_core::model::Foot;
        for (native, expected) in [
            (0, Some(Foot::Left)),
            (1, Some(Foot::Left)),
            (2, Some(Foot::Right)),
            (3, Some(Foot::Right)),
            (4, Some(Foot::Both)),
            (5, None),
            (6, None),
        ] {
            let fields = HashMap::from([("Footedness.PreferredFoot".into(), json!(native))]);
            let decoded: Option<Foot> =
                serde_json::from_value(json!(observed_foot(&fields))).unwrap();
            assert_eq!(decoded, expected);
        }
        assert_eq!(observed_foot(&HashMap::new()), None);
        for invalid in [json!(-1), json!(1.5), json!("1")] {
            assert_eq!(
                observed_foot(&HashMap::from([(
                    "Footedness.PreferredFoot".into(),
                    invalid
                )])),
                None
            );
        }
    }

    #[test]
    fn native_attribute_names_are_accepted_by_the_consumer_schema() {
        for (name, _) in NORMAL_ATTRIBUTES {
            assert!(
                fm27_core::model::ATTRIBUTES.contains(name),
                "unsupported native normal attribute {name}"
            );
        }
        for name in ["leftFoot", "rightFoot"] {
            assert!(fm27_core::model::ATTRIBUTES.contains(&name));
        }
        for (name, _) in HIDDEN_ATTRIBUTES {
            assert!(
                fm27_core::model::HIDDEN_ATTRIBUTES.contains(name),
                "unsupported native hidden attribute {name}"
            );
        }
    }
}
