//! Closed standalone NPC CA/PA/raw-reputation/scaled-attribute model lane. All addresses and
//! bodies are callback-local; only scalar observations and opaque digests leave.
//!
//! Source authority: fm27-staff-setter-closure-20261108/admission-manifest.json
//! (thin ARM64 SHA256 180ec7c132b60f7e4129aee1a3f6e4aaf86f72b3b7ff3fb3a685bdb26e2dff6c).
//! This source does not establish current-career applicability. The caller owns
//! fresh Main membership/UID acquisition, policy, durable once/status and the
//! permanent same-world unknown barrier. It must bind the Main-owned load lease
//! before entering this helper and reacquire Main identity for later readback.
//! The first lane additionally requires the actual empty audit-context registry
//! and canonical default None carrier. The unchanged normal audit helper then
//! naturally returns false before any event/formatting/job callback is reached.
//! Other audit contexts are unsupported; no state or flag is changed to qualify.
//! The fifteen attribute setter branches do not call AUDIT; the same natural
//! premise remains a conservative shared gate, never a substituted callback.

use super::{Entry, Field, ObservedTarget, WriteKind};
use crate::{
    engine_queue::{EngineScope, FrameIdentity},
    native_access::{add, NativeAccess},
};
use sha2::{Digest, Sha256};
use std::{ffi::c_void, marker::PhantomData, rc::Rc};

const NPC_BYTES: usize = 0x228;
const CONTRACT_BYTES: usize = 0xc8;
const MAX_ROWS: u64 = 0x80_0000;

#[derive(Clone, Copy)]
struct Layout {
    person_db: u64,
    team_db: u64,
    club_db: u64,
    mode: u64,
    loaded: u64,
    game: u64,
    primary_vptr: u64,
    actual_person_vptr: u64,
    person_vptr: u64,
    npc_rtti: u64,
    actual_person: usize,
    person: usize,
    ca: usize,
    pa: usize,
    attribute_scale: usize,
    contract_role: usize,
    attribute_selector_table: u64,
    contract: usize,
    alternate: usize,
    setter: u64,
    primitive_types: u64,
    types_vptr: u64,
    types_rtti: u64,
    audit_context: u64,
    audit_default: u64,
    none_offset: u64,
    none_vptr: u64,
    none_rtti: u64,
}
const LAYOUT: Layout = Layout {
    person_db: 0x56d2d80,
    team_db: 0x56d2db0,
    club_db: 0x56d2d28,
    mode: 0x56d34e0,
    loaded: 0x56d4987,
    game: 0x56d48b8,
    primary_vptr: 0x5583660,
    actual_person_vptr: 0x5583ce8,
    person_vptr: 0x55849d8,
    npc_rtti: 0x5587cb0,
    actual_person: 0xf8,
    person: 0x208,
    ca: 0xda,
    pa: 0xdc,
    attribute_scale: 0xeb,
    contract_role: 0x26,
    attribute_selector_table: 0x5387760,
    contract: 0x78,
    alternate: 0x80,
    setter: 0xc9694c,
    primitive_types: 0x573bba0,
    types_vptr: 0x569ca38,
    types_rtti: 0x569ca60,
    audit_context: 0x56d38c0,
    audit_default: 0x56d63c0,
    none_offset: 8,
    none_vptr: 0x569ca88,
    none_rtti: 0x569cb60,
};

/// The complete manifest is pinned once per helper invocation, never per
/// sample. Its 71,460 bytes plus thirty selector-table bytes use the existing
/// 128 KiB/2,048-check scalar budget;
/// this module neither raises nor resets that budget or the callback deadline.
const CODE_PROFILE: &[(u64, usize, &str)] = &[
    (
        0xc8b220,
        1696,
        "cc1ae9423c2abc742fae81decd7c5831b41ed50104265e6a56986dcfef085e45",
    ),
    (
        0x106696c,
        112,
        "b034227c0906f918b83b2b4ed008ec629a3b63e713badbb0c50b49acfa321c20",
    ),
    (
        0x107bf68,
        584,
        "64abe837918545aa01d3259b5ef4fae20b38d61f8ab3692cd5b17f79e340145c",
    ),
    (
        0x111344c,
        2728,
        "5a0d032ecd8df71c1456ff867dd05f10ba7d226a874a946f69c92adff40b7f0a",
    ),
    (
        0x11d9874,
        1548,
        "d2abaa09803e9452324615641d4465ad0092223c47acf2cac49adcf9e8d42a1a",
    ),
    (
        0x129a4b8,
        8,
        "23ba31bca6e99eeaeca35232f284c89f546e52d3ab4cc441902fc17db7fc1dc1",
    ),
    (
        0x129fffc,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0x1465e18,
        4940,
        "3bc0acf538156ca6cc95b1852a6de849cbb6a8fd4d30bfd86cb07256fe8ff169",
    ),
    (
        0x1467164,
        1232,
        "8b34234d0a447a96ede94390c1a93ebc63547fb9e9776ef9d1fcebba357930ea",
    ),
    (
        0x1b2c78,
        2892,
        "e5073db1f0736887f6e58fe65474cc68902e1e2e32eb2a59ad69b256eb8dbae1",
    ),
    (
        0x1f4de2c,
        8512,
        "735356f5f157e8d87852755b73cfe626619fb0ca616b807c1edb543052f1b5b8",
    ),
    (
        0x1f56bc8,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0x28d24b4,
        836,
        "d3ea6d895eaee16e7e6c8e0947ccc69afd3bf6ddc7d02a0f0038856774d9c501",
    ),
    (
        0x28e28,
        8,
        "04d63990d737e9b1c54f43eb89304f2b27873d85e0b71a0f00dd4109dbb6e578",
    ),
    (
        0x28e54,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0x2a59bbc,
        4040,
        "6ac61c7d919953a10104dcf070c1d18bf6648bbc992013ad8a587d90ef349260",
    ),
    (
        0x4356b30,
        412,
        "90670ec3468c78f5898bdbf0d5b228db1684fe06ee59d6707ca1dee12e8699db",
    ),
    (
        0x4358000,
        344,
        "3d057a0f1c570efa0bb9f84c027b5d78419a4c9222efae3053d3d6a1f679c281",
    ),
    (
        0x4400a5c,
        436,
        "57e1fafb291cf848602a1727290cd537be2223f941392560209eaedd3d9a7ead",
    ),
    (
        0x4403cd4,
        440,
        "bb40a8e5d1d4affaaa89981d455de17680810ad7655ce463d483452518d557a4",
    ),
    (
        0x4403ec0,
        52,
        "ea20969dfa47a597da99f1a795dc53936e24c8ffcdbac1573b8f15b9c6570c0a",
    ),
    (
        0x4406e68,
        8,
        "8dbb25b672f93eade1453bdc98f1aea48e43246a8588e4b919e7cb8e677a04e8",
    ),
    (
        0x4406e70,
        20,
        "d979097dfe37103c5935d59e14d4160e35b65743244cc706101c4f33d490743f",
    ),
    (
        0x4406e84,
        20,
        "6d298f3ba5142ffd4fbd835abd9ae36d7af84ca5017542d7c2647d2d0afbcef3",
    ),
    (
        0x4406e98,
        60,
        "480c33ce360026cc62c36a1862199e63a1c8c20cca75e251dc8fa27a79246475",
    ),
    (
        0x4406ed4,
        16,
        "aa5cef5a792fa5b86a45a1207a169efde87731428da5477fe5d726c75b92909e",
    ),
    (
        0x4406ef8,
        8,
        "1254a6c437cb5cd460d6794cf8ebf1defe342c04a4e1428fd6a07ed1415f633d",
    ),
    (
        0x769f1c,
        220,
        "667eac6670f82d562a63d21624e97949d230db9474882666a65d4166512e8473",
    ),
    (
        0x76a06c,
        20,
        "3876983324912e34b4bf7a830636e00d73621029f65629334bc93c090b74df93",
    ),
    (
        0x76fdd4,
        200,
        "74c37957f024202138e936f12a30cb67b34191ad540785b25fa43b9484fd5f6d",
    ),
    (
        0xc87f94,
        320,
        "76313fa361d96388d130576699c8ed05e5df5be6023cc02e991e972d470e1f4e",
    ),
    (
        0xc88590,
        6496,
        "e97fa99ca4aa23c5a241af92a903ebc96ab593b561df2fb8a2840b0b95a893c4",
    ),
    (
        0xc8cdf0,
        96,
        "b5e0d9c049be709af1d1247b1dd6b971b16ffa192db1f7ebf876f655c6b0eba6",
    ),
    (
        0xc8cf20,
        64,
        "207979a4160eb708962c03bc99109154b678bbdc473a42eda955a3f5b70861b3",
    ),
    (
        0xc9694c,
        11952,
        "025184096df5c4d84843b2e8a3e6e9774a48ae6498e5a8600b5fe51afa710658",
    ),
    (
        0xc9a0a8,
        18972,
        "e2a9a50d5676de8d9c5efea3aabde416d8c94953dd2d0cf838f9bb2b9aab04b2",
    ),
    (
        0xc9ec0c,
        16,
        "5a7ff3b17386f714831876e1f66b3b2c41ab046c9d3a0028d802b50428d10822",
    ),
    (
        0xca452c,
        8,
        "5103ba3de080c52a046485f800433848701faa49ab8f60241a80987ca249d7ac",
    ),
    (
        0xca4534,
        8,
        "d3c844a0173107453aa9896cdb7276470625501e7ff067cd764c7a160ece5ca3",
    ),
    (
        0xca47ec,
        8,
        "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
    ),
    (
        0xca49dc,
        8,
        "d3c844a0173107453aa9896cdb7276470625501e7ff067cd764c7a160ece5ca3",
    ),
    (
        0xca4a6c,
        8,
        "d3c844a0173107453aa9896cdb7276470625501e7ff067cd764c7a160ece5ca3",
    ),
    (
        0xca4a7c,
        8,
        "d3c844a0173107453aa9896cdb7276470625501e7ff067cd764c7a160ece5ca3",
    ),
    (
        0xca4e10,
        8,
        "5103ba3de080c52a046485f800433848701faa49ab8f60241a80987ca249d7ac",
    ),
    (
        0xca4e78,
        20,
        "d00a7e05bbc8b02cfe3ef011a288eeb1d787d8e9d9bea42002c050b8b2a56139",
    ),
    (
        0xca4e8c,
        20,
        "c3719ee73c7556f633194a0644fe570347a4a5f1c09cedde41b5f62e753e4fbf",
    ),
    (
        0xca70b0,
        336,
        "8fb81a91e8575462a69b637e398309e49f683ab7a0430e1bf671f15f96cfe775",
    ),
    (
        0xcb36dc,
        24,
        "8ec6815dfc2912ab6bc1fcec1a8e5def9008e0bbaff0a21ad3f97a6aecd4c1c0",
    ),
    (
        0xcb85fc,
        1644,
        "671f408e0f459d91457c63d89717b3937b07703b9bdeebfe868c1ad1baa62b62",
    ),
    (
        0xcb8c68,
        20,
        "25c942ded4925619f93fb980c3fde293992b8e61aa50588e1f093c2a01e5cabb",
    ),
    (
        0xd8c3c8,
        8,
        "2ce3d9dd052c51e9b635f532c8c1836f5f6300e103cf5ac7f3599a786e511f57",
    ),
];

