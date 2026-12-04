//! Raw reputation units/policy fixtures only; visible game stars are not these
//! values and no native writer is admitted or executed by this test source.
use fm27_core::{
    edits::{EditField, EditValue, NativeValue},
    policy::{hidden_field, WorkspacePolicyChange},
    Store,
};
#[test]
fn raw_reputation_is_distinct_from_stars_ability_and_attributes_and_requires_hidden_mode() {
    for field in [
        EditField::CurrentReputation,
        EditField::HomeReputation,
        EditField::WorldReputation,
    ] {
        assert!(field.is_reputation());
        assert!(!field.is_attribute());
        assert!(!field.is_position());
        assert!(!field.is_club());
        assert!(hidden_field(field));
        assert_eq!(field.unit(), "reputation");
        for value in [0, 1, 10000] {
            assert_eq!(
                field.display(NativeValue::ReputationRaw(value)).unwrap(),
                EditValue::Reputation(value as u16)
            );
        }
        for value in [-1, 10001, 32767] {
            assert!(field.display(NativeValue::ReputationRaw(value)).is_err());
        }
        for value in [
            EditValue::Ability(180),
            EditValue::Attribute(18),
            EditValue::PositionProficiency(18),
        ] {
            assert!(field.validate(value).is_err());
        }
        assert!(field.display(NativeValue::AbilityRaw(180)).is_err());
        let mut store = Store::memory().unwrap();
        assert!(store.require_editor_for(field).is_err());
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: false,
            })
            .unwrap();
        assert!(store.require_editor_for(field).is_err());
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: true,
            })
            .unwrap();
        assert!(store.require_editor_for(field).is_ok());
    }
}
