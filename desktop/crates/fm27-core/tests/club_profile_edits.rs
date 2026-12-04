//! Closed facility/reputation domain fixtures only, no native game calls.
//! Native current/live-copy/mode predicates remain the adapter's obligation.
use fm27_core::{
    edits::{EditField, EditValue, NativeValue},
    policy::hidden_field,
};
#[test]
fn club_profile_fields_are_scoped_hidden_and_distinct_from_money_or_player_attributes() {
    for field in [
        EditField::ClubTrainingFacilities,
        EditField::ClubYouthFacilities,
        EditField::ClubYouthCoaching,
        EditField::ClubYouthRecruitment,
        EditField::ClubYouthImportance,
        EditField::ClubCorporateFacilities,
    ] {
        assert!(field.is_club());
        assert!(field.is_facility());
        assert!(hidden_field(field));
        assert!(!field.is_attribute());
        assert_eq!(field.unit(), "facilityLevel");
        for value in [1, 20] {
            assert!(field
                .validate_requested(EditValue::FacilityLevel(value))
                .is_ok());
        }
        for value in [-1, 0, 21] {
            assert!(field
                .validate_requested(EditValue::FacilityLevel(value))
                .is_err());
        }
        assert!(field.display(NativeValue::AttributeRaw(15)).is_err());
        assert!(field.validate(EditValue::MoneyGbp(15)).is_err());
        assert_eq!(
            field.display(NativeValue::FacilityLevelRaw(0)).unwrap(),
            EditValue::FacilityLevel(0)
        );
        let negative = field.display(NativeValue::FacilityLevelRaw(-1));
        assert_eq!(
            negative.is_ok(),
            !matches!(
                field,
                EditField::ClubTrainingFacilities | EditField::ClubCorporateFacilities
            )
        );
    }
    let field = EditField::ClubReputation;
    assert!(field.is_club());
    assert!(field.is_reputation());
    assert!(hidden_field(field));
    assert_eq!(field.unit(), "reputation");
    assert_eq!(
        field.display(NativeValue::ReputationRaw(10000)).unwrap(),
        EditValue::Reputation(10000)
    );
    assert!(field.validate_requested(EditValue::Reputation(0)).is_err());
}
