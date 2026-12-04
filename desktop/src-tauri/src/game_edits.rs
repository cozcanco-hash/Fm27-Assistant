//! Authenticated fixed game edit/undo adapters. Diagnostics remain read-only;
//! frontend JSON cannot select an address, game method or manufacture an ack.
use super::*;
use fm27_core::calendar_date::CalendarDate;
use fm27_core::{edits::*, Error, Source};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HistoryInspection {
    phase: String,
    edit_id: u64,
    field: EditField,
    player_id: u32,
    player_name: String,
    person_index: u32,
    condition: u8,
    value: bool,
    can_edit: bool,
    guard: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TraitInspection {
    phase: String,
    edit_id: u64,
    field: EditField,
    player_id: u32,
    player_name: String,
    person_index: u32,
    condition: u8,
    value: bool,
    native_value: bool,
    can_edit: bool,
    guard: String,
}

#[derive(Clone, Copy)]
struct AbilityBounds {
    min: i16,
    max: i16,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NumericInspection {
    phase: String,
    edit_id: u64,
    field: EditField,
    player_id: u32,
    player_name: String,
    person_index: u32,
    condition: u8,
    value: i32,
    native_value: i32,
    // The native Cwwb getter treats this exact raw number as a sentinel and
    // may normalize/rewrite it. Only that fixed wage field supplies this.
    #[serde(default, deserialize_with = "optional_i32")]
    forbidden_native_value: Option<i32>,
    #[serde(default)]
    club_id: Option<u32>,
    can_edit: bool,
    guard: String,
    // Rust-only bounds from a second authenticated native inspection. Wire
    // metadata and a stale roster snapshot cannot supply this authority.
    #[serde(skip)]
    ability_bounds: Option<AbilityBounds>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DateInspection {
    phase: String,
    edit_id: u64,
    field: EditField,
    player_id: u32,
    player_name: String,
    person_index: u32,
    condition: u8,
    value: CalendarDate,
    native_value: u32,
    minimum_calendar_date: CalendarDate,
    can_edit: bool,
    guard: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Inspection {
    History(HistoryInspection),
    Trait(TraitInspection),
    Numeric(NumericInspection),
    Date(DateInspection),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HistoryAcknowledgement {
    phase: String,
    field: EditField,
    player_id: u32,
    operation_id: OperationId,
    guard: String,
    before: bool,
    after: bool,
    native_readback_verified: bool,
    ordinary_game_update: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TraitAcknowledgement {
    phase: String,
    field: EditField,
    player_id: u32,
    operation_id: OperationId,
    guard: String,
    before: bool,
    after: bool,
    native_before: bool,
    native_after: bool,
    native_readback_verified: bool,
    ordinary_game_update: bool,
    native_owner_thread_update: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NumericAcknowledgement {
    phase: String,
    field: EditField,
    player_id: u32,
    operation_id: OperationId,
    guard: String,
    before: i32,
    after: i32,
    native_before: i32,
    native_after: i32,
    #[serde(default)]
    club_id: Option<u32>,
    native_readback_verified: bool,
    ordinary_game_update: bool,
    native_owner_thread_update: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DateAcknowledgement {
    phase: String,
    field: EditField,
    player_id: u32,
    operation_id: OperationId,
    guard: String,
    before: CalendarDate,
    after: CalendarDate,
    native_before: u32,
    native_after: u32,
    native_readback_verified: bool,
    ordinary_game_update: bool,
    native_owner_thread_update: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Acknowledgement {
    History(HistoryAcknowledgement),
    Trait(TraitAcknowledgement),
    Numeric(NumericAcknowledgement),
    Date(DateAcknowledgement),
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn optional_i32<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<i32>, D::Error> {
    // Omission is None; a supplied value must be an integer, never null,
    // a string, a fractional value, or a silently narrowed wider integer.
    i32::deserialize(deserializer).map(Some)
}

fn native_number(field: EditField, raw: i32) -> Result<NativeValue> {
    let narrow =
        || i16::try_from(raw).map_err(|_| "Yerel sayısal değer aralığı geçersiz.".to_owned());
    let value = match field {
        field if field.is_attribute() => NativeValue::AttributeRaw(narrow()?),
        field if field.is_position() => NativeValue::PositionProficiencyRaw(narrow()?),
        field if field.is_reputation() => NativeValue::ReputationRaw(narrow()?),
        field if field.is_facility() => NativeValue::FacilityLevelRaw(narrow()?),
        EditField::Fatigue => NativeValue::FatigueRaw(narrow()?),
        EditField::HeightCm => NativeValue::CentimetresRaw(narrow()?),
        EditField::ConditionPercent => NativeValue::ConditionRaw(narrow()?),
        EditField::MatchSharpnessPercent => NativeValue::SharpnessRaw(narrow()?),
        EditField::Morale => NativeValue::MoraleRaw(narrow()?),
        EditField::CurrentAbility | EditField::PotentialAbility => {
            NativeValue::AbilityRaw(narrow()?)
        }
        EditField::ClubBalance | EditField::ClubTransferBudget => NativeValue::MoneyGbpRaw(raw),
        EditField::ClubWeeklyWageBudget | EditField::PlayerWeeklyWage => {
            NativeValue::WeeklyWageGbpRaw(raw)
        }
        EditField::KeepHistoryAfterRetirement => {
            return Err("Boolean alan sayısal yoldan düzenlenemez.".into())
        }
        _ => return Err("Bu oyuncu alanının kesin birimi desteklenmiyor.".into()),
    };
    field.display(value).map_err(|e| e.to_string())?;
    Ok(value)
}

fn number(value: NativeValue) -> Result<i32> {
    match value {
        NativeValue::ConditionRaw(v)
        | NativeValue::SharpnessRaw(v)
        | NativeValue::MoraleRaw(v)
        | NativeValue::AbilityRaw(v)
        | NativeValue::AttributeRaw(v) => Ok(i32::from(v)),
        NativeValue::PositionProficiencyRaw(v)
        | NativeValue::ReputationRaw(v)
        | NativeValue::FatigueRaw(v)
        | NativeValue::CentimetresRaw(v) => Ok(i32::from(v)),
        NativeValue::FacilityLevelRaw(v) => Ok(i32::from(v)),
        NativeValue::MoneyGbpRaw(v) | NativeValue::WeeklyWageGbpRaw(v) => Ok(v),
        NativeValue::CalendarDateRaw(v) => {
            i32::try_from(v).map_err(|_| "Tarih ham değeri aralık dışında.".into())
        }
        NativeValue::Boolean(_) => Err("Boolean değer sayısal işlemde kullanılamaz.".into()),
    }
}

fn primitive(value: EditValue) -> Value {
    match value {
        EditValue::Boolean(v) => json!(v),
        EditValue::ConditionPercent(v)
        | EditValue::SharpnessPercent(v)
        | EditValue::MoraleLevel(v)
        | EditValue::Attribute(v) => json!(v),
        EditValue::PositionProficiency(v) => json!(v),
        EditValue::Ability(v) | EditValue::Reputation(v) | EditValue::Centimetres(v) => json!(v),
        EditValue::Fatigue(v) | EditValue::FacilityLevel(v) => json!(v),
        EditValue::MoneyGbp(v) | EditValue::WeeklyWageGbp(v) => json!(v),
        EditValue::CalendarDate(v) => json!(v),
    }
}

fn requested_native(
    field: EditField,
    value: EditValue,
    before: NativeValue,
) -> Result<NativeValue> {
    field.validate_requested(value).map_err(|e| e.to_string())?;
    Ok(match value {
        EditValue::Boolean(v) => NativeValue::Boolean(v),
        EditValue::ConditionPercent(v) => NativeValue::ConditionRaw(i16::from(v) * 100),
        EditValue::SharpnessPercent(v) => NativeValue::SharpnessRaw(i16::from(v) * 100),
        EditValue::MoraleLevel(v) => NativeValue::MoraleRaw(i16::from(v)),
        EditValue::Attribute(v) => NativeValue::AttributeRaw(i16::from(v)),
        EditValue::PositionProficiency(v) => NativeValue::PositionProficiencyRaw(i16::from(v)),
        EditValue::Reputation(v) => {
            NativeValue::ReputationRaw(i16::try_from(v).map_err(|_| "İtibar aralığı geçersiz.")?)
        }
        EditValue::Fatigue(v) => NativeValue::FatigueRaw(v),
        EditValue::FacilityLevel(v) => NativeValue::FacilityLevelRaw(v),
        EditValue::Centimetres(v) => {
            NativeValue::CentimetresRaw(i16::try_from(v).map_err(|_| "Boy aralığı geçersiz.")?)
        }
        EditValue::Ability(v) => {
            NativeValue::AbilityRaw(i16::try_from(v).map_err(|_| "Yetenek aralığı geçersiz.")?)
        }
        EditValue::MoneyGbp(v) => NativeValue::MoneyGbpRaw(v),
        EditValue::WeeklyWageGbp(v) => NativeValue::WeeklyWageGbpRaw(v),
        EditValue::CalendarDate(v) => {
            let NativeValue::CalendarDateRaw(old) = before else {
                return Err("Tarihin kesin oyun birimi okunamadı.".into());
            };
            NativeValue::CalendarDateRaw(
                v.with_native_time(old).map_err(|error| error.to_string())?,
            )
        }
    })
}

fn ability_companion(field: EditField) -> Option<EditField> {
    match field {
        EditField::CurrentAbility => Some(EditField::PotentialAbility),
        EditField::PotentialAbility => Some(EditField::CurrentAbility),
        _ => None,
    }
}

impl Inspection {
    fn validate(&self, uid: u32, field: EditField, club_id: Option<u32>) -> Result<()> {
        let (phase, edit_id, actual_field, actual_uid, name, index, condition, guard, actual_club) =
            match self {
                Self::History(v) => {
                    if field != EditField::KeepHistoryAfterRetirement {
                        return Err("Düzenleme yolu bu alanla eşleşmiyor.".into());
                    }
                    (
                        &v.phase,
                        v.edit_id,
                        v.field,
                        v.player_id,
                        &v.player_name,
                        v.person_index,
                        v.condition,
                        &v.guard,
                        None,
                    )
                }
                Self::Trait(v) => {
                    if !field.is_preferred_move() {
                        return Err("Oyuncu özelliğinin Boolean yolu bu alanla eşleşmiyor.".into());
                    }
                    (
                        &v.phase,
                        v.edit_id,
                        v.field,
                        v.player_id,
                        &v.player_name,
                        v.person_index,
                        v.condition,
                        &v.guard,
                        None,
                    )
                }
                Self::Numeric(v) => {
                    if matches!(
                        field,
                        EditField::KeepHistoryAfterRetirement | EditField::ContractEndDate
                    ) || field.is_preferred_move()
                    {
                        return Err("Düzenleme yolu bu alanla eşleşmiyor.".into());
                    }
                    let valid_forbidden = if field.is_position() || field.is_reputation() {
                        v.forbidden_native_value == Some(0)
                    } else {
                        (field == EditField::ClubWeeklyWageBudget)
                            == v.forbidden_native_value.is_some()
                    };
                    if !valid_forbidden {
                        return Err("Alanın özel yerel değer kuralı doğrulanamadı.".into());
                    }
                    (
                        &v.phase,
                        v.edit_id,
                        v.field,
                        v.player_id,
                        &v.player_name,
                        v.person_index,
                        v.condition,
                        &v.guard,
                        v.club_id,
                    )
                }
                Self::Date(v) => {
                    if field != EditField::ContractEndDate {
                        return Err("Tarih düzenleme yolu bu alanla eşleşmiyor.".into());
                    }
                    (
                        &v.phase,
                        v.edit_id,
                        v.field,
                        v.player_id,
                        &v.player_name,
                        v.person_index,
                        v.condition,
                        &v.guard,
                        None,
                    )
                }
            };
        if phase != "ready"
            || actual_field != field
            || actual_uid != uid
            || uid == 0
            || uid > i32::MAX as u32
            || edit_id == 0
            || index >= 1_000_000
            || !(1..=100).contains(&condition)
            || !hex(guard, 64)
            || name.trim().is_empty()
            || name.len() > 512
            || name.chars().any(char::is_control)
            || field.is_club() != club_id.is_some()
            || actual_club != club_id
            || club_id.is_some_and(|id| id == 0 || id > i32::MAX as u32)
        {
            return Err("Oyuncu, kulüp veya düzenleme kimliği doğrulanamadı.".into());
        }
        if field
            .display(self.native_value()?)
            .map_err(|e| e.to_string())?
            != self.display_value()?
        {
            return Err("Görünen değer ile kesin oyun değeri eşleşmiyor.".into());
        }
        Ok(())
    }

    fn native_value(&self) -> Result<NativeValue> {
        match self {
            Self::History(v) => Ok(NativeValue::Boolean(v.value)),
            Self::Trait(v) => Ok(NativeValue::Boolean(v.native_value)),
            Self::Numeric(v) => native_number(v.field, v.native_value),
            Self::Date(v) => Ok(NativeValue::CalendarDateRaw(v.native_value)),
        }
    }

    fn display_value(&self) -> Result<EditValue> {
        match self {
            Self::History(v) => Ok(EditValue::Boolean(v.value)),
            Self::Trait(v) => Ok(EditValue::Boolean(v.value)),
            Self::Numeric(v) => v
                .field
                .parse_display(&json!(v.value))
                .map_err(|e| e.to_string()),
            Self::Date(v) => Ok(EditValue::CalendarDate(v.value)),
        }
    }

    fn bind_ability_companion(&mut self, companion: &Inspection) -> Result<()> {
        let (uid, field) = match self {
            Self::Numeric(value) => {
                value.ability_bounds = None;
                (value.player_id, value.field)
            }
            Self::History(_) | Self::Trait(_) | Self::Date(_) => {
                return Err("Yetenek sınırı bu alanla eşleşmiyor.".into())
            }
        };
        let other_field = ability_companion(field).ok_or("Yetenek sınırı bu alanla eşleşmiyor.")?;
        self.validate(uid, field, None)?;
        companion.validate(uid, other_field, None)?;
        let (Self::Numeric(value), Self::Numeric(other)) = (self, companion) else {
            return Err("Yetenek sınırının kesin sayısal birimi doğrulanamadı.".into());
        };
        if value.player_id != other.player_id
            || value.player_name != other.player_name
            || value.person_index != other.person_index
            || value.guard != other.guard
        {
            return Err(
                "CA/PA okunurken oyuncu veya oyun bağlantısı değişti. Düzenlemeyi yeniden hazırla."
                    .into(),
            );
        }
        let other_raw = i16::try_from(other.native_value)
            .map_err(|_| "Yetenek sınırının kesin birimi doğrulanamadı.")?;
        let bounds = if field == EditField::CurrentAbility {
            AbilityBounds {
                min: 1,
                max: other_raw,
            }
        } else {
            AbilityBounds {
                min: other_raw,
                max: 200,
            }
        };
        if value.native_value < i32::from(bounds.min) || value.native_value > i32::from(bounds.max)
        {
            return Err("CA/PA değerleri okunurken değişti. Düzenlemeyi yeniden hazırla.".into());
        }
        value.ability_bounds = Some(bounds);
        value.can_edit &= other.can_edit;
        Ok(())
    }

    fn check_ability_bounds(&self, requested: NativeValue) -> Result<()> {
        let Self::Numeric(value) = self else {
            return Ok(());
        };
        if ability_companion(value.field).is_none() {
            return Ok(());
        }
        let bounds = value
            .ability_bounds
            .as_ref()
            .ok_or("CA/PA sınırları güncel oyundan okunamadı. Düzenlemeyi yeniden hazırla.")?;
        let requested = number(requested)?;
        if requested < i32::from(bounds.min) || requested > i32::from(bounds.max) {
            return Err(match value.field {
                EditField::CurrentAbility => format!(
                    "CA değeri mevcut PA'yı ({}) aşamaz. Önce PA değerini en az {requested} yap, ardından CA'yı değiştir.", bounds.max),
                EditField::PotentialAbility => format!(
                    "PA değeri mevcut CA'nın ({}) altına inemez. Önce CA değerini {requested} veya altına indir, ardından PA'yı değiştir.", bounds.min),
                _ => unreachable!(),
            });
        }
        Ok(())
    }

    fn player_name(&self) -> &str {
        match self {
            Self::History(v) => &v.player_name,
            Self::Trait(v) => &v.player_name,
            Self::Numeric(v) => &v.player_name,
            Self::Date(v) => &v.player_name,
        }
    }
    fn can_edit(&self) -> bool {
        match self {
            Self::History(v) => v.can_edit,
            // false is a valid observed trait membership and editable inverse.
            Self::Trait(v) => v.can_edit,
            Self::Numeric(v) => {
                v.can_edit
                    && v.forbidden_native_value != Some(v.native_value)
                    && (v.field != EditField::HeightCm || (150..=212).contains(&v.native_value))
                    && (v.field != EditField::MatchSharpnessPercent || v.native_value > 0)
                    && (v.field != EditField::Morale || (1..=20).contains(&v.native_value))
                    && (!v.field.is_facility() || (1..=20).contains(&v.native_value))
                    && (v.field != EditField::PlayerWeeklyWage
                        || (1..=1_000_000).contains(&v.native_value))
            }
            Self::Date(v) => v.can_edit && v.value >= v.minimum_calendar_date,
        }
    }
    fn forbidden_native_value(&self) -> Option<i32> {
        match self {
            Self::History(_) | Self::Trait(_) => None,
            Self::Numeric(v) => v.forbidden_native_value,
            Self::Date(_) => None,
        }
    }
    fn guard(&self) -> &str {
        match self {
            Self::History(v) => &v.guard,
            Self::Trait(v) => &v.guard,
            Self::Numeric(v) => &v.guard,
            Self::Date(v) => &v.guard,
        }
    }
    fn minimum_calendar_date(&self) -> Option<CalendarDate> {
        match self {
            Self::Date(v) => Some(v.minimum_calendar_date),
            _ => None,
        }
    }
    fn check_contract_bounds(&self, after: NativeValue) -> Result<()> {
        if let Self::Date(v) = self {
            let NativeValue::CalendarDateRaw(after) = after else {
                return Err("Tarih değeri kesin birimle eşleşmiyor.".into());
            };
            let date = CalendarDate::from_native(after).map_err(|error| error.to_string())?;
            if date < v.minimum_calendar_date
                || v.value < v.minimum_calendar_date
                || (after & 0xfe00) != (v.native_value & 0xfe00)
            {
                return Err(format!("Sözleşme bitişi {} veya sonrasında olmalı; mevcut tarih de geri alınabilir olmalı.",v.minimum_calendar_date));
            }
        }
        Ok(())
    }
}

impl LiveGame {
    async fn exchange_game_edit(
        &self,
        request: Value,
        captured: &CapturedContext,
    ) -> Result<Value> {
        // Only the closed callers here construct this route. The separate
        // diagnostic/read validator continues to reject all gameEdit requests.
        let reply = self.enqueue_captured_request(request, captured).await?;
        let admission = self
            .shared
            .admission
            .lock()
            .map_err(|_| "Oyun kimliği kullanılamıyor.")?;
        if admission
            .as_ref()
            .is_none_or(|a| a.peer != reply.peer || a.session_id != reply.session_id)
        {
            return Err("Düzenleme sırasında oyun bağlantısı değişti.".into());
        }
        drop(admission);
        let bytes = self
            .unwrap_response(&reply)?
            .ok_or("Düzenleme yanıtı bulunamadı.")?;
        serde_json::from_slice(bytes).map_err(|_| "Düzenleme yanıtı geçersiz.".into())
    }

    async fn inspect_edit_locked(
        &self,
        uid: u32,
        field: EditField,
    ) -> Result<(Inspection, EditContext)> {
        if uid == 0 || uid > i32::MAX as u32 {
            return Err("Oyuncu kimliği geçersiz.".into());
        }
        let captured = self.edit_capture_context()?;
        let status = self.status()?;
        let receipt = status
            .last_capture
            .ok_or("Önce bu oyun bağlantısından güncel kadroyu al.")?;
        let (revision, captured_at, career_id, name, club_id) = self
            .assistant
            .read(move |store| {
                store.require_current_observation()?;
                let snapshot = store.snapshot();
                if snapshot.source != Source::Live {
                    return Err(Error::Invalid(
                        "Düzenleme için canlı FM27 kadrosu gerekli.".into(),
                    ));
                }
                let player = snapshot
                    .players
                    .iter()
                    .find(|p| p.id == uid)
                    .ok_or_else(|| Error::Invalid("Oyuncu güncel kadroda bulunamadı.".into()))?;
                let club_id = if field.is_club() {
                    Some(
                        snapshot
                            .finances
                            .as_ref()
                            .map(|v| v.club_id)
                            .ok_or_else(|| {
                                Error::Invalid(
                                    "Önce bu kariyerin güncel kulüp maliyesini al.".into(),
                                )
                            })?,
                    )
                } else {
                    None
                };
                Ok((
                    store.roster_revision(),
                    snapshot.captured_at.clone(),
                    snapshot.career_id.clone(),
                    player.name.clone(),
                    club_id,
                ))
            })
            .await
            .map_err(|e| e.to_string())?;
        if receipt.captured_at != captured_at
            || receipt.session_id != status.session_id
            || captured.captured_at != captured_at
            || captured.roster_revision != revision
            || captured.session_id != status.session_id
        {
            return Err("Kayıtlı kadro bu oyun bağlantısına ait değil; kadroyu yeniden al.".into());
        }
        let mut query = json!({"method":"gameEdit","phase":"inspect","playerId":uid});
        if field != EditField::KeepHistoryAfterRetirement {
            query["field"] = json!(field.name());
        }
        if let Some(club_id) = club_id {
            query["clubId"] = json!(club_id);
        }
        let mut inspection: Inspection =
            serde_json::from_value(self.exchange_game_edit(query, &captured).await?)
                .map_err(|_| "Oyun düzenleme incelemesi bu bağlayıcıda desteklenmiyor.")?;
        inspection.validate(uid, field, club_id)?;
        if inspection.player_name() != name {
            return Err("Oyuncunun adı değişti; güncel kadroyu yeniden al.".into());
        }
        if let Some(other_field) = ability_companion(field) {
            // A second real inspection uses the existing numeric protocol
            // under the caller's same operation/roster permits. A roster's
            // cached CA/PA never supplies these private bounds.
            let companion: Inspection = serde_json::from_value(
                self.exchange_game_edit(
                    json!({"method":"gameEdit","phase":"inspect",
                    "playerId":uid,"field":other_field.name()}),
                    &captured,
                )
                .await?,
            )
            .map_err(|_| "CA/PA sınırları bu oyun bağlantısından okunamadı.")?;
            inspection.bind_ability_companion(&companion)?;
            // These are separate fresh reads, not an atomic compare-and-set
            // against another game actor; the native adapter still rechecks.
        }
        // Journal only a one-way scope digest, never the bearer token or
        // discovery descriptor's actual authenticated session identifier.
        let current_session = self.status()?.session_id;
        if current_session != status.session_id {
            return Err("Düzenleme hazırlanırken oyun bağlantısı değişti.".into());
        }
        let session_id = session_digest(&current_session);
        let context = EditContext {
            career_id,
            session_id,
            native_context_id: inspection.guard().to_owned(),
            capture_revision: revision,
            player_uid: uid,
            club_id,
        };
        Ok((inspection, context))
    }

    pub async fn inspect_game_edit(&self, uid: u32, field: EditField) -> Result<Value> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let _roster_permit = self
            .assistant
            .game_edit_permit()
            .map_err(|e| e.to_string())?;
        self.assistant
            .require_editor_for(field)
            .await
            .map_err(|e| e.to_string())?;
        let (inspection, context) = self.inspect_edit_locked(uid, field).await?;
        // Disclosure can be revoked while the native read is in flight.
        self.assistant
            .require_editor_for(field)
            .await
            .map_err(|e| e.to_string())?;
        let mut preview = json!({"field":field.name(),"unit":field.unit(),"playerId":uid,"playerName":inspection.player_name(),
            "value":primitive(inspection.display_value()?),
            "canEdit":inspection.can_edit(),"context":context,
            "message":if inspection.can_edit() {"Bu alan düzenlenebilir."} else {"Bu alan şu anda düzenlenemiyor."}});
        if let Some(minimum) = inspection.minimum_calendar_date() {
            preview["minimumCalendarDate"] = json!(minimum);
        }
        Ok(preview)
    }

    pub async fn apply_game_edit(&self, request: EditRequest) -> Result<EditCompletion> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let _roster_permit = self
            .assistant
            .game_edit_permit()
            .map_err(|e| e.to_string())?;
        let previous = self.edit_capture_context()?;
        self.assistant
            .require_editor_for(request.field)
            .await
            .map_err(|e| e.to_string())?;
        let (inspection, context) = self
            .inspect_edit_locked(request.context.player_uid, request.field)
            .await?;
        let plan = checked_plan(&inspection, &context, &request)?;
        let saved = request.clone();
        let entry = self
            .assistant
            .read(move |store| Ok(store.prepare_edit(saved, &plan)?.entry().clone()))
            .await
            .map_err(|e| e.to_string())?;
        let confirmed = self.finish_game_edit(entry, &previous).await?;
        self.complete_game_edit(confirmed, previous).await
    }

    pub async fn undo_game_edit(&self, id: OperationId) -> Result<EditCompletion> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let _roster_permit = self
            .assistant
            .game_edit_permit()
            .map_err(|e| e.to_string())?;
        let previous = self.edit_capture_context()?;
        let original_id = id.clone();
        let original = self
            .assistant
            .read(move |store| store.undo_candidate(&original_id))
            .await
            .map_err(|e| e.to_string())?;
        let (inspection, context) = self
            .inspect_edit_locked(original.request.context.player_uid, original.request.field)
            .await?;
        let request = EditRequest {
            context,
            field: original.request.field,
            expected_before: original.request.requested_after,
            requested_after: original.request.expected_before,
        };
        // Restore the journalled raw scalar (e.g. 9740), not a recomputed
        // displayed percentage (97*100). Store::prepare_undo checks both ends.
        let plan = checked_plan_with_after(
            &inspection,
            &request.context,
            &request,
            Some(original.native_before),
        )?;
        let proof_context = request.context.clone();
        let expected_context = original.request.context.clone();
        let proof = VerifiedUndoContinuation::from_adapter(id.clone(), &plan, |adapter| {
            let mut expected = expected_context;
            expected.capture_revision = proof_context.capture_revision.clone();
            if adapter.request.context != proof_context
                || proof_context != expected
                || proof_context.capture_revision != previous.roster_revision
                || proof_context.session_id != session_digest(&previous.session_id)
                || adapter.native_before != original.native_after
                || adapter.native_after != original.native_before
            {
                return Err(Error::Invalid(
                    "Geri alma önceki doğrulanmış oturum ve kesin değerlerle eşleşmiyor.".into(),
                ));
            }
            Ok(())
        })
        .map_err(|e| e.to_string())?;
        let entry = self
            .assistant
            .read(move |store| {
                Ok(store
                    .prepare_undo_continued(&id, &plan, &proof)?
                    .entry()
                    .clone())
            })
            .await
            .map_err(|e| e.to_string())?;
        let confirmed = self.finish_game_edit(entry, &previous).await?;
        self.complete_game_edit(confirmed, previous).await
    }

    /// A cart is intent only. Refresh the actual field and retain every old
    /// identity and expected endpoint; only the admitted capture revision moves.
    pub(crate) async fn rebind_batch_edit(&self, original: &EditRequest) -> Result<EditRequest> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let _roster_permit = self
            .assistant
            .game_edit_permit()
            .map_err(|e| e.to_string())?;
        self.assistant
            .require_editor_for(original.field)
            .await
            .map_err(|e| e.to_string())?;
        let request = original.clone();
        self.assistant
            .read(move |store| {
                store.require_current_observation()?;
                if !store.edit_revision_is_current_or_continued(&request.context) {
                    return Err(Error::Invalid(
                        "Sepet taslağı güncel oyun bağlamına ait değil.".into(),
                    ));
                }
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())?;
        let (inspection, current) = self
            .inspect_edit_locked(original.context.player_uid, original.field)
            .await?;
        let mut expected = original.context.clone();
        expected.capture_revision = current.capture_revision.clone();
        if expected != current
            || inspection.display_value()? != original.expected_before
            || !inspection.can_edit()
        {
            return Err("Sepetteki alanın değeri veya oyun kimliği değişti. Üzerine yazılmadı; taslağı yeniden hazırla.".into());
        }
        self.assistant
            .require_editor_for(original.field)
            .await
            .map_err(|e| e.to_string())?;
        let mut rebound = original.clone();
        rebound.context = current;
        Ok(rebound)
    }
    pub(crate) async fn batch_ability_order(
        &self,
        ca: &EditRequest,
        pa: &EditRequest,
    ) -> Result<bool> {
        if ca.field != EditField::CurrentAbility
            || pa.field != EditField::PotentialAbility
            || ca.context.player_uid != pa.context.player_uid
        {
            return Err("CA/PA taslak çifti geçersiz.".into());
        }
        let ca = self.rebind_batch_edit(ca).await?;
        let pa = self.rebind_batch_edit(pa).await?;
        let (
            EditValue::Ability(before_ca),
            EditValue::Ability(after_ca),
            EditValue::Ability(before_pa),
            EditValue::Ability(after_pa),
        ) = (
            ca.expected_before,
            ca.requested_after,
            pa.expected_before,
            pa.requested_after,
        )
        else {
            return Err("CA/PA birimleri geçersiz.".into());
        };
        ability_batch_order(before_ca, before_pa, after_ca, after_pa)
    }
    pub(super) fn edit_capture_context(&self) -> Result<CapturedContext> {
        let status = self
            .shared
            .status
            .lock()
            .map_err(|_| "Oyun durumu kullanılamıyor.")?;
        let context = self
            .shared
            .captured_context
            .lock()
            .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
            .clone()
            .ok_or("Önce Load Game ile güncel kadroyu al.")?;
        if status.state != LiveState::RuntimeReady
            || status.session_id != context.session_id
            || status.last_capture.as_ref().is_none_or(|receipt| {
                receipt.captured_at != context.captured_at
                    || receipt.process_id != context.peer.process_id
                    || receipt.user_id != context.peer.user_id
            })
        {
            return Err("Düzenleme için doğrulanmış güncel oyun kadrosu gerekli.".into());
        }
        Ok(context)
    }

    async fn complete_game_edit(
        &self,
        entry: JournalEntry,
        previous: CapturedContext,
    ) -> Result<EditCompletion> {
        if entry.state != EditState::Confirmed {
            return Err(
                "İşlemin sonucu doğrulanamadı. Günlüğü kontrol et; otomatik tekrar uygulanmadı."
                    .into(),
            );
        }
        // The durable intent already marked the observation dirty. The old
        // capture is no longer eligible for resume or another write, even if
        // the following read-only recapture fails. Never replay the mutation.
        self.shared
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .last_capture = None;
        let refresh = match self.capture_locked(Some(previous), true).await {
            Ok(capture) => EditRefresh {
                state: EditRefreshState::Refreshed, same_workspace: capture.same_workspace,
                captured_at: Some(capture.captured_at), roster_revision: Some(capture.roster_revision),
                message: "İşlem doğrulandı ve güncel kadro oyundan yeniden okundu. Kariyer dosyası için FM’den kaydet.".into(),
            },
            Err(error) => {
                self.record_error(&error);
                EditRefresh { state: EditRefreshState::Required, same_workspace: false,
                    captured_at: None, roster_revision: None,
                    message: "İşlem oyunda doğrulandı; kadro yenilenemedi. Load Game ile yeniden oku. İşlemi tekrar gönderme.".into() }
            }
        };
        let undo = if refresh.state == EditRefreshState::Refreshed
            && entry.direction == EditDirection::Apply
        {
            let context = self.edit_capture_context().ok();
            if let Some(context) = context {
                let selected = entry.request.context.player_uid;
                let operation_id = entry.operation_id.clone();
                self.assistant
                    .read(move |store| {
                        let candidate = store.undo_candidate(&operation_id).ok();
                        Ok(candidate
                            .filter(|candidate| {
                                candidate.request.context.session_id
                                    == session_digest(&context.session_id)
                                    && context.roster_revision == store.roster_revision()
                            })
                            .map(|candidate| EditUndo {
                                operation_id: candidate.operation_id,
                                player_id: selected,
                                capture_revision: context.roster_revision,
                            }))
                    })
                    .await
                    .unwrap_or(None)
            } else {
                None
            }
        } else {
            None
        };
        Ok(EditCompletion {
            entry,
            refresh,
            undo,
        })
    }

    async fn finish_game_edit(
        &self,
        entry: JournalEntry,
        captured: &CapturedContext,
    ) -> Result<JournalEntry> {
        // Intent and exact native endpoints were committed before any dispatch.
        let result = match apply_payload(&entry) {
            Ok(payload) => self.exchange_game_edit(payload, captured).await,
            Err(error) => Err(error),
        };
        let checked = result.and_then(|value| checked_readback(&entry, value));
        match checked {
            Ok(readback) => self
                .assistant
                .read(move |store| store.record_edit_readback(&readback))
                .await
                .map_err(|e| e.to_string()),
            Err(error) => {
                self.record_error(&error);
                let id = entry.operation_id;
                self.assistant
                    .read(move |store| {
                        store
                            .mark_edit_indeterminate(&id, IndeterminateReason::UnknownNativeOutcome)
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                Err("Oyundaki işlem sonucu doğrulanamadı. Değişiklik günlüğünde belirsiz olarak saklandı; otomatik tekrar uygulanmadı.".into())
            }
        }
    }
}

fn ability_batch_order(
    current_ca: u16,
    current_pa: u16,
    next_ca: u16,
    next_pa: u16,
) -> Result<bool> {
    if next_ca > 200 || next_pa > 200 || next_ca > next_pa {
        return Err("Hedef CA, PA değerinden büyük olamaz; CA/PA çifti uygulanmadı.".into());
    }
    if next_ca <= current_pa {
        return Ok(false);
    }
    if next_pa >= current_ca {
        return Ok(true);
    }
    Err(
        "Bu CA/PA çifti izin verilen iki doğrudan adımla uygulanamıyor; ara değer gönderilmedi."
            .into(),
    )
}

fn checked_plan(
    inspection: &Inspection,
    context: &EditContext,
    request: &EditRequest,
) -> Result<VerifiedPlan> {
    checked_plan_with_after(inspection, context, request, None)
}

fn checked_plan_with_after(
    inspection: &Inspection,
    context: &EditContext,
    request: &EditRequest,
    exact_after: Option<NativeValue>,
) -> Result<VerifiedPlan> {
    inspection.validate(context.player_uid, request.field, context.club_id)?;
    let before = inspection.native_value()?;
    let after = exact_after.map_or_else(
        || requested_native(request.field, request.requested_after, before),
        Ok,
    )?;
    inspection.check_ability_bounds(after)?;
    inspection.check_contract_bounds(after)?;
    if let Some(forbidden) = inspection.forbidden_native_value() {
        if number(after)? == forbidden {
            return Err(if request.field.is_reputation() {
                "Sıfır ham itibar değeri bu oyun yazma yolunda güvenle geri yüklenemiyor."
            } else if request.field.is_position() {
                "Sıfır pozisyon yetkinliği bu oyun yazma yolunda güvenle geri yüklenemiyor."
            } else {
                "Bu maaş bütçesi değeri oyunda özel bir işlem tetiklediği için uygulanamaz."
            }
            .into());
        }
    }
    VerifiedPlan::from_adapter(
        AdapterPlan {
            request: request.clone(),
            native_before: before,
            native_after: after,
        },
        |plan| {
            if !inspection.can_edit()
                || &plan.request.context != context
                || inspection.guard() != context.native_context_id
                || inspection.display_value().map_err(Error::Invalid)? != request.expected_before
            {
                return Err(Error::Invalid(
                    "Oyun değeri, izin veya kadro değişti. Düzenlemeyi yeniden hazırla.".into(),
                ));
            }
            Ok(())
        },
    )
    .map_err(|e| e.to_string())
}

fn apply_payload(entry: &JournalEntry) -> Result<Value> {
    let field = entry.request.field;
    if field
        .display(entry.native_before)
        .map_err(|e| e.to_string())?
        != entry.request.expected_before
        || field
            .display(entry.native_after)
            .map_err(|e| e.to_string())?
            != entry.request.requested_after
        || field.is_club() != entry.request.context.club_id.is_some()
    {
        return Err("Günlükteki kesin oyun değerleri bu işlemle eşleşmiyor.".into());
    }
    let mut payload = json!({"method":"gameEdit","phase":"apply","playerId":entry.request.context.player_uid,
        "operationId":entry.operation_id,"guard":entry.request.context.native_context_id});
    if field == EditField::KeepHistoryAfterRetirement {
        let (NativeValue::Boolean(expected), NativeValue::Boolean(requested)) =
            (entry.native_before, entry.native_after)
        else {
            return Err("Geçmiş alanının kesin birimi geçersiz.".into());
        };
        payload["expected"] = json!(expected);
        payload["requested"] = json!(requested);
    } else if field.is_preferred_move() {
        let (NativeValue::Boolean(expected), NativeValue::Boolean(requested)) =
            (entry.native_before, entry.native_after)
        else {
            return Err("Oyuncu özelliğinin kesin Boolean birimi geçersiz.".into());
        };
        // Only the stable finite public field crosses this private bridge.
        // Native owns the exact PM key/property lookup; no caller selects it.
        payload["field"] = json!(field.name());
        payload["expectedNative"] = json!(expected);
        payload["requestedNative"] = json!(requested);
    } else {
        payload["field"] = json!(field.name());
        payload["expectedNative"] = json!(number(entry.native_before)?);
        payload["requestedNative"] = json!(number(entry.native_after)?);
        if let Some(club_id) = entry.request.context.club_id {
            payload["clubId"] = json!(club_id);
        }
    }
    Ok(payload)
}

fn checked_readback(entry: &JournalEntry, value: Value) -> Result<VerifiedReadback> {
    let ack: Acknowledgement =
        serde_json::from_value(value).map_err(|_| "Geçersiz oyun düzenleme makbuzu.")?;
    let field = entry.request.field;
    let (
        before,
        after,
        phase,
        actual_field,
        player_id,
        operation_id,
        guard,
        verified,
        route_valid,
        club_id,
    ) = match &ack {
        Acknowledgement::History(v) => (
            NativeValue::Boolean(v.before),
            NativeValue::Boolean(v.after),
            &v.phase,
            v.field,
            v.player_id,
            &v.operation_id,
            &v.guard,
            v.native_readback_verified,
            field == EditField::KeepHistoryAfterRetirement && v.ordinary_game_update,
            None,
        ),
        Acknowledgement::Trait(v) => {
            if v.before != v.native_before || v.after != v.native_after {
                return Err(
                    "Oyuncu özelliği makbuzunun görünen ve kesin Boolean değerleri uyuşmuyor."
                        .into(),
                );
            }
            (
                NativeValue::Boolean(v.native_before),
                NativeValue::Boolean(v.native_after),
                &v.phase,
                v.field,
                v.player_id,
                &v.operation_id,
                &v.guard,
                v.native_readback_verified,
                field.is_preferred_move()
                    && !v.ordinary_game_update
                    && v.native_owner_thread_update,
                None,
            )
        }
        Acknowledgement::Numeric(v) => {
            let before = native_number(v.field, v.native_before)?;
            let after = native_number(v.field, v.native_after)?;
            if primitive(v.field.display(before).map_err(|e| e.to_string())?) != json!(v.before)
                || primitive(v.field.display(after).map_err(|e| e.to_string())?) != json!(v.after)
            {
                return Err("Makbuzdaki görünen ve kesin oyun değerleri uyuşmuyor.".into());
            }
            (
                before,
                after,
                &v.phase,
                v.field,
                v.player_id,
                &v.operation_id,
                &v.guard,
                v.native_readback_verified,
                field != EditField::KeepHistoryAfterRetirement
                    && !v.ordinary_game_update
                    && v.native_owner_thread_update,
                v.club_id,
            )
        }
        Acknowledgement::Date(v) => {
            let before = NativeValue::CalendarDateRaw(v.native_before);
            let after = NativeValue::CalendarDateRaw(v.native_after);
            if v.field != EditField::ContractEndDate
                || v.field.display(before).map_err(|error| error.to_string())?
                    != EditValue::CalendarDate(v.before)
                || v.field.display(after).map_err(|error| error.to_string())?
                    != EditValue::CalendarDate(v.after)
                || (v.native_before & 0xfe00) != (v.native_after & 0xfe00)
            {
                return Err("Tarih makbuzunun görünen ve kesin değerleri uyuşmuyor.".into());
            }
            (
                before,
                after,
                &v.phase,
                v.field,
                v.player_id,
                &v.operation_id,
                &v.guard,
                v.native_readback_verified,
                !v.ordinary_game_update && v.native_owner_thread_update,
                None,
            )
        }
    };
    VerifiedReadback::from_adapter(
        Readback {
            operation_id: entry.operation_id.clone(),
            context: entry.request.context.clone(),
            field,
            before: Some(before),
            after: Some(after),
            outcome: ReadbackOutcome::Applied,
        },
        |_| {
            if phase != "verified"
                || actual_field != field
                || player_id != entry.request.context.player_uid
                || operation_id != &entry.operation_id
                || guard != &entry.request.context.native_context_id
                || !verified
                || !route_valid
                || club_id != entry.request.context.club_id
                || before != entry.native_before
                || after != entry.native_after
            {
                return Err(Error::Invalid(
                    "Düzenleme makbuzu bu işlemi doğrulamıyor.".into(),
                ));
            }
            Ok(())
        },
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn ability_pairs_order_real_endpoints_without_unauthorized_intermediate_values() {
        assert!(super::ability_batch_order(150, 170, 180, 190).unwrap());
        assert!(!super::ability_batch_order(180, 190, 150, 170).unwrap());
        assert!(!super::ability_batch_order(150, 190, 170, 180).unwrap());
        assert!(super::ability_batch_order(150, 170, 190, 180).is_err());
        // An inconsistent old pair cannot be repaired by inventing a third
        // intermediate write that the user's cart never authorized.
        assert!(super::ability_batch_order(190, 150, 170, 180).is_err());
    }
    use super::*;

    fn context(field: EditField) -> EditContext {
        EditContext {
            career_id: None,
            session_id: "a".repeat(32),
            native_context_id: "b".repeat(64),
            capture_revision: "1:fixture".into(),
            player_uid: 42,
            club_id: field.is_club().then_some(1871),
        }
    }
    fn inspect(field: EditField, display: Value, native: Option<i32>) -> Inspection {
        let mut value = json!({"phase":"ready","editId":1,"field":field.name(),"playerId":42,
            "playerName":"Fixture","personIndex":7,"condition":87,"value":display,
            "canEdit":true,"guard":"b".repeat(64)});
        if let Some(raw) = native {
            value["nativeValue"] = json!(raw);
        }
        if field.is_club() {
            value["clubId"] = json!(1871);
        }
        if field == EditField::ClubWeeklyWageBudget || field.is_position() || field.is_reputation()
        {
            value["forbiddenNativeValue"] = json!(0);
        }
        let mut result: Inspection = serde_json::from_value(value.clone()).unwrap();
        if let Some(other_field) = ability_companion(field) {
            let other_raw = if other_field == EditField::PotentialAbility {
                200
            } else {
                1
            };
            value["editId"] = json!(2);
            value["field"] = json!(other_field.name());
            value["value"] = json!(other_raw);
            value["nativeValue"] = json!(other_raw);
            let other: Inspection = serde_json::from_value(value).unwrap();
            result.bind_ability_companion(&other).unwrap();
        }
        result
    }
    fn request(field: EditField, before: EditValue, after: EditValue) -> EditRequest {
        EditRequest {
            context: context(field),
            field,
            expected_before: before,
            requested_after: after,
        }
    }
    fn entry(request: EditRequest, before: NativeValue, after: NativeValue) -> JournalEntry {
        JournalEntry {
            operation_id: OperationId::parse(&"c".repeat(32)).unwrap(),
            request,
            native_before: before,
            native_after: after,
            direction: EditDirection::Apply,
            undo_of: None,
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
        }
    }
    fn numeric_ack(entry: &JournalEntry) -> Value {
        let mut value = json!({"phase":"verified","field":entry.request.field.name(),"playerId":42,
            "operationId":entry.operation_id,"guard":entry.request.context.native_context_id,
            "before":primitive(entry.request.expected_before),"after":primitive(entry.request.requested_after),
            "nativeBefore":number(entry.native_before).unwrap(),"nativeAfter":number(entry.native_after).unwrap(),
            "nativeReadbackVerified":true,"ordinaryGameUpdate":false,"nativeOwnerThreadUpdate":true});
        if let Some(club_id) = entry.request.context.club_id {
            value["clubId"] = json!(club_id);
        }
        value
    }

    fn trait_inspection(field: EditField, value: bool) -> Value {
        json!({"phase":"ready","editId":1,"field":field.name(),"playerId":42,
            "playerName":"Fixture","personIndex":7,"condition":87,
            "value":value,"nativeValue":value,"canEdit":true,"guard":"b".repeat(64)})
    }

    fn trait_ack(entry: &JournalEntry) -> Value {
        let (NativeValue::Boolean(before), NativeValue::Boolean(after)) =
            (entry.native_before, entry.native_after)
        else {
            panic!("fixture must use Boolean native units")
        };
        json!({"phase":"verified","field":entry.request.field.name(),"playerId":42,
            "operationId":entry.operation_id,"guard":entry.request.context.native_context_id,
            "before":before,"after":after,"nativeBefore":before,"nativeAfter":after,
            "nativeReadbackVerified":true,"ordinaryGameUpdate":false,"nativeOwnerThreadUpdate":true})
    }

    #[test]
    fn all_finite_trait_routes_keep_boolean_false_editable_and_restore_exact_inverse() {
        // Synthetic DTOs only. No native exchange, game call or dispatch runs.
        for definition in fm27_core::preferred_moves::FIELDS {
            let field = definition.field;
            for before in [false, true] {
                let raw = trait_inspection(field, before);
                let inspection: Inspection = serde_json::from_value(raw).unwrap();
                let intent = request(
                    field,
                    EditValue::Boolean(before),
                    EditValue::Boolean(!before),
                );
                assert!(checked_plan(&inspection, &context(field), &intent).is_ok());
                assert!(inspection.can_edit());
                assert_eq!(inspection.forbidden_native_value(), None);
                let pending = entry(
                    intent,
                    NativeValue::Boolean(before),
                    NativeValue::Boolean(!before),
                );
                let payload = apply_payload(&pending).unwrap();
                assert_eq!(payload["expectedNative"], before);
                assert_eq!(payload["requestedNative"], !before);
                assert_eq!(payload["field"], field.name());
                assert!(
                    payload["expectedNative"].is_boolean()
                        && payload["requestedNative"].is_boolean()
                );
                assert!(payload.get("clubId").is_none() && payload.get("nativeKey").is_none());
                assert!(!payload
                    .to_string()
                    .contains(fm27_core::preferred_moves::native_key(field).unwrap()));
                assert!(checked_readback(&pending, trait_ack(&pending)).is_ok());
                // A new actual inspection must show the committed after value
                // before the exact original Boolean can become the inverse.
                let current: Inspection =
                    serde_json::from_value(trait_inspection(field, !before)).unwrap();
                let inverse = request(
                    field,
                    EditValue::Boolean(!before),
                    EditValue::Boolean(before),
                );
                assert!(checked_plan_with_after(
                    &current,
                    &context(field),
                    &inverse,
                    Some(pending.native_before)
                )
                .is_ok());
                let mut undo = entry(inverse, pending.native_after, pending.native_before);
                undo.operation_id = OperationId::parse(&"d".repeat(32)).unwrap();
                undo.direction = EditDirection::Undo;
                undo.undo_of = Some(pending.operation_id.clone());
                let payload = apply_payload(&undo).unwrap();
                assert_eq!(payload["requestedNative"], before);
                assert!(checked_readback(&undo, trait_ack(&undo)).is_ok());
            }
        }
    }

    #[test]
    fn trait_inspection_rejects_numeric_coercion_hidden_authority_and_legacy_routes() {
        let field = EditField::TraitRunsWithBallOften;
        let value = trait_inspection(field, false);
        for (key, bad) in [
            ("value", json!(0)),
            ("nativeValue", json!(0)),
            ("nativeValue", json!("false")),
            ("nativeKey", json!("PMro")),
            ("mask", json!(1)),
            ("clubId", json!(1871)),
            ("forbiddenNativeValue", json!(0)),
        ] {
            let mut changed = value.clone();
            changed[key] = bad;
            assert!(serde_json::from_value::<Inspection>(changed).is_err());
        }
        let mut inconsistent = value.clone();
        inconsistent["nativeValue"] = json!(true);
        let inconsistent: Inspection = serde_json::from_value(inconsistent).unwrap();
        assert!(inconsistent.validate(42, field, None).is_err());
        let mut legacy = value.clone();
        legacy.as_object_mut().unwrap().remove("nativeValue");
        let legacy: Inspection = serde_json::from_value(legacy).unwrap();
        assert!(legacy.validate(42, field, None).is_err());
        let mut numeric = value.clone();
        numeric["value"] = json!(0);
        numeric["nativeValue"] = json!(0);
        let numeric: Inspection = serde_json::from_value(numeric).unwrap();
        assert!(numeric.validate(42, field, None).is_err());
        let mut other = value.clone();
        other["field"] = json!("keepHistoryAfterRetirement");
        let other: Inspection = serde_json::from_value(other).unwrap();
        assert!(other
            .validate(42, EditField::KeepHistoryAfterRetirement, None)
            .is_err());
        let mut denied = value;
        denied["canEdit"] = json!(false);
        let denied: Inspection = serde_json::from_value(denied).unwrap();
        assert!(checked_plan(
            &denied,
            &context(field),
            &request(field, EditValue::Boolean(false), EditValue::Boolean(true))
        )
        .is_err());
    }

    #[test]
    fn trait_receipt_requires_exact_boolean_values_operation_identity_and_native_route() {
        let field = EditField::TraitRunsWithBallOften;
        let pending = entry(
            request(field, EditValue::Boolean(true), EditValue::Boolean(false)),
            NativeValue::Boolean(true),
            NativeValue::Boolean(false),
        );
        let ack = trait_ack(&pending);
        assert!(checked_readback(&pending, ack.clone()).is_ok());
        for (key, bad) in [
            ("nativeBefore", json!(false)),
            ("nativeAfter", json!(true)),
            ("before", json!(false)),
            ("after", json!(true)),
            ("nativeReadbackVerified", json!(false)),
            ("ordinaryGameUpdate", json!(true)),
            ("nativeOwnerThreadUpdate", json!(false)),
            ("playerId", json!(43)),
            ("operationId", json!("d".repeat(32))),
            ("guard", json!("d".repeat(64))),
            ("field", json!("traitRunsWithBallRarely")),
            ("clubId", json!(1871)),
            ("nativeKey", json!("PMro")),
        ] {
            let mut changed = ack.clone();
            changed[key] = bad;
            assert!(checked_readback(&pending, changed).is_err());
        }
        let mut integers = ack.clone();
        for key in ["before", "nativeBefore"] {
            integers[key] = json!(1);
        }
        for key in ["after", "nativeAfter"] {
            integers[key] = json!(0);
        }
        assert!(checked_readback(&pending, integers).is_err());
        let mut history = ack;
        for key in ["nativeBefore", "nativeAfter", "nativeOwnerThreadUpdate"] {
            history.as_object_mut().unwrap().remove(key);
        }
        history["ordinaryGameUpdate"] = json!(true);
        assert!(checked_readback(&pending, history).is_err());
    }

    #[test]
    fn diagnostic_read_validator_never_admits_game_writes() {
        for phase in ["inspect", "apply"] {
            for field in [None, Some("currentAbility"), Some("clubBalance")] {
                let mut value = json!({"method":"gameEdit","phase":phase,"playerId":42});
                if let Some(field) = field {
                    value["field"] = json!(field);
                }
                assert!(validate_request(&value).is_err());
            }
        }
    }

    #[test]
    fn contract_date_requires_fresh_minimum_exact_raw_time_and_correlated_receipt() {
        let field = EditField::ContractEndDate;
        let old = (2027 << 16) | (93 << 9) | 1;
        let before = CalendarDate::parse("2027-01-01").unwrap();
        let after = CalendarDate::parse("2028-01-01").unwrap();
        let raw = after.with_native_time(old).unwrap();
        let wire = json!({"phase":"ready","editId":1,"field":"contractEndDate","playerId":42,
            "playerName":"Fixture","personIndex":7,"condition":87,"value":"2027-01-01","nativeValue":old,
            "minimumCalendarDate":"2026-11-08","canEdit":true,"guard":"b".repeat(64)});
        let inspection: Inspection = serde_json::from_value(wire.clone()).unwrap();
        let valid = request(
            field,
            EditValue::CalendarDate(before),
            EditValue::CalendarDate(after),
        );
        assert!(checked_plan(&inspection, &context(field), &valid).is_ok());
        let pending = entry(
            valid,
            NativeValue::CalendarDateRaw(old),
            NativeValue::CalendarDateRaw(raw),
        );
        let ack = numeric_ack(&pending);
        assert!(checked_readback(&pending, ack.clone()).is_ok());
        assert_eq!(
            apply_payload(&pending).unwrap()["requestedNative"],
            json!(raw)
        );
        let mut bad = ack.clone();
        bad["nativeAfter"] = json!(raw ^ (1 << 9));
        assert!(checked_readback(&pending, bad).is_err());
        let mut bad = ack;
        bad["before"] = json!("2026-01-01");
        assert!(checked_readback(&pending, bad).is_err());
        let mut too_late = wire.clone();
        too_late["minimumCalendarDate"] = json!("2027-02-01");
        let too_late: Inspection = serde_json::from_value(too_late).unwrap();
        assert!(!too_late.can_edit());
        assert!(checked_plan(&too_late, &context(field), &pending.request).is_err());
        for key in ["minimumCalendarDate", "nativeValue"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<Inspection>(missing).is_err());
        }
        let too_early = request(
            field,
            EditValue::CalendarDate(before),
            EditValue::CalendarDate(CalendarDate::parse("2026-01-01").unwrap()),
        );
        assert!(checked_plan(&inspection, &context(field), &too_early).is_err());
    }

    #[test]
    fn positive_contract_wage_cap_is_independent_of_a_native_can_edit_claim() {
        let field = EditField::PlayerWeeklyWage;
        for current in [0, 1_000_001] {
            let inspection = inspect(field, json!(current), Some(current));
            assert!(!inspection.can_edit());
        }
        let inspection = inspect(field, json!(50_000), Some(50_000));
        let valid = request(
            field,
            EditValue::WeeklyWageGbp(50_000),
            EditValue::WeeklyWageGbp(60_000),
        );
        assert!(checked_plan(&inspection, &context(field), &valid).is_ok());
        let pending = entry(
            valid,
            NativeValue::WeeklyWageGbpRaw(50_000),
            NativeValue::WeeklyWageGbpRaw(60_000),
        );
        assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
        for value in [0, 1_000_001] {
            let request = request(
                field,
                EditValue::WeeklyWageGbp(50_000),
                EditValue::WeeklyWageGbp(value),
            );
            assert!(checked_plan(&inspection, &context(field), &request).is_err());
        }
    }

    #[test]
    fn sharpness_current_zero_is_read_only_and_undo_keeps_the_exact_history_scalar() {
        let field = EditField::MatchSharpnessPercent;
        let current = inspect(field, json!(97), Some(9740));
        let forward = request(
            field,
            EditValue::SharpnessPercent(97),
            EditValue::SharpnessPercent(100),
        );
        assert!(checked_plan(&current, &context(field), &forward).is_ok());
        assert_eq!(
            requested_native(
                field,
                forward.requested_after,
                NativeValue::SharpnessRaw(9740)
            )
            .unwrap(),
            NativeValue::SharpnessRaw(10000)
        );
        let pending = entry(
            forward,
            NativeValue::SharpnessRaw(9740),
            NativeValue::SharpnessRaw(10000),
        );
        assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
        let after = inspect(field, json!(100), Some(10000));
        let inverse = request(
            field,
            EditValue::SharpnessPercent(100),
            EditValue::SharpnessPercent(97),
        );
        assert!(checked_plan_with_after(
            &after,
            &context(field),
            &inverse,
            Some(NativeValue::SharpnessRaw(9740))
        )
        .is_ok());
        let zero = inspect(field, json!(1), Some(0));
        assert!(!zero.can_edit());
        let from_zero = request(
            field,
            EditValue::SharpnessPercent(1),
            EditValue::SharpnessPercent(100),
        );
        assert!(checked_plan(&zero, &context(field), &from_zero).is_err());
        let wrong = request(
            field,
            EditValue::ConditionPercent(97),
            EditValue::ConditionPercent(100),
        );
        assert!(checked_plan(&current, &context(field), &wrong).is_err());
    }

    #[test]
    fn morale_plan_preserves_level_units_and_independently_rejects_zero_current_or_target() {
        let field = EditField::Morale;
        let current = inspect(field, json!(18), Some(18));
        let valid = request(
            field,
            EditValue::MoraleLevel(18),
            EditValue::MoraleLevel(20),
        );
        assert!(checked_plan(&current, &context(field), &valid).is_ok());
        assert_eq!(
            requested_native(field, valid.requested_after, NativeValue::MoraleRaw(18)).unwrap(),
            NativeValue::MoraleRaw(20)
        );
        let pending = entry(
            valid,
            NativeValue::MoraleRaw(18),
            NativeValue::MoraleRaw(20),
        );
        assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
        let zero = inspect(field, json!(0), Some(0));
        assert!(!zero.can_edit());
        assert!(checked_plan(
            &zero,
            &context(field),
            &request(field, EditValue::MoraleLevel(0), EditValue::MoraleLevel(20))
        )
        .is_err());
        assert!(checked_plan(
            &current,
            &context(field),
            &request(field, EditValue::MoraleLevel(18), EditValue::MoraleLevel(0))
        )
        .is_err());
        assert!(checked_plan(
            &current,
            &context(field),
            &request(field, EditValue::Attribute(18), EditValue::Attribute(20))
        )
        .is_err());
    }

    #[test]
    fn denied_permissions_stale_contexts_and_uncorrelated_fields_cannot_create_plans() {
        for (field, before, after, raw) in [
            (
                EditField::KeepHistoryAfterRetirement,
                EditValue::Boolean(false),
                EditValue::Boolean(true),
                None,
            ),
            (
                EditField::CurrentAbility,
                EditValue::Ability(165),
                EditValue::Ability(166),
                Some(165),
            ),
            (
                EditField::ClubBalance,
                EditValue::MoneyGbp(12),
                EditValue::MoneyGbp(13),
                Some(12),
            ),
        ] {
            let context = context(field);
            let mut inspection = inspect(field, primitive(before), raw);
            let request = request(field, before, after);
            assert!(checked_plan(&inspection, &context, &request).is_ok());
            match &mut inspection {
                Inspection::History(v) => v.can_edit = false,
                Inspection::Trait(v) => v.can_edit = false,
                Inspection::Numeric(v) => v.can_edit = false,
                Inspection::Date(v) => v.can_edit = false,
            }
            assert!(checked_plan(&inspection, &context, &request).is_err());
            match &mut inspection {
                Inspection::History(v) => v.can_edit = true,
                Inspection::Trait(v) => v.can_edit = true,
                Inspection::Numeric(v) => v.can_edit = true,
                Inspection::Date(v) => v.can_edit = true,
            }
            let mut stale = context.clone();
            stale.native_context_id = "d".repeat(64);
            assert!(checked_plan(&inspection, &stale, &request).is_err());
            let mut wrong = request.clone();
            wrong.field = EditField::PotentialAbility;
            assert!(checked_plan(&inspection, &context, &wrong).is_err());
        }
    }

    #[test]
    fn condition_undo_payload_restores_the_journalled_raw_precision() {
        let field = EditField::ConditionPercent;
        let original = entry(
            request(
                field,
                EditValue::ConditionPercent(97),
                EditValue::ConditionPercent(100),
            ),
            NativeValue::ConditionRaw(9740),
            NativeValue::ConditionRaw(10000),
        );
        let inspection = inspect(field, json!(100), Some(10000));
        let reverse = request(
            field,
            EditValue::ConditionPercent(100),
            EditValue::ConditionPercent(97),
        );
        assert!(checked_plan_with_after(
            &inspection,
            &reverse.context,
            &reverse,
            Some(original.native_before)
        )
        .is_ok());
        let mut store = fm27_core::Store::memory().unwrap();
        let mut snapshot = fm27_core::demo_snapshot();
        snapshot.source = Source::Live;
        snapshot.career_id = None;
        store.replace(snapshot).unwrap();
        store.initialize_edit_journal().unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(fm27_core::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: false,
            })
            .unwrap();
        // Native endpoints are inspected directly here through the opaque-plan
        // contract's journal preparation, with a valid fixture current scope.
        let mut actual = reverse;
        actual.context.capture_revision = store.roster_revision();
        actual.context.player_uid = store.snapshot().players[0].id;
        let mut inspection = inspect(field, json!(100), Some(10000));
        if let Inspection::Numeric(v) = &mut inspection {
            v.player_id = actual.context.player_uid;
        }
        let plan = checked_plan_with_after(
            &inspection,
            &actual.context,
            &actual,
            Some(original.native_before),
        )
        .unwrap();
        let pending = store.prepare_edit(actual, &plan).unwrap();
        assert_eq!(
            pending.entry().native_after,
            NativeValue::ConditionRaw(9740)
        );
        let payload = apply_payload(pending.entry()).unwrap();
        assert_eq!(payload["expectedNative"], 10000);
        assert_eq!(payload["requestedNative"], 9740);
        assert!(payload.get("requested").is_none());
        drop(plan);
    }

    #[test]
    fn numeric_inspections_reject_cache_only_values_wrong_clubs_and_extra_authority() {
        let field = EditField::CurrentAbility;
        let value = json!({"phase":"ready","editId":1,"field":field.name(),"playerId":42,
            "playerName":"Fixture","personIndex":7,"condition":87,"value":165,
            "nativeValue":166,"canEdit":true,"guard":"b".repeat(64)});
        let inspection: Inspection = serde_json::from_value(value.clone()).unwrap();
        assert!(inspection.validate(42, field, None).is_err());
        for (key, content) in [
            ("address", json!(123)),
            ("nativeOwnerThreadUpdate", json!(true)),
            ("permission", json!(true)),
        ] {
            let mut changed = value.clone();
            changed[key] = content;
            assert!(serde_json::from_value::<Inspection>(changed).is_err());
        }
        let finance = inspect(EditField::ClubBalance, json!(12), Some(12));
        assert!(finance
            .validate(42, EditField::ClubBalance, Some(1871))
            .is_ok());
        assert!(finance
            .validate(42, EditField::ClubBalance, Some(9))
            .is_err());
        assert!(finance.validate(42, EditField::ClubBalance, None).is_err());
    }

    #[test]
    fn numeric_ack_requires_raw_values_exact_owner_route_and_target_identity() {
        let field = EditField::ConditionPercent;
        let entry = entry(
            request(
                field,
                EditValue::ConditionPercent(97),
                EditValue::ConditionPercent(100),
            ),
            NativeValue::ConditionRaw(9740),
            NativeValue::ConditionRaw(10000),
        );
        let ack = numeric_ack(&entry);
        assert!(checked_readback(&entry, ack.clone()).is_ok());
        for (key, value) in [
            ("nativeBefore", json!(9700)),
            ("before", json!(98)),
            ("nativeOwnerThreadUpdate", json!(false)),
            ("ordinaryGameUpdate", json!(true)),
            ("nativeReadbackVerified", json!(false)),
            ("playerId", json!(43)),
            ("field", json!("currentAbility")),
            ("guard", json!("d".repeat(64))),
            ("operationId", json!("d".repeat(32))),
            ("clubId", json!(1871)),
            ("address", json!(123)),
        ] {
            let mut changed = ack.clone();
            changed[key] = value;
            assert!(checked_readback(&entry, changed).is_err(), "accepted {key}");
        }
        for key in ["nativeBefore", "nativeAfter", "nativeOwnerThreadUpdate"] {
            let mut changed = ack.clone();
            changed.as_object_mut().unwrap().remove(key);
            assert!(checked_readback(&entry, changed).is_err());
        }
    }

    #[test]
    fn finance_receipt_preserves_signed_base_currency_and_weekly_units() {
        for (field, before, after, raw_before, raw_after) in [
            (
                EditField::ClubBalance,
                EditValue::MoneyGbp(-1234567),
                EditValue::MoneyGbp(2345678),
                NativeValue::MoneyGbpRaw(-1234567),
                NativeValue::MoneyGbpRaw(2345678),
            ),
            (
                EditField::ClubWeeklyWageBudget,
                EditValue::WeeklyWageGbp(123456),
                EditValue::WeeklyWageGbp(654321),
                NativeValue::WeeklyWageGbpRaw(123456),
                NativeValue::WeeklyWageGbpRaw(654321),
            ),
        ] {
            let entry = entry(request(field, before, after), raw_before, raw_after);
            let payload = apply_payload(&entry).unwrap();
            assert_eq!(payload["clubId"], 1871);
            assert_eq!(payload["expectedNative"], number(raw_before).unwrap());
            let ack = numeric_ack(&entry);
            assert!(checked_readback(&entry, ack.clone()).is_ok());
            for replacement in [None, Some(9)] {
                let mut changed = ack.clone();
                if let Some(club_id) = replacement {
                    changed["clubId"] = json!(club_id);
                } else {
                    changed.as_object_mut().unwrap().remove("clubId");
                }
                assert!(checked_readback(&entry, changed).is_err());
            }
        }
    }

    #[test]
    fn history_receipt_keeps_the_legacy_shape_and_rejects_numeric_hybrids() {
        let entry = entry(
            request(
                EditField::KeepHistoryAfterRetirement,
                EditValue::Boolean(false),
                EditValue::Boolean(true),
            ),
            NativeValue::Boolean(false),
            NativeValue::Boolean(true),
        );
        let ack = json!({"phase":"verified","field":"keepHistoryAfterRetirement","playerId":42,
            "operationId":entry.operation_id,"guard":entry.request.context.native_context_id,
            "before":false,"after":true,"nativeReadbackVerified":true,"ordinaryGameUpdate":true});
        assert!(checked_readback(&entry, ack.clone()).is_ok());
        for key in ["nativeBefore", "nativeOwnerThreadUpdate", "clubId"] {
            let mut changed = ack.clone();
            changed[key] = json!(1);
            assert!(checked_readback(&entry, changed).is_err());
        }
    }

    #[test]
    fn wage_sentinel_metadata_is_required_only_for_its_fixed_numeric_field() {
        let field = EditField::ClubWeeklyWageBudget;
        let valid = json!({"phase":"ready","editId":1,"field":field.name(),"playerId":42,
            "playerName":"Fixture","personIndex":7,"condition":87,"value":123456,
            "nativeValue":123456,"forbiddenNativeValue":234567,"clubId":1871,
            "canEdit":true,"guard":"b".repeat(64)});
        let inspection: Inspection = serde_json::from_value(valid.clone()).unwrap();
        assert!(inspection.validate(42, field, Some(1871)).is_ok());
        let mut missing = valid.clone();
        missing
            .as_object_mut()
            .unwrap()
            .remove("forbiddenNativeValue");
        let inspection: Inspection = serde_json::from_value(missing).unwrap();
        assert!(inspection.validate(42, field, Some(1871)).is_err());
        for invalid in [
            json!(null),
            json!("234567"),
            json!(234567.5),
            json!(2147483648i64),
        ] {
            let mut changed = valid.clone();
            changed["forbiddenNativeValue"] = invalid;
            assert!(serde_json::from_value::<Inspection>(changed).is_err());
        }
        for (other, display, raw) in [
            (EditField::CurrentAbility, json!(165), 165),
            (EditField::ConditionPercent, json!(97), 9740),
            (EditField::ClubBalance, json!(123456), 123456),
            (EditField::ClubTransferBudget, json!(123456), 123456),
        ] {
            let mut inspection = inspect(other, display, Some(raw));
            if let Inspection::Numeric(v) = &mut inspection {
                v.forbidden_native_value = Some(234567);
            }
            assert!(inspection
                .validate(42, other, context(other).club_id)
                .is_err());
        }
    }

    #[test]
    fn wage_sentinel_blocks_apply_and_exact_undo_before_journal_authority_exists() {
        let field = EditField::ClubWeeklyWageBudget;
        let mut inspection = inspect(field, json!(123456), Some(123456));
        if let Inspection::Numeric(v) = &mut inspection {
            v.forbidden_native_value = Some(234567);
        }
        let forbidden = request(
            field,
            EditValue::WeeklyWageGbp(123456),
            EditValue::WeeklyWageGbp(234567),
        );
        assert!(checked_plan(&inspection, &forbidden.context, &forbidden).is_err());
        let allowed = request(
            field,
            EditValue::WeeklyWageGbp(123456),
            EditValue::WeeklyWageGbp(234568),
        );
        assert!(checked_plan(&inspection, &allowed.context, &allowed).is_ok());
        if let Inspection::Numeric(v) = &mut inspection {
            // Even a mistakenly true producer flag cannot make a sentinel
            // current value editable at the authenticated host boundary.
            v.forbidden_native_value = Some(123456);
        }
        assert!(!inspection.can_edit());
        assert!(checked_plan(&inspection, &allowed.context, &allowed).is_err());

        let mut after = inspect(field, json!(234567), Some(234567));
        if let Inspection::Numeric(v) = &mut after {
            v.forbidden_native_value = Some(123456);
        }
        let undo = request(
            field,
            EditValue::WeeklyWageGbp(234567),
            EditValue::WeeklyWageGbp(123456),
        );
        assert!(checked_plan_with_after(
            &after,
            &undo.context,
            &undo,
            Some(NativeValue::WeeklyWageGbpRaw(123456))
        )
        .is_err());
        let mut store = fm27_core::Store::memory().unwrap();
        store.initialize_edit_journal().unwrap();
        assert!(store.game_edits(100).unwrap().is_empty());
    }

    #[test]
    fn fresh_companion_bounds_deny_invalid_ability_plans_and_allow_updated_values() {
        let field = EditField::CurrentAbility;
        let mut ca = inspect(field, json!(165), Some(165));
        let pa = inspect(EditField::PotentialAbility, json!(170), Some(170));
        ca.bind_ability_companion(&pa).unwrap();
        let change = request(field, EditValue::Ability(165), EditValue::Ability(190));
        let error = checked_plan(&ca, &change.context, &change).unwrap_err();
        assert!(error.contains("Önce PA"));
        // Only another authenticated companion observation widens the bound.
        let pa = inspect(EditField::PotentialAbility, json!(200), Some(200));
        ca.bind_ability_companion(&pa).unwrap();
        assert!(checked_plan(&ca, &change.context, &change).is_ok());

        let field = EditField::PotentialAbility;
        let mut pa = inspect(field, json!(170), Some(170));
        let ca = inspect(EditField::CurrentAbility, json!(165), Some(165));
        pa.bind_ability_companion(&ca).unwrap();
        let change = request(field, EditValue::Ability(170), EditValue::Ability(160));
        assert!(checked_plan(&pa, &change.context, &change)
            .unwrap_err()
            .contains("Önce CA"));
    }

    #[test]
    fn ability_companion_identity_and_units_are_correlated_before_authorizing_bounds() {
        let field = EditField::CurrentAbility;
        let mut ca = inspect(field, json!(165), Some(165));
        let raw = json!({"phase":"ready","editId":2,"field":"potentialAbility","playerId":42,
            "playerName":"Fixture","personIndex":7,"condition":87,"value":170,
            "nativeValue":170,"canEdit":true,"guard":"b".repeat(64)});
        for (key, changed) in [
            ("playerId", json!(43)),
            ("playerName", json!("Other")),
            ("personIndex", json!(8)),
            ("guard", json!("c".repeat(64))),
            ("field", json!("currentAbility")),
            ("nativeValue", json!(171)),
        ] {
            let mut altered = raw.clone();
            altered[key] = changed;
            let companion: Inspection = serde_json::from_value(altered).unwrap();
            assert!(
                ca.bind_ability_companion(&companion).is_err(),
                "accepted {key}"
            );
        }
        let missing: Inspection = serde_json::from_value(json!({"phase":"ready","editId":1,
            "field":"currentAbility","playerId":42,"playerName":"Fixture","personIndex":7,
            "condition":87,"value":165,"nativeValue":165,"canEdit":true,"guard":"b".repeat(64)}))
        .unwrap();
        let change = request(field, EditValue::Ability(165), EditValue::Ability(166));
        assert!(checked_plan(&missing, &change.context, &change).is_err());
        for key in ["abilityBounds", "allowedMin", "allowedMax"] {
            let mut supplied = raw.clone();
            supplied[key] = json!({"min":1,"max":200});
            assert!(serde_json::from_value::<Inspection>(supplied).is_err());
        }
    }

    #[test]
    fn exact_ability_undo_is_checked_against_the_fresh_companion_before_journalling() {
        let field = EditField::PotentialAbility;
        let mut pa = inspect(field, json!(200), Some(200));
        let current_ca = inspect(EditField::CurrentAbility, json!(190), Some(190));
        pa.bind_ability_companion(&current_ca).unwrap();
        let undo = request(field, EditValue::Ability(200), EditValue::Ability(170));
        let exact_original = NativeValue::AbilityRaw(170);
        assert!(checked_plan_with_after(&pa, &undo.context, &undo, Some(exact_original)).is_err());
        let restored_ca = inspect(EditField::CurrentAbility, json!(165), Some(165));
        pa.bind_ability_companion(&restored_ca).unwrap();
        assert!(checked_plan_with_after(&pa, &undo.context, &undo, Some(exact_original)).is_ok());
    }
    #[test]
    fn attribute_plans_and_acks_preserve_exact_units_and_reject_unknown_or_uncorrelated_values() {
        for key in fm27_core::model::ATTRIBUTES.iter().copied().chain([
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
        ]) {
            let field: EditField = serde_json::from_value(json!(key)).unwrap();
            let inspection = inspect(field, json!(14), Some(14));
            let intent = request(field, EditValue::Attribute(14), EditValue::Attribute(15));
            assert!(checked_plan(&inspection, &context(field), &intent).is_ok());
            let pending = entry(
                intent.clone(),
                NativeValue::AttributeRaw(14),
                NativeValue::AttributeRaw(15),
            );
            let payload = apply_payload(&pending).unwrap();
            assert_eq!(payload["field"], key);
            assert_eq!(payload["expectedNative"], 14);
            assert_eq!(payload["requestedNative"], 15);
            assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
            for raw in [-1, 0, 21, 200] {
                assert!(native_number(field, raw).is_err());
            }
            let wrong = inspect(field, json!(14), Some(13));
            assert!(checked_plan(&wrong, &context(field), &intent).is_err());
            let mut ack = numeric_ack(&pending);
            ack["field"] = json!("currentAbility");
            assert!(checked_readback(&pending, ack).is_err());
            let wrong = entry(
                intent,
                NativeValue::AbilityRaw(14),
                NativeValue::AbilityRaw(15),
            );
            assert!(apply_payload(&wrong).is_err());
        }
    }

    #[test]
    fn position_unit_keeps_observed_zero_but_blocks_zero_or_bad_metadata_before_intent() {
        let field = EditField::PositionMidfielderCentre;
        let inspection = inspect(field, json!(14), Some(14));
        let valid = request(
            field,
            EditValue::PositionProficiency(14),
            EditValue::PositionProficiency(15),
        );
        assert!(checked_plan(&inspection, &context(field), &valid).is_ok());
        let zero = request(
            field,
            EditValue::PositionProficiency(14),
            EditValue::PositionProficiency(0),
        );
        assert!(checked_plan(&inspection, &context(field), &zero).is_err());
        let pending = entry(
            valid,
            NativeValue::PositionProficiencyRaw(14),
            NativeValue::PositionProficiencyRaw(15),
        );
        assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
        assert_eq!(apply_payload(&pending).unwrap()["requestedNative"], 15);
        for metadata in [None, Some(1), Some(-1)] {
            let mut altered = inspect(field, json!(14), Some(14));
            let Inspection::Numeric(ref mut numeric) = altered else {
                panic!()
            };
            numeric.forbidden_native_value = metadata;
            assert!(altered.validate(42, field, None).is_err());
        }
        let mut zero_before = inspect(field, json!(0), Some(0));
        let Inspection::Numeric(ref mut numeric) = zero_before else {
            panic!()
        };
        numeric.can_edit = true; // even a positive canEdit cannot override0.
        assert_eq!(
            zero_before.display_value().unwrap(),
            EditValue::PositionProficiency(0)
        );
        let intent = request(
            field,
            EditValue::PositionProficiency(0),
            EditValue::PositionProficiency(15),
        );
        assert!(checked_plan(&zero_before, &context(field), &intent).is_err());
        let wrong = inspect(EditField::Pace, json!(14), Some(14));
        assert!(wrong.validate(42, field, None).is_err());
    }

    #[test]
    fn reputation_preflight_requires_fixed_zero_rule_and_exact_reputation_units() {
        for field in [
            EditField::CurrentReputation,
            EditField::HomeReputation,
            EditField::WorldReputation,
        ] {
            let inspection = inspect(field, json!(8000), Some(8000));
            let valid = request(
                field,
                EditValue::Reputation(8000),
                EditValue::Reputation(9000),
            );
            assert!(checked_plan(&inspection, &context(field), &valid).is_ok());
            let zero = request(field, EditValue::Reputation(8000), EditValue::Reputation(0));
            assert!(checked_plan(&inspection, &context(field), &zero).is_err());
            let pending = entry(
                valid,
                NativeValue::ReputationRaw(8000),
                NativeValue::ReputationRaw(9000),
            );
            assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
            let mut wrong = inspect(field, json!(8000), Some(8000));
            let Inspection::Numeric(ref mut raw) = wrong else {
                panic!()
            };
            raw.forbidden_native_value = Some(1);
            assert!(wrong.validate(42, field, None).is_err());
            let initial_zero = inspect(field, json!(0), Some(0));
            assert!(!initial_zero.can_edit());
            assert_eq!(
                initial_zero.display_value().unwrap(),
                EditValue::Reputation(0)
            );
            assert!(field.display(NativeValue::AbilityRaw(180)).is_err());
        }
    }

    #[test]
    fn fatigue_zero_is_writable_but_uninitialized_height_is_never_admitted() {
        let fatigue = inspect(EditField::Fatigue, json!(0), Some(0));
        let intent = request(
            EditField::Fatigue,
            EditValue::Fatigue(0),
            EditValue::Fatigue(-500),
        );
        assert!(checked_plan(&fatigue, &context(EditField::Fatigue), &intent).is_ok());
        let pending = entry(
            intent,
            NativeValue::FatigueRaw(0),
            NativeValue::FatigueRaw(-500),
        );
        assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
        assert_eq!(apply_payload(&pending).unwrap()["requestedNative"], -500);
        for current in [0, 1, 149] {
            let raw = inspect(EditField::HeightCm, json!(current), Some(current));
            assert!(!raw.can_edit());
            let intent = request(
                EditField::HeightCm,
                EditValue::Centimetres(current as u16),
                EditValue::Centimetres(180),
            );
            assert!(checked_plan(&raw, &context(EditField::HeightCm), &intent).is_err());
        }
        let height = inspect(EditField::HeightCm, json!(180), Some(180));
        let valid = request(
            EditField::HeightCm,
            EditValue::Centimetres(180),
            EditValue::Centimetres(190),
        );
        assert!(checked_plan(&height, &context(EditField::HeightCm), &valid).is_ok());
        let bad = request(
            EditField::HeightCm,
            EditValue::Centimetres(180),
            EditValue::Centimetres(149),
        );
        assert!(checked_plan(&height, &context(EditField::HeightCm), &bad).is_err());
    }

    #[test]
    fn club_profile_requires_current_club_units_and_positive_editable_start() {
        for field in [
            EditField::ClubTrainingFacilities,
            EditField::ClubYouthFacilities,
            EditField::ClubYouthCoaching,
            EditField::ClubYouthRecruitment,
            EditField::ClubYouthImportance,
            EditField::ClubCorporateFacilities,
        ] {
            let inspected = inspect(field, json!(14), Some(14));
            let valid = request(
                field,
                EditValue::FacilityLevel(14),
                EditValue::FacilityLevel(15),
            );
            assert!(checked_plan(&inspected, &context(field), &valid).is_ok());
            let pending = entry(
                valid,
                NativeValue::FacilityLevelRaw(14),
                NativeValue::FacilityLevelRaw(15),
            );
            assert!(checked_readback(&pending, numeric_ack(&pending)).is_ok());
            let zero = inspect(field, json!(0), Some(0));
            assert!(!zero.can_edit());
            assert!(zero.validate(42, field, Some(999)).is_err());
            let mut fake = inspect(field, json!(14), Some(14));
            let Inspection::Numeric(ref mut numeric) = fake else {
                panic!()
            };
            numeric.forbidden_native_value = Some(0);
            assert!(fake.validate(42, field, Some(1871)).is_err());
        }
        let field = EditField::ClubReputation;
        let inspected = inspect(field, json!(8000), Some(8000));
        let valid = request(
            field,
            EditValue::Reputation(8000),
            EditValue::Reputation(8500),
        );
        assert!(checked_plan(&inspected, &context(field), &valid).is_ok());
        assert!(inspected.validate(42, field, None).is_err());
    }
}