/// Exact loaded dispatch entries used by the normal c8b220(selector,1) getter.
/// They are source data, never caller-provided selectors or an arbitrary enum.
const ATTRIBUTE_SELECTOR_TABLE: &[(u8, u16)] = &[
    (3, 239),
    (4, 186),
    (5, 228),
    (13, 253),
    (14, 221),
    (18, 56),
    (0, 21),
    (19, 173),
    (16, 250),
    (2, 210),
    (6, 180),
    (9, 215),
    (8, 218),
    (7, 183),
    (12, 126),
];

const VERIFIED_SLOTS: &[(u64, u64, u64)] = &[
    (0x5583660, 0xc8, 0xc9694c),
    (0x5583660, 0xd0, 0xc9a0a8),
    (0x55849d8, 0x18, 0xc9ec0c),
    (0x55849d8, 0x40, 0xca452c),
    (0x55849d8, 0x3c0, 0xcb8c68),
    (0x55849d8, 0x3f8, 0xc8cdf0),
    (0x55849d8, 0x408, 0xc8cf20),
    (0x55849d8, 0x658, 0xca4e78),
    (0x55849d8, 0x668, 0xca49dc),
    (0x55849d8, 0x6d0, 0xca4e8c),
    (0x5583ce8, 0x438, 0xcb36dc),
    (0x55abd68, 0x58, 0xd8c3c8),
    (0x55abd68, 0x70, 0x129a4b8),
    (0x55abd68, 0x90, 0x129fffc),
    (0x569cc88, 0x10, 0x28e28),
    (0x569cc88, 0x18, 0x4406e68),
    (0x569cc88, 0x20, 0x4406e70),
    (0x569cc88, 0x28, 0x4406e84),
    (0x569cc88, 0x38, 0x4406ed4),
    (0x569cc88, 0x48, 0x4406ef8),
    (0x569ca88, 0x38, 0x28e54),
    (0x55deba8, 0x38, 0x1f56bc8),
    (0x55deba8, 0x88, 0x1f4de2c),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Observation {
    pub(super) current_ability: i16,
    pub(super) potential_ability: i16,
    // Private raw cells are separate from the two-cell ability anchor. Never
    // serialize a reputation as an ability or require other reputations > 0.
    reputations: [i16; 3],
    // Raw signed-byte endpoints; never serialize them as visible1..20 values.
    attributes: [i16; 15],
    pub(super) guard: String,
}
impl Observation {
    pub(super) fn selected(&self, field: Field) -> i16 {
        match field {
            Field::CurrentAbility => self.current_ability,
            Field::PotentialAbility => self.potential_ability,
            Field::CurrentReputation => self.reputations[0],
            Field::HomeReputation => self.reputations[1],
            Field::WorldReputation => self.reputations[2],
            Field::CoachingAttacking => self.attributes[0],
            Field::CoachingDefending => self.attributes[1],
            Field::CoachingFitness => self.attributes[2],
            Field::JudgingPlayerAbility => self.attributes[3],
            Field::JudgingPlayerPotential => self.attributes[4],
            Field::AnalysingData => self.attributes[5],
            Field::CoachingGoalkeeping => self.attributes[6],
            Field::JudgingStaffAbility => self.attributes[7],
            Field::Motivating => self.attributes[8],
            Field::PeopleManagement => self.attributes[9],
            Field::CoachingPossession => self.attributes[10],
            Field::CoachingSetPieces => self.attributes[11],
            Field::CoachingTactical => self.attributes[12],
            Field::CoachingTechnical => self.attributes[13],
            Field::Determination => self.attributes[14],
        }
    }
}

/// No native address, bytes, admission capability or wire representation.
/// An unknown attempt never creates this proof, even when its value matches.
#[derive(Clone)]
pub(super) struct ReadbackProof {
    full_state: [u8; 32],
    owner: [u8; 32],
    before_pair: [i16; 2],
    after_pair: [i16; 2],
    before_value: i16,
    after_value: i16,
    field: Field,
    frame: FrameIdentity,
    write_kind: WriteKind,
}

/// Process-local original facts, minted only from an actual successful model
/// attempt and retained only after later readback and Main-root cleanup. No
/// address or deserializable capability survives the callback.
#[derive(Clone)]
pub(super) struct SealedTransition {
    pub(super) target: ObservedTarget,
    pub(super) field: Field,
    pub(super) before_value: i16,
    pub(super) after_value: i16,
    pub(super) before_pair: [i16; 2],
    pub(super) after_pair: [i16; 2],
    full_state: [u8; 32],
    owner: [u8; 32],
}
impl ReadbackProof {
    pub(super) fn seal(&self, target: &ObservedTarget) -> SealedTransition {
        SealedTransition {
            target: target.clone(),
            field: self.field,
            before_value: self.before_value,
            after_value: self.after_value,
            before_pair: self.before_pair,
            after_pair: self.after_pair,
            full_state: self.full_state,
            owner: self.owner,
        }
    }
}
impl SealedTransition {
    fn require_current(&self, target: &ObservedTarget, actual: &Sample) -> Result<(), String> {
        if &self.target != target
            || actual.pair() != self.after_pair
            || actual.selected(self.field) != self.after_value
            || actual.digest(false) != self.full_state
            || actual.digest(true) != self.owner
        {
            return Err(
                "Staff inverse no longer matches its genuine original terminal state and owner"
                    .into(),
            );
        }
        Ok(())
    }
}

pub(super) enum Attempt {
    Rejected(String),
    Unknown {
        reason: String,
        model_entry: Entry,
        store_entry: Entry,
    },
    Applied {
        before: Observation,
        after: Observation,
        proof: ReadbackProof,
    },
}

// These types intentionally cannot be sent, serialized or supplied by callers.
// Distinct wrappers prevent Person/ActualPerson/primary receiver substitution.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Person(u64, PhantomData<Rc<()>>);
#[derive(Clone, Debug, PartialEq, Eq)]
struct NonPlayer(u64, PhantomData<Rc<()>>);
#[derive(Clone, Debug, PartialEq, Eq)]
struct ActualPerson(u64, PhantomData<Rc<()>>);
#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    address: u64,
    bytes: Vec<u8>,
    _local: PhantomData<Rc<()>>,
}

