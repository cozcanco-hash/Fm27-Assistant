//! Finite Staff scalar semantics. A field derives its units, bounds and Undo
//! scope; callers cannot reinterpret reputation as an ability or choose units.
//! This registry supplies no native membership, model or dispatch authority.
use crate::{
    staff_edits::{StaffAbilityField, StaffUndoScope},
    Error, Result,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffScalarField {
    CurrentAbility,
    PotentialAbility,
    CurrentReputation,
    HomeReputation,
    WorldReputation,
    CoachingAttacking,
    CoachingDefending,
    CoachingFitness,
    JudgingPlayerAbility,
    JudgingPlayerPotential,
    AnalysingData,
    CoachingGoalkeeping,
    JudgingStaffAbility,
    Motivating,
    PeopleManagement,
    CoachingPossession,
    CoachingSetPieces,
    CoachingTactical,
    CoachingTechnical,
    Determination,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffScalarUnit {
    Ability,
    RawReputation,
    Attribute,
}
/// Explicit opt-in for new observations. Missing historical metadata retains
/// the original exact5x codec; no old journal row is silently upgraded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffEndpointCodec {
    PositiveStoredAttribute,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffWriteKind {
    #[default]
    NormalModelSetter,
    OriginalAttributeByte,
}
impl StaffWriteKind {
    pub const fn is_normal(self) -> bool {
        matches!(self, Self::NormalModelSetter)
    }
    pub const fn is_normal_ref(&self) -> bool {
        self.is_normal()
    }
}
/// Trusted adapter data persisted with the pending intent before Native entry.
/// This record carries exact endpoints, never native access authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffNativeEndpoints {
    pub codec: StaffEndpointCodec,
    pub before: i16,
    pub after: i16,
    pub write_kind: StaffWriteKind,
}
impl StaffNativeEndpoints {
    pub fn validate(self, field: StaffScalarField, before: u16, after: u16) -> Result<()> {
        if field.decode_observed(self.before, Some(self.codec)).ok() != Some(before)
            || field.decode_observed(self.after, Some(self.codec)).ok() != Some(after)
            || before == after
            || match self.write_kind {
                StaffWriteKind::NormalModelSetter => {
                    field.encode_native(after).ok() != Some(self.after)
                }
                StaffWriteKind::OriginalAttributeByte => {
                    field.encode_native(before).ok() != Some(self.before) || self.after % 5 == 0
                }
            }
        {
            return Err(Error::Invalid(
                "Personel işleminin kesin yerel uç değerleri veya geri alma yolu geçersiz.".into(),
            ));
        }
        Ok(())
    }
}
impl StaffScalarField {
    pub const ALL: [Self; 20] = [
        Self::CurrentAbility,
        Self::PotentialAbility,
        Self::CurrentReputation,
        Self::HomeReputation,
        Self::WorldReputation,
        Self::CoachingAttacking,
        Self::CoachingDefending,
        Self::CoachingFitness,
        Self::JudgingPlayerAbility,
        Self::JudgingPlayerPotential,
        Self::AnalysingData,
        Self::CoachingGoalkeeping,
        Self::JudgingStaffAbility,
        Self::Motivating,
        Self::PeopleManagement,
        Self::CoachingPossession,
        Self::CoachingSetPieces,
        Self::CoachingTactical,
        Self::CoachingTechnical,
        Self::Determination,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::CurrentAbility => "currentAbility",
            Self::PotentialAbility => "potentialAbility",
            Self::CurrentReputation => "currentReputation",
            Self::HomeReputation => "homeReputation",
            Self::WorldReputation => "worldReputation",
            Self::CoachingAttacking => "coachingAttacking",
            Self::CoachingDefending => "coachingDefending",
            Self::CoachingFitness => "coachingFitness",
            Self::JudgingPlayerAbility => "judgingPlayerAbility",
            Self::JudgingPlayerPotential => "judgingPlayerPotential",
            Self::AnalysingData => "analysingData",
            Self::CoachingGoalkeeping => "coachingGoalkeeping",
            Self::JudgingStaffAbility => "judgingStaffAbility",
            Self::Motivating => "motivating",
            Self::PeopleManagement => "peopleManagement",
            Self::CoachingPossession => "coachingPossession",
            Self::CoachingSetPieces => "coachingSetPieces",
            Self::CoachingTactical => "coachingTactical",
            Self::CoachingTechnical => "coachingTechnical",
            Self::Determination => "determination",
        }
    }
    pub const fn ability_field(self) -> Option<StaffAbilityField> {
        match self {
            Self::CurrentAbility => Some(StaffAbilityField::CurrentAbility),
            Self::PotentialAbility => Some(StaffAbilityField::PotentialAbility),
            Self::CurrentReputation | Self::HomeReputation | Self::WorldReputation => None,
            Self::CoachingAttacking
            | Self::CoachingDefending
            | Self::CoachingFitness
            | Self::JudgingPlayerAbility
            | Self::JudgingPlayerPotential
            | Self::AnalysingData
            | Self::CoachingGoalkeeping
            | Self::JudgingStaffAbility
            | Self::Motivating
            | Self::PeopleManagement
            | Self::CoachingPossession
            | Self::CoachingSetPieces
            | Self::CoachingTactical
            | Self::CoachingTechnical
            | Self::Determination => None,
        }
    }
    pub const fn unit(self) -> StaffScalarUnit {
        match self {
            Self::CurrentAbility | Self::PotentialAbility => StaffScalarUnit::Ability,
            Self::CurrentReputation | Self::HomeReputation | Self::WorldReputation => {
                StaffScalarUnit::RawReputation
            }
            Self::CoachingAttacking
            | Self::CoachingDefending
            | Self::CoachingFitness
            | Self::JudgingPlayerAbility
            | Self::JudgingPlayerPotential
            | Self::AnalysingData
            | Self::CoachingGoalkeeping
            | Self::JudgingStaffAbility
            | Self::Motivating
            | Self::PeopleManagement
            | Self::CoachingPossession
            | Self::CoachingSetPieces
            | Self::CoachingTactical
            | Self::CoachingTechnical
            | Self::Determination => StaffScalarUnit::Attribute,
        }
    }
    pub const fn minimum(self) -> u16 {
        1
    }
    pub const fn maximum(self) -> u16 {
        match self.unit() {
            StaffScalarUnit::Ability => 200,
            StaffScalarUnit::RawReputation => 10_000,
            StaffScalarUnit::Attribute => 20,
        }
    }
    pub const fn contains(self, value: u16) -> bool {
        value >= self.minimum() && value <= self.maximum()
    }
    /// Fixed codec for the Native adapter's exact scaled subset. This does
    /// not authorize a native mode, getter, target or setter. Native must
    /// independently attest its actual scaled-mode flag, contract role and
    /// divisible-by-five old raw cell before either endpoint can be used.
    pub const fn native_factor(self) -> u16 {
        match self.unit() {
            StaffScalarUnit::Attribute => 5,
            _ => 1,
        }
    }
    pub fn encode_native(self, value: u16) -> Result<i16> {
        if !self.contains(value) {
            return Err(Error::Invalid(
                "Personel değeri seçilen alanın sınırları dışında.".into(),
            ));
        }
        value
            .checked_mul(self.native_factor())
            .and_then(|value| i16::try_from(value).ok())
            .ok_or_else(|| Error::Invalid("Personel değerinin sabit yerel birimi geçersiz.".into()))
    }
    pub fn decode_native(self, value: i16) -> Result<u16> {
        let value = u16::try_from(value).map_err(|_| {
            Error::Invalid("Personelin yerel değeri desteklenen pozitif aralıkta değil.".into())
        })?;
        let factor = self.native_factor();
        if !value.is_multiple_of(factor) || !self.contains(value / factor) {
            return Err(Error::Invalid(
                "Personelin yerel değeri kesin birim dönüşümüyle geri alınamıyor.".into(),
            ));
        }
        Ok(value / factor)
    }
    pub fn decode_observed(self, value: i16, codec: Option<StaffEndpointCodec>) -> Result<u16> {
        match codec {
            None => self.decode_native(value),
            Some(StaffEndpointCodec::PositiveStoredAttribute) => {
                if self.unit() != StaffScalarUnit::Attribute || !(1..=100).contains(&value) {
                    return Err(Error::Invalid(
                        "Personelin hassas saklanan değeri desteklenen özellik aralığında değil."
                            .into(),
                    ));
                }
                Ok(((value + 2) / 5).clamp(1, 20) as u16)
            }
        }
    }
    pub const fn undo_scope(self) -> StaffUndoScope {
        match self.unit() {
            StaffScalarUnit::Ability => StaffUndoScope::StaffAbilityFieldsOnly,
            StaffScalarUnit::RawReputation => StaffUndoScope::StaffReputationFieldsOnly,
            StaffScalarUnit::Attribute => StaffUndoScope::StaffAttributeFieldsOnly,
        }
    }
    pub const fn workflow_note(self) -> &'static str {
        match self.unit(){
            StaffScalarUnit::Ability=>"Geri alma yalnız personelin CA/PA değerlerini geri yükler; oyunun denetim geçmişini silmez.",
            StaffScalarUnit::RawReputation=>"Geri alma yalnız personelin itibar değerini geri yükler; oyunun denetim geçmişini silmez.",
            StaffScalarUnit::Attribute=>"Geri alma yalnız seçilen personel özelliğini geri yükler; oyunun denetim geçmişini silmez.",
        }
    }
}
impl From<StaffAbilityField> for StaffScalarField {
    fn from(value: StaffAbilityField) -> Self {
        match value {
            StaffAbilityField::CurrentAbility => Self::CurrentAbility,
            StaffAbilityField::PotentialAbility => Self::PotentialAbility,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positive_observation_preserves_finer_raw_values_without_relaxing_legacy_codec() {
        for field in StaffScalarField::ALL {
            for raw in 1i16..=100 {
                let observed =
                    field.decode_observed(raw, Some(StaffEndpointCodec::PositiveStoredAttribute));
                if field.unit() == StaffScalarUnit::Attribute {
                    assert_eq!(observed.unwrap(), ((raw + 2) / 5).clamp(1, 20) as u16);
                    assert_eq!(field.decode_native(raw).is_ok(), raw % 5 == 0);
                } else {
                    assert!(observed.is_err());
                }
            }
        }
        let field = StaffScalarField::Motivating;
        for raw in [-128, -1, 0, 101, 127, 255] {
            assert!(field
                .decode_observed(raw, Some(StaffEndpointCodec::PositiveStoredAttribute))
                .is_err());
        }
        assert_eq!(
            field
                .decode_observed(87, Some(StaffEndpointCodec::PositiveStoredAttribute))
                .unwrap(),
            17
        );
        assert_eq!(
            field
                .decode_observed(88, Some(StaffEndpointCodec::PositiveStoredAttribute))
                .unwrap(),
            18
        );
        assert_eq!(field.encode_native(17).unwrap(), 85);
    }
    #[test]
    fn scalar_units_bounds_and_scope_are_derived_without_expanding_ability_fields() {
        for field in StaffScalarField::ALL {
            let (maximum, scope) = match field.unit() {
                StaffScalarUnit::Ability => (200, StaffUndoScope::StaffAbilityFieldsOnly),
                StaffScalarUnit::RawReputation => {
                    (10_000, StaffUndoScope::StaffReputationFieldsOnly)
                }
                StaffScalarUnit::Attribute => (20, StaffUndoScope::StaffAttributeFieldsOnly),
            };
            assert_eq!(field.maximum(), maximum);
            assert_eq!(field.undo_scope(), scope);
            assert!(!field.contains(0));
            assert!(field.contains(1));
            assert!(field.contains(field.maximum()));
            assert!(!field.contains(field.maximum() + 1));
            assert_eq!(serde_json::to_value(field).unwrap(), field.key());
        }
        for field in [
            StaffScalarField::CurrentReputation,
            StaffScalarField::HomeReputation,
            StaffScalarField::WorldReputation,
        ] {
            assert!(
                serde_json::from_str::<StaffAbilityField>(&format!("\"{}\"", field.key())).is_err()
            );
            assert_eq!(field.ability_field(), None);
        }
        assert!(serde_json::from_str::<StaffScalarField>("\"coachingTechnique\"").is_err());
    }
    #[test]
    fn attribute_codec_is_exact_scaled_and_cannot_round_or_admit_unscaled_values() {
        for field in StaffScalarField::ALL {
            assert!(field.encode_native(0).is_err());
            assert!(field.encode_native(field.maximum() + 1).is_err());
            for visible in [1, field.maximum()] {
                let raw = field.encode_native(visible).unwrap();
                assert_eq!(raw, i16::try_from(visible * field.native_factor()).unwrap());
                assert_eq!(field.decode_native(raw).unwrap(), visible);
            }
            if field.unit() == StaffScalarUnit::Attribute {
                assert_eq!(field.ability_field(), None);
                for visible in 1..=20 {
                    let raw = i16::try_from(visible * 5).unwrap();
                    assert_eq!(field.encode_native(visible).unwrap(), raw);
                    assert_eq!(field.decode_native(raw).unwrap(), visible);
                }
                for raw in 1u16..=100 {
                    assert_eq!(
                        field.decode_native(i16::try_from(raw).unwrap()).is_ok(),
                        raw.is_multiple_of(5)
                    );
                }
                for raw in [-1, 0, 1, 4, 17, 87, 99, 101] {
                    assert!(field.decode_native(raw).is_err());
                }
                assert_eq!(field.decode_native(100).unwrap(), 20);
            } else {
                assert_eq!(field.native_factor(), 1);
            }
        }
    }
    #[test]
    fn expanded_staff_registry_has_exact_intent_keys_and_no_native_or_player_aliases() {
        let new_fields = [
            (StaffScalarField::AnalysingData, "analysingData"),
            (StaffScalarField::CoachingGoalkeeping, "coachingGoalkeeping"),
            (StaffScalarField::JudgingStaffAbility, "judgingStaffAbility"),
            (StaffScalarField::Motivating, "motivating"),
            (StaffScalarField::PeopleManagement, "peopleManagement"),
            (StaffScalarField::CoachingPossession, "coachingPossession"),
            (StaffScalarField::CoachingSetPieces, "coachingSetPieces"),
            (StaffScalarField::CoachingTactical, "coachingTactical"),
            (StaffScalarField::CoachingTechnical, "coachingTechnical"),
            (StaffScalarField::Determination, "determination"),
        ];
        assert_eq!(StaffScalarField::ALL.len(), 20);
        let keys: std::collections::BTreeSet<_> = StaffScalarField::ALL
            .into_iter()
            .map(StaffScalarField::key)
            .collect();
        assert_eq!(keys.len(), 20);
        for (field, key) in new_fields {
            assert!(StaffScalarField::ALL.contains(&field));
            assert_eq!(field.key(), key);
            assert_eq!(serde_json::to_value(field).unwrap(), key);
            assert_eq!(
                serde_json::from_value::<StaffScalarField>(serde_json::json!(key)).unwrap(),
                field
            );
            assert_eq!(field.unit(), StaffScalarUnit::Attribute);
            assert_eq!(field.undo_scope(), StaffUndoScope::StaffAttributeFieldsOnly);
            assert!(serde_json::from_value::<StaffAbilityField>(serde_json::json!(key)).is_err());
        }
        for excluded in [
            "goalkeepingCoaching",
            "possession",
            "setPieces",
            "tactical",
            "technical",
            "coachingGoalkeepingShotStopping",
            "authority",
            "workingWithYoungsters",
            "adaptability",
            "tacticalKnowledge",
            "physiotherapy",
            "sportsScience",
            "negotiating",
            "Npgs",
            "4e706773",
            "personUid",
            "playerUid",
        ] {
            assert!(
                serde_json::from_value::<StaffScalarField>(serde_json::json!(excluded)).is_err()
            );
        }
    }
}
