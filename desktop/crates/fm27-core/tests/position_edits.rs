//! Domain/transport fixtures only. No native transition is admitted here.
use fm27_core::edits::{EditField, EditValue, NativeValue};
use serde_json::json;
#[test]
fn positions_use_a_distinct_zero_preserving_unit_and_never_reuse_speed_or_coarse_positions() {
    let keys = [
        "positionGoalkeeper",
        "positionDefenderLeft",
        "positionDefenderCentre",
        "positionDefenderRight",
        "positionDefensiveMidfielder",
        "positionWingBackLeft",
        "positionWingBackRight",
        "positionMidfielderLeft",
        "positionMidfielderCentre",
        "positionMidfielderRight",
        "positionAttackingMidfielderLeft",
        "positionAttackingMidfielderCentre",
        "positionAttackingMidfielderRight",
        "positionStriker",
    ];
    for key in keys {
        let field: EditField = serde_json::from_value(json!(key)).unwrap();
        assert_eq!(field.name(), key);
        assert!(field.is_position());
        assert!(!field.is_attribute());
        assert!(!field.is_club());
        assert_eq!(field.unit(), "positionProficiency");
        for value in [0, 1, 20] {
            assert_eq!(
                field
                    .display(NativeValue::PositionProficiencyRaw(value))
                    .unwrap(),
                EditValue::PositionProficiency(value as u8)
            );
        }
        for value in [-1, 21, 32767] {
            assert!(field
                .display(NativeValue::PositionProficiencyRaw(value))
                .is_err());
        }
        assert!(field.validate(EditValue::Attribute(15)).is_err());
        assert!(field.display(NativeValue::AttributeRaw(15)).is_err());
        assert!(field.validate(EditValue::PositionProficiency(21)).is_err());
    }
    assert!(!EditField::Pace.is_position());
    assert_ne!(EditField::PositionStriker, EditField::Pace);
    assert!(EditField::Pace
        .display(NativeValue::PositionProficiencyRaw(18))
        .is_err());
}
