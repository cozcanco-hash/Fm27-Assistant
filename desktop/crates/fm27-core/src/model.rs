use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PLAYERS: usize = 5_000;
pub const HIDDEN_ATTRIBUTES: &[&str] = &[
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
pub const ATTRIBUTES: &[&str] = &[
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

/// Product labels for the closed observed player-attribute catalogue.
pub fn attribute_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "acceleration" => "Hızlanma",
        "pace" => "Hız",
        "stamina" => "Dayanıklılık",
        "strength" => "Güç",
        "agility" => "Çeviklik",
        "balance" => "Denge",
        "jumpingReach" => "Zıplama",
        "naturalFitness" => "Doğal kondisyon",
        "leftFoot" => "Sol ayak kullanımı",
        "rightFoot" => "Sağ ayak kullanımı",
        "passing" => "Pas",
        "firstTouch" => "İlk kontrol",
        "technique" => "Teknik",
        "dribbling" => "Top sürme",
        "finishing" => "Bitiricilik",
        "crossing" => "Orta",
        "tackling" => "Top kapma",
        "marking" => "Markaj",
        "heading" => "Kafa",
        "corners" => "Korner",
        "freeKickTaking" => "Serbest vuruş",
        "longShots" => "Uzaktan şut",
        "longThrows" => "Uzun taç",
        "penaltyTaking" => "Penaltı",
        "positioning" => "Pozisyon alma",
        "anticipation" => "Önsezi",
        "decisions" => "Karar",
        "vision" => "Vizyon",
        "offTheBall" => "Topsuz alan",
        "teamwork" => "Takım oyunu",
        "workRate" => "Çalışkanlık",
        "composure" => "Soğukkanlılık",
        "concentration" => "Konsantrasyon",
        "aggression" => "Agresiflik",
        "bravery" => "Cesaret",
        "determination" => "Kararlılık",
        "flair" => "Özel yetenek",
        "leadership" => "Liderlik",
        "reflexes" => "Refleks",
        "handling" => "Elle kontrol",
        "aerialReach" => "Hava hakimiyeti",
        "oneOnOnes" => "Bire bir",
        "kicking" => "Ayakla dağıtım",
        "commandOfArea" => "Alan hakimiyeti",
        "communication" => "İletişim",
        "eccentricity" => "Eksantriklik",
        "rushingOut" => "Kale dışına çıkma",
        "tendencyToPunch" => "Yumruklama eğilimi",
        "throwing" => "Elle dağıtım",
        "consistency" => "İstikrar",
        "importantMatches" => "Önemli maçlar",
        "injuryProneness" => "Sakatlık yatkınlığı",
        "versatility" => "Çok yönlülük",
        "professionalism" => "Profesyonellik",
        "ambition" => "Hırs",
        "pressure" => "Baskıyla başa çıkma",
        "temperament" => "Mizaç",
        "loyalty" => "Sadakat",
        "adaptability" => "Uyum sağlama",
        "sportsmanship" => "Sportmenlik",
        "controversy" => "Tartışma eğilimi",
        "dirtiness" => "Sertlik",
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Demo,
    Manual,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    GK,
    DC,
    DL,
    DR,
    DM,
    MC,
    AML,
    AMR,
    AMC,
    ST,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Foot {
    Left,
    Right,
    Both,
}

/// Display observations supplied by the game, without a currency, wage-period
/// or calendar conversion performed by the assistant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlayerContract {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wage_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_date_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_remaining_display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClubFinances {
    pub club_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_budget_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_debt_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining_wage_budget_display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_wage_spending_display: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Player {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub age: Option<u8>,
    pub positions: Vec<Position>,
    #[serde(default)]
    pub foot: Option<Foot>,
    #[serde(default)]
    pub condition: Option<u8>,
    #[serde(default)]
    pub morale: Option<u8>,
    pub form: Option<f64>,
    #[serde(default)]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub injured: Option<bool>,
    pub attributes: BTreeMap<String, u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_ability: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub potential_ability: Option<u16>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden_attributes: BTreeMap<String, u8>,
    /// Only present finite keys are observed. A missing key is unknown, while
    /// false is actual observed non-membership; neither implies training state.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub preferred_moves: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<PlayerContract>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub schema_version: u32,
    pub club: String,
    pub season: String,
    pub captured_at: String,
    pub source: Source,
    pub players: Vec<Player>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub career_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finances: Option<ClubFinances>,
}

/// The file-import boundary never accepts a caller's claim of live origin.
/// Authenticated captures enter through `live::ValidatedCapture` instead.
pub fn parse_snapshot(bytes: &[u8]) -> Result<Snapshot> {
    let snapshot = parse_persisted_snapshot(bytes)?;
    if snapshot.source == Source::Live {
        return Err(Error::Invalid(
            "Dosyadan alınan kadro canlı oyun verisi olarak işaretlenemez.".into(),
        ));
    }
    Ok(snapshot)
}

/// Restore the origin already committed by the application, without treating
/// a persisted capture as a new file import or a current game connection.
pub(crate) fn parse_persisted_snapshot(bytes: &[u8]) -> Result<Snapshot> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(Error::Invalid(
            "Kadro dosyası en fazla 4 MB olabilir.".into(),
        ));
    }
    let snapshot: Snapshot = serde_json::from_slice(bytes)?;
    snapshot.validate()?;
    Ok(snapshot)
}

fn valid_label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control)
}

fn valid_display_fields(fields: &[Option<&str>]) -> bool {
    fields.iter().any(Option::is_some)
        && fields.iter().flatten().all(|value| valid_label(value, 200))
}