struct Watch<'scope> {
    memory: &'scope mut NativeAccess,
    base: u64,
    spans: Vec<Span>,
}
impl Watch<'_> {
    fn bytes(&mut self, address: u64, count: usize) -> Result<Vec<u8>, String> {
        let bytes = self.memory.bytes(address, count)?;
        self.spans.push(Span {
            address,
            bytes: bytes.clone(),
            _local: PhantomData,
        });
        Ok(bytes)
    }
    fn u8(&mut self, address: u64) -> Result<u8, String> {
        Ok(self.bytes(address, 1)?[0])
    }
    fn u32(&mut self, address: u64) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.bytes(address, 4)?
                .try_into()
                .map_err(|_| "Short staff u32")?,
        ))
    }
    fn u64(&mut self, address: u64) -> Result<u64, String> {
        Ok(word(&self.bytes(address, 8)?, 0))
    }
    fn header(&mut self, vptr: u64, top: i64, rtti: u64) -> Result<(), String> {
        let header = self.bytes(vptr.checked_sub(16).ok_or("Staff header underflow")?, 16)?;
        if word(&header, 0) as i64 != top || word(&header, 8) != add(self.base, rtti)? {
            return Err("Staff exact concrete subobject header changed".into());
        }
        Ok(())
    }
    fn profile(&mut self, object: u64, vptr: u64, top: i64, rtti: u64) -> Result<(), String> {
        if self.u64(object)? != add(self.base, vptr)? {
            return Err("Staff concrete native object profile changed".into());
        }
        self.header(add(self.base, vptr)?, top, rtti)
    }
    fn signed_word(&mut self, vptr: u64, before: u64, expected: i64) -> Result<(), String> {
        let address = add(self.base, vptr)?
            .checked_sub(before)
            .ok_or("Staff vbase underflow")?;
        if self.u64(address)? as i64 != expected {
            return Err("Staff concrete virtual-base conversion changed".into());
        }
        Ok(())
    }
}
fn pointer(value: u64) -> Result<u64, String> {
    if value == 0 || !value.is_multiple_of(8) {
        return Err("Staff native record identity is null or unaligned".into());
    }
    Ok(value)
}
fn word(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("fixed native word"),
    )
}
fn number(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("fixed Person number"),
    )
}
fn scalar(bytes: &[u8], offset: usize) -> i16 {
    i16::from_le_bytes(
        bytes[offset..offset + 2]
            .try_into()
            .expect("fixed NPC ability"),
    )
}
fn cell(bytes: &[u8], field: Field) -> i16 {
    match field.cell_width() {
        super::NativeCellWidth::Byte => i16::from(bytes[field.offset()] as i8),
        super::NativeCellWidth::Halfword => scalar(bytes, field.offset()),
    }
}
fn attribute_role_allowed(role: u8) -> bool {
    role >= 2
        && !matches!(
            role,
            4 | 5
                | 6
                | 7
                | 8
                | 9
                | 24
                | 25
                | 28
                | 29
                | 38
                | 39
                | 46
                | 47
                | 66
                | 67
                | 68
                | 69
                | 70
                | 71
                | 84
                | 85
        )
}
fn attribute_source_allowed(field: Field, scale: u8, role: u8) -> bool {
    !field.is_attribute()
        || (scale & 1 == 1
            && attribute_role_allowed(role)
            && field.attribute_selector().is_some_and(|selector| {
                ATTRIBUTE_SELECTOR_TABLE.iter().any(|row| row.0 == selector)
            }))
}
fn pair_valid(pair: [i16; 2]) -> bool {
    1 <= pair[0] && pair[0] <= pair[1] && pair[1] <= 200
}
fn selected_pair(mut pair: [i16; 2], field: Field, value: i16) -> [i16; 2] {
    match field {
        Field::CurrentAbility => pair[0] = value,
        Field::PotentialAbility => pair[1] = value,
        Field::CurrentReputation
        | Field::HomeReputation
        | Field::WorldReputation
        | Field::CoachingAttacking
        | Field::CoachingDefending
        | Field::CoachingFitness
        | Field::JudgingPlayerAbility
        | Field::JudgingPlayerPotential
        | Field::AnalysingData
        | Field::CoachingGoalkeeping
        | Field::JudgingStaffAbility
        | Field::Motivating
        | Field::PeopleManagement
        | Field::CoachingPossession
        | Field::CoachingSetPieces
        | Field::CoachingTactical
        | Field::CoachingTechnical
        | Field::Determination => {}
    }
    pair
}
fn scalar_transition(
    field: Field,
    before_value: i16,
    after_value: i16,
    before_pair: [i16; 2],
    after_pair: [i16; 2],
) -> bool {
    field.accepts_observed(before_value)
        && field.accepts(after_value)
        && field.display(before_value) != field.display(after_value)
        && pair_valid(before_pair)
        && pair_valid(after_pair)
        && match field {
            Field::CurrentAbility => before_pair[0] == before_value,
            Field::PotentialAbility => before_pair[1] == before_value,
            Field::CurrentReputation
            | Field::HomeReputation
            | Field::WorldReputation
            | Field::CoachingAttacking
            | Field::CoachingDefending
            | Field::CoachingFitness
            | Field::JudgingPlayerAbility
            | Field::JudgingPlayerPotential
            | Field::AnalysingData
            | Field::CoachingGoalkeeping
            | Field::JudgingStaffAbility
            | Field::Motivating
            | Field::PeopleManagement
            | Field::CoachingPossession
            | Field::CoachingSetPieces
            | Field::CoachingTactical
            | Field::CoachingTechnical
            | Field::Determination => true,
        }
        && selected_pair(before_pair, field, after_value) == after_pair
}

