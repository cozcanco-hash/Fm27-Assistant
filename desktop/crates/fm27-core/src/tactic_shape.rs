//! Pointer-free formation and phase-role intent for on-disk tactic files.
//! Slot identity links the same player's two phases; it is not a roster index.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhaseRole {
    pub position: String,
    pub role: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Slot {
    pub slot: u8,
    pub in_possession: PhaseRole,
    pub out_of_possession: PhaseRole,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Lineup {
    pub slots: Vec<Slot>,
}
impl Lineup {
    pub(crate) fn structure(&self) -> Result<()> {
        if self.slots.len() != 11 {
            return Err(invalid(
                "Serbest diziliş her iki evrede aynı on bir oyuncu yuvasını içermeli.",
            ));
        }
        let mut slots = BTreeSet::new();
        for slot in &self.slots {
            if slot.slot > 10 || !slots.insert(slot.slot) {
                return Err(invalid(
                    "Dizilişte 0–10 arasında on bir farklı oyuncu yuvası olmalı.",
                ));
            }
            for role in [&slot.in_possession, &slot.out_of_possession] {
                if !crate::tactics::label(&role.position, 32)
                    || !crate::tactics::label(&role.role, 80)
                    || (slot.slot == 0) != (role.position == "GK")
                {
                    return Err(invalid("Kaleci her iki evrede 0 numaralı yuvada olmalı; konum ve rol katalogdan seçilmeli."));
                }
            }
        }
        Ok(())
    }
    pub(crate) fn ordered(&self) -> Result<Vec<&Slot>> {
        self.structure()?;
        let mut slots: Vec<_> = self.slots.iter().collect();
        slots.sort_by_key(|slot| slot.slot);
        Ok(slots)
    }
}

const IP: &str = "inPossession";
const OOP: &str = "outOfPossession";
const NATIVE_SHA: &str = "180ec7c132b60f7e4129aee1a3f6e4aaf86f72b3b7ff3fb3a685bdb26e2dff6c";
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Catalogue {
    schema_version: u8,
    native_image_sha256: String,
    source_catalogue_sha256: String,
    positions: Vec<Position>,
    roles: BTreeMap<String, Vec<RoleChoice>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Position {
    key: String,
    header: u32,
    rules: BTreeMap<String, Vec<Rule>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rule {
    role_mask: String,
    defenders: Vec<[u8; 2]>,
    defensive_midfielders: Vec<[u8; 2]>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RoleChoice {
    key: String,
    bit: String,
    selected: String,
    duty: String,
}
fn ranges(ranges: &[[u8; 2]], count: u8) -> bool {
    ranges.iter().any(|[lo, hi]| *lo <= count && count <= *hi)
}
impl Rule {
    fn applies(&self, dc: u8, dm: u8) -> bool {
        ranges(&self.defenders, dc) && ranges(&self.defensive_midfielders, dm)
    }
    fn mask(&self) -> Result<u64> {
        self.role_mask
            .parse()
            .map_err(|_| invalid("Dosya rol kataloğu okunamadı."))
    }
}
impl RoleChoice {
    fn bit(&self) -> Result<u64> {
        self.bit
            .parse()
            .map_err(|_| invalid("Dosya rol kodu okunamadı."))
    }
    fn selected(&self) -> Result<u64> {
        self.selected
            .parse()
            .map_err(|_| invalid("Dosya rol seçimi okunamadı."))
    }
}
impl Catalogue {
    fn position(&self, key: &str) -> Result<&Position> {
        self.positions
            .iter()
            .find(|p| p.key == key)
            .ok_or_else(|| invalid("Dizilişte katalogda olmayan bir konum var."))
    }
    fn validate(&self) -> Result<()> {
        if self.schema_version != 1
            || self.native_image_sha256 != NATIVE_SHA
            || !crate::tactics::hex(&self.source_catalogue_sha256, 64)
            || self.positions.len() != 26
            || self.roles.len() != 2
            || self.roles.get(IP).is_none_or(|v| v.len() != 40)
            || self.roles.get(OOP).is_none_or(|v| v.len() != 39)
        {
            return Err(invalid("Dosya rol kataloğunun sürümü doğrulanamadı."));
        }
        let mut keys = BTreeSet::new();
        let mut headers = BTreeSet::new();
        for position in &self.positions {
            if !keys.insert(&position.key)
                || !headers.insert(position.header)
                || position.header == 0
                || position.rules.len() != 2
            {
                return Err(invalid(
                    "Dosya konum kataloğunda yinelenen veya eksik kayıt var.",
                ));
            }
            for phase in [IP, OOP] {
                let roles = self
                    .roles
                    .get(phase)
                    .ok_or_else(|| invalid("Dosya rol evresi eksik."))?;
                let mut role_keys = BTreeSet::new();
                let mut bits = BTreeSet::new();
                let mut union = 0;
                for role in roles {
                    let bit = role.bit()?;
                    let selected = role.selected()?;
                    let duty = match role.duty.as_str() {
                        "defend" => 0x200000,
                        "support" => 0x400000,
                        "attack" => 0x800000,
                        _ => return Err(invalid("Dosya rol görevi desteklenmiyor.")),
                    };
                    if !bit.is_power_of_two()
                        || !role_keys.insert(&role.key)
                        || !bits.insert(bit)
                        || selected != (bit | duty)
                    {
                        return Err(invalid("Dosya rol kataloğu tutarsız."));
                    }
                    union |= bit;
                }
                let rules = position
                    .rules
                    .get(phase)
                    .filter(|v| !v.is_empty() && v.len() <= 4)
                    .ok_or_else(|| invalid("Dosya rol koşulları eksik."))?;
                for rule in rules {
                    if rule.mask()? & !union != 0
                        || [&rule.defenders, &rule.defensive_midfielders]
                            .iter()
                            .any(|ranges| {
                                ranges.is_empty()
                                    || ranges.len() > 3
                                    || ranges.iter().any(|[a, b]| a > b || *b > 11)
                            })
                    {
                        return Err(invalid("Dosya rol koşulları geçersiz."));
                    }
                }
                for dc in 0..=11 {
                    for dm in 0..=11 {
                        if rules.iter().filter(|r| r.applies(dc, dm)).count() != 1 {
                            return Err(invalid("Dosya rol koşulları eksik veya belirsiz."));
                        }
                    }
                }
            }
        }
        if self.position("GK")?.header != 1
            || self.position("FR")?.header == self.position("FCR")?.header
            || self.position("FL")?.header == self.position("FCL")?.header
        {
            return Err(invalid("Dosya konum anahtarları birbirine karışıyor."));
        }
        Ok(())
    }
}
fn catalogue() -> Result<&'static Catalogue> {
    static CATALOGUE: OnceLock<std::result::Result<Catalogue, String>> = OnceLock::new();
    CATALOGUE
        .get_or_init(|| {
            let value: Catalogue =
                serde_json::from_str(include_str!("../resources/tactic-file-roles.json"))
                    .map_err(|_| "Dosya rol kataloğu okunamadı.".to_string())?;
            value.validate().map_err(|error| error.to_string())?;
            Ok(value)
        })
        .as_ref()
        .map_err(|error| invalid(error))
}
pub(crate) struct ResolvedRole {
    pub position: u32,
    pub selected: u64,
}
pub(crate) struct ResolvedSlot {
    pub slot: u8,
    pub ip: ResolvedRole,
    pub oop: ResolvedRole,
}
pub(crate) struct ResolvedLineup {
    pub slots: Vec<ResolvedSlot>,
    pub in_possession_formation: String,
    pub out_of_possession_formation: String,
}
pub(crate) fn formation(headers: &[u32]) -> String {
    let mut bands = [0u8; 7];
    for header in headers {
        let band = match header & 0x1ffff {
            1 => continue,
            2 => 0,
            4 | 8 | 16 => 1,
            32 | 64 => 2,
            128 => 3,
            256 | 512 | 1024 => 4,
            2048 | 4096 | 8192 => 5,
            _ => 6,
        };
        bands[band] += 1;
    }
    bands
        .into_iter()
        .filter(|n| *n > 0)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("–")
}
impl Lineup {
    pub(crate) fn resolve(&self) -> Result<ResolvedLineup> {
        let ordered = self.ordered()?;
        let catalogue = catalogue()?;
        let mut phase_headers = BTreeMap::new();
        for phase in [IP, OOP] {
            let headers = ordered
                .iter()
                .map(|slot| {
                    catalogue
                        .position(if phase == IP {
                            &slot.in_possession.position
                        } else {
                            &slot.out_of_possession.position
                        })
                        .map(|p| p.header)
                })
                .collect::<Result<Vec<_>>>()?;
            if headers.iter().copied().collect::<BTreeSet<_>>().len() != 11 {
                return Err(invalid("Her evrede on bir farklı saha konumu seçilmeli."));
            }
            phase_headers.insert(phase, headers);
        }
        let mut result = Vec::new();
        for slot in ordered {
            let resolve = |phase: &str, value: &PhaseRole| -> Result<ResolvedRole> {
                let headers = &phase_headers[phase];
                let dc = headers.iter().filter(|h| **h & 0x10 != 0).count() as u8;
                let dm = headers.iter().filter(|h| **h & 0x80 != 0).count() as u8;
                let position = catalogue.position(&value.position)?;
                let rule = position.rules[phase]
                    .iter()
                    .find(|r| r.applies(dc, dm))
                    .ok_or_else(|| invalid("Bu dizilişin rol koşulları bulunamadı."))?;
                let role = catalogue.roles[phase]
                    .iter()
                    .find(|r| r.key == value.role)
                    .ok_or_else(|| {
                        invalid("Seçilen rol bu evrenin desteklenen rol kataloğunda yok.")
                    })?;
                if rule.mask()? & role.bit()? == 0 {
                    return Err(invalid(&format!(
                        "{} rolü {} konumunda bu diziliş ve evre için kullanılamıyor.",
                        value.role, value.position
                    )));
                }
                Ok(ResolvedRole {
                    position: position.header,
                    selected: role.selected()?,
                })
            };
            result.push(ResolvedSlot {
                slot: slot.slot,
                ip: resolve(IP, &slot.in_possession)?,
                oop: resolve(OOP, &slot.out_of_possession)?,
            });
        }
        Ok(ResolvedLineup {
            slots: result,
            in_possession_formation: formation(&phase_headers[IP]),
            out_of_possession_formation: formation(&phase_headers[OOP]),
        })
    }
}
pub(crate) fn prompt_catalogue() -> Result<serde_json::Value> {
    let catalogue = catalogue()?;
    let positions=catalogue.positions.iter().map(|position| {
        let mut phases=BTreeMap::new();
        for phase in [IP,OOP] {
            let rules=position.rules[phase].iter().map(|rule| -> Result<serde_json::Value> {
                let mask=rule.mask()?;
                let roles=catalogue.roles[phase].iter().filter_map(|role|role.bit().ok().filter(|bit|mask & bit !=0).map(|_|role.key.clone())).collect::<Vec<_>>();
                Ok(serde_json::json!({"centreBackCount":rule.defenders,"defensiveMidfielderCount":rule.defensive_midfielders,"roles":roles}))
            }).collect::<Result<Vec<_>>>()?;
            phases.insert(phase,rules);
        }
        Ok(serde_json::json!({"position":position.key,"phases":phases}))
    }).collect::<Result<Vec<_>>>()?;
    Ok(
        serde_json::json!({"positions":positions,"inPossessionRoleCount":40,"outOfPossessionRoleCount":39,"slotCount":11,"goalkeeperSlot":0,"phasePositionsMustBeUnique":true,"duties":"Derived from the genuine role/phase defaults; not selected by the AI.","naming":"FR/FL are wide forward cells; FCR/FC/FCL are distinct centre-forward cells. AMCR/AMC/AMCL and MCR/MC/MCL and DMR/DM/DML are distinct cells too."}),
    )
}

#[cfg(test)]
pub(crate) fn test_lineup() -> Lineup {
    serde_json::from_str(include_str!("../tests/fixtures/free-tactic-lineup.json")).unwrap()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_two_phase_plan_is_not_limited_to_the_file_templates_shape() {
        let result = test_lineup().resolve().unwrap();
        assert_eq!(result.slots.len(), 11);
        assert_eq!(result.in_possession_formation, "4–1–2–2–1");
        assert_eq!(result.out_of_possession_formation, "4–1–4–1");
        assert_eq!(result.slots[0].ip.selected, 0x200001);
        assert_eq!(result.slots[0].oop.selected, 0x400001);
    }
    #[test]
    fn complete_catalogue_retains_distinct_forward_cells_and_excludes_the_source_conflict() {
        let data = catalogue().unwrap();
        assert_eq!(data.positions.len(), 26);
        assert_eq!(data.roles[IP].len(), 40);
        assert_eq!(data.roles[OOP].len(), 39);
        assert_eq!(data.position("FR").unwrap().header, 0x8000);
        assert_eq!(data.position("FCR").unwrap().header, 0x204000);
        assert!(!data.roles[IP]
            .iter()
            .any(|r| r.key == "No-Nonsense Full-Back"));
    }
    #[test]
    fn phase_rules_do_not_borrow_defender_or_midfielder_counts_from_the_other_phase() {
        let mut lineup = test_lineup();
        lineup.slots[2].in_possession.role = "Wide Centre-Back".into();
        assert!(lineup.resolve().is_err());
        lineup.slots[6].in_possession = PhaseRole {
            position: "DC".into(),
            role: "Central Defender".into(),
        };
        assert!(lineup.resolve().is_ok());
        lineup.slots[2].out_of_possession.role = "Wide Centre-Back".into();
        assert!(lineup.resolve().is_err()); // Only IP has three centre backs.
        let mut lineup = test_lineup();
        lineup.slots[5].out_of_possession.role = "Pressing Defensive Midfielder".into();
        assert!(lineup.resolve().is_err());
        lineup.slots[6].out_of_possession = PhaseRole {
            position: "DMR".into(),
            role: "Defensive Midfielder".into(),
        };
        assert!(lineup.resolve().is_ok());
    }
    #[test]
    fn missing_duplicate_and_foreign_phase_roles_never_become_file_intent() {
        let mut lineup = test_lineup();
        lineup.slots.pop();
        assert!(lineup.resolve().is_err());
        let mut lineup = test_lineup();
        lineup.slots[1].slot = 0;
        assert!(lineup.resolve().is_err());
        let mut lineup = test_lineup();
        lineup.slots[1].in_possession.position = "GK".into();
        assert!(lineup.resolve().is_err());
        let mut lineup = test_lineup();
        lineup.slots[3].in_possession.position = "DCR".into();
        assert!(lineup.resolve().is_err());
        let mut lineup = test_lineup();
        lineup.slots[0].in_possession.role = "Sweeper Keeper".into();
        assert!(lineup.resolve().is_err());
        let mut value = serde_json::to_value(test_lineup()).unwrap();
        value["slots"][0]["inPossession"]["duty"] = "attack".into();
        assert!(serde_json::from_value::<Lineup>(value).is_err());
    }
    #[test]
    fn input_order_cannot_change_logical_player_phase_pairing() {
        let mut lineup = test_lineup();
        lineup.slots.reverse();
        let result = lineup.resolve().unwrap();
        assert_eq!(
            result.slots.iter().map(|s| s.slot).collect::<Vec<_>>(),
            (0..11).collect::<Vec<u8>>()
        );
    }
}
