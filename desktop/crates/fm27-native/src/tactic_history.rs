//! Exact passive no-applicable-history branch of2cabfb8. The first normal
//! Tempo subset admits only this branch:2cf61e4 returns before aggregate
//! callbacks or derived routine writes. A present, malformed or unknown
//! history is unsupported, never treated as an empty history.
use super::*;
use std::collections::BTreeSet;

const SERVICE: u64 = 0x56a5740;
const MAX_HISTORIES: usize = 64;
const MAX_TEAMS: usize = 64;
const MAX_HISTORY_TEAMS: usize = 128;
const CLUB_VPTR: u64 = 0x559cf48;
const CLUB_RTTI: u64 = 0x559da18;

struct Layout {
    records: u64,
    history_person: u64,
    history_tree: u64,
    club_teams: u64,
    club_relations: u64,
    club_flags: u64,
    relation_owner: u64,
    relation_club: u64,
    relation_kind: u64,
}
const HISTORY: Layout = Layout {
    records: 0x38,
    history_person: 0x90,
    history_tree: 0x48,
    club_teams: 0x18,
    club_relations: 0x118,
    club_flags: 0x163,
    relation_owner: 8,
    relation_club: 0,
    relation_kind: 0x30,
};

fn code(scope: &mut EngineScope) -> Result<(), String> {
    let base = scope.base();
    for &(relative, length, expected) in CODE {
        let memory = scope.memory();
        memory.tactic_code(base, relative, length, expected)?;
    }
    Ok(())
}

fn contains_team(
    mut read: impl FnMut(u64, usize) -> Result<u64, String>,
    tree: u64,
    team: u64,
) -> Result<bool, String> {
    let sentinel = add(tree, 8)?;
    let first = read(tree, 8)?;
    let root = read(sentinel, 8)?;
    let count = read(add(tree, 16)?, 8)?;
    if count > MAX_HISTORY_TEAMS as u64
        || (count == 0) != (root == 0)
        || (count == 0 && first != sentinel)
    {
        return Err("Set-piece history Team tree has an invalid count/root".into());
    }
    let mut pending = Vec::new();
    if root != 0 {
        pending.push((root, sentinel, None, None));
    }
    let mut seen = BTreeSet::new();
    let mut keys = Vec::with_capacity(count as usize);
    while let Some((node, parent, lower, upper)) = pending.pop() {
        pointer(node)?;
        if seen.len() >= MAX_HISTORY_TEAMS
            || !seen.insert(node)
            || read(add(node, 0x10)?, 8)? != parent
        {
            return Err("Set-piece history Team tree has a cycle or changed parent".into());
        }
        let key = read(add(node, 0x20)?, 8)?;
        pointer(key)?;
        if lower.is_some_and(|bound| key <= bound) || upper.is_some_and(|bound| key >= bound) {
            return Err("Set-piece history Team tree has invalid pointer-key ordering".into());
        }
        keys.push((key, node));
        for (at, lower, upper) in [(0, lower, Some(key)), (8, Some(key), upper)] {
            let child = read(add(node, at)?, 8)?;
            if child != 0 {
                pending.push((child, node, lower, upper));
            }
        }
    }
    keys.sort_unstable_by_key(|(key, _)| *key);
    if keys.len() != count as usize || keys.first().is_some_and(|(_, node)| *node != first) {
        return Err("Set-piece history Team tree size/begin changed".into());
    }
    Ok(keys.iter().any(|(key, _)| *key == team))
}

fn first_team(memory: &mut NativeAccess, base: u64, club: u64) -> Result<Option<u64>, String> {
    profile(memory, base, club, CLUB_VPTR, CLUB_RTTI)?;
    let rows = vector(memory, add(club, HISTORY.club_teams)?, MAX_TEAMS)?;
    let first = rows.first().copied().unwrap_or(0);
    if first == 0 {
        return Ok(None);
    }
    pointer(first)?;
    profile(
        memory,
        base,
        first,
        super::super::super::TEAM_VPTR,
        super::super::super::TEAM_RTTI,
    )?;
    Ok(Some(first))
}

fn related_club(
    memory: &mut NativeAccess,
    base: u64,
    club: u64,
    human: u64,
) -> Result<Option<u64>, String> {
    // Exact175e870 domestic branch. Its only virtual reads are constant
    //is-human and Human identity conversions on the first related Team's
    //manager. All decoded values stay within this owned engine callback.
    if memory.u8(add(club, HISTORY.club_flags)?)? & 0x10 != 0 {
        return Ok(None);
    }
    for relation in vector(memory, add(club, HISTORY.club_relations)?, MAX_TEAMS)? {
        pointer(relation)?;
        if memory.u64(add(relation, HISTORY.relation_owner)?)? != club {
            continue;
        }
        let kind = memory.u8(add(relation, HISTORY.relation_kind)?)?;
        if kind > 20 || (1u32 << kind) & 0x0010_01f0 == 0 {
            continue;
        }
        let related = memory.u64(add(relation, HISTORY.relation_club)?)?;
        if related == 0 {
            return Ok(None);
        }
        pointer(related)?;
        let Some(team) = first_team(memory, base, related)? else {
            return Ok(None);
        };
        let manager = memory.u64(add(team, LAYOUT.team_manager)?)?;
        if manager == 0 {
            return Ok(None);
        }
        pointer(manager)?;
        let primary = pointer(memory.u64(manager)?)?;
        let delta = memory.u64(
            primary
                .checked_sub(0x20)
                .ok_or("Invalid related manager vbase")?,
        )? as i64;
        let person = manager
            .checked_add_signed(delta)
            .ok_or("Invalid related manager PERSON conversion")?;
        let vptr = pointer(memory.u64(person)?)?;
        let getter = memory.u64(add(vptr, 0x1b0)?)?;
        if getter < base || !getter.is_multiple_of(4) {
            return Err("Related manager type getter is unavailable".into());
        }
        memory.executable(getter, 8)?;
        match literal_type(&memory.bytes(getter, 8)?)? {
            0 => return Ok(None),
            1 => {
                profile(memory, base, manager, HUMAN_PRIMARY, HUMAN_RTTI)?;
                if person != add(manager, PERSON_TO_HUMAN)?
                    || vptr != add(base, HUMAN_PERSON)?
                    || getter != add(base, 0x1300058)?
                    || memory.u64(add(vptr, 0x6f0)?)? != add(base, 0x1300074)?
                {
                    return Err("Related Human identity conversion is unsupported".into());
                }
                return Ok((manager == human).then_some(related));
            }
            _ => return Err("Related manager has an unsupported is-human query".into()),
        }
    }
    Ok(None)
}

