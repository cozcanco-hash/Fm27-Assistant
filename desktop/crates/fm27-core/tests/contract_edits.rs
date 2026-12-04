//! Contract units and journal boundaries only. No native/game call is made.
use fm27_core::{
    calendar_date::CalendarDate,
    edits::{
        AdapterPlan, EditContext, EditField, EditRequest, EditValue, NativeValue, VerifiedPlan,
    },
    policy::hidden_field,
};
use serde_json::json;

#[test]
fn player_wage_is_weekly_whole_gbp_and_keeps_its_player_identity() {
    let field = EditField::PlayerWeeklyWage;
    assert!(!field.is_club());
    assert!(hidden_field(field));
    assert_eq!(field.unit(), "weeklyWageGbp");
    for value in [0, 1, 1_000_000, i32::MAX] {
        assert_eq!(
            field.display(NativeValue::WeeklyWageGbpRaw(value)).unwrap(),
            EditValue::WeeklyWageGbp(value)
        );
    }
    for value in [0, -1, 1_000_001, i32::MAX] {
        assert!(field
            .validate_requested(EditValue::WeeklyWageGbp(value))
            .is_err());
    }
    for value in [1, 50_000, 1_000_000] {
        assert!(field
            .validate_requested(EditValue::WeeklyWageGbp(value))
            .is_ok());
    }
    assert!(field.display(NativeValue::MoneyGbpRaw(50000)).is_err());
    assert!(field.parse_display(&json!("50000")).is_err());
}

#[test]
fn calendar_date_plan_never_changes_the_preserved_time_or_accepts_timestamps() {
    let field = EditField::ContractEndDate;
    assert!(hidden_field(field));
    let before = CalendarDate::parse("2027-01-01").unwrap();
    let after = CalendarDate::parse("2028-01-01").unwrap();
    let raw_before = (2027 << 16) | (93 << 9) | 1;
    let raw_after = after.with_native_time(raw_before).unwrap();
    let request = EditRequest {
        context: EditContext {
            career_id: None,
            session_id: "a".repeat(32),
            native_context_id: "b".repeat(64),
            capture_revision: "fixture:revision".into(),
            player_uid: 42,
            club_id: None,
        },
        field,
        expected_before: EditValue::CalendarDate(before),
        requested_after: EditValue::CalendarDate(after),
    };
    let plan = AdapterPlan {
        request,
        native_before: NativeValue::CalendarDateRaw(raw_before),
        native_after: NativeValue::CalendarDateRaw(raw_after),
    };
    assert!(VerifiedPlan::from_adapter(plan.clone(), |_| Ok(())).is_ok());
    let altered = AdapterPlan {
        native_after: NativeValue::CalendarDateRaw(raw_after ^ (1 << 9)),
        ..plan
    };
    assert!(VerifiedPlan::from_adapter(altered, |_| Ok(())).is_err());
    assert_eq!(
        field.parse_display(&json!("2028-01-01")).unwrap(),
        EditValue::CalendarDate(after)
    );
    for value in [
        json!(20280101),
        json!("2028-01-01T00:00:00Z"),
        json!("2027-02-29"),
    ] {
        assert!(field.parse_display(&value).is_err());
    }
}
