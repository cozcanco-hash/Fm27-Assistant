//! The first staff domain is an observed, read-only membership list.
//!
//! Evidence: fm27-staff-membership-20261108/TYPED-READ-BOUNDARY.md. The ordinary
//! current Team's StaffAllList is a deduplicated Club aggregate; membership
//! does not establish employment, a NonPlayer subtype or permission to edit.
//! This module defines the closed read surface; native reading and in-game
//!delivery belong to trusted adapters. There is no persistence, AI or writer.
use crate::{policy::WorkspacePolicy, Error, Result, Source, Store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MAX_STAFF_MEMBERS: usize = 256;
pub const MAX_STAFF_BYTES: usize = 128 * 1024;
pub const MAX_STAFF_NAME_BYTES: usize = 256;
pub const MAX_STAFF_NAME_CHARS: usize = 120;
pub const MAX_STAFF_SEARCH_BYTES: usize = 256;
pub const MAX_STAFF_PAGE_SIZE: usize = 25;

fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
fn uid(value: u32) -> bool {
    value != 0 && value <= i32::MAX as u32
}
fn label(value: &str, bytes: usize, characters: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= bytes
        && value.chars().count() <= characters
        && !value.chars().any(char::is_control)
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A positive independently observed Person UniqueId, never a database index
/// or packed dref. The numerical range cannot prove that provenance: the
/// future adapter must resolve UniqueId independently for every actual member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct StaffPersonUid(u32);
impl StaffPersonUid {
    pub fn get(self) -> u32 {
        self.0
    }
}
impl TryFrom<u32> for StaffPersonUid {
    type Error = Error;
    fn try_from(value: u32) -> Result<Self> {
        if !uid(value) {
            return Err(invalid("Personelin bağımsız kişi kimliği geçersiz."));
        }
        Ok(Self(value))
    }
}
impl From<StaffPersonUid> for u32 {
    fn from(value: StaffPersonUid) -> Self {
        value.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffMembershipSource {
    CurrentTeamStaffAllList,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffMembershipScope {
    OrdinaryReturnedClubAggregate,
}

/// Host/session/world/capture identity, not a persistent career identifier.
/// The trusted host supplies these values from its current admitted capture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffContext {
    pub host_instance: String,
    pub session_id: String,
    pub context_fingerprint: String,
    pub capture_revision: String,
    pub workspace_scope: String,
    pub manager_uid: u32,
    pub team_uid: u32,
    pub club_uid: u32,
}
impl StaffContext {
    pub fn validate(&self) -> Result<()> {
        if !label(&self.host_instance, 128, 128)
            || !hex(&self.session_id, 32)
            || !hex(&self.context_fingerprint, 64)
            || !label(&self.capture_revision, 128, 128)
            || !label(&self.workspace_scope, 128, 128)
            || !uid(self.manager_uid)
            || !uid(self.team_uid)
            || !uid(self.club_uid)
        {
            return Err(invalid("Personel gözleminin güncel oyun bağlamı geçersiz."));
        }
        Ok(())
    }
}

/// Only these three row facts have an initial read boundary. Classification,
/// role, employment, CA/PA, reputation and attributes remain unknown; they are
/// neither defaulted nor copied from Player fields. No arbitrary extra map can
/// bypass this closed surface or survive a later disclosure-policy change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffMember {
    pub person_uid: StaffPersonUid,
    pub name: String,
    pub membership_ordinal: u16,
}
impl StaffMember {
    fn validate(&self) -> Result<()> {
        if !label(&self.name, MAX_STAFF_NAME_BYTES, MAX_STAFF_NAME_CHARS)
            || usize::from(self.membership_ordinal) >= MAX_STAFF_MEMBERS
        {
            return Err(invalid(
                "Personelin gözlenen adı veya üyelik sırası geçersiz.",
            ));
        }
        Ok(())
    }
}

/// An untrusted data shape only. Successful parsing or validation establishes
/// no live origin, complete native membership, employment or write authority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffMembership {
    pub source: StaffMembershipSource,
    pub membership_scope: StaffMembershipScope,
    pub context: StaffContext,
    pub members: Vec<StaffMember>,
}
impl StaffMembership {
    pub fn validate(&self) -> Result<()> {
        self.context.validate()?;
        if self.members.len() > MAX_STAFF_MEMBERS {
            return Err(invalid(
                "Personel üyeliği en fazla256 gözlenen kişi içerebilir.",
            ));
        }
        let mut seen = BTreeSet::new();
        for (ordinal, member) in self.members.iter().enumerate() {
            member.validate()?;
            if usize::from(member.membership_ordinal) != ordinal || !seen.insert(member.person_uid)
            {
                return Err(invalid(
                    "Personel üyeliği eksik, yinelenmiş veya sırası değişmiş; kısmi liste gösterilmedi.",
                ));
            }
        }
        Ok(())
    }
}

/// Bound bytes before serde allocates a collection. This parser never admits
/// an imported/caller-produced list as a new live observation.
pub fn parse_membership(bytes: &[u8]) -> Result<StaffMembership> {
    if bytes.len() > MAX_STAFF_BYTES {
        return Err(invalid("Personel gözlemi boyut sınırını aşıyor."));
    }
    let membership: StaffMembership = serde_json::from_slice(bytes)?;
    membership.validate()?;
    Ok(membership)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffSort {
    #[default]
    MembershipOrder,
    Name,
    PersonUid,
}
fn default_limit() -> usize {
    MAX_STAFF_PAGE_SIZE
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person_uid: Option<StaffPersonUid>,
    #[serde(default)]
    pub sort: StaffSort,
    #[serde(default)]
    pub descending: bool,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
impl Default for StaffQuery {
    fn default() -> Self {
        Self {
            search: None,
            person_uid: None,
            sort: StaffSort::default(),
            descending: false,
            offset: 0,
            limit: default_limit(),
        }
    }
}
impl StaffQuery {
    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_STAFF_PAGE_SIZE).contains(&self.limit)
            || self.offset > MAX_STAFF_MEMBERS
            || self
                .search
                .as_ref()
                .is_some_and(|text| !label(text, MAX_STAFF_SEARCH_BYTES, MAX_STAFF_NAME_CHARS))
        {
            return Err(invalid("Personel araması veya sayfa aralığı geçersiz."));
        }
        Ok(())
    }
}

/// The in-game page supplies only its current roster revision and a bounded
///public query. The host alone selects and authenticates the live source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StaffRequest {
    pub roster_revision: String,
    #[serde(default)]
    pub query: StaffQuery,
    #[serde(default)]
    pub refresh: bool,
}
impl StaffRequest {
    pub fn validate(&self) -> Result<()> {
        if !label(&self.roster_revision, 128, 128) {
            return Err(invalid("Personel isteğinin güncel kadro kimliği geçersiz."));
        }
        self.query.validate()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StaffUnavailableReason {
    NativeReadAdapterUnavailable,
    StaffDetailsUnproven,
    HiddenStaffDetailsUnavailable,
    ReadOnlyDomain,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffCapability {
    available: bool,
    reason: Option<StaffUnavailableReason>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffCapabilities {
    membership_read: StaffCapability,
    details: StaffCapability,
    hidden_information: StaffCapability,
    editing: StaffCapability,
}
impl StaffCapabilities {
    fn for_membership(observed: bool) -> Self {
        let unavailable = |reason| StaffCapability {
            available: false,
            reason: Some(reason),
        };
        Self {
            membership_read: if observed {
                StaffCapability {
                    available: true,
                    reason: None,
                }
            } else {
                unavailable(StaffUnavailableReason::NativeReadAdapterUnavailable)
            },
            details: unavailable(StaffUnavailableReason::StaffDetailsUnproven),
            hidden_information: unavailable(StaffUnavailableReason::HiddenStaffDetailsUnavailable),
            editing: unavailable(StaffUnavailableReason::ReadOnlyDomain),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffPage {
    pub source: StaffMembershipSource,
    pub membership_scope: StaffMembershipScope,
    pub context: StaffContext,
    pub workspace_policy: WorkspacePolicy,
    pub members: Vec<StaffMember>,
    /// Total matching members of this observed aggregate, not a Team-only
    /// staff count or evidence of current employment.
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StaffView {
    Unavailable {
        capabilities: StaffCapabilities,
    },
    Observed {
        page: Box<StaffPage>,
        capabilities: StaffCapabilities,
    },
}
impl StaffView {
    /// Truthful current default until the real membership adapter is wired.
    /// No empty observed list, fictional staff or seeded values are returned.
    pub fn unavailable() -> Self {
        Self::Unavailable {
            capabilities: StaffCapabilities::for_membership(false),
        }
    }
}

/// Not deserializable and not a write token. Only the trusted host's future
/// adapter callback can attest actual full membership/UID resolution and
/// before/after current load ownership. A JSON field cannot supply that proof.
pub struct VerifiedStaffMembership {
    membership: StaffMembership,
    policy: WorkspacePolicy,
}
impl VerifiedStaffMembership {
    fn from_adapter(
        membership: StaffMembership,
        expected: &StaffContext,
        policy: &WorkspacePolicy,
        verify_live: impl FnOnce(&StaffMembership) -> Result<()>,
    ) -> Result<Self> {
        membership.validate()?;
        expected.validate()?;
        validate_policy(policy)?;
        if membership.context != *expected || policy.scope != expected.workspace_scope {
            return Err(invalid(
                "Personel okuması güncel oyun ve bilgi tercihleriyle eşleşmiyor.",
            ));
        }
        verify_live(&membership)?;
        Ok(Self {
            membership,
            policy: policy.clone(),
        })
    }

    /// Current context and policy come from the trusted host/Store, never
    /// echoed UI input. Any rotation, capture or disclosure change invalidates
    /// retained pages. Hidden ON adds no unobserved details or editing power.
    fn page(
        &self,
        current: &StaffContext,
        policy: &WorkspacePolicy,
        query: &StaffQuery,
    ) -> Result<StaffView> {
        current.validate()?;
        validate_policy(policy)?;
        query.validate()?;
        if self.membership.context != *current || self.policy != *policy {
            return Err(invalid(
                "Oyun veya bilgi tercihleri değişti; personel listesini yeniden oku.",
            ));
        }
        let search = query.search.as_ref().map(|text| search_key(text.trim()));
        let mut members: Vec<_> = self
            .membership
            .members
            .iter()
            .filter(|member| {
                query.person_uid.is_none_or(|uid| member.person_uid == uid)
                    && search
                        .as_ref()
                        .is_none_or(|text| search_key(&member.name).contains(text))
            })
            .collect();
        members.sort_by(|a, b| {
            let order = match query.sort {
                StaffSort::MembershipOrder => a.membership_ordinal.cmp(&b.membership_ordinal),
                StaffSort::Name => search_key(&a.name).cmp(&search_key(&b.name)),
                StaffSort::PersonUid => a.person_uid.cmp(&b.person_uid),
            };
            let order = if query.descending {
                order.reverse()
            } else {
                order
            };
            order.then_with(|| a.membership_ordinal.cmp(&b.membership_ordinal))
        });
        let total = members.len();
        let members = members
            .into_iter()
            .skip(query.offset)
            .take(query.limit)
            .cloned()
            .collect();
        Ok(StaffView::Observed {
            page: Box::new(StaffPage {
                source: self.membership.source,
                membership_scope: self.membership.membership_scope,
                context: current.clone(),
                workspace_policy: policy.clone(),
                members,
                total,
                offset: query.offset,
                limit: query.limit,
            }),
            capabilities: StaffCapabilities::for_membership(true),
        })
    }
}
impl Store {
    fn require_staff_context(&self, current: &StaffContext) -> Result<()> {
        self.require_current_observation()?;
        current.validate()?;
        if self.snapshot().source != Source::Live
            || current.capture_revision != self.roster_revision()
            || current.workspace_scope != self.workspace_policy().scope
        {
            return Err(invalid(
                "Personel listesi için güncel doğrulanmış canlı oyun kadrosu gerekli.",
            ));
        }
        Ok(())
    }

    /// The host adapter must authenticate the real peer/session, exact
    /// current manager/Team/Club, complete ordered list and independent Person
    /// UIDs before this callback can attest them.
    pub fn admit_staff_membership(
        &self,
        membership: StaffMembership,
        current: &StaffContext,
        verify_live: impl FnOnce(&StaffMembership) -> Result<()>,
    ) -> Result<VerifiedStaffMembership> {
        self.require_staff_context(current)?;
        VerifiedStaffMembership::from_adapter(
            membership,
            current,
            &self.workspace_policy(),
            verify_live,
        )
    }

    /// A retained membership never overrides Dirty/Unavailable observation,
    /// a new capture with the same UIDs, or a changed disclosure policy.
    pub fn staff_membership_page(
        &self,
        membership: &VerifiedStaffMembership,
        current: &StaffContext,
        query: &StaffQuery,
    ) -> Result<StaffView> {
        self.require_staff_context(current)?;
        membership.page(current, &self.workspace_policy(), query)
    }
}
fn validate_policy(policy: &WorkspacePolicy) -> Result<()> {
    if !label(&policy.scope, 128, 128) || policy.hidden_information && !policy.editor_enabled {
        return Err(invalid("Personel görünümü için bilgi tercihleri geçersiz."));
    }
    Ok(())
}
fn search_key(value: &str) -> String {
    value
        .chars()
        .flat_map(|character| match character {
            'I' | 'İ' | 'ı' => vec!['i'],
            other => other.to_lowercase().collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn policy() -> WorkspacePolicy {
        WorkspacePolicy {
            scope: "workspace-fixture".into(),
            revision: 7,
            editor_enabled: false,
            hidden_information: false,
        }
    }
    fn membership() -> StaffMembership {
        StaffMembership {
            source: StaffMembershipSource::CurrentTeamStaffAllList,
            membership_scope: StaffMembershipScope::OrdinaryReturnedClubAggregate,
            context: StaffContext {
                host_instance: "host-fixture".into(),
                session_id: "a".repeat(32),
                context_fingerprint: "b".repeat(64),
                capture_revision: "capture-fixture".into(),
                workspace_scope: policy().scope,
                manager_uid: 41,
                team_uid: 52,
                club_uid: 63,
            },
            members: vec![
                StaffMember {
                    person_uid: StaffPersonUid::try_from(201).unwrap(),
                    name: "Kurgusal Işık".into(),
                    membership_ordinal: 0,
                },
                StaffMember {
                    person_uid: StaffPersonUid::try_from(202).unwrap(),
                    name: "Kurgusal Deniz".into(),
                    membership_ordinal: 1,
                },
            ],
        }
    }

    #[test]
    fn closed_rows_reject_packed_reference_fields_private_data_and_unknown_values() {
        let original = serde_json::to_value(membership()).unwrap();
        for (key, value) in [
            ("dref", json!(123)),
            ("databaseIndex", json!(123)),
            ("recordType", json!("NonPlayer")),
            ("currentAbility", json!(180)),
            ("potentialAbility", json!(200)),
            ("attributes", json!({"coaching":20})),
        ] {
            let mut changed = original.clone();
            changed["members"][0][key] = value;
            assert!(parse_membership(&serde_json::to_vec(&changed).unwrap()).is_err());
        }
        for uid in [0, i32::MAX as u32 + 1] {
            let mut changed = original.clone();
            changed["members"][0]["personUid"] = json!(uid);
            assert!(parse_membership(&serde_json::to_vec(&changed).unwrap()).is_err());
        }
        let mut missing = original;
        missing["members"][0]
            .as_object_mut()
            .unwrap()
            .remove("personUid");
        assert!(parse_membership(&serde_json::to_vec(&missing).unwrap()).is_err());
    }

    #[test]
    fn whole_membership_rejects_duplicates_gaps_and_oversize_without_partial_admission() {
        let original = membership();
        let mut duplicate = original.clone();
        duplicate.members[1].person_uid = duplicate.members[0].person_uid;
        assert!(duplicate.validate().is_err());
        let mut gap = original.clone();
        gap.members[1].membership_ordinal = 2;
        assert!(gap.validate().is_err());
        let mut reversed = original.clone();
        reversed.members.reverse();
        assert!(reversed.validate().is_err());
        let mut oversize = original;
        oversize.members = (0..=MAX_STAFF_MEMBERS)
            .map(|index| StaffMember {
                person_uid: StaffPersonUid::try_from(index as u32 + 1).unwrap(),
                name: "Kurgusal personel".into(),
                membership_ordinal: index as u16,
            })
            .collect();
        assert!(oversize.validate().is_err());
        assert!(parse_membership(&vec![b' '; MAX_STAFF_BYTES + 1]).is_err());
    }

    #[test]
    fn admission_rechecks_context_before_calling_the_trusted_adapter_verifier() {
        let source = membership();
        let mut other = source.context.clone();
        other.club_uid += 1;
        let called = std::cell::Cell::new(false);
        assert!(
            VerifiedStaffMembership::from_adapter(source, &other, &policy(), |_| {
                called.set(true);
                Ok(())
            })
            .is_err()
        );
        assert!(!called.get());
    }

    #[test]
    fn public_browsing_needs_no_editor_but_retained_views_reject_context_and_policy_changes() {
        let source = membership();
        let context = source.context.clone();
        let admitted =
            VerifiedStaffMembership::from_adapter(source, &context, &policy(), |_| Ok(())).unwrap();
        let view = serde_json::to_value(
            admitted
                .page(&context, &policy(), &StaffQuery::default())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(view["state"], "observed");
        assert_eq!(view["page"]["members"][0]["personUid"], 201);
        assert_eq!(view["capabilities"]["membershipRead"]["available"], true);
        for key in ["details", "hiddenInformation", "editing"] {
            assert_eq!(view["capabilities"][key]["available"], false);
        }
        for field in 0..7 {
            let mut changed = context.clone();
            match field {
                0 => changed.host_instance = "another-host".into(),
                1 => changed.session_id = "c".repeat(32),
                2 => changed.context_fingerprint = "d".repeat(64),
                3 => changed.capture_revision = "another-capture".into(),
                4 => changed.manager_uid += 1,
                5 => changed.team_uid += 1,
                _ => changed.club_uid += 1,
            }
            assert!(admitted
                .page(&changed, &policy(), &StaffQuery::default())
                .is_err());
        }
        let changed = WorkspacePolicy {
            revision: 8,
            editor_enabled: true,
            hidden_information: true,
            ..policy()
        };
        assert!(admitted
            .page(&context, &changed, &StaffQuery::default())
            .is_err());
        let source = membership();
        let hidden =
            VerifiedStaffMembership::from_adapter(source, &context, &changed, |_| Ok(())).unwrap();
        let view = serde_json::to_value(
            hidden
                .page(&context, &changed, &StaffQuery::default())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            view["capabilities"]["hiddenInformation"]["available"],
            false
        );
        assert!(hidden
            .page(&context, &policy(), &StaffQuery::default())
            .is_err());
    }

    #[test]
    fn bounded_search_preserves_membership_ordinals_without_inventing_role_filters() {
        let source = membership();
        let context = source.context.clone();
        let admitted =
            VerifiedStaffMembership::from_adapter(source, &context, &policy(), |_| Ok(())).unwrap();
        let query = StaffQuery {
            sort: StaffSort::Name,
            limit: 1,
            ..Default::default()
        };
        let StaffView::Observed { page, .. } = admitted.page(&context, &policy(), &query).unwrap()
        else {
            panic!("fixture observation unavailable")
        };
        assert_eq!(page.total, 2);
        assert_eq!(page.members[0].membership_ordinal, 1);
        let query = StaffQuery {
            search: Some("IŞIK".into()),
            ..Default::default()
        };
        let StaffView::Observed { page, .. } = admitted.page(&context, &policy(), &query).unwrap()
        else {
            panic!("fixture observation unavailable")
        };
        assert_eq!(page.total, 1);
        assert_eq!(page.members[0].person_uid.get(), 201);
        for value in [
            json!({"minCa":100}),
            json!({"role":"coach"}),
            json!({"sort":"potential"}),
        ] {
            assert!(serde_json::from_value::<StaffQuery>(value).is_err());
        }
        assert!(StaffQuery {
            offset: usize::MAX,
            ..Default::default()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn unavailable_adapter_is_distinct_from_a_verified_empty_membership() {
        let unavailable = serde_json::to_value(StaffView::unavailable()).unwrap();
        assert_eq!(unavailable["state"], "unavailable");
        assert!(unavailable.get("page").is_none());
        assert_eq!(
            unavailable["capabilities"]["membershipRead"]["available"],
            false
        );
        let mut source = membership();
        source.members.clear();
        let context = source.context.clone();
        let admitted =
            VerifiedStaffMembership::from_adapter(source, &context, &policy(), |_| Ok(())).unwrap();
        let observed = serde_json::to_value(
            admitted
                .page(&context, &policy(), &StaffQuery::default())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(observed["state"], "observed");
        assert_eq!(observed["page"]["total"], 0);
        assert_eq!(observed["capabilities"]["editing"]["available"], false);
    }

    #[test]
    fn store_publication_requires_ready_live_observation_and_exact_capture_revision() {
        let mut store = Store::memory().unwrap();
        let mut source = membership();
        source.context.capture_revision = store.roster_revision();
        source.context.workspace_scope = store.workspace_policy().scope;
        assert!(store
            .admit_staff_membership(source.clone(), &source.context, |_| Ok(()))
            .is_err());

        // Fictional transport fixture only; no native observation is claimed.
        let mut snapshot = crate::demo_snapshot();
        snapshot.source = Source::Live;
        store.replace(snapshot.clone()).unwrap();
        source.context.capture_revision = store.roster_revision();
        source.context.workspace_scope = store.workspace_policy().scope;
        let context = source.context.clone();
        let admitted = store
            .admit_staff_membership(source, &context, |_| Ok(()))
            .unwrap();
        assert!(store
            .staff_membership_page(&admitted, &context, &StaffQuery::default())
            .is_ok());
        store.mark_observation_unavailable().unwrap();
        assert!(store
            .staff_membership_page(&admitted, &context, &StaffQuery::default())
            .is_err());
        store.replace(snapshot).unwrap();
        assert!(store
            .staff_membership_page(&admitted, &context, &StaffQuery::default())
            .is_err());
    }
}