impl PlayerContract {
    fn validate(&self) -> Result<()> {
        if !valid_display_fields(&[
            self.wage_display.as_deref(),
            self.end_date_display.as_deref(),
            self.time_remaining_display.as_deref(),
        ]) {
            return Err(Error::Invalid(
                "Sözleşme bilgileri boş olmayan, en fazla 200 karakterlik metinler içermeli."
                    .into(),
            ));
        }
        Ok(())
    }
}

impl ClubFinances {
    fn validate(&self) -> Result<()> {
        if self.club_id == 0
            || !valid_display_fields(&[
                self.balance_display.as_deref(),
                self.transfer_budget_display.as_deref(),
                self.total_debt_display.as_deref(),
                self.remaining_wage_budget_display.as_deref(),
                self.current_wage_spending_display.as_deref(),
            ])
        {
            return Err(Error::Invalid(
                "Finans bilgileri geçerli bir kulüp kimliği ve en az bir tutar metni içermeli. Metinler en fazla 200 karakter olabilir.".into(),
            ));
        }
        Ok(())
    }
}

impl Snapshot {
    pub fn validate(&self) -> Result<()> {
        let invalid = |message: &str| Error::Invalid(message.into());
        if self.schema_version != 1 {
            return Err(invalid("Desteklenmeyen kadro şeması. Beklenen sürüm: 1."));
        }
        if !valid_label(&self.club, 100) || !valid_label(&self.season, 30) {
            return Err(invalid("Kulüp ve sezon alanlarını kontrol edin."));
        }
        if self.source == Source::Live && self.game_date.is_none() {
            return Err(invalid(
                "Oyundan alınan kadro için gerçek oyun tarihi gerekli.",
            ));
        }
        if self
            .career_id
            .as_ref()
            .is_some_and(|id| !valid_label(id, 100))
        {
            return Err(invalid("Kariyer kimliği 1–100 karakter olmalı."));
        }
        if self.game_date.as_ref().is_some_and(|date| {
            date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err()
        }) {
            return Err(invalid("Oyun tarihi YYYY-AA-GG biçiminde olmalı."));
        }
        if self.captured_at.len() > 64
            || chrono::DateTime::parse_from_rfc3339(&self.captured_at).is_err()
        {
            return Err(invalid(
                "Veri tarihi saat dilimi içeren ISO 8601 biçiminde olmalı.",
            ));
        }
        if self.players.is_empty() || self.players.len() > MAX_PLAYERS {
            return Err(invalid("Kadro 1 ile 5.000 arasında oyuncu içermeli."));
        }
        if let Some(finances) = &self.finances {
            finances.validate()?;
        }
        let mut ids = HashSet::new();
        for player in &self.players {
            if player.preferred_moves.len() > crate::preferred_moves::FIELDS.len()
                || player.preferred_moves.keys().any(|key| {
                    !crate::preferred_moves::FIELDS
                        .iter()
                        .any(|entry| entry.field.name() == key)
                })
            {
                return Err(invalid("Oyuncu özellikleri yalnız tanımlı61 Boolean anahtarı içermeli; bilinmeyen üyelikler boş bırakılmalı."));
            }
            if let Some(contract) = &player.contract {
                contract.validate()?;
            }
            if player
                .current_ability
                .is_some_and(|v| !(1..=200).contains(&v))
                || player
                    .potential_ability
                    .is_some_and(|v| !(1..=200).contains(&v))
            {
                return Err(invalid("Mevcut ve potansiyel yetenek 1–200 aralığında olmalı. Bilinmeyen değerleri boş bırak."));
            }
            for (key, value) in &player.hidden_attributes {
                if !HIDDEN_ATTRIBUTES.contains(&key.as_str()) || !(1..=20).contains(value) {
                    return Err(invalid(
                        "Gizli özellikler tanımlı anahtarlarla ve 1–20 aralığında olmalı.",
                    ));
                }
            }
            if player.id == 0 || !ids.insert(player.id) {
                return Err(invalid("Oyuncu kimlikleri pozitif ve benzersiz olmalı."));
            }
            if !valid_label(&player.name, 100)
                || player.age.is_some_and(|age| !(14..=60).contains(&age))
                || player.positions.is_empty()
                || player.positions.len() > 10
                || player.condition.is_some_and(|condition| condition > 100)
                || player
                    .morale
                    .is_some_and(|morale| !(1..=20).contains(&morale))
                || player.minutes.is_some_and(|minutes| minutes > 100_000)
                || player
                    .form
                    .is_some_and(|v| !v.is_finite() || !(0.0..=10.0).contains(&v))
            {
                return Err(invalid(
                    "Oyuncu adı, yaş, mevki, kondisyon, moral veya form alanı geçersiz.",
                ));
            }
            for (key, value) in &player.attributes {
                if !ATTRIBUTES.contains(&key.as_str()) || !(1..=20).contains(value) {
                    return Err(invalid("Özellikler tanımlı anahtarlarla ve 1–20 aralığında girilmeli. Bilinmeyen özellikler boş bırakılmalı."));
                }
            }
        }
        Ok(())
    }

    /// Imported files never gain "live" provenance. A sample cannot silently
    /// become game data, and explicit demo provenance remains visible.
    pub fn imported(mut self) -> Self {
        if self.source != Source::Demo {
            self.source = Source::Manual;
        }
        self
    }
}

pub fn demo_snapshot() -> Snapshot {
    parse_snapshot(include_bytes!("../../../fixtures/demo-squad.json"))
        .expect("bundled fictional demo must validate")
}
