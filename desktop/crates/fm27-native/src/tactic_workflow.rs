//! Specific ordinary manager workflow/history dependencies reached by the
//! normal Tempo route. These are observed, never silently erased or restored
//! by raw stores. This is not a complete recruitment-worker effect model.
use super::*;

struct Layout {
    team_data: u64,
    manager_details: u64,
    details_owner_team: u64,
    details_status: u64,
    cache_values: [u64; 3],
    cache_dates: [u64; 3],
    manager_records: u64,
    gender_records: [u64; 2],
    current_intervals: [(u64, u64, u64); 2],
    saved_intervals: [(u64, u64, u64); 2],
    actor_history: [u64; 2],
    current_sessions: u64,
    conversation_team: u64,
    conversation_topic: u64,
}
const WORKFLOW: Layout = Layout {
    team_data: 0xa0,
    manager_details: 0xc8,
    details_owner_team: 0x40,
    details_status: 0x74,
    cache_values: [0xce, 0xcf, 0xd0],
    cache_dates: [0xac, 0xb4, 0xbc],
    manager_records: 0x50,
    gender_records: [8, 0x10],
    current_intervals: [(0x68, 0x6c, 0x70), (0x78, 0x7c, 0x80)],
    saved_intervals: [(0x50, 0x54, 0x58), (0x70, 0x74, 0x78)],
    actor_history: [0x110, 0x128],
    current_sessions: 0x218,
    conversation_team: 0x22c,
    conversation_topic: 0x217,
};
fn details_owner_matches(actual: u64, status: u8, expected: u64) -> bool {
    expected != 0 && actual == expected && status == 3
}
fn gender_record_matches(actual: u8, index: usize) -> bool {
    index < 2 && usize::from(actual) == index
}
fn cached_detail_admitted(value: u64) -> bool {
    value != 0 && value.is_multiple_of(8)
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TeamValue {
    uid: u32,
    index: u32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Interval {
    start: u32,
    end: u32,
    team: Option<TeamValue>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Records {
    current: [Interval; 2],
    saved: [Option<[Interval; 2]>; 2],
}
#[derive(Clone, Debug, Eq, PartialEq)]
struct Details {
    status: u8,
    values: [u8; 3],
    dates: [u32; 3],
}
/// Logical cache values and dated Team intervals only. In particular this is
/// NOT a claim that ManagerDetails' candidate vector or entire manager record
/// graph has been captured. No source pointer is retained or serialized.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Observation {
    today: u32,
    details: Option<Details>,
    records: Option<Records>,
    actor_history: [u8; 32],
    conversation_queries: [u8; 32],
}
impl Observation {
    pub(super) fn digest(&self) -> [u8; 32] {
        fn interval(hash: &mut Sha256, value: &Interval) {
            hash.update(value.start.to_le_bytes());
            hash.update(value.end.to_le_bytes());
            hash.update([u8::from(value.team.is_some())]);
            if let Some(team) = &value.team {
                hash.update(team.uid.to_le_bytes());
                hash.update(team.index.to_le_bytes());
            }
        }
        let mut hash = Sha256::new();
        hash.update(b"fm27-observed-manager-workflow-v1\0");
        hash.update(self.today.to_le_bytes());
        hash.update(self.actor_history);
        hash.update(self.conversation_queries);
        hash.update([u8::from(self.details.is_some())]);
        if let Some(details) = &self.details {
            hash.update([details.status]);
            hash.update(details.values);
            for date in details.dates {
                hash.update(date.to_le_bytes());
            }
        }
        hash.update([u8::from(self.records.is_some())]);
        if let Some(records) = &self.records {
            for value in &records.current {
                interval(&mut hash, value);
            }
            for record in &records.saved {
                hash.update([u8::from(record.is_some())]);
                if let Some(record) = record {
                    for value in record {
                        interval(&mut hash, value);
                    }
                }
            }
        }
        hash.finalize().into()
    }
}

const CONVERSATION_VPTR: u64 = 0x55e5478;
const CONVERSATION_RTTI: u64 = 0x55e5450;
const CONVERSATION_QUERY: [(u64, u64); 5] = [
    (0x10, 0x2284924),
    (0x28, 0x34d730),
    (0x30, 0x2282650),
    (0x38, 0x2282658),
    (0x40, 0x34d7c8),
];

fn conversation_profile_matches(base: u64, vptr: u64, methods: &[u64; 5]) -> bool {
    base.checked_add(CONVERSATION_VPTR) == Some(vptr)
        && CONVERSATION_QUERY
            .iter()
            .zip(methods)
            .all(|((_, method), actual)| base.checked_add(*method) == Some(*actual))
}

fn conversation_queries(
    memory: &mut NativeAccess,
    base: u64,
    human: u64,
) -> Result<[u8; 32], String> {
    let header = add(human, WORKFLOW.current_sessions)?;
    let sessions = vector(memory, header, MAX_OWNED)?;
    let mut hash = Sha256::new();
    hash.update(b"fm27-concrete-pure-conversation-queries-v1\0");
    hash.update((sessions.len() as u32).to_le_bytes());
    for session in sessions {
        hash.update([u8::from(session != 0)]);
        if session == 0 {
            continue;
        }
        pointer(session)?;
        let vptr = pointer(memory.u64(session)?)?;
        let getter = memory.u64(add(vptr, 0x10)?)?;
        if getter < base || !getter.is_multiple_of(4) {
            return Err("Current manager session type has an invalid implementation".into());
        }
        memory.executable(getter, 8)?;
        let tag = literal_type(&memory.bytes(getter, 8)?)?;
        hash.update(tag.to_le_bytes());
        if tag != 0x26 {
            continue;
        }
        //223b928 invokes+28 only for tag0x26. The exact class overrides
        //+30/+38/+40 with two field loads and constant -1, so34d730 is a
        //pure Team/topic/reference comparison. No session method is called
        //here, and a same-tag unrelated implementation is not admitted.
        profile(memory, base, session, CONVERSATION_VPTR, CONVERSATION_RTTI)?;
        let mut methods = [0u64; 5];
        for (index, (slot, _)) in CONVERSATION_QUERY.iter().enumerate() {
            methods[index] = memory.u64(add(vptr, *slot)?)?;
        }
        if !conversation_profile_matches(base, vptr, &methods) {
            return Err("Current conversation query has an unsupported concrete receiver".into());
        }
        hash.update(
            memory
                .u32(add(session, WORKFLOW.conversation_team)?)?
                .to_le_bytes(),
        );
        hash.update([memory.u8(add(session, WORKFLOW.conversation_topic)?)?]);
        if memory.u64(session)? != vptr {
            return Err("Current conversation session changed during observation".into());
        }
    }
    Ok(hash.finalize().into())
}

fn actor_identity(
    memory: &mut NativeAccess,
    base: u64,
    value: u64,
) -> Result<Option<(u32, u32)>, String> {
    if value == 0 {
        return Ok(None);
    }
    pointer(value)?;
    let index = memory.u32(add(value, LAYOUT.row_index)?)?;
    let uid = memory.u32(add(value, LAYOUT.row_uid)?)?;
    if uid == 0
        || uid == u32::MAX
        || db_row(memory, base, PERSON_TABLE, 0x55a19b8, 0x55a3058, index)? != value
    {
        return Err(
            "Manager actor-history reference is not an existing canonical PERSON row".into(),
        );
    }
    Ok(Some((uid, index)))
}
fn cached_actor_history(
    memory: &mut NativeAccess,
    base: u64,
    human: u64,
) -> Result<[u8; 32], String> {
    let mut hash = Sha256::new();
    hash.update(b"fm27-existing-manager-actor-detail-branch-v1\0");
    for offset in WORKFLOW.actor_history {
        let header = add(human, offset)?;
        let rows = vector(memory, header, 128)?;
        hash.update((rows.len() as u32).to_le_bytes());
        for row in rows {
            pointer(row)?;
            memory.readable(row, 0x48)?;
            let detail = memory.u64(add(row, 0x30)?)?;
            if !cached_detail_admitted(detail) {
                return Err("Normal Tempo preparation requires existing actor-history details; lazy creation/eviction is not admitted".into());
            }
            //12d85e8 returns the existing row immediately when+30 is present.
            // Nothing in this preparation dereferences or owns that detail.
            for at in [0, 8] {
                let reference = memory.u64(add(row, at)?)?;
                let identity = actor_identity(memory, base, reference)?;
                hash.update([u8::from(identity.is_some())]);
                if let Some((uid, index)) = identity {
                    hash.update(uid.to_le_bytes());
                    hash.update(index.to_le_bytes());
                }
            }
            hash.update(memory.u32(add(row, 0x18)?)?.to_le_bytes());
            hash.update([memory.u8(add(row, 0x40)?)?]);
            if memory.u64(add(row, 0x30)?)? != detail {
                return Err(
                    "Manager actor-history detail branch changed during observation".into(),
                );
            }
        }
    }
    Ok(hash.finalize().into())
}

fn team(memory: &mut NativeAccess, base: u64, value: u64) -> Result<Option<TeamValue>, String> {
    if value == 0 {
        return Ok(None);
    }
    pointer(value)?;
    profile(
        memory,
        base,
        value,
        super::super::super::TEAM_VPTR,
        super::super::super::TEAM_RTTI,
    )?;
    let uid = memory.u32(add(value, 0xc)?)?;
    let index = memory.u32(add(value, 8)?)?;
    if uid == 0 || u64::from(index) >= MAX_ROWS {
        return Err("Manager workflow interval has an invalid real Team identity".into());
    }
    Ok(Some(TeamValue { uid, index }))
}
fn intervals(
    memory: &mut NativeAccess,
    base: u64,
    owner: u64,
    layout: [(u64, u64, u64); 2],
) -> Result<[Interval; 2], String> {
    let read = |memory: &mut NativeAccess, (start, end, value)| -> Result<Interval, String> {
        let team_ptr = memory.u64(add(owner, value)?)?;
        Ok(Interval {
            start: memory.u32(add(owner, start)?)?,
            end: memory.u32(add(owner, end)?)?,
            team: team(memory, base, team_ptr)?,
        })
    };
    Ok([read(memory, layout[0])?, read(memory, layout[1])?])
}

pub(super) fn inspect(
    memory: &mut NativeAccess,
    base: u64,
    human: u64,
    current_team: u64,
) -> Result<Observation, String> {
    if memory.u64(add(base, HUMAN_PERSON + 0x678)?)? != add(base, 0x1300060)?
        || memory.u64(add(base, HUMAN_PERSON - 0x688)?)? as i64 != -(PERSON_TO_HUMAN as i64)
    {
        return Err("Normal manager Human fast-path getter changed".into());
    }
    // These are concrete fixed normal services, not caller-selected method
    // targets. A registry reload or alternate implementation rejects before
    // this observation can be used by a future action admission.
    for (global, vptr, rtti, methods) in [
        (
            0x56d2cb0,
            0x55deba8,
            0x55decd8,
            &[(0x70, 0x1f490a8), (0xc0, 0x1f4a618)][..],
        ),
        (0x56d2ca0, 0x55e0e30, 0x55e1038, &[(0x98, 0x2039c64)][..]),
    ] {
        let service = pointer(memory.u64(add(base, global)?)?)?;
        profile(memory, base, service, vptr, rtti)?;
        for &(slot, method) in methods {
            if memory.u64(add(add(base, vptr)?, slot)?)? != add(base, method)? {
                return Err("Concrete normal manager workflow service changed".into());
            }
        }
    }
    let data = pointer(memory.u64(add(current_team, WORKFLOW.team_data)?)?)?;
    let details_ptr = memory.u64(add(data, WORKFLOW.manager_details)?)?;
    let details = if details_ptr == 0 {
        None
    } else {
        pointer(details_ptr)?;
        //25965b4 constructs this exact current human-club subtype with status3.
        // Nation/BClub/base variants have different admitted extents/semantics.
        profile(memory, base, details_ptr, 0x55f4e78, 0x55f4f28)?;
        if !details_owner_matches(
            memory.u64(add(details_ptr, WORKFLOW.details_owner_team)?)?,
            memory.u8(add(details_ptr, WORKFLOW.details_status)?)?,
            current_team,
        ) {
            return Err("Manager workflow details do not belong to this current Human/Team".into());
        }
        let mut values = [0u8; 3];
        let mut dates = [0u32; 3];
        for index in 0..3 {
            values[index] = memory.u8(add(details_ptr, WORKFLOW.cache_values[index])?)?;
            dates[index] = memory.u32(add(details_ptr, WORKFLOW.cache_dates[index])?)?;
        }
        Some(Details {
            status: 3,
            values,
            dates,
        })
    };
    let records_ptr = memory.u64(add(human, WORKFLOW.manager_records)?)?;
    let records = if records_ptr == 0 {
        None
    } else {
        pointer(records_ptr)?;
        let current = intervals(memory, base, records_ptr, WORKFLOW.current_intervals)?;
        let mut saved = [None, None];
        for (index, offset) in WORKFLOW.gender_records.iter().copied().enumerate() {
            let value = memory.u64(add(records_ptr, offset)?)?;
            if value != 0 {
                pointer(value)?;
                //3943870 initializes each0x100-byte gender record with this
                // exact branch discriminator. A shifted/unrelated owner is
                // not admitted merely because its interval pointers are null.
                memory.readable(value, 0x100)?;
                if !gender_record_matches(memory.u8(add(value, 0xf9)?)?, index) {
                    return Err("Manager history record has a different gender owner".into());
                }
                saved[index] = Some(intervals(memory, base, value, WORKFLOW.saved_intervals)?);
            }
        }
        Some(Records { current, saved })
    };
    if memory.u64(add(current_team, WORKFLOW.team_data)?)? != data
        || memory.u64(add(data, WORKFLOW.manager_details)?)? != details_ptr
        || memory.u64(add(human, WORKFLOW.manager_records)?)? != records_ptr
    {
        return Err("Manager workflow owners changed during observation".into());
    }
    Ok(Observation {
        today: memory.u32(add(base, 0x56b1db8)?)?,
        details,
        records,
        actor_history: cached_actor_history(memory, base, human)?,
        conversation_queries: conversation_queries(memory, base, human)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shifted_manager_details_owner_or_status_is_rejected_before_foreign_use() {
        let mut bytes = [0u8; 0xd8];
        bytes[0x40..0x48].copy_from_slice(&0x1000u64.to_le_bytes());
        bytes[0x74] = 3;
        let owner = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        assert!(details_owner_matches(owner(0x40), bytes[0x74], 0x1000));
        assert!(!details_owner_matches(owner(0x48), bytes[0x74], 0x1000));
        assert!(!details_owner_matches(owner(0x40), bytes[0x75], 0x1000));
        assert!(!details_owner_matches(owner(0x40), bytes[0x74], 0x2000));
        let mut gender = [0u8; 0x100];
        gender[0xf9] = 1;
        assert!(gender_record_matches(gender[0xf9], 1));
        assert!(!gender_record_matches(gender[0xf8], 1));
        assert!(!gender_record_matches(2, 2));
        let mut actor = [0u8; 0x48];
        actor[0x30..0x38].copy_from_slice(&0x1000u64.to_le_bytes());
        let detail = |at: usize| u64::from_le_bytes(actor[at..at + 8].try_into().unwrap());
        assert!(cached_detail_admitted(detail(0x30)));
        assert!(!cached_detail_admitted(detail(0x28)));
        assert!(!cached_detail_admitted(0x1004));
    }
    #[test]
    fn dependency_guard_retains_exact_derived_cache_and_dated_history() {
        let original = Observation {
            today: 0x7ea0001,
            details: Some(Details {
                status: 3,
                values: [1, 2, 3],
                dates: [4, 5, 6],
            }),
            records: None,
            actor_history: [0; 32],
            conversation_queries: [0; 32],
        };
        let mut changed = original.clone();
        changed.details.as_mut().unwrap().values[0] = 4;
        assert_ne!(original.digest(), changed.digest());
        changed = original.clone();
        changed.records = Some(Records {
            current: [
                Interval {
                    start: 1,
                    end: 2,
                    team: Some(TeamValue { uid: 9, index: 8 }),
                },
                Interval {
                    start: 1,
                    end: 2,
                    team: None,
                },
            ],
            saved: [None, None],
        });
        assert_ne!(original.digest(), changed.digest());
        let before = changed.digest();
        changed.records.as_mut().unwrap().current[0].end = 3;
        assert_ne!(before, changed.digest());
    }
    #[test]
    fn same_tag_conversation_requires_the_exact_pure_query_overrides() {
        let base = 0x1000;
        let methods = CONVERSATION_QUERY.map(|(_, relative)| base + relative);
        assert!(conversation_profile_matches(
            base,
            base + CONVERSATION_VPTR,
            &methods
        ));
        let mut replaced = methods;
        replaced[2] += 4;
        assert!(!conversation_profile_matches(
            base,
            base + CONVERSATION_VPTR,
            &replaced
        ));
        assert!(!conversation_profile_matches(
            base,
            base + CONVERSATION_VPTR + 8,
            &methods
        ));
    }
}