fn sample(scope: &mut EngineScope, source: &SourceSample) -> Result<(), String> {
    source.check_frame(scope)?;
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    // The final synchronous normal route uses this exact current contract's
    //Team+18 to mark ClubData bit17. Missing/alternate contracts would select
    //other fallback getters and are outside this first subset.
    let contract = pointer(memory.u64(add(source.human, 0x4b0)?)?)?;
    profile(memory, base, contract, 0x55abd68, 0x55abd40)?;
    if memory.u64(add(contract, 0x18)?)? != source.team
        || memory.u64(add(add(base, 0x55abd68)?, 0x90)?)? != add(base, 0x129fffc)?
    {
        return Err("Normal Tempo requires the existing current Human/Team full contract".into());
    }
    let service = pointer(memory.u64(add(base, SERVICE)?)?)?;
    let records = vector(memory, add(service, HISTORY.records)?, MAX_HISTORIES)?;
    let club = pointer(memory.u64(add(source.team, EFFECTS.team_owner)?)?)?;
    let mut teams = vec![source.team];
    if let Some(team) = first_team(memory, base, club)? {
        teams.push(team);
    }
    if let Some(club) = related_club(memory, base, club, source.human)? {
        if let Some(team) = first_team(memory, base, club)? {
            teams.push(team);
        }
    }
    for record in records {
        pointer(record)?;
        if memory.u64(add(record, HISTORY.history_person)?)? != source.person {
            continue;
        }
        for team in &teams {
            if contains_team(
                |address, width| match width {
                    8 => memory.u64(address),
                    _ => Err("Unsupported history tree word".into()),
                },
                add(record, HISTORY.history_tree)?,
                *team,
            )? {
                return Err("This normal Tempo subset requires no applicable set-piece history; existing-history callbacks are not admitted".into());
            }
        }
    }
    if memory.u64(add(base, SERVICE)?)? != service {
        return Err("The set-piece history service changed during observation".into());
    }
    scope.check_idle()
}

/// No public constructor, serde or raw target. Recheck is another bounded
/// passive lookup; neither absence nor this seal can call the game by itself.
pub(super) struct NoApplicableHistory {
    frame: crate::engine_queue::FrameIdentity,
    _local: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl NoApplicableHistory {
    pub(super) fn inspect(scope: &mut EngineScope, source: &SourceSample) -> Result<Self, String> {
        code(scope)?;
        sample(scope, source)?;
        sample(scope, source)?;
        Ok(Self {
            frame: scope.frame_identity(),
            _local: std::marker::PhantomData,
        })
    }
    pub(super) fn recheck(
        &self,
        scope: &mut EngineScope,
        source: &SourceSample,
    ) -> Result<(), String> {
        if self.frame != scope.frame_identity() {
            return Err("No-history precondition belongs to another engine callback".into());
        }
        sample(scope, source)
    }
}

const CODE: &[(u64, usize, &str)] = &[
    (
        0x129fffc,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0x2cabfb8,
        548,
        "4b9160f3f830108c85c222f6d393ba3982854b2795b41e601eda420fc8a40216",
    ),
    (
        0x175e870,
        372,
        "3cc3376ff579340723d380c254d7efd68ffd25c93717c02f8b1a9145dd016243",
    ),
    (
        0x2cf61e4,
        280,
        "fc46c69114361bd162049ef803fcf93cd76209c822abdd7c6aaa207e9c5ca72f",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn applicable_history_uses_full_pointer_key_and_rejects_shifted_or_malformed_tree() {
        let rows = BTreeMap::from([
            (0x1048, 0x2000u64),
            (0x1050, 0x2000),
            (0x1058, 1),
            (0x2000, 0),
            (0x2008, 0),
            (0x2010, 0x1050),
            (0x2020, 0x10_0000_1000),
        ]);
        let check = |rows: &BTreeMap<u64, u64>, tree, team| {
            contains_team(
                |at, width| {
                    if width != 8 {
                        return Err("Wrong key width".into());
                    }
                    rows.get(&at).copied().ok_or("Missing fixture word".into())
                },
                tree,
                team,
            )
        };
        assert!(check(&rows, 0x1048, 0x10_0000_1000).unwrap());
        assert!(!check(&rows, 0x1048, 0x1000).unwrap());
        assert!(check(&rows, 0x1040, 0x10_0000_1000).is_err());
        let mut bad = rows.clone();
        bad.insert(0x2010, 0x1048);
        assert!(check(&bad, 0x1048, 0x10_0000_1000).is_err());
        bad = rows.clone();
        bad.insert(0x2000, 0x2000);
        assert!(check(&bad, 0x1048, 0x10_0000_1000).is_err());
        bad = rows.clone();
        bad.insert(0x1058, MAX_HISTORY_TEAMS as u64 + 1);
        assert!(check(&bad, 0x1048, 0x10_0000_1000).is_err());
    }
}
