//! Domain/transport fixtures only. Native game-type and current-height
//! eligibility remain fresh adapter obligations; no game code runs here.
use fm27_core::{
    edits::{EditField, EditValue, NativeValue},
    policy::hidden_field,
};
use serde_json::json;
#[test]
fn fatigue_is_signed_zero_valid_and_distinct_from_condition_percentage() {
    let field = EditField::Fatigue;
    assert!(hidden_field(field));
    assert_eq!(field.unit(), "fatigue");
    for value in [-500, -250, 0, 1000] {
        assert_eq!(
            field.display(NativeValue::FatigueRaw(value)).unwrap(),
            EditValue::Fatigue(value)
        );
        assert!(field.validate_requested(EditValue::Fatigue(value)).is_ok());
    }
    for value in [-501, 1001] {
        assert!(field.display(NativeValue::FatigueRaw(value)).is_err());
    }
    assert!(field.validate(EditValue::ConditionPercent(50)).is_err());
    assert!(field.display(NativeValue::ConditionRaw(5000)).is_err());
    assert_eq!(
        field.parse_display(&json!(-500)).unwrap(),
        EditValue::Fatigue(-500)
    );
    assert!(field.parse_display(&json!("-500")).is_err());
}
#[test]
fn height_preserves_uninitialized_raw_read_but_new_intents_require_proved_centimetres() {
    let field = EditField::HeightCm;
    assert!(!hidden_field(field));
    assert_eq!(field.unit(), "centimetres");
    for value in [0, 149, 150, 212] {
        assert_eq!(
            field.display(NativeValue::CentimetresRaw(value)).unwrap(),
            EditValue::Centimetres(value as u16)
        );
    }
    for value in [0, 149, 213] {
        assert!(field
            .validate_requested(EditValue::Centimetres(value))
            .is_err());
    }
    for value in [150, 180, 212] {
        assert!(field
            .validate_requested(EditValue::Centimetres(value))
            .is_ok());
    }
    assert!(field.display(NativeValue::CentimetresRaw(-180)).is_err());
    assert!(field.display(NativeValue::ReputationRaw(180)).is_err());
    assert!(EditField::PositionStriker
        .validate_requested(EditValue::PositionProficiency(0))
        .is_err());
    assert!(EditField::CurrentReputation
        .validate_requested(EditValue::Reputation(0))
        .is_err());
}

#[test]
fn match_sharpness_uses_its_own_percent_unit_and_exact_raw_rounding() {
    let field = EditField::MatchSharpnessPercent;
    assert!(!hidden_field(field));
    assert_eq!(field.unit(), "sharpnessPercent");
    for (raw, display) in [
        (0, 1),
        (1, 1),
        (49, 1),
        (9740, 97),
        (9750, 98),
        (10000, 100),
    ] {
        assert_eq!(
            field.display(NativeValue::SharpnessRaw(raw)).unwrap(),
            EditValue::SharpnessPercent(display)
        );
    }
    for value in [0, 101] {
        assert!(field
            .validate_requested(EditValue::SharpnessPercent(value))
            .is_err());
    }
    for raw in [-1, 10001] {
        assert!(field.display(NativeValue::SharpnessRaw(raw)).is_err());
    }
    assert!(field.display(NativeValue::ConditionRaw(9740)).is_err());
    assert!(field.validate(EditValue::ConditionPercent(97)).is_err());
    assert_eq!(
        field.parse_display(&json!(97)).unwrap(),
        EditValue::SharpnessPercent(97)
    );
    assert!(field.parse_display(&json!("97")).is_err());
}

#[test]
fn hidden_morale_level_is_not_a_snapshot_percentage_or_attribute_and_zero_is_read_only() {
    let field = EditField::Morale;
    assert!(hidden_field(field));
    assert_eq!(field.unit(), "moraleLevel");
    for raw in [0, 1, 18, 20] {
        assert_eq!(
            field.display(NativeValue::MoraleRaw(raw)).unwrap(),
            EditValue::MoraleLevel(raw as u8)
        );
    }
    assert!(field.validate_requested(EditValue::MoraleLevel(0)).is_err());
    assert!(field
        .validate_requested(EditValue::MoraleLevel(21))
        .is_err());
    assert!(field.validate_requested(EditValue::MoraleLevel(20)).is_ok());
    assert!(field.display(NativeValue::MoraleRaw(-1)).is_err());
    assert!(field.display(NativeValue::MoraleRaw(21)).is_err());
    assert!(field.display(NativeValue::AttributeRaw(20)).is_err());
    assert!(field.validate(EditValue::ConditionPercent(20)).is_err());
    assert!(field.validate(EditValue::Attribute(20)).is_err());
    assert!(field.parse_display(&json!("20")).is_err());
}