/// Non-cloneable callback-local code witness. It cannot be re-used next frame
/// or minted from wire data, and performs no constructor/native call.
struct CodeProof {
    frame: FrameIdentity,
    _local: PhantomData<Rc<()>>,
}
fn proofs(scope: &mut EngineScope) -> Result<CodeProof, String> {
    scope.check_bound_load_lease()?;
    scope.check_idle()?;
    let base = scope.base();
    for &(rva, bytes, sha) in CODE_PROFILE {
        let address = add(base, rva)?;
        scope.memory().executable(address, bytes)?;
        if format!(
            "{:x}",
            Sha256::digest(scope.memory().bytes(address, bytes)?)
        ) != sha
        {
            return Err("Pinned standalone staff native source bytes changed".into());
        }
    }
    for &(selector, expected) in ATTRIBUTE_SELECTOR_TABLE {
        let address = add(
            base,
            LAYOUT.attribute_selector_table + u64::from(selector) * 2,
        )?;
        if scope.memory().bytes(address, 2)?.as_slice() != expected.to_le_bytes() {
            return Err("Staff fixed attribute getter selector table changed".into());
        }
    }
    scope.check_idle()?;
    Ok(CodeProof {
        frame: scope.frame_identity(),
        _local: PhantomData,
    })
}
impl CodeProof {
    fn check(&self, scope: &EngineScope) -> Result<(), String> {
        scope.check_bound_load_lease()?;
        if self.frame != scope.frame_identity() {
            return Err("Staff source proof crossed its native callback lifetime".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Vector {
    begin: u64,
    end: u64,
    count: u64,
    _local: PhantomData<Rc<()>>,
}
fn vector(w: &mut Watch<'_>, header: u64) -> Result<Vector, String> {
    let bytes = w.bytes(header, 16)?;
    let begin = word(&bytes, 0);
    let end = word(&bytes, 8);
    if (begin == 0) != (end == 0) || !begin.is_multiple_of(8) || !end.is_multiple_of(8) {
        return Err("Staff database vector alignment/null header changed".into());
    }
    let size = end
        .checked_sub(begin)
        .filter(|bytes| bytes % 8 == 0)
        .ok_or("Staff database vector is reversed or truncated")?;
    if size / 8 > MAX_ROWS {
        return Err("Staff database vector exceeds its fixed row bound".into());
    }
    Ok(Vector {
        begin,
        end,
        count: size / 8,
        _local: PhantomData,
    })
}
fn vector_row(w: &mut Watch<'_>, vector: &Vector, index: u32) -> Result<Option<u64>, String> {
    if u64::from(index) >= vector.count {
        return Ok(None);
    }
    Ok(Some(pointer(
        w.u64(add(vector.begin, u64::from(index) * 8)?)?,
    )?))
}

/// Passively reproduces 106696c's mode-dependent fast/fallback selection.
/// It checks each header actually used, never invokes the asserting resolver,
/// and conservatively rejects any accessible fast/fallback row disagreement.
fn row(w: &mut Watch<'_>, manager: u64, index: u32, mode: u8) -> Result<u64, String> {
    if u64::from(index) >= MAX_ROWS {
        return Err("Staff database index is outside its 23-bit bound".into());
    }
    let fast = vector(w, add(manager, 0x68)?)?;
    let fast_row = vector_row(w, &fast, index)?;
    let fallback_header = w.u64(add(manager, 0x88)?)?;
    let fallback_row = if fallback_header == 0 {
        None
    } else {
        let fallback = vector(w, pointer(fallback_header)?)?;
        vector_row(w, &fallback, index)?
    };
    if let (Some(fast), Some(fallback)) = (fast_row, fallback_row) {
        if fast != fallback {
            return Err("Staff fast and fallback database rows disagree".into());
        }
    }
    if mode & 1 == 0 {
        if let Some(fast) = fast_row {
            return Ok(fast);
        }
    }
    fallback_row.ok_or_else(|| "Staff selected database row is absent or out of bounds".into())
}

/// Reached native policy reads are recorded in their real branch order.
/// No provider/disclosure/audit/mode flag is changed to gain admission.
fn provider(w: &mut Watch<'_>) -> Result<(), String> {
    let provider = pointer(w.u64(add(w.base, 0x56d2cb0)?)?)?;
    w.profile(provider, 0x55deba8, 0, 0x55decd8)?;
    if !provider_unhandled(|rva| w.u8(add(w.base, rva)?))? {
        return Err("Staff ordinary provider currently returns a masked handled value".into());
    }
    // Preserve even currently non-reached flags as extra conservative guards.
    // The branch witness above remains separate and in original read order.
    for rva in [
        LAYOUT.loaded,
        0x56d499f,
        0x56d4950,
        LAYOUT.mode,
        0x56d49a1,
        0x56d498a,
        0x56d498b,
    ] {
        w.u8(add(w.base, rva)?)?;
    }
    Ok(())
}

fn provider_unhandled(mut read: impl FnMut(u64) -> Result<u8, String>) -> Result<bool, String> {
    if read(LAYOUT.loaded)? != 1 {
        return Ok(false);
    }
    if read(0x56d499f)? == 1 {
        let disclosure = read(0x56d4950)?;
        if !(1..=3).contains(&disclosure) && read(LAYOUT.mode)? == 1 && read(0x56d49a1)? != 1 {
            return Ok(true);
        }
    }
    Ok(read(0x56d498b)? & 1 != 0)
}

/// Only owned observations from the current callback. No heap context entry is
/// read: 11d98dc/11d9908 select the process-static default when begin == end.
/// Its canonical None handler's v38 is pinned literal-false 28e54, so the
/// unchanged 11d9874 returns at 11d9938 before subsequent virtual callbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NaturalAuditReturn {
    context_header: [u8; 16],
    default_carrier: [u8; 16],
    none_handler: u64,
    _local: PhantomData<Rc<()>>,
}

fn empty_audit_context(header: &[u8; 16]) -> bool {
    let begin = word(header, 0);
    begin == word(header, 8) && begin.is_multiple_of(8)
}

fn natural_audit_return(w: &mut Watch<'_>, types: u64) -> Result<NaturalAuditReturn, String> {
    let context_header: [u8; 16] = w
        .bytes(add(w.base, LAYOUT.audit_context)?, 16)?
        .try_into()
        .map_err(|_| "Staff audit-context header has the wrong extent")?;
    if !empty_audit_context(&context_header) {
        return Err("Staff editing is unsupported for the current nonempty audit context".into());
    }
    let default_carrier: [u8; 16] = w
        .bytes(add(w.base, LAYOUT.audit_default)?, 16)?
        .try_into()
        .map_err(|_| "Staff default audit carrier has the wrong extent")?;
    let none_handler = add(types, LAYOUT.none_offset)?;
    if word(&default_carrier, 0) != none_handler {
        return Err(
            "Staff editing requires the naturally selected canonical default None audit carrier"
                .into(),
        );
    }
    // Both objects must be the real, already initialized singleton layout.
    // Neither the factory, a constructor nor the None truth method is called.
    w.profile(types, LAYOUT.types_vptr, 0, LAYOUT.types_rtti)?;
    w.profile(none_handler, LAYOUT.none_vptr, 0, LAYOUT.none_rtti)?;
    if w.u8(add(none_handler, 8)?)? != 0 {
        return Err("Staff default audit handler is outside the initialized None subset".into());
    }
    Ok(NaturalAuditReturn {
        context_header,
        default_carrier,
        none_handler,
        _local: PhantomData,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    frame: FrameIdentity,
    target: ObservedTarget,
    person: Person,
    primary: NonPlayer,
    actual_person: ActualPerson,
    body: [u8; NPC_BYTES],
    contract_role: u8,
    spans: Vec<Span>,
    int_handler: u64,
    natural_audit_return: NaturalAuditReturn,
    _local: PhantomData<Rc<()>>,
}
impl Sample {
    fn pair(&self) -> [i16; 2] {
        [scalar(&self.body, LAYOUT.ca), scalar(&self.body, LAYOUT.pa)]
    }
    fn selected(&self, field: Field) -> i16 {
        cell(&self.body, field)
    }
    fn require_field(&self, field: Field) -> Result<(), String> {
        if !field.accepts_observed(self.selected(field)) {
            return Err("The selected staff scalar has no supported positive stored value".into());
        }
        if !attribute_source_allowed(field, self.body[LAYOUT.attribute_scale], self.contract_role) {
            return Err("Staff attribute requires its actual scaled byte and eligible current FULL_CONTRACT role; unscaled/fallback sources are unsupported".into());
        }
        Ok(())
    }
    fn digest(&self, owner_only: bool) -> [u8; 32] {
        state_digest(&self.target, self.primary.0, &self.spans, owner_only)
    }
    fn observation(&self) -> Observation {
        Observation {
            current_ability: self.pair()[0],
            potential_ability: self.pair()[1],
            reputations: [
                self.selected(Field::CurrentReputation),
                self.selected(Field::HomeReputation),
                self.selected(Field::WorldReputation),
            ],
            attributes: Field::ATTRIBUTE_FIELDS.map(|field| self.selected(field)),
            // The exact complete state includes BOTH current ability cells.
            // No scalar normalization can hide companion or neighbor drift.
            guard: format!("{:x}", Sha256::digest(self.digest(false))),
        }
    }
}

fn state_digest(
    target: &ObservedTarget,
    primary: u64,
    spans: &[Span],
    owner_only: bool,
) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(if owner_only {
        b"fm27-staff-owner/v1".as_slice()
    } else {
        b"fm27-staff-complete-state/v1".as_slice()
    });
    for value in [
        target.person_uid,
        target.person_index,
        target.manager_uid,
        target.manager_index,
        target.team_uid,
        target.team_index,
        target.club_uid,
        target.club_index,
    ] {
        hash.update(value.to_le_bytes());
    }
    // The label comes only from the independently retained Main member row.
    // Bind its exact bytes so later readback cannot relabel a proved actor.
    hash.update((target.person_name.len() as u64).to_le_bytes());
    hash.update(target.person_name.as_bytes());
    hash.update((target.context_fingerprint.len() as u64).to_le_bytes());
    hash.update(target.context_fingerprint.as_bytes());
    for span in spans {
        if owner_only && span.address == primary && span.bytes.len() == NPC_BYTES {
            continue;
        }
        hash.update(span.address.to_le_bytes());
        hash.update((span.bytes.len() as u64).to_le_bytes());
        hash.update(&span.bytes);
    }
    hash.finalize().into()
}

fn target_valid(target: &ObservedTarget) -> Result<(), String> {
    for (uid, index) in [
        (target.person_uid, target.person_index),
        (target.manager_uid, target.manager_index),
        (target.team_uid, target.team_index),
        (target.club_uid, target.club_index),
    ] {
        if uid == 0 || uid > i32::MAX as u32 || u64::from(index) >= MAX_ROWS {
            return Err("Staff owned Main source has an invalid independent UID/index".into());
        }
    }
    if target.person_name.is_empty()
        || target.person_name.len() > 256
        || target.person_name.chars().count() > 120
    {
        return Err("Staff owned Main member name is absent or oversized".into());
    }
    if target.context_fingerprint.is_empty() || target.context_fingerprint.len() > 1024 {
        return Err("Staff owned Main context fingerprint is absent or oversized".into());
    }
    Ok(())
}
fn own_record(w: &mut Watch<'_>, object: u64, uid: u32, index: u32) -> Result<(), String> {
    if w.u32(add(object, 8)?)? != index || w.u32(add(object, 12)?)? != uid {
        return Err(
            "Staff native row index/UID differs from the independent current Main source".into(),
        );
    }
    Ok(())
}
fn sample(
    scope: &mut EngineScope,
    target: &ObservedTarget,
    proof: &CodeProof,
) -> Result<Sample, String> {
    target_valid(target)?;
    proof.check(scope)?;
    scope.check_idle()?;
    let base = scope.base();
    let frame = scope.frame_identity();
    let mut w = Watch {
        memory: scope.memory(),
        base,
        spans: Vec::new(),
    };
    provider(&mut w)?;
    pointer(w.u64(add(base, LAYOUT.game)?)?)?;
    let mode = w.u8(add(base, LAYOUT.mode)?)?;
    let person_db = pointer(w.u64(add(base, LAYOUT.person_db)?)?)?;
    w.profile(person_db, 0x55a19b8, 0, 0x55a3058)?;
    let person = Person(
        row(&mut w, person_db, target.person_index, mode)?,
        PhantomData,
    );
    own_record(&mut w, person.0, target.person_uid, target.person_index)?;
    let primary = NonPlayer(
        pointer(
            person
                .0
                .checked_sub(LAYOUT.person as u64)
                .ok_or("Staff Person-to-complete-object underflow")?,
        )?,
        PhantomData,
    );
    let actual_person = ActualPerson(add(primary.0, LAYOUT.actual_person as u64)?, PhantomData);
    w.profile(primary.0, LAYOUT.primary_vptr, 0, LAYOUT.npc_rtti)?;
    w.profile(
        actual_person.0,
        LAYOUT.actual_person_vptr,
        -0xf8,
        LAYOUT.npc_rtti,
    )?;
    w.profile(person.0, LAYOUT.person_vptr, -0x208, LAYOUT.npc_rtti)?;
    for (vptr, before, expected) in [
        (LAYOUT.primary_vptr, 0x20, 0x208),
        (LAYOUT.primary_vptr, 0x18, 0xf8),
        (LAYOUT.actual_person_vptr, 0x28, -0xf8),
        (LAYOUT.actual_person_vptr, 0x20, -0xf8),
        (LAYOUT.actual_person_vptr, 0x18, 0x110),
        (LAYOUT.person_vptr, 0x28, -0x208),
        (LAYOUT.person_vptr, 0x20, -0x208),
        (LAYOUT.person_vptr, 0x18, -0x208),
        (LAYOUT.person_vptr, 0x6e0, -0x208),
        (LAYOUT.person_vptr, 0x668, -0x208),
        (LAYOUT.person_vptr, 0x3d0, -0x110),
        (LAYOUT.person_vptr, 0x408, -0x208),
        (LAYOUT.person_vptr, 0x418, -0x208),
    ] {
        w.signed_word(vptr, before, expected)?;
    }
    for &(vptr, slot, entry) in VERIFIED_SLOTS {
        if w.u64(add(base, vptr + slot)?)? != add(base, entry)? {
            return Err("Staff closed concrete provider/model/carrier method changed".into());
        }
    }
    let body: [u8; NPC_BYTES] = w
        .bytes(primary.0, NPC_BYTES)?
        .try_into()
        .map_err(|_| "Staff complete NPC body has the wrong extent")?;
    if word(&body, 0) != add(base, LAYOUT.primary_vptr)?
        || word(&body, LAYOUT.actual_person) != add(base, LAYOUT.actual_person_vptr)?
        || word(&body, LAYOUT.person) != add(base, LAYOUT.person_vptr)?
        || number(&body, LAYOUT.person + 8) != target.person_index
        || number(&body, LAYOUT.person + 12) != target.person_uid
        || !pair_valid([scalar(&body, LAYOUT.ca), scalar(&body, LAYOUT.pa)])
    {
        return Err("Staff complete NPC identity or coupled CA/PA anchor changed".into());
    }
    let contract = pointer(word(&body, LAYOUT.actual_person + LAYOUT.contract))?;
    if word(&body, LAYOUT.actual_person + LAYOUT.alternate) != 0 {
        return Err("Staff current employment has an alternate contract holder".into());
    }
    w.profile(contract, 0x55abd68, 0, 0x55abd40)?;
    let contract_body = w.bytes(contract, CONTRACT_BYTES)?;
    let contract_role = contract_body[LAYOUT.contract_role];
    if word(&contract_body, 8) != person.0 || contract_role < 2 {
        return Err("Staff FULL_CONTRACT Person/role does not prove current employment".into());
    }
    let team = pointer(word(&contract_body, 0x10))?;
    w.profile(team, 0x55c2e40, 0, 0x55c3088)?;
    own_record(&mut w, team, target.team_uid, target.team_index)?;
    if w.u8(add(team, 0x2f)?)? != 0 {
        return Err("Staff employer is outside the current actual Team subset".into());
    }
    let club = pointer(w.u64(add(team, 0x30)?)?)?;
    w.profile(club, 0x559cf48, 0, 0x559da18)?;
    own_record(&mut w, club, target.club_uid, target.club_index)?;
    let team_db = pointer(w.u64(add(base, LAYOUT.team_db)?)?)?;
    w.profile(team_db, 0x55a1c88, 0, 0x55a30e8)?;
    if row(&mut w, team_db, target.team_index, mode)? != team {
        return Err("Staff employer is not the independently owned native Team row".into());
    }
    let club_db = pointer(w.u64(add(base, LAYOUT.club_db)?)?)?;
    w.profile(club_db, 0x55a1508, 0, 0x55a2f68)?;
    if row(&mut w, club_db, target.club_index, mode)? != club {
        return Err("Staff employer is not the independently owned native Club row".into());
    }
    let manager = row(&mut w, person_db, target.manager_index, mode)?;
    own_record(&mut w, manager, target.manager_uid, target.manager_index)?;
    // Observe only the real initialized primitive handler; this never runs the
    // lazy type factory or a constructor to qualify an uninitialized target.
    let types = pointer(w.u64(add(base, LAYOUT.primitive_types)?)?)?;
    let int_handler = add(types, 0x28)?;
    if w.u64(int_handler)? != add(base, 0x569cc88)? || w.u8(add(int_handler, 8)?)? != 1 {
        return Err("Staff ordinary Int32 carrier singleton is not already initialized".into());
    }
    let natural_audit_return = natural_audit_return(&mut w, types)?;
    // AUDIT's own mutable event/job/network buffers are deliberately not part
    // of the NPC gameplay body and are never read, cleared or restored here.
    let audit = pointer(w.u64(add(base, 0x56a49e0)?)?)?;
    w.profile(audit, 0x54eda20, 0, 0x54eda60)?;
    if w.u8(add(audit, 0x198)?)? > 1 {
        return Err("Staff ordinary AUDIT receiver enabled state is invalid".into());
    }
    let result = Sample {
        frame,
        target: target.clone(),
        person,
        primary,
        actual_person,
        body,
        contract_role,
        spans: w.spans,
        int_handler,
        natural_audit_return,
        _local: PhantomData,
    };
    scope.check_idle()?;
    proof.check(scope)?;
    Ok(result)
}
fn stable(
    scope: &mut EngineScope,
    target: &ObservedTarget,
    proof: &CodeProof,
) -> Result<Sample, String> {
    let first = sample(scope, target, proof)?;
    let second = sample(scope, target, proof)?;
    if first != second {
        return Err(
            "Staff complete actor, employment, database or provider changed during inspection"
                .into(),
        );
    }
    Ok(second)
}

pub(super) fn inspect(
    scope: &mut EngineScope,
    target: &ObservedTarget,
    field: Field,
) -> Result<Observation, String> {
    let proof = proofs(scope)?;
    let observed = stable(scope, target, &proof)?;
    observed.require_field(field)?;
    Ok(observed.observation())
}

#[repr(C, align(8))]
struct IntCarrier {
    handler: u64,
    value: i32,
    padding: u32,
}
unsafe extern "C" {
    fn fm27_model_set_u32_noexcept(
        entry: usize,
        owner: *mut c_void,
        data_id: u32,
        carrier: *const c_void,
        attempted: *mut u32,
        handled: *mut u32,
    ) -> u32;
}
fn preserved(before: &Sample, after: &Sample, field: Field) -> bool {
    if before.frame != after.frame
        || before.target != after.target
        || before.person != after.person
        || before.primary != after.primary
        || before.actual_person != after.actual_person
        || before.contract_role != after.contract_role
        || before.int_handler != after.int_handler
        || before.natural_audit_return != after.natural_audit_return
        || before.spans.len() != after.spans.len()
    {
        return false;
    }
    preserved_bytes(
        &before.body,
        &after.body,
        before.primary.0,
        &before.spans,
        &after.spans,
        field,
    )
}
fn preserved_bytes(
    before_body: &[u8; NPC_BYTES],
    after_body: &[u8; NPC_BYTES],
    primary: u64,
    before_spans: &[Span],
    after_spans: &[Span],
    field: Field,
) -> bool {
    if before_spans.len() != after_spans.len() {
        return false;
    }
    let offset = field.offset();
    let width = field.cell_width().bytes();
    let mut expected = *before_body;
    expected[offset..offset + width].copy_from_slice(&after_body[offset..offset + width]);
    if expected != *after_body {
        return false;
    }
    for (old, new) in before_spans.iter().zip(after_spans) {
        if old.address != new.address || old.bytes.len() != new.bytes.len() {
            return false;
        }
        if old.address == primary && old.bytes.len() == NPC_BYTES {
            if new.bytes.as_slice() != expected.as_slice() {
                return false;
            }
        } else if old.bytes != new.bytes {
            return false;
        }
    }
    true
}
fn boundary_outcome(status: u32, attempted: u32, handled: u32) -> Result<(), Entry> {
    if (status, attempted, handled) == (0, 1, 1) {
        Ok(())
    } else {
        Err(if attempted == 1 {
            Entry::Entered
        } else {
            Entry::Unverified
        })
    }
}

fn unknown(reason: impl Into<String>, model_entry: Entry) -> Attempt {
    Attempt::Unknown {
        reason: reason.into(),
        model_entry,
        store_entry: Entry::NotEntered,
    }
}
fn unknown_store(reason: impl Into<String>) -> Attempt {
    Attempt::Unknown {
        reason: reason.into(),
        model_entry: Entry::NotEntered,
        store_entry: Entry::Entered,
    }
}

pub(super) fn apply(
    scope: &mut EngineScope,
    target: &ObservedTarget,
    field: Field,
    expected: i16,
    requested: i16,
    guard: &str,
    inverse: Option<&SealedTransition>,
) -> Attempt {
    // All failures here are authoritatively before the fixed model boundary.
    let prepared = (|| -> Result<(CodeProof, Sample, IntCarrier, usize), String> {
        if !field.accepts_observed(expected)
            || !field.accepts(requested)
            || field.display(expected) == field.display(requested)
        {
            return Err("Staff scalar/inverse range or no-op is invalid".into());
        }
        let proof = proofs(scope)?;
        let before = stable(scope, target, &proof)?;
        before.require_field(field)?;
        if let Some(original) = inverse {
            if original.field != field
                || original.after_value != expected
                || original.before_value != requested
            {
                return Err(
                    "Staff normal inverse differs from its sealed original endpoints".into(),
                );
            }
            original.require_current(target, &before)?;
        }
        if before.selected(field) != expected
            || before.observation().guard != guard
            || !pair_valid(selected_pair(before.pair(), field, requested))
        {
            return Err(
                "Staff exact current state, companion CA/PA or expected value conflicts".into(),
            );
        }
        let carrier = IntCarrier {
            handler: before.int_handler,
            value: field
                .normal_input(requested)
                .ok_or("Staff normal setter input is not exact")?,
            padding: 0,
        };
        scope.memory().writable(
            add(before.primary.0, field.offset() as u64)?,
            field.cell_width().bytes(),
        )?;
        let entry = usize::try_from(add(scope.base(), LAYOUT.setter)?)
            .map_err(|_| "Staff fixed model entry address width changed")?;
        if sample(scope, target, &proof)? != before {
            return Err("Staff complete state changed immediately before model dispatch".into());
        }
        Ok((proof, before, carrier, entry))
    })();
    let (proof, before, value, entry) = match prepared {
        Ok(prepared) => prepared,
        Err(reason) => return Attempt::Rejected(reason),
    };
    let mut attempted = 0;
    let mut handled = 0;
    // Own 16-byte initialized primitive storage is borrowed only synchronously.
    // CA/PA/Rep setter branches call their ordinary audit helper; this sample
    // proves its natural default-None return. The fifteen attribute branches have
    // no audit call, but retain this conservative shared admission premise.
    // No callback, registry entry, flag or helper call is substituted.
    // No native read, code pin, constructor or sample may intervene here.
    if let Err(reason) = scope.check_before_scalar_write() {
        return Attempt::Rejected(reason);
    }
    let status = unsafe {
        fm27_model_set_u32_noexcept(
            entry,
            before.primary.0 as *mut c_void,
            field.data_id(),
            (&value as *const IntCarrier).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if let Err(model_entry) = boundary_outcome(status, attempted, handled) {
        return unknown("Staff model boundary did not establish a normal handled result; outcome is unknown; do not retry", model_entry);
    }
    let after = match stable(scope, target, &proof) {
        Ok(after) => after,
        Err(_) => return unknown("Staff model entered; complete independent readback or native scope is unknown; do not retry", Entry::Entered),
    };
    if after.require_field(field).is_err()
        || after.selected(field) != requested
        || !scalar_transition(
            field,
            before.selected(field),
            after.selected(field),
            before.pair(),
            after.pair(),
        )
        || !preserved(&before, &after, field)
    {
        return unknown("Staff model entered; complete actor/employment/provider/companion preservation conflicts; do not retry", Entry::Entered);
    }
    let readback = ReadbackProof {
        full_state: after.digest(false),
        owner: after.digest(true),
        before_pair: before.pair(),
        after_pair: after.pair(),
        before_value: before.selected(field),
        after_value: after.selected(field),
        field,
        frame: scope.frame_identity(),
        write_kind: WriteKind::NormalModelSetter,
    };
    Attempt::Applied {
        before: before.observation(),
        after: after.observation(),
        proof: readback,
    }
}

fn restored_attribute_transition(
    field: Field,
    before: i16,
    after: i16,
    before_pair: [i16; 2],
    after_pair: [i16; 2],
) -> bool {
    field.is_attribute()
        && field.accepts(before)
        && field.accepts_observed(after)
        && after % 5 != 0
        && field.display(before) != field.display(after)
        && pair_valid(before_pair)
        && before_pair == after_pair
}

/// Original-receipt-only inverse. The sole destination/byte is derived from
/// finite sealed facts plus a fresh callback-local Sample. No wire raw value,
/// pointer, width or user-selectable restoration mode is accepted here.
pub(super) fn restore_original_attribute(
    scope: &mut EngineScope,
    target: &ObservedTarget,
    original: &SealedTransition,
    guard: &str,
) -> Attempt {
    let field = original.field;
    let prepared = (|| -> Result<(CodeProof, Sample), String> {
        if !restored_attribute_transition(
            field,
            original.after_value,
            original.before_value,
            original.after_pair,
            original.before_pair,
        ) || scope.memory().has_written()
        {
            return Err("Staff exact-byte inverse has no supported original transition".into());
        }
        let proof = proofs(scope)?;
        let before = stable(scope, target, &proof)?;
        before.require_field(field)?;
        original.require_current(target, &before)?;
        if before.observation().guard != guard {
            return Err(
                "Staff exact-byte inverse requires the complete fresh current guard".into(),
            );
        }
        scope
            .memory()
            .writable(add(before.primary.0, field.offset() as u64)?, 1)?;
        if sample(scope, target, &proof)? != before {
            return Err("Staff state changed immediately before original-byte restoration".into());
        }
        scope.check_before_scalar_write()?;
        Ok((proof, before))
    })();
    let (proof, before) = match prepared {
        Ok(value) => value,
        Err(reason) => return Attempt::Rejected(reason),
    };
    let address = match add(before.primary.0, field.offset() as u64) {
        Ok(address) => address,
        Err(reason) => return Attempt::Rejected(reason),
    };
    let restored = scope
        .memory()
        .write_original_staff_byte(address, original.before_value as u8);
    if let Err(reason) = restored {
        return if scope.memory().has_written() {
            unknown_store(reason)
        } else {
            Attempt::Rejected(reason)
        };
    }
    let after = match stable(scope, target, &proof) {
        Ok(after) => after,
        Err(reason) => return unknown_store(reason),
    };
    if after.require_field(field).is_err()
        || after.selected(field) != original.before_value
        || !restored_attribute_transition(
            field,
            before.selected(field),
            after.selected(field),
            before.pair(),
            after.pair(),
        )
        || !preserved(&before, &after, field)
    {
        return unknown_store("Staff original byte was entered but complete selected-only restoration could not be confirmed");
    }
    let readback = ReadbackProof {
        full_state: after.digest(false),
        owner: after.digest(true),
        before_pair: before.pair(),
        after_pair: after.pair(),
        before_value: before.selected(field),
        after_value: after.selected(field),
        field,
        frame: scope.frame_identity(),
        write_kind: WriteKind::OriginalAttributeByte,
    };
    Attempt::Applied {
        before: before.observation(),
        after: after.observation(),
        proof: readback,
    }
}

/// Called only after a separately reacquired trusted Main target and a newly
/// bound load lease. A same-frame sample cannot count as independent readback.
/// This function cannot turn an exception/unknown outcome into confirmation.
pub(super) fn readback(
    scope: &mut EngineScope,
    target: &ObservedTarget,
    expected: &ReadbackProof,
) -> Result<Observation, String> {
    if scope.frame_identity() == expected.frame {
        return Err("Staff readback must use a distinct later native callback".into());
    }
    let valid_transition = match expected.write_kind {
        WriteKind::NormalModelSetter => scalar_transition,
        WriteKind::OriginalAttributeByte => restored_attribute_transition,
    };
    if !valid_transition(
        expected.field,
        expected.before_value,
        expected.after_value,
        expected.before_pair,
        expected.after_pair,
    ) {
        return Err("Staff readback proof has an invalid coupled scalar transition".into());
    }
    let proof = proofs(scope)?;
    let actual = stable(scope, target, &proof)?;
    actual.require_field(expected.field)?;
    if actual.pair() != expected.after_pair
        || actual.selected(expected.field) != expected.after_value
        || actual.digest(false) != expected.full_state
        || actual.digest(true) != expected.owner
    {
        return Err("Staff later actual readback differs from its exact expected state or owner proof; outcome is unknown; do not retry".into());
    }
    Ok(actual.observation())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> ObservedTarget {
        ObservedTarget {
            person_uid: 100,
            person_index: 7,
            person_name: "Fictional Staff Member".into(),
            manager_uid: 200,
            manager_index: 8,
            team_uid: 300,
            team_index: 9,
            club_uid: 400,
            club_index: 10,
            context_fingerprint: "same-owned-main-context".into(),
        }
    }
    // Pure fixture only: no NativeAccess, game address or model call is made.
    fn body() -> [u8; NPC_BYTES] {
        let mut body = [0x5a; NPC_BYTES];
        body[LAYOUT.ca..LAYOUT.ca + 2].copy_from_slice(&100i16.to_le_bytes());
        body[LAYOUT.pa..LAYOUT.pa + 2].copy_from_slice(&150i16.to_le_bytes());
        body
    }
    struct Fixture {
        target: ObservedTarget,
        body: [u8; NPC_BYTES],
        spans: Vec<Span>,
    }
    impl Fixture {
        fn digest(&self) -> [u8; 32] {
            state_digest(&self.target, 0x1000, &self.spans, false)
        }
    }
    fn fixture() -> Fixture {
        let body = body();
        Fixture {
            target: target(),
            body,
            spans: vec![
                Span {
                    address: 0x1000,
                    bytes: body.to_vec(),
                    _local: PhantomData,
                },
                Span {
                    address: 0x2000,
                    bytes: vec![0x11; CONTRACT_BYTES],
                    _local: PhantomData,
                },
                Span {
                    address: 0x3000,
                    bytes: vec![1],
                    _local: PhantomData,
                },
            ],
        }
    }
    fn change(sample: &mut Fixture, offset: usize, value: u8) {
        sample.body[offset] = value;
        sample.spans[0].bytes[offset] = value;
    }
    fn fixture_preserved(before: &Fixture, after: &Fixture, field: Field) -> bool {
        preserved_bytes(
            &before.body,
            &after.body,
            0x1000,
            &before.spans,
            &after.spans,
            field,
        )
    }

    #[test]
    fn complete_manifest_is_bounded_and_not_a_branch_prefix_sample() {
        assert_eq!(CODE_PROFILE.len(), 51);
        assert_eq!(CODE_PROFILE.iter().map(|row| row.1).sum::<usize>(), 71_460);
        assert!(CODE_PROFILE
            .iter()
            .all(|(_, bytes, hash)| *bytes <= 32 * 1024 && hash.len() == 64));
        assert_eq!(
            CODE_PROFILE
                .iter()
                .find(|row| row.0 == LAYOUT.setter)
                .map(|row| row.1),
            Some(11_952)
        );
        assert!(CODE_PROFILE.contains(&(
            0x28e54,
            8,
            "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a"
        )));
        assert!(VERIFIED_SLOTS.contains(&(LAYOUT.none_vptr, 0x38, 0x28e54)));
        assert!(CODE_PROFILE.contains(&(
            0xc8b220,
            1696,
            "cc1ae9423c2abc742fae81decd7c5831b41ed50104265e6a56986dcfef085e45"
        )));
        assert_eq!(
            ATTRIBUTE_SELECTOR_TABLE,
            &[
                (3, 239),
                (4, 186),
                (5, 228),
                (13, 253),
                (14, 221),
                (18, 56),
                (0, 21),
                (19, 173),
                (16, 250),
                (2, 210),
                (6, 180),
                (9, 215),
                (8, 218),
                (7, 183),
                (12, 126),
            ]
        );
        assert_eq!(
            ATTRIBUTE_SELECTOR_TABLE.len(),
            Field::ATTRIBUTE_FIELDS.len()
        );
        assert_eq!(
            CODE_PROFILE.iter().map(|row| row.1).sum::<usize>()
                + ATTRIBUTE_SELECTOR_TABLE.len() * 2,
            71_490
        );
        assert_eq!(Field::CoachingGoalkeeping.attribute_selector(), Some(0));
    }

    #[test]
    fn audit_context_admission_is_empty_only_without_following_heap_entries() {
        for (begin, end, admitted) in [
            (0u64, 0u64, true),
            (0x1000, 0x1000, true),
            (0x1000, 0x1010, false),
            (0x1010, 0x1000, false),
            (0, 0x1000, false),
            (0x1001, 0x1001, false),
        ] {
            let mut header = [0; 16];
            header[..8].copy_from_slice(&begin.to_le_bytes());
            header[8..].copy_from_slice(&end.to_le_bytes());
            assert_eq!(empty_audit_context(&header), admitted);
        }
        // The full sampled guard retains the complete header and carrier,
        // including bytes not read by the naturally early-returning helper.
        let mut before = fixture();
        before.spans.push(Span {
            address: LAYOUT.audit_context,
            bytes: vec![0; 16],
            _local: PhantomData,
        });
        before.spans.push(Span {
            address: LAYOUT.audit_default,
            bytes: vec![0; 16],
            _local: PhantomData,
        });
        let original = before.digest();
        for span in 3..=4 {
            for offset in 0..16 {
                before.spans[span].bytes[offset] ^= 1;
                assert_ne!(original, before.digest());
                before.spans[span].bytes[offset] ^= 1;
            }
        }
    }

    #[test]
    fn own_integer_carrier_uses_the_closed_initialized_shape() {
        assert_eq!(std::mem::size_of::<IntCarrier>(), 16);
        assert_eq!(std::mem::align_of::<IntCarrier>(), 8);
        assert_eq!(std::mem::offset_of!(IntCarrier, handler), 0);
        assert_eq!(std::mem::offset_of!(IntCarrier, value), 8);
        let value = IntCarrier {
            handler: 0x1238,
            value: 200,
            padding: 0,
        };
        assert_eq!(value.value, 200);
        assert_eq!(value.padding, 0);
    }

    #[test]
    fn coupled_pairs_preserve_the_companion_at_each_step() {
        assert!(pair_valid([1, 200]));
        for pair in [[0, 200], [150, 149], [1, 201], [-10, 100]] {
            assert!(!pair_valid(pair));
        }
        assert!(!pair_valid(selected_pair(
            [100, 150],
            Field::CurrentAbility,
            151
        )));
        assert!(!pair_valid(selected_pair(
            [100, 150],
            Field::PotentialAbility,
            99
        )));
        assert_eq!(
            selected_pair([100, 150], Field::CurrentAbility, 120),
            [120, 150]
        );
        assert_eq!(
            selected_pair([100, 150], Field::PotentialAbility, 170),
            [100, 170]
        );
        assert_eq!(Field::CurrentAbility.offset(), LAYOUT.ca);
        assert_eq!(Field::PotentialAbility.offset(), LAYOUT.pa);
        assert_eq!(Field::CurrentAbility.data_id(), 0x4e637261);
        assert_eq!(Field::PotentialAbility.data_id(), 0x4e707461);
    }

    #[test]
    fn raw_reputation_endpoints_never_become_ability_pair_values() {
        for field in [
            Field::CurrentReputation,
            Field::HomeReputation,
            Field::WorldReputation,
        ] {
            assert_eq!(selected_pair([100, 150], field, 9_000), [100, 150]);
            assert!(scalar_transition(
                field,
                1_000,
                9_000,
                [100, 150],
                [100, 150]
            ));
            assert!(!scalar_transition(
                field,
                1_000,
                9_000,
                [100, 150],
                [100, 151]
            ));
            assert!(!scalar_transition(
                field,
                1_000,
                9_000,
                [150, 100],
                [150, 100]
            ));
            for old in [0, -1, 10_001] {
                assert!(!scalar_transition(
                    field,
                    old,
                    1_000,
                    [100, 150],
                    [100, 150]
                ));
            }
        }
        assert!(scalar_transition(
            Field::CurrentAbility,
            100,
            101,
            [100, 150],
            [101, 150]
        ));
        assert!(!scalar_transition(
            Field::CurrentAbility,
            99,
            101,
            [100, 150],
            [101, 150]
        ));
        assert!(!scalar_transition(
            Field::PotentialAbility,
            150,
            99,
            [100, 150],
            [100, 99]
        ));
        let observation = Observation {
            current_ability: 100,
            potential_ability: 150,
            reputations: [5_000, 0, -1],
            attributes: [75, 0, -1, 87, 100, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50],
            guard: "fixture-only-no-authority".into(),
        };
        assert_eq!(observation.selected(Field::CurrentReputation), 5_000);
        assert_eq!(observation.selected(Field::HomeReputation), 0);
        assert_eq!(observation.selected(Field::WorldReputation), -1);
        assert!(Field::CurrentReputation.accepts(observation.selected(Field::CurrentReputation)));
        assert!(!Field::HomeReputation.accepts(observation.selected(Field::HomeReputation)));
        assert_eq!(observation.selected(Field::CurrentAbility), 100);
        assert_eq!(observation.selected(Field::PotentialAbility), 150);
    }

    #[test]
    fn shifted_ability_layout_fails_the_coupled_range_anchor() {
        let actual = body();
        assert!(pair_valid([
            scalar(&actual, LAYOUT.ca),
            scalar(&actual, LAYOUT.pa)
        ]));
        for shift in [1usize, 2, 4, 8] {
            assert!(!pair_valid([
                scalar(&actual, LAYOUT.ca + shift),
                scalar(&actual, LAYOUT.pa + shift)
            ]));
        }
    }

    #[test]
    fn every_attribute_uses_its_exact_signed_byte_range_anchor_and_rejects_shifted_layout() {
        let mut offsets = std::collections::BTreeSet::new();
        let mut selectors = std::collections::BTreeSet::new();
        let mut data_ids = std::collections::BTreeSet::new();
        for field in Field::ATTRIBUTE_FIELDS {
            assert!(offsets.insert(field.offset()));
            assert!(selectors.insert(field.attribute_selector().unwrap()));
            assert!(data_ids.insert(field.data_id()));
            assert!(field.offset() + 1 < NPC_BYTES);
            let mut actual = body();
            actual[field.offset() - 1] = 0;
            actual[field.offset() + 1] = 0;
            actual[field.offset()] = 75;
            assert!(pair_valid([
                scalar(&actual, LAYOUT.ca),
                scalar(&actual, LAYOUT.pa)
            ]));
            assert_eq!(cell(&actual, field), 75);
            assert!(field.accepts(cell(&actual, field)));
            for shifted in [field.offset() - 1, field.offset() + 1] {
                assert!(!field.accepts(i16::from(actual[shifted] as i8)));
            }
            for raw in [0u8, 4, 87, 101, 128, 255] {
                actual[field.offset()] = raw;
                assert!(!field.accepts(cell(&actual, field)));
            }
        }
    }

    #[test]
    fn selected_store_is_the_only_permitted_change_in_all_552_actor_bytes() {
        let before = fixture();
        for field in [
            Field::CurrentAbility,
            Field::PotentialAbility,
            Field::CurrentReputation,
            Field::HomeReputation,
            Field::WorldReputation,
        ]
        .into_iter()
        .chain(Field::ATTRIBUTE_FIELDS)
        {
            for offset in 0..NPC_BYTES {
                let mut after = fixture();
                change(&mut after, offset, before.body[offset] ^ 1);
                assert_eq!(
                    fixture_preserved(&before, &after, field),
                    (field.offset()..field.offset() + field.cell_width().bytes()).contains(&offset)
                );
            }
        }
    }

    #[test]
    fn attributes_require_actual_scaled_flag_and_natural_full_role_path() {
        let field = Field::CoachingAttacking;
        let excluded = [
            4, 5, 6, 7, 8, 9, 24, 25, 28, 29, 38, 39, 46, 47, 66, 67, 68, 69, 70, 71, 84, 85,
        ];
        for role in 0..=255 {
            let allowed = role >= 2 && !excluded.contains(&role);
            assert_eq!(attribute_source_allowed(field, 1, role), allowed);
            assert_eq!(attribute_source_allowed(field, 0xff, role), allowed);
            assert!(!attribute_source_allowed(field, 0, role));
            assert!(!attribute_source_allowed(field, 0xfe, role));
        }
        assert!(attribute_source_allowed(Field::CurrentAbility, 0, 4));
        assert!(attribute_source_allowed(Field::HomeReputation, 0, 4));
        assert!(scalar_transition(field, 75, 80, [100, 150], [100, 150]));
        assert!(scalar_transition(field, 87, 80, [100, 150], [100, 150]));
        assert!(!scalar_transition(field, 87, 85, [100, 150], [100, 150]));
        assert!(!scalar_transition(field, 75, 80, [100, 150], [101, 150]));
    }

    #[test]
    fn positive_raw_forward_and_exact_inverse_preserve_the_entire_neighbor_footprint() {
        for field in Field::ATTRIBUTE_FIELDS {
            for original in 1u8..=100 {
                let requested = if field.display(i16::from(original)) == 18 {
                    95
                } else {
                    90
                };
                let mut before = fixture();
                change(&mut before, field.offset(), original);
                let original_digest = before.digest();
                let mut after = fixture();
                after.body = before.body;
                after.spans = before.spans.clone();
                change(&mut after, field.offset(), requested);
                assert!(scalar_transition(
                    field,
                    i16::from(original),
                    i16::from(requested),
                    [100, 150],
                    [100, 150]
                ));
                assert!(fixture_preserved(&before, &after, field));
                if original % 5 != 0 {
                    assert!(restored_attribute_transition(
                        field,
                        i16::from(requested),
                        i16::from(original),
                        [100, 150],
                        [100, 150]
                    ));
                }
                change(&mut after, field.offset(), original);
                assert_eq!(after.digest(), original_digest);
                assert_eq!(after.body, before.body);
                change(
                    &mut after,
                    field.offset() + 1,
                    before.body[field.offset() + 1] ^ 1,
                );
                assert!(!fixture_preserved(&before, &after, field));
            }
        }
        assert!(!restored_attribute_transition(
            Field::CurrentAbility,
            100,
            87,
            [100, 150],
            [100, 150]
        ));
        assert!(!restored_attribute_transition(
            Field::Motivating,
            90,
            85,
            [100, 150],
            [100, 150]
        ));
        assert!(!restored_attribute_transition(
            Field::Motivating,
            90,
            87,
            [100, 150],
            [101, 150]
        ));
    }

    #[test]
    fn scaled_attribute_inverse_retains_exact_raw_byte_and_every_neighbor() {
        for field in Field::ATTRIBUTE_FIELDS {
            let mut before = fixture();
            change(&mut before, field.offset(), 75);
            change(&mut before, LAYOUT.attribute_scale, 0xa5);
            let original_guard = before.digest();
            let mut after = fixture();
            after.body = before.body;
            after.spans = before.spans.clone();
            change(&mut after, field.offset(), 80);
            assert!(fixture_preserved(&before, &after, field));
            assert_eq!(cell(&before.body, field), 75);
            assert_eq!(cell(&after.body, field), 80);
            assert_ne!(original_guard, after.digest());
            change(&mut after, field.offset(), 75);
            assert_eq!(original_guard, after.digest());
            change(
                &mut after,
                field.offset() + 1,
                before.body[field.offset() + 1] ^ 1,
            );
            assert!(!fixture_preserved(&before, &after, field));
            change(
                &mut after,
                field.offset() + 1,
                before.body[field.offset() + 1],
            );
            change(&mut after, LAYOUT.attribute_scale, 0xa4);
            assert!(!fixture_preserved(&before, &after, field));
        }
    }

    #[test]
    fn raw_reputation_inverse_preserves_unset_companions_and_full_actor_bytes() {
        let mut before = fixture();
        for (field, value) in [
            (Field::CurrentReputation, 5_000i16),
            (Field::HomeReputation, 0),
            (Field::WorldReputation, -1),
        ] {
            for (delta, byte) in value.to_le_bytes().into_iter().enumerate() {
                change(&mut before, field.offset() + delta, byte);
            }
        }
        let mut after = fixture();
        after.body = before.body;
        after.spans[0].bytes = after.body.to_vec();
        for (delta, byte) in 9_000i16.to_le_bytes().into_iter().enumerate() {
            change(&mut after, Field::CurrentReputation.offset() + delta, byte);
        }
        assert!(fixture_preserved(&before, &after, Field::CurrentReputation));
        assert_eq!(scalar(&after.body, Field::HomeReputation.offset()), 0);
        assert_eq!(scalar(&after.body, Field::WorldReputation.offset()), -1);
        assert_ne!(before.digest(), after.digest());
        for (delta, byte) in 5_000i16.to_le_bytes().into_iter().enumerate() {
            change(&mut after, Field::CurrentReputation.offset() + delta, byte);
        }
        assert_eq!(before.digest(), after.digest());
        change(&mut after, Field::HomeReputation.offset(), 1);
        assert!(!fixture_preserved(
            &before,
            &after,
            Field::CurrentReputation
        ));
    }

    #[test]
    fn guard_binds_both_cells_contract_provider_and_independent_main_identity() {
        let before = fixture();
        let initial = before.digest();
        for offset in [LAYOUT.ca, LAYOUT.pa, 0, NPC_BYTES - 1] {
            let mut changed = fixture();
            change(&mut changed, offset, before.body[offset] ^ 1);
            assert_ne!(initial, changed.digest());
        }
        let mut contract = fixture();
        contract.spans[1].bytes[CONTRACT_BYTES - 1] ^= 1;
        assert!(!fixture_preserved(
            &before,
            &contract,
            Field::CurrentAbility
        ));
        assert_ne!(initial, contract.digest());
        let mut provider = fixture();
        provider.spans[2].bytes[0] ^= 1;
        assert!(!fixture_preserved(
            &before,
            &provider,
            Field::CurrentAbility
        ));
        assert_ne!(initial, provider.digest());
        let mut different_uid = fixture();
        different_uid.target.person_uid += 1;
        assert_ne!(initial, different_uid.digest());
        let mut renamed = fixture();
        renamed.target.person_name.push('x');
        assert_ne!(initial, renamed.digest());
        let mut moved_row = fixture();
        moved_row.spans[0].address += 8;
        assert_ne!(initial, moved_row.digest());
    }
    #[test]
    fn ordinary_provider_uses_only_its_actually_reached_unhandled_branch() {
        use std::collections::BTreeMap;
        let mut flags = BTreeMap::from([
            (LAYOUT.loaded, 1),
            (0x56d499f, 1),
            (0x56d4950, 0),
            (LAYOUT.mode, 1),
            (0x56d49a1, 0),
            (0x56d498b, 0),
        ]);
        let mut reads = Vec::new();
        assert!(provider_unhandled(|rva| {
            reads.push(rva);
            Ok(flags[&rva])
        })
        .unwrap());
        assert_eq!(
            reads,
            vec![LAYOUT.loaded, 0x56d499f, 0x56d4950, LAYOUT.mode, 0x56d49a1]
        );
        flags.insert(0x56d4950, 2);
        reads.clear();
        assert!(!provider_unhandled(|rva| {
            reads.push(rva);
            Ok(flags[&rva])
        })
        .unwrap());
        assert_eq!(reads, vec![LAYOUT.loaded, 0x56d499f, 0x56d4950, 0x56d498b]);
        flags.insert(0x56d498b, 1);
        assert!(provider_unhandled(|rva| Ok(flags[&rva])).unwrap());
        flags.insert(LAYOUT.loaded, 0);
        reads.clear();
        assert!(!provider_unhandled(|rva| {
            reads.push(rva);
            Ok(flags[&rva])
        })
        .unwrap());
        assert_eq!(reads, vec![LAYOUT.loaded]);
        flags.insert(LAYOUT.loaded, 1);
        flags.insert(0x56d499f, 0);
        reads.clear();
        assert!(provider_unhandled(|rva| {
            reads.push(rva);
            Ok(flags[&rva])
        })
        .unwrap());
        assert_eq!(reads, vec![LAYOUT.loaded, 0x56d499f, 0x56d498b]);
    }

    #[test]
    fn only_an_exact_normal_handled_tuple_can_create_a_later_readback_proof() {
        assert!(boundary_outcome(0, 1, 1).is_ok());
        for (status, attempted, handled) in [(1, 1, 0), (2, 1, 1), (0, 1, 0), (0, 1, 2)] {
            assert!(matches!(
                boundary_outcome(status, attempted, handled),
                Err(Entry::Entered)
            ));
        }
        for (status, attempted, handled) in [(0, 0, 1), (1, 0, 0), (0, 2, 1), (2, 42, 1)] {
            assert!(matches!(
                boundary_outcome(status, attempted, handled),
                Err(Entry::Unverified)
            ));
        }
    }
}
