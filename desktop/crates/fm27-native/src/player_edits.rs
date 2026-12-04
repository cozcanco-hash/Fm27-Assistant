//! Fixed player data operations in the admitted native engine callback.
//!
//! CA/PA use the existing ACTUAL_PLAYER Pxxx model operation, including its
//! validation, audit hooks and derived-byte recalculation. Condition changes
//! exactly its proven two-byte raw field; it does not invoke heal/recovery.
//! No wire input selects an address, property ID, method or native layout.
//! Static authority: native-model/ability-edit-20261107/result.json.
//! An undo restores the chosen scalar, not RNG or the entire simulation.

use crate::player_attribute_fields::{
    self, AttributeSpec, AttributeStorage, PositionSpec, ReputationSpec,
};
use crate::{engine_queue::EngineScope, native_access::NativeAccess};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{ffi::c_void, sync::OnceLock};

const MAX_ROWS: u64 = 1_000_000;
const NEIGHBOUR_START: u64 = 0x250;
const NEIGHBOUR_BYTES: usize = 0x28;
const ATTRIBUTE_START: u64 = 0x140;
const ATTRIBUTE_BYTES: usize = 0x4d;
const ATTRIBUTE_SCALE_FLAG: u64 = 0x270;
const ATTRIBUTE_HANDLER: u64 = 0x1562f74;
const ATTRIBUTE_HANDLER_BYTES: usize = 1876;
const ATTRIBUTE_HANDLER_SHA: &str =
    "48b5cce22ae90e4f705ee86a8f546e253c3dd81f3e6eedbe867e9d94cdc99f94";
const PERSONALITY_START: u64 = 0x2b0;
const PERSONALITY_BYTES: usize = 0x20;
const PERSONALITY_HANDLER: u64 = 0xcee9b8;
const PERSONALITY_HANDLER_BYTES: usize = 7848;
const PERSONALITY_HANDLER_SHA: &str =
    "a3de27820d77581dbb63ebab9487ecef644ba07289fc66d380d3f1e730642598";
const POSITION_SETTER: u64 = 0xd19254;
const POSITION_SETTER_BYTES: usize = 1364;
const POSITION_SETTER_SHA: &str =
    "e0dbbde206d6dec352665ee246390e2a823fdc1172aafd78725dd0a2447042fa";
const POSITION_BYTE_SETTER: u64 = 0xd197a8;
const POSITION_BYTE_SETTER_BYTES: usize = 680;
const POSITION_BYTE_SETTER_SHA: &str =
    "230d0971b233abeb172f9ba06f3dc29720305fa89eb7d4149b9a60bb64d97fe6";
const POSITION_CLASSIFIER: u64 = 0xd19a50;
const POSITION_CLASSIFIER_BYTES: usize = 68;
const POSITION_CLASSIFIER_SHA: &str =
    "01cf109064d4056c33325d5858be90d1c37e817c24eb784286e39c9527835197";
const PLAYER_SETTER: u64 = 0xd3aea8;
const PLAYER_SETTER_BYTES: usize = 14_052;
const PLAYER_SETTER_SHA: &str = "03e50e5f82710e82bf99bc381044939ddcd89d638a048756e924e811d074b3b2";
const INT_CONSTRUCTOR: u64 = 0x4403ec0;
const INT_CONSTRUCTOR_BYTES: usize = 52;
const INT_CONSTRUCTOR_SHA: &str =
    "ea20969dfa47a597da99f1a795dc53936e24c8ffcdbac1573b8f15b9c6570c0a";
const DERIVED_RECALCULATOR: u64 = 0x14f8b28;
const DERIVED_RECALCULATOR_BYTES: usize = 1_892;
const DERIVED_RECALCULATOR_SHA: &str =
    "7995ee5debfc1c09dd50b27025db55b8a94cfd500eb10ac427e2b00ba51b0f43";
const FATIGUE_GETTER: u64 = 0xd3016c;
const FATIGUE_GETTER_BYTES: usize = 64;
const FATIGUE_GETTER_SHA: &str = "529371733a6e38ad859532e3b4ac26168ff67e7bcc12da198bb1b2dd840d258b";
const HEIGHT_GETTER: u64 = 0xcfff34;
const HEIGHT_GETTER_BYTES: usize = 28;
const HEIGHT_GETTER_SHA: &str = "d5269d7dc8c1d25868c424cb55bc98f96586f7dca2aba2faa38569cf2d861852";
const HEIGHT_READ_HELPER: u64 = 0x15267f8;
const HEIGHT_READ_HELPER_BYTES: usize = 852;
const HEIGHT_READ_HELPER_SHA: &str =
    "3fdeda53519bd5f2aace47c6c66b17e19f3b18450b164e6b877841cab92473fb";
const BODY_START: u64 = 0x220;
const BODY_BYTES: usize = 16;

#[derive(Clone, Copy)]
struct Layout {
    manager_slot: u64,
    manager_vptr: u64,
    manager_type_info: u64,
    mode_byte: u64,
    game_mode_byte: u64,
    game_slot: u64,
    fast_begin: u64,
    fallback_header: u64,
    person_vptr: u64,
    player_vptr: u64,
    player_type_info: u64,
    person_delta_word: u64,
    height_person_delta_word: u64,
    condition: u64,
    current_ability: u64,
    potential_ability: u64,
    derived_ability: u64,
    position_auxiliary: u64,
    fatigue: u64,
    height: u64,
    game_type_byte: u64,
}

const LAYOUT: Layout = Layout {
    manager_slot: 0x56d2d80,
    manager_vptr: 0x55a19b8,
    manager_type_info: 0x55a3058,
    mode_byte: 0x56d34e0,
    game_mode_byte: 0x56d4987,
    game_slot: 0x56d48b8,
    fast_begin: 0x68,
    fallback_header: 0x88,
    person_vptr: 0x558a780,
    player_vptr: 0x5588ee8,
    player_type_info: 0x558ee60,
    person_delta_word: 0x6f0,
    height_person_delta_word: 0x268,
    condition: 0x254,
    current_ability: 0x25c,
    potential_ability: 0x25e,
    derived_ability: 0x26d,
    position_auxiliary: 0x1a0,
    fatigue: 0x252,
    height: 0x226,
    game_type_byte: 0x56d4951,
};

/// Fixed source-proven mutable cells for public owner-guard normalization only.
/// Actual field writes/readbacks still use their narrower preserved predicates.
pub(crate) fn owner_guard_cells() -> [(u64, usize); 6] {
    [
        (LAYOUT.condition, 2),
        (LAYOUT.current_ability, 2),
        (LAYOUT.potential_ability, 2),
        (LAYOUT.derived_ability, 1),
        (LAYOUT.fatigue, 2),
        (LAYOUT.height, 2),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayerEditField {
    CurrentAbility,
    PotentialAbility,
    Condition,
    Attribute(AttributeSpec),
    Position(PositionSpec),
    Reputation(ReputationSpec),
    Fatigue,
    Height,
}

impl PlayerEditField {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "currentAbility" => Ok(Self::CurrentAbility),
            "potentialAbility" => Ok(Self::PotentialAbility),
            "conditionPercent" => Ok(Self::Condition),
            "fatigue" => Ok(Self::Fatigue),
            "heightCm" => Ok(Self::Height),
            _ => player_attribute_fields::find(value)
                .map(Self::Attribute)
                .or_else(|| player_attribute_fields::position(value).map(Self::Position))
                .or_else(|| player_attribute_fields::reputation(value).map(Self::Reputation))
                .ok_or_else(|| "Unsupported fixed native player field".into()),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::CurrentAbility => "currentAbility",
            Self::PotentialAbility => "potentialAbility",
            Self::Condition => "conditionPercent",
            Self::Attribute(spec) => spec.key,
            Self::Position(spec) => spec.key,
            Self::Reputation(spec) => spec.key,
            Self::Fatigue => "fatigue",
            Self::Height => "heightCm",
        }
    }

    fn offset(self, layout: Layout) -> u64 {
        match self {
            Self::CurrentAbility => layout.current_ability,
            Self::PotentialAbility => layout.potential_ability,
            Self::Condition => layout.condition,
            Self::Attribute(spec) => spec.offset,
            Self::Position(spec) => spec.offset(),
            Self::Reputation(spec) => spec.offset,
            Self::Fatigue => layout.fatigue,
            Self::Height => layout.height,
        }
    }

    fn property(self) -> Option<u32> {
        match self {
            Self::CurrentAbility => Some(0x50434142), // PCAB, native model ID.
            Self::PotentialAbility => Some(0x50504142), // PPAB, native model ID.
            Self::Condition => None,
            Self::Attribute(spec) => Some(spec.property),
            Self::Position(spec) => Some(spec.property),
            Self::Reputation(spec) => Some(spec.property),
            Self::Fatigue => Some(0x506a6164), // Pjad, exact native fatigue.
            Self::Height => Some(0x50686573),  // Phes, exact centimetres.
        }
    }

    fn prefix_route(self) -> crate::player_model_prefix::Route {
        if matches!(self,Self::Attribute(spec) if spec.storage==AttributeStorage::PlayerBlock) {
            crate::player_model_prefix::Route::AttributeData
        } else {
            crate::player_model_prefix::Route::Fallback
        }
    }
    fn validate_raw(self, value: i16) -> Result<(), String> {
        let valid = match self {
            Self::CurrentAbility | Self::PotentialAbility => (1..=200).contains(&value),
            Self::Condition => (0..=10000).contains(&value),
            Self::Attribute(_) => (1..=20).contains(&value),
            Self::Position(_) => (0..=20).contains(&value),
            Self::Reputation(_) => (0..=10000).contains(&value),
            Self::Fatigue => (-500..=1000).contains(&value),
            Self::Height => (0..=212).contains(&value),
        };
        if valid {
            Ok(())
        } else {
            Err("Unsupported exact native player value".into())
        }
    }

    fn display(self, raw: i16) -> Result<i16, String> {
        self.validate_raw(raw)?;
        Ok(match self {
            Self::Condition => ((i32::from(raw) + 50) / 100).clamp(1, 100) as i16,
            _ => raw,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    base: u64,
    game: u64,
    manager: u64,
    mode: u8,
    header: u64,
    begin: u64,
    end: u64,
    row: u64,
    person: u64,
    player: u64,
    uid: u32,
    index: u32,
    prefix: Option<crate::player_model_prefix::Witness>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sample {
    identity: Identity,
    neighbours: [u8; NEIGHBOUR_BYTES],
    attributes: [u8; ATTRIBUTE_BYTES],
    personality: [u8; PERSONALITY_BYTES],
    position_auxiliary: Option<PositionAuxiliary>,
    health_mode: Option<u8>,
    body: Option<[u8; BODY_BYTES]>,
    scale_flag: i8,
    condition: i16,
    ca: i16,
    pa: i16,
    derived: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct PositionAuxiliary {
    pointer: u64,
    begin: u64,
    end: u64,
}

impl Sample {
    fn raw(&self, field: PlayerEditField) -> i16 {
        match field {
            PlayerEditField::CurrentAbility => self.ca,
            PlayerEditField::PotentialAbility => self.pa,
            PlayerEditField::Condition => self.condition,
            PlayerEditField::Attribute(spec) => {
                if spec.storage == AttributeStorage::Personality {
                    self.personality[(spec.offset - PERSONALITY_START) as usize] as i8 as i16
                } else {
                    self.attributes[(spec.offset - ATTRIBUTE_START) as usize] as i8 as i16
                }
            }
            PlayerEditField::Position(spec) => {
                self.attributes[(spec.offset() - ATTRIBUTE_START) as usize] as i8 as i16
            }
            PlayerEditField::Reputation(spec) => {
                let at = (spec.offset - NEIGHBOUR_START) as usize;
                i16::from_le_bytes([self.neighbours[at], self.neighbours[at + 1]])
            }
            PlayerEditField::Fatigue => {
                let at = (LAYOUT.fatigue - NEIGHBOUR_START) as usize;
                i16::from_le_bytes([self.neighbours[at], self.neighbours[at + 1]])
            }
            PlayerEditField::Height => self
                .body
                .as_ref()
                .map(|body| {
                    let at = (LAYOUT.height - BODY_START) as usize;
                    i16::from_le_bytes([body[at], body[at + 1]])
                })
                .unwrap_or(i16::MIN),
        }
    }

    fn state(&self) -> Value {
        json!({"conditionRaw":self.condition,"currentAbilityRaw":self.ca,
            "potentialAbilityRaw":self.pa,"derivedAbilityByte":self.derived})
    }

    fn eligible(&self, field: PlayerEditField) -> Result<(), String> {
        field.validate_raw(self.raw(field))?;
        if matches!(field, PlayerEditField::Attribute(spec) if spec.storage == AttributeStorage::PlayerBlock)
            && self.scale_flag != 0
        {
            return Err(
                "Attribute edits require the independently proven direct 1-20 scale".into(),
            );
        }
        if matches!(
            field,
            PlayerEditField::CurrentAbility | PlayerEditField::PotentialAbility
        ) && (!(1..=200).contains(&self.ca)
            || !(1..=200).contains(&self.pa)
            || self.ca > self.pa)
        {
            return Err("CA/PA must be known in 1-200 with CA no greater than PA".into());
        }
        Ok(())
    }

    fn validate_requested(&self, field: PlayerEditField, requested: i16) -> Result<(), String> {
        self.eligible(field)?;
        field.validate_raw(requested)?;
        if field == PlayerEditField::Fatigue && !self.fatigue_mode_available() {
            return Err(
                "This native game type forces fatigue; exact scalar dispatch denied".into(),
            );
        }
        if field == PlayerEditField::Height
            && (!(150..=212).contains(&self.raw(field)) || !(150..=212).contains(&requested))
        {
            return Err(
                "Height scalar and its inverse require known positive150-212 centimetres".into(),
            );
        }
        if matches!(field, PlayerEditField::Reputation(_))
            && (requested == 0 || self.raw(field) == 0)
        {
            return Err(
                "Loaded-game reputation scalar requires a positive current value and exact inverse"
                    .into(),
            );
        }
        if let PlayerEditField::Position(spec) = field {
            if requested == 0
                || !self.position_scalar_available(spec)
                || !position_pair_safe(&self.position_values(), spec.index, requested as u8)
            {
                return Err("Position change or exact inverse would alter coupled state; scalar dispatch denied".into());
            }
        }
        // Conservative product policy, not a claim about every FM record.
        if (field == PlayerEditField::CurrentAbility && requested > self.pa)
            || (field == PlayerEditField::PotentialAbility && requested < self.ca)
        {
            return Err("The requested CA/PA pair would violate CA <= PA".into());
        }
        Ok(())
    }
    fn position_values(&self) -> [u8; 15] {
        std::array::from_fn(|index| self.attributes[8 + index])
    }
    fn fatigue_mode_available(&self) -> bool {
        self.health_mode.is_some_and(|mode| mode != 1 && mode != 2)
    }
    fn position_scalar_available(&self, spec: PositionSpec) -> bool {
        self.position_auxiliary
            .as_ref()
            .is_some_and(|value| value.begin == value.end)
            && self.raw(PlayerEditField::Position(spec)) > 0
            && (1..=20)
                .all(|requested| position_pair_safe(&self.position_values(), spec.index, requested))
    }
}

/// Exact direct vector effects when the manager hook does not skip normalizing.
/// The admitted scalar subset also works when that hook skips normalization.
/// True marks the native fallback which rewrites derived context text.
fn position_transition(mut values: [u8; 15], index: u8, requested: u8) -> Option<([u8; 15], bool)> {
    if index > 14
        || index == 1
        || requested == 0
        || requested > 20
        || values.iter().any(|value| *value > 20)
    {
        return None;
    }
    values[index as usize] = requested;
    if requested >= 2 {
        if index == 0 {
            values[0] = 20;
            values[1..].fill(1);
        } else if values[0] >= 2 {
            values[0] = 1;
        }
    }
    let natural = values
        .iter()
        .enumerate()
        .any(|(position, value)| position != 1 && *value == 20);
    if !natural {
        values[if index == 3 { 12 } else { 3 }] = 20;
    }
    Some((values, !natural))
}
fn position_pair_safe(before: &[u8; 15], index: u8, requested: u8) -> bool {
    if index > 14 || index == 1 {
        return false;
    }
    let Some((after, changed_context)) = position_transition(*before, index, requested) else {
        return false;
    };
    let mut expected = *before;
    expected[index as usize] = requested;
    if changed_context || after != expected {
        return false;
    }
    let Some((restored, changed_context)) =
        position_transition(after, index, before[index as usize])
    else {
        return false;
    };
    !changed_context && restored == *before
}

/// Interpret only the exact pinned handler's integer comparison tree. This is
/// not target execution: no branch beyond its selector prefix is followed.
/// The common tail adds eight to this index inside the P+0x140 attribute object.
fn attribute_offset(code: &[u8], property: u32) -> Result<u64, String> {
    const SELECTOR: usize = 0x1c;
    const COMMON: usize = 0x678;
    if code.len() != ATTRIBUTE_HANDLER_BYTES
        || code.get(0x738..0x73c) != Some(&0x8b354268u32.to_le_bytes())
        || code.get(0x73c..0x740) != Some(&0x39002114u32.to_le_bytes())
    {
        return Err("Native attribute common byte-store proof changed".into());
    }
    let mut registers = [0u32; 32];
    registers[1] = property;
    let mut compared = None;
    let mut selected = false;
    let mut pc = SELECTOR;
    for _ in 0..160 {
        if pc == COMMON {
            return if selected {
                Ok(ATTRIBUTE_START + 8 + u64::from(registers[21]))
            } else {
                Err("Native attribute selector has no exact offset".into())
            };
        }
        if pc >= COMMON || !pc.is_multiple_of(4) {
            return Err("Native attribute property is outside the fixed comparison tree".into());
        }
        let word = u32::from_le_bytes(
            code[pc..pc + 4]
                .try_into()
                .map_err(|_| "Short native attribute instruction")?,
        );
        let opcode = word & 0xff800000;
        if matches!(opcode, 0x52800000 | 0x72800000) {
            let register = (word & 31) as usize;
            let shift = ((word >> 21) & 3) * 16;
            if ![8, 21].contains(&register) || shift > 16 {
                return Err("Unsupported native attribute selector register".into());
            }
            let value = ((word >> 5) & 65535) << shift;
            registers[register] = if opcode == 0x52800000 {
                value
            } else {
                (registers[register] & !(65535 << shift)) | value
            };
            selected |= register == 21;
            pc += 4;
        } else if word & 0xffe0fc1f == 0x6b00001f {
            let left = ((word >> 5) & 31) as usize;
            let right = ((word >> 16) & 31) as usize;
            if left != 1 || right != 8 {
                return Err("Unsupported native attribute comparison".into());
            }
            compared = Some((registers[left] as i32).cmp(&(registers[right] as i32)));
            pc += 4;
        } else if word & 0xff000010 == 0x54000000 {
            use std::cmp::Ordering;
            let comparison = compared.ok_or("Native attribute branch lacks comparison")?;
            let take = match word & 15 {
                0 => comparison == Ordering::Equal,
                1 => comparison != Ordering::Equal,
                12 => comparison == Ordering::Greater,
                13 => comparison != Ordering::Greater,
                _ => return Err("Unsupported native attribute branch condition".into()),
            };
            let displacement = ((((word >> 5) & 0x7ffff) as i32) << 13) >> 11;
            pc = if take {
                usize::try_from(pc as i64 + i64::from(displacement))
                    .map_err(|_| "Native attribute branch underflow")?
            } else {
                pc + 4
            };
        } else if word & 0xfc000000 == 0x14000000 {
            let displacement = (((word & 0x03ffffff) as i32) << 6) >> 4;
            pc = usize::try_from(pc as i64 + i64::from(displacement))
                .map_err(|_| "Native attribute branch underflow")?;
        } else {
            return Err("Native attribute selector instruction changed".into());
        }
    }
    Err("Native attribute selector exceeded its bounded tree".into())
}

fn check_attribute(scope: &mut EngineScope, field: PlayerEditField) -> Result<(), String> {
    if matches!(field, PlayerEditField::Fatigue | PlayerEditField::Height) {
        return check_health_personal(scope, field);
    }
    if let PlayerEditField::Reputation(spec) = field {
        return check_reputation(scope, spec);
    }
    if let PlayerEditField::Position(spec) = field {
        return check_position(scope, spec);
    }
    let PlayerEditField::Attribute(spec) = field else {
        return Ok(());
    };
    let base = scope.base();
    let memory = scope.memory();
    if spec.storage == AttributeStorage::Personality {
        let address = code(
            memory,
            base,
            PERSONALITY_HANDLER,
            PERSONALITY_HANDLER_BYTES,
            PERSONALITY_HANDLER_SHA,
        )?;
        let bytes = memory.bytes(address, PERSONALITY_HANDLER_BYTES)?;
        if personality_offset(&bytes, spec.property)? != spec.offset {
            return Err("Native personality offset disagrees with its fixed model setter".into());
        }
        return Ok(());
    }
    let address = code(
        memory,
        base,
        ATTRIBUTE_HANDLER,
        ATTRIBUTE_HANDLER_BYTES,
        ATTRIBUTE_HANDLER_SHA,
    )?;
    let bytes = memory.bytes(address, ATTRIBUTE_HANDLER_BYTES)?;
    if spec.offset < ATTRIBUTE_START
        || spec.offset >= ATTRIBUTE_START + ATTRIBUTE_BYTES as u64
        || attribute_offset(&bytes, spec.property)? != spec.offset
    {
        return Err("Native attribute registry offset disagrees with its exact handler".into());
    }
    Ok(())
}

fn check_health_personal(scope: &mut EngineScope, field: PlayerEditField) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    let setter = code(
        memory,
        base,
        PLAYER_SETTER,
        PLAYER_SETTER_BYTES,
        PLAYER_SETTER_SHA,
    )?;
    let bytes = memory.bytes(setter, PLAYER_SETTER_BYTES)?;
    let (leaf, offset, vtable, slot, getter) = match field {
        PlayerEditField::Fatigue => {
            let getter = code(
                memory,
                base,
                FATIGUE_GETTER,
                FATIGUE_GETTER_BYTES,
                FATIGUE_GETTER_SHA,
            )?;
            let load = memory.u32(add(getter, 0x30)?)?;
            if !halfword_load_layout(load, 19, LAYOUT.fatigue) || load & 31 != 0 {
                return Err("Native fatigue direct raw load changed".into());
            }
            (0xd3d56c, LAYOUT.fatigue, LAYOUT.player_vptr, 0x468, getter)
        }
        PlayerEditField::Height => {
            code(
                memory,
                base,
                HEIGHT_READ_HELPER,
                HEIGHT_READ_HELPER_BYTES,
                HEIGHT_READ_HELPER_SHA,
            )?;
            let getter = code(
                memory,
                base,
                HEIGHT_GETTER,
                HEIGHT_GETTER_BYTES,
                HEIGHT_GETTER_SHA,
            )?;
            (0xd3c5ec, LAYOUT.height, LAYOUT.person_vptr, 0x258, getter)
        }
        _ => return Err("Unsupported native health or physical scalar proof".into()),
    };
    if player_scalar_selector(&bytes, field.property().ok_or("Missing health property")?)?
        != (leaf, offset as u16)
        || memory.u64(add(add(base, vtable)?, slot)?)? != getter
    {
        return Err("Native health or physical model route changed".into());
    }
    Ok(())
}

fn check_reputation(scope: &mut EngineScope, spec: ReputationSpec) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    let address = code(
        memory,
        base,
        PLAYER_SETTER,
        PLAYER_SETTER_BYTES,
        PLAYER_SETTER_SHA,
    )?;
    let bytes = memory.bytes(address, PLAYER_SETTER_BYTES)?;
    let getter = add(base, spec.getter)?;
    memory.executable(getter, 8)?;
    if player_scalar_selector(&bytes, spec.property)? != (spec.setter_leaf, spec.offset as u16)
        || memory.u64(add(add(base, LAYOUT.player_vptr)?, spec.getter_slot)?)? != getter
        || !reputation_load_layout(spec, memory.u32(getter)?, memory.u32(add(getter, 4)?)?)
    {
        return Err(
            "Native reputation model property, halfword getter or exact units changed".into(),
        );
    }
    Ok(())
}
fn reputation_load_layout(spec: ReputationSpec, load: u32, tail: u32) -> bool {
    [0x256, 0x258, 0x25a].contains(&spec.offset)
        && load == (0x79c00000 | (((spec.offset / 2) as u32) << 10))
        && tail == 0xd65f03c0
}

fn position_load_layout(spec: PositionSpec, load: u32, tail: u32, selected: u32) -> bool {
    spec.index <= 14
        && spec.index != 1
        && (0x148..=0x156).contains(&spec.offset())
        && load == (0x39c00000 | ((spec.offset() as u32) << 10))
        && tail == 0xd65f03c0
        && selected == (0x52800001 | (u32::from(spec.index) << 5))
}

fn check_position(scope: &mut EngineScope, spec: PositionSpec) -> Result<(), String> {
    let base = scope.base();
    let memory = scope.memory();
    for (rva, size, sha) in [
        (PLAYER_SETTER, PLAYER_SETTER_BYTES, PLAYER_SETTER_SHA),
        (POSITION_SETTER, POSITION_SETTER_BYTES, POSITION_SETTER_SHA),
        (
            POSITION_BYTE_SETTER,
            POSITION_BYTE_SETTER_BYTES,
            POSITION_BYTE_SETTER_SHA,
        ),
        (
            POSITION_CLASSIFIER,
            POSITION_CLASSIFIER_BYTES,
            POSITION_CLASSIFIER_SHA,
        ),
    ] {
        code(memory, base, rva, size, sha)?;
    }
    let selector = memory.bytes(add(base, PLAYER_SETTER)?, PLAYER_SETTER_BYTES)?;
    if player_scalar_selector(&selector, spec.property)?
        != (spec.setter_index_pc, u16::from(spec.index))
    {
        return Err("Native position property does not select its exact fixed byte".into());
    }
    let getter = add(base, spec.getter)?;
    memory.executable(getter, 8)?;
    if memory.u64(add(add(base, LAYOUT.player_vptr)?, spec.getter_slot)?)? != getter
        || !position_load_layout(
            spec,
            memory.u32(getter)?,
            memory.u32(add(getter, 4)?)?,
            memory.u32(add(base, spec.setter_index_pc)?)?,
        )
    {
        return Err("Native position getter, selector or direct byte units changed".into());
    }
    Ok(())
}

/// Bounded symbolic selector proof only; no game instruction is executed.
/// The source hash separately anchors the native validation and coupled effects.
fn player_scalar_selector(bytes: &[u8], property: u32) -> Result<(u64, u16), String> {
    if bytes.len() != PLAYER_SETTER_BYTES {
        return Err("Short native position property selector".into());
    }
    let mut registers = [0u32; 32];
    registers[21] = property;
    let mut compared = None;
    let mut pc = 0xb0usize;
    let word = |at: usize| -> Result<u32, String> {
        bytes
            .get(at..at + 4)
            .and_then(|value| value.try_into().ok())
            .map(u32::from_le_bytes)
            .ok_or_else(|| "Native position selector left fixed code".into())
    };
    for _ in 0..400 {
        if !pc.is_multiple_of(4) || pc + 36 > bytes.len() {
            return Err("Native position selector left its bounded function".into());
        }
        let instruction = word(pc)?;
        let opcode = instruction & 0xff800000;
        if matches!(opcode, 0x52800000 | 0x72800000 | 0x12800000) {
            let register = (instruction & 31) as usize;
            let shift = ((instruction >> 21) & 3) * 16;
            if register != 8 || shift > 16 {
                return Err("Native position selector register changed".into());
            }
            let value = ((instruction >> 5) & 65535) << shift;
            registers[register] = match opcode {
                0x52800000 => value,
                0x72800000 => (registers[register] & !(65535 << shift)) | value,
                _ => !value,
            };
            pc += 4;
        } else if instruction & 0xffe0fc1f == 0x6b00001f {
            if (instruction >> 5) & 31 != 21 || (instruction >> 16) & 31 != 8 {
                return Err("Native position selector comparison changed".into());
            }
            compared = Some((property as i32).cmp(&(registers[8] as i32)));
            pc += 4;
        } else if instruction & 0xff000010 == 0x54000000 {
            use std::cmp::Ordering;
            let comparison = compared.ok_or("Native position selector lacks comparison")?;
            let take = match instruction & 15 {
                0 => comparison == Ordering::Equal,
                1 => comparison != Ordering::Equal,
                12 => comparison == Ordering::Greater,
                13 => comparison != Ordering::Greater,
                _ => return Err("Unsupported native position selector branch".into()),
            };
            let displacement = ((((instruction >> 5) & 0x7ffff) as i32) << 13) >> 11;
            pc = if take {
                usize::try_from(pc as i64 + i64::from(displacement))
                    .map_err(|_| "Native position selector branch underflow")?
            } else {
                pc + 4
            };
        } else if instruction & 0xfc000000 == 0x14000000 {
            let displacement = (((instruction & 0x3ffffff) as i32) << 6) >> 4;
            pc = usize::try_from(pc as i64 + i64::from(displacement))
                .map_err(|_| "Native position selector branch underflow")?;
        } else if pc == 0x528 && property.wrapping_add(registers[8]) == 16 {
            // Exact arithmetic selector for Pmls, including its exclusion mask.
            let expected = [
                0x0b0802a8, 0x7100591f, 0x54004328, 0x52800029, 0x1ac82129, 0x5294006a, 0x72a0080a,
                0x6a0a013f, 0x54007961, 0x7100411f, 0x54004221,
            ];
            if !expected
                .iter()
                .enumerate()
                .all(|(index, value)| word(pc + index * 4).ok() == Some(*value))
            {
                return Err("Native position arithmetic selector changed".into());
            }
            pc += expected.len() * 4;
        } else if instruction == 0xf9400268 && word(pc + 4)? == 0xf85e8115 {
            // Fixed reputation cases audit the old signed halfword, extract
            // the new Int32, clamp to loaded mode..10000, then store only it.
            let load = word(pc + 8)?;
            let offset = u16::try_from(((load >> 10) & 4095) * 2)
                .map_err(|_| "Reputation offset overflow")?;
            if load & 0xffc003ff != 0x79c00276
                || ![0x256, 0x258, 0x25a].contains(&offset)
                || word(pc + 0x7c)? != (0x79000268 | (u32::from(offset / 2) << 10))
            {
                return Err("Native reputation signed load/store layout changed".into());
            }
            return Ok((PLAYER_SETTER + pc as u64, offset));
        } else if instruction == 0xf9400280 && word(pc + 20)? == 0x13003c08 {
            let expected = [0xf9400280, 0xf9400008, 0xf9402508, 0xaa1403e1, 0xd63f0100];
            if !expected
                .iter()
                .enumerate()
                .all(|(index, value)| word(pc + index * 4).ok() == Some(*value))
            {
                return Err("Native signed physical scalar carrier changed".into());
            }
            let leaf = PLAYER_SETTER + pc as u64;
            let (offset, store_delta) = match leaf {
                0xd3d56c => (0x252u16, 0x48),
                0xd3c5ec => (0x226u16, 0x3c),
                _ => return Err("Property is not a fixed health or physical scalar".into()),
            };
            if word(pc + store_delta)? != (0x79000268 | (u32::from(offset / 2) << 10)) {
                return Err("Native health or physical halfword store changed".into());
            }
            return Ok((leaf, offset));
        } else if instruction == 0xf9400280 {
            let expected = [
                0xf9400280, 0xf9400008, 0xf9402508, 0xaa1403e1, 0xd63f0100, 0x13001c02, 0xaa1303e0,
            ];
            if !expected
                .iter()
                .enumerate()
                .all(|(index, value)| word(pc + index * 4).ok() == Some(*value))
            {
                return Err("Native position integer extraction changed".into());
            }
            let selected = word(pc + 28)?;
            if selected & 0xfffffe1f != 0x52800001 {
                return Err("Native position selector lacks fixed position index".into());
            }
            let index = ((selected >> 5) & 15) as u8;
            let branch = word(pc + 32)?;
            let target = i64::try_from(PLAYER_SETTER + pc as u64 + 32)
                .map_err(|_| "Position selector overflow")?
                + i64::from((((branch & 0x3ffffff) as i32) << 6) >> 4);
            let route = if PLAYER_SETTER + pc as u64 + 32 == 0xd3d4a0 {
                branch & 0xfc000000 == 0x94000000 && target == POSITION_SETTER as i64
            } else {
                branch & 0xfc000000 == 0x14000000 && target == 0xd3d4a0
            };
            if index > 14 || index == 1 || !route {
                return Err("Native property does not route to the exact position setter".into());
            }
            return Ok((PLAYER_SETTER + pc as u64 + 28, u16::from(index)));
        } else {
            return Err("Property is not an admitted position scalar selector".into());
        }
    }
    Err("Native position selector exceeded its bounded tree".into())
}

/// Fixed symbolic property selection, stopped at a side-effect-free old-value
/// load. The exact complete setter hash anchors the ensuing audit/clamp/store.
fn personality_offset(bytes: &[u8], property: u32) -> Result<u64, String> {
    if bytes.len() != PERSONALITY_HANDLER_BYTES {
        return Err("Short personality model selector".into());
    }
    let mut registers = [0u32; 32];
    registers[1] = property;
    let mut comparison = None;
    let mut pc = 0x28usize;
    for _ in 0..160 {
        if !pc.is_multiple_of(4) || pc + 12 > bytes.len() {
            return Err("Personality selector left its fixed function".into());
        }
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
        let instruction = word(pc);
        let opcode = instruction & 0xff800000;
        if matches!(opcode, 0x52800000 | 0x72800000) {
            let reg = (instruction & 31) as usize;
            let shift = ((instruction >> 21) & 3) * 16;
            if reg != 8 || shift > 16 {
                return Err("Unsupported personality selector register".into());
            }
            let value = ((instruction >> 5) & 65535) << shift;
            registers[reg] = if opcode == 0x52800000 {
                value
            } else {
                (registers[reg] & !(65535 << shift)) | value
            };
            pc += 4;
        } else if instruction & 0xffe0fc1f == 0x6b00001f {
            if (instruction >> 5) & 31 != 1 || (instruction >> 16) & 31 != 8 {
                return Err("Unsupported personality comparison".into());
            }
            comparison = Some((property as i32).cmp(&(registers[8] as i32)));
            pc += 4;
        } else if instruction & 0xff000010 == 0x54000000 {
            use std::cmp::Ordering;
            let result = comparison.ok_or("Personality branch lacks comparison")?;
            let take = match instruction & 15 {
                0 => result == Ordering::Equal,
                1 => result != Ordering::Equal,
                12 => result == Ordering::Greater,
                13 => result != Ordering::Greater,
                _ => return Err("Unsupported personality branch".into()),
            };
            let offset = ((((instruction >> 5) & 0x7ffff) as i32) << 13) >> 11;
            pc = if take {
                usize::try_from(pc as i64 + i64::from(offset))
                    .map_err(|_| "Personality branch underflow")?
            } else {
                pc + 4
            };
        } else if instruction & 0xfc000000 == 0x14000000 {
            let offset = (((instruction & 0x3ffffff) as i32) << 6) >> 4;
            pc = usize::try_from(pc as i64 + i64::from(offset))
                .map_err(|_| "Personality branch underflow")?;
        } else if instruction == 0xf9400268 && word(pc + 4) == 0xf85e8114 {
            let load = word(pc + 8);
            if load & 0xffc003ff != 0x39c00275 {
                return Err("Personality old-value byte load changed".into());
            }
            let offset = u64::from((load >> 10) & 4095);
            if !(0x40..=0x47).contains(&offset) {
                return Err("Personality byte lies outside its fixed block".into());
            }
            return Ok(0x278 + offset);
        } else {
            return Err("Property is not a fixed personality byte".into());
        }
    }
    Err("Personality selector exceeded its bounded tree".into())
}

fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Native player address overflow".into())
}

fn pointer(address: u64) -> Result<u64, String> {
    if address == 0 || !address.is_multiple_of(8) {
        return Err("Null or unaligned native player identity".into());
    }
    Ok(address)
}

fn header(memory: &mut NativeAccess, vptr: u64, top: i64, rtti: u64) -> Result<(), String> {
    let start = vptr.checked_sub(16).ok_or("Native header underflow")?;
    if memory.u64(start)? as i64 != top || memory.u64(add(start, 8)?)? != rtti {
        return Err("Native player concrete type header changed".into());
    }
    Ok(())
}

fn halfword_load_layout(word: u32, base_register: u32, offset: u64) -> bool {
    word & 0xffc00000 == 0x79c00000
        && (word >> 5) & 31 == base_register
        && u64::from((word >> 10) & 4095) * 2 == offset
}

fn check_loads(memory: &mut NativeAccess, base: u64, layout: Layout) -> Result<(), String> {
    // Independently proven signed native loads, not a second guessed layout.
    for (rva, instruction, register, offset) in [
        (0xd09d58, 0x79c4b800, 0, layout.current_ability),
        (0xd28d64, 0x79c4bc00, 0, layout.potential_ability),
        (0xd3015c, 0x79c4aa60, 19, layout.condition),
    ] {
        if !halfword_load_layout(instruction, register, offset)
            || memory.u32(add(base, rva)?)? != instruction
        {
            return Err("Native player scalar load/layout proof changed".into());
        }
    }
    Ok(())
}

fn sample(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
    field: PlayerEditField,
) -> Result<Sample, String> {
    if uid == 0 || uid > i32::MAX as u32 || u64::from(index) >= MAX_ROWS {
        return Err("Invalid internally owned player UID/index".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    if memory.u8(add(base, LAYOUT.game_mode_byte)?)? != 1 {
        return Err("Native scalar edits require the verified loaded-game mode".into());
    }
    check_loads(memory, base, LAYOUT)?;
    let game = pointer(memory.u64(add(base, LAYOUT.game_slot)?)?)?;
    let manager = pointer(memory.u64(add(base, LAYOUT.manager_slot)?)?)?;
    let manager_vptr = memory.u64(manager)?;
    if manager_vptr != add(base, LAYOUT.manager_vptr)? {
        return Err("Native player manager profile changed".into());
    }
    header(
        memory,
        manager_vptr,
        0,
        add(base, LAYOUT.manager_type_info)?,
    )?;
    let mode = memory.u8(add(base, LAYOUT.mode_byte)?)?;
    let header_address = if mode & 1 == 0 {
        add(manager, LAYOUT.fast_begin)?
    } else {
        pointer(memory.u64(add(manager, LAYOUT.fallback_header)?)?)?
    };
    let begin = pointer(memory.u64(header_address)?)?;
    let end = pointer(memory.u64(add(header_address, 8)?)?)?;
    let size = end
        .checked_sub(begin)
        .ok_or("Native player table is reversed")?;
    if size == 0 || !size.is_multiple_of(8) || size / 8 > MAX_ROWS || u64::from(index) >= size / 8 {
        return Err("Native player table/index is outside the admitted bounds".into());
    }
    let row = add(begin, u64::from(index) * 8)?;
    let person = pointer(memory.u64(row)?)?;
    let person_vptr = memory.u64(person)?;
    if person_vptr != add(base, LAYOUT.person_vptr)? {
        return Err("Unsupported native Person profile".into());
    }
    let rtti = add(base, LAYOUT.player_type_info)?;
    header(memory, person_vptr, -0x388, rtti)?;
    let delta_at = person_vptr
        .checked_sub(LAYOUT.person_delta_word)
        .ok_or("Native Person conversion underflow")?;
    if memory.u64(delta_at)? as i64 != -0x388
        || memory.u64(add(person_vptr, 0x6e0)?)? != add(base, 0xd5c610)?
    {
        return Err("Native Person/Player conversion changed".into());
    }
    let player = pointer(
        person
            .checked_sub(0x388)
            .ok_or("Native Player address underflow")?,
    )?;
    let player_vptr = memory.u64(player)?;
    if player_vptr != add(base, LAYOUT.player_vptr)?
        || memory.u32(add(person, 0xc)?)? != uid
        || memory.u64(add(player_vptr, 0x30)?)? != add(base, 0xd09d58)?
        || memory.u64(add(player_vptr, 0x38)?)? != add(base, 0xd28d64)?
        || memory.u64(add(player_vptr, 0x5e0)?)? != add(base, PLAYER_SETTER)?
    {
        return Err("Native Player type, UID or scalar methods changed".into());
    }
    header(memory, player_vptr, 0, rtti)?;
    // Actual-person virtual base is independently proven by the Player and
    // Person vbase words. Do not compose FMRTE's disagreeing candidate layout.
    let actual_person = add(player, 0x278)?;
    let actual_vptr = memory.u64(actual_person)?;
    if memory.u64(
        player_vptr
            .checked_sub(0x20)
            .ok_or("Player vbase underflow")?,
    )? != 0x278
        || actual_vptr != add(base, 0x5589a90)?
        || memory.u64(
            actual_vptr
                .checked_sub(0x18)
                .ok_or("Personality vbase underflow")?,
        )? != 0x110
    {
        return Err("Actual-person virtual-base profile changed".into());
    }
    header(memory, actual_vptr, -0x278, rtti)?;
    let neighbours: [u8; NEIGHBOUR_BYTES] = memory
        .bytes(add(player, NEIGHBOUR_START)?, NEIGHBOUR_BYTES)?
        .try_into()
        .map_err(|_| "Short native player scalar neighbourhood")?;
    let raw = |offset: u64| -> Result<i16, String> {
        let relative = usize::try_from(
            offset
                .checked_sub(NEIGHBOUR_START)
                .ok_or("Invalid scalar offset")?,
        )
        .map_err(|_| "Invalid scalar offset")?;
        let bytes = neighbours
            .get(relative..relative + 2)
            .ok_or("Scalar outside native neighbourhood")?;
        Ok(i16::from_le_bytes([bytes[0], bytes[1]]))
    };
    let condition = raw(LAYOUT.condition)?;
    if !(0..=10000).contains(&condition) {
        return Err("Native player condition does not satisfy the record anchor".into());
    }
    let health_mode = if field == PlayerEditField::Fatigue {
        Some(memory.u8(add(base, LAYOUT.game_type_byte)?)?)
    } else {
        None
    };
    let body = if field == PlayerEditField::Height {
        // The exact normal Person height thunk uses this virtual-base word.
        if memory.u64(
            person_vptr
                .checked_sub(LAYOUT.height_person_delta_word)
                .ok_or("Height vbase underflow")?,
        )? as i64
            != -0x388
        {
            return Err("Native Person height virtual-base relation changed".into());
        }
        Some(
            memory
                .bytes(add(player, BODY_START)?, BODY_BYTES)?
                .try_into()
                .map_err(|_| "Short physical body neighbourhood")?,
        )
    } else {
        None
    };
    // This collection can be pruned by the normal position setter. The scalar
    // subset admits only a null/empty collection, sampled only for positions.
    let position_auxiliary = if matches!(field, PlayerEditField::Position(_)) {
        let auxiliary = memory.u64(add(player, LAYOUT.position_auxiliary)?)?;
        let (begin, end) = if auxiliary == 0 {
            (0, 0)
        } else {
            pointer(auxiliary)?;
            let begin = memory.u64(auxiliary)?;
            let end = memory.u64(add(auxiliary, 8)?)?;
            if (begin == 0) != (end == 0)
                || !begin.is_multiple_of(8)
                || !end.is_multiple_of(8)
                || end < begin
            {
                return Err("Native position auxiliary header changed".into());
            }
            (begin, end)
        };
        Some(PositionAuxiliary {
            pointer: auxiliary,
            begin,
            end,
        })
    } else {
        None
    };
    let prefix = field
        .property()
        .map(|property| {
            crate::player_model_prefix::observe(memory, base, property, field.prefix_route())
        })
        .transpose()?;
    let result = Sample {
        identity: Identity {
            base,
            game,
            manager,
            mode,
            header: header_address,
            begin,
            end,
            row,
            person,
            player,
            uid,
            index,
            prefix,
        },
        condition,
        ca: raw(LAYOUT.current_ability)?,
        pa: raw(LAYOUT.potential_ability)?,
        derived: neighbours[(LAYOUT.derived_ability - NEIGHBOUR_START) as usize],
        scale_flag: neighbours[(ATTRIBUTE_SCALE_FLAG - NEIGHBOUR_START) as usize] as i8,
        attributes: memory
            .bytes(add(player, ATTRIBUTE_START)?, ATTRIBUTE_BYTES)?
            .try_into()
            .map_err(|_| "Short native attribute neighbourhood")?,
        personality: memory
            .bytes(add(player, PERSONALITY_START)?, PERSONALITY_BYTES)?
            .try_into()
            .map_err(|_| "Short native personality neighbourhood")?,
        position_auxiliary,
        health_mode,
        body,
        neighbours,
    };
    scope.check_idle()?;
    Ok(result)
}

fn stable(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
    field: PlayerEditField,
) -> Result<Sample, String> {
    let before = sample(scope, uid, index, field)?;
    let after = sample(scope, uid, index, field)?;
    if before != after {
        return Err("Native player identity or scalar values changed during inspection".into());
    }
    Ok(after)
}

fn guard(identity: &Identity) -> Result<String, String> {
    static NONCE: OnceLock<Result<[u8; 32], String>> = OnceLock::new();
    let nonce = NONCE
        .get_or_init(|| {
            let mut bytes = [0u8; 32];
            getrandom::fill(&mut bytes)
                .map_err(|_| "Cannot create native edit process identity".to_owned())?;
            Ok(bytes)
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let mut hash = Sha256::new();
    hash.update(b"fm27-fixed-player-identity/v1");
    hash.update(nonce);
    for value in [
        identity.base,
        identity.game,
        identity.manager,
        u64::from(identity.mode),
        identity.header,
        identity.begin,
        identity.end,
        identity.row,
        identity.person,
        identity.player,
        u64::from(identity.uid),
        u64::from(identity.index),
    ] {
        hash.update(value.to_le_bytes());
    }
    if let Some(prefix) = &identity.prefix {
        // CA and PA bind the same player/provider guard. Their fixed property
        // proof still remains in Sample.identity.prefix for exact equality.
        hash.update(prefix.provider_identity_digest());
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn sample_guard(sample: &Sample, field: PlayerEditField) -> Result<String, String> {
    let identity = guard(&sample.identity)?;
    if field == PlayerEditField::Fatigue {
        let mode = sample
            .health_mode
            .ok_or("Missing sampled native fatigue mode")?;
        let mut hash = Sha256::new();
        hash.update(b"fm27-fixed-fatigue-mode/v1");
        hash.update(identity.as_bytes());
        hash.update([mode]);
        return Ok(format!("{:x}", hash.finalize()));
    }
    Ok(identity)
}

pub(crate) fn inspect(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
    field: PlayerEditField,
) -> Result<Value, String> {
    if field != PlayerEditField::Condition {
        crate::player_model_prefix::proofs(scope)?;
    }
    check_attribute(scope, field)?;
    let value = stable(scope, uid, index, field)?;
    value.eligible(field)?;
    let mut result = json!({"phase":"ready","field":field.name(),"playerId":uid,"personIndex":index,
        "value":field.display(value.raw(field))?,"nativeValue":value.raw(field),
        "guard":sample_guard(&value,field)?,"canEdit":true,"nativeOwnerThread":true,
        "observedState":value.state()});
    if let PlayerEditField::Attribute(spec) = field {
        result["attributeScaleFlag"] = json!(value.scale_flag);
        result["directPersonalityUnits"] = json!(spec.storage == AttributeStorage::Personality);
    }
    if let PlayerEditField::Position(spec) = field {
        result["canEdit"] = json!(value.position_scalar_available(spec));
        result["directPositionUnits"] = json!(true);
        result["forbiddenNativeValue"] = json!(0);
    }
    if let PlayerEditField::Reputation(_) = field {
        result["canEdit"] = json!(value.raw(field) > 0);
        result["directReputationUnits"] = json!(true);
        result["forbiddenNativeValue"] = json!(0);
    }
    if field == PlayerEditField::Fatigue {
        result["canEdit"] = json!(value.fatigue_mode_available());
        result["directFatigueUnits"] = json!(true);
    }
    if field == PlayerEditField::Height {
        result["canEdit"] = json!((150..=212).contains(&value.raw(field)));
        result["directCentimetresUnits"] = json!(true);
    }
    Ok(result)
}

#[repr(C, align(8))]
struct NativeIntValue {
    handler: *mut c_void,
    payload: i32,
    padding: u32,
}

unsafe extern "C" {
    fn fm27_model_set_u32_noexcept(
        entry: usize,
        player: *mut c_void,
        data_id: u32,
        carrier: *const c_void,
        attempted: *mut u32,
        handled: *mut u32,
    ) -> u32;
}

/// The noexcept C++ boundary reports three independent facts. Only an exact
/// normal return after invocation with the model's handled value1 permits a
/// fresh readback. A throw can follow a mutation/audit event; every other tuple
/// stays unknown and must never authorize another dispatch or a rejection ack.
pub(crate) fn model_dispatch_returned(status: u32, attempted: u32, handled: u32) -> bool {
    model_dispatch_completed(status, attempted) && handled == 1
}

/// For exact byte-return model routes whose Boolean was never an ack, retain
/// that existing semantic: completion only permits the independent full read.
pub(crate) fn model_dispatch_completed(status: u32, attempted: u32) -> bool {
    (status, attempted) == (0, 1)
}

fn code(
    memory: &mut NativeAccess,
    base: u64,
    rva: u64,
    size: usize,
    sha: &str,
) -> Result<u64, String> {
    let address = add(base, rva)?;
    memory.executable(address, size)?;
    if format!("{:x}", Sha256::digest(memory.bytes(address, size)?)) != sha {
        return Err("Pinned native player operation bytes changed".into());
    }
    Ok(address)
}

fn invoke_model(
    scope: &mut EngineScope,
    before: &Sample,
    field: PlayerEditField,
    requested: i16,
) -> Result<(), String> {
    let base = before.identity.base;
    let memory = scope.memory();
    let setter = code(
        memory,
        base,
        PLAYER_SETTER,
        PLAYER_SETTER_BYTES,
        PLAYER_SETTER_SHA,
    )?;
    let constructor = code(
        memory,
        base,
        INT_CONSTRUCTOR,
        INT_CONSTRUCTOR_BYTES,
        INT_CONSTRUCTOR_SHA,
    )?;
    code(
        memory,
        base,
        DERIVED_RECALCULATOR,
        DERIVED_RECALCULATOR_BYTES,
        DERIVED_RECALCULATOR_SHA,
    )?;
    check_attribute(scope, field)?;
    if matches!(field,PlayerEditField::Attribute(spec) if spec.storage==AttributeStorage::Personality)
    {
        let memory = scope.memory();
        // Preserve the normal inherited model route and its existing hooks.
        for (rva, size, sha) in [
            (
                0xccdb18,
                28192,
                "c0b90f157e83c7cfe8b3ba331e7063389eebb379778882964caa376c1979e6d1",
            ),
            (
                0x1475750,
                13288,
                "bc037a86ddf7dab3d4491fd34c3e989ea7ea416d1894f1904dc2af32daa8dd12",
            ),
            (
                0x11b09a0,
                3920,
                "2ac6a9c0cf8439bc03902f647f0ccd2d36cf68a468a3b5e65a51785f4fa64bda",
            ),
        ] {
            code(memory, base, rva, size, sha)?;
        }
    }
    let memory = scope.memory();
    // Require the game's already initialized value-handler singleton. Do not
    // trigger native initialization/allocation or construct our own vtable.
    let singleton = pointer(memory.u64(add(base, 0x573bba0)?)?)?;
    let handler = add(singleton, 0x28)?;
    let handler_vptr = add(base, 0x569cc88)?;
    if memory.u64(handler)? != handler_vptr
        || memory.u8(add(handler, 8)?)? != 1
        || memory.u64(add(handler_vptr, 0x48)?)? != add(base, 0x4406ef8)?
    {
        return Err("The initialized native Int32 carrier changed".into());
    }
    let mut value = NativeIntValue {
        handler: std::ptr::null_mut(),
        payload: 0,
        padding: 0,
    };
    type Constructor = unsafe extern "C" fn(*mut NativeIntValue, i32) -> *mut NativeIntValue;
    // All addresses are fixed, independently byte-checked functions in the
    // exact verified image. The EngineScope is the only admitted call site.
    let construct: Constructor = unsafe { std::mem::transmute(constructor as usize) };
    let result = unsafe { construct(&mut value, i32::from(requested)) };
    if !std::ptr::eq(result, &value)
        || value.handler as u64 != handler
        || value.payload != i32::from(requested)
    {
        return Err("Native Int32 construction did not preserve its value".into());
    }
    scope.check_idle()?;
    if sample(scope, before.identity.uid, before.identity.index, field)? != *before {
        return Err("Native player changed before model dispatch".into());
    }
    let property = field
        .property()
        .ok_or("Missing fixed native model property")?;
    // Synchronous borrowed carrier: the integer handler has no owned payload.
    scope.check_before_scalar_write()?;
    let mut attempted = 0;
    let mut handled = 0;
    let status = unsafe {
        fm27_model_set_u32_noexcept(
            setter as usize,
            before.identity.player as *mut c_void,
            property,
            (&value as *const NativeIntValue).cast(),
            &mut attempted,
            &mut handled,
        )
    };
    if !model_dispatch_returned(status, attempted, handled) {
        return Err(
            "Game model call did not establish a verified result; outcome is unknown; do not retry"
                .into(),
        );
    }
    Ok(())
}

fn preserved(before: &Sample, after: &Sample, field: PlayerEditField) -> bool {
    if before.identity != after.identity {
        return false;
    }
    if field == PlayerEditField::Height {
        let selected = (LAYOUT.height - BODY_START) as usize;
        return before.attributes == after.attributes
            && before.personality == after.personality
            && before.neighbours == after.neighbours
            && before
                .body
                .as_ref()
                .zip(after.body.as_ref())
                .is_some_and(|(a, b)| {
                    a.iter()
                        .zip(b)
                        .enumerate()
                        .all(|(index, (a, b))| index == selected || index == selected + 1 || a == b)
                });
    }
    if field == PlayerEditField::Fatigue {
        let selected = (LAYOUT.fatigue - NEIGHBOUR_START) as usize;
        return before.attributes == after.attributes
            && before.personality == after.personality
            && before.health_mode == after.health_mode
            && before.fatigue_mode_available()
            && before
                .neighbours
                .iter()
                .zip(&after.neighbours)
                .enumerate()
                .all(|(index, (a, b))| index == selected || index == selected + 1 || a == b);
    }
    if let PlayerEditField::Reputation(spec) = field {
        let selected = (spec.offset - NEIGHBOUR_START) as usize;
        return before.attributes == after.attributes
            && before.personality == after.personality
            && before
                .neighbours
                .iter()
                .zip(&after.neighbours)
                .enumerate()
                .all(|(index, (a, b))| index == selected || index == selected + 1 || a == b);
    }
    if let PlayerEditField::Position(spec) = field {
        let selected = (spec.offset() - ATTRIBUTE_START) as usize;
        return before.position_auxiliary.is_some()
            && before.position_auxiliary == after.position_auxiliary
            && before
                .position_auxiliary
                .as_ref()
                .is_some_and(|value| value.begin == value.end)
            && before.neighbours == after.neighbours
            && before.personality == after.personality
            && before
                .attributes
                .iter()
                .zip(&after.attributes)
                .enumerate()
                .all(|(index, (a, b))| index == selected || a == b);
    }
    if let PlayerEditField::Attribute(spec) = field {
        if spec.storage == AttributeStorage::Personality {
            let selected = (spec.offset - PERSONALITY_START) as usize;
            return before.neighbours == after.neighbours
                && before.attributes == after.attributes
                && before
                    .personality
                    .iter()
                    .zip(&after.personality)
                    .enumerate()
                    .all(|(index, (a, b))| index == selected || a == b);
        }
        let selected = (spec.offset - ATTRIBUTE_START) as usize;
        return before.neighbours == after.neighbours
            && before.personality == after.personality
            && before.scale_flag == after.scale_flag
            && before
                .attributes
                .iter()
                .zip(&after.attributes)
                .enumerate()
                .all(|(index, (a, b))| index == selected || a == b);
    }
    let selected = (field.offset(LAYOUT) - NEIGHBOUR_START) as usize;
    let derived = (LAYOUT.derived_ability - NEIGHBOUR_START) as usize;
    before
        .neighbours
        .iter()
        .zip(&after.neighbours)
        .enumerate()
        .all(|(index, (a, b))| {
            index == selected
                || index == selected + 1
                || (field != PlayerEditField::Condition && index == derived)
                || a == b
        })
}

pub(crate) fn apply(
    scope: &mut EngineScope,
    uid: u32,
    index: u32,
    field: PlayerEditField,
    expected_raw: i16,
    requested_raw: i16,
    expected_guard: &str,
) -> Result<Value, String> {
    if field != PlayerEditField::Condition {
        crate::player_model_prefix::proofs(scope)?;
    }
    check_attribute(scope, field)?;
    field.validate_raw(expected_raw)?;
    field.validate_raw(requested_raw)?;
    if expected_raw == requested_raw {
        return Err("Native player edit must change the exact raw value".into());
    }
    let before = stable(scope, uid, index, field)?;
    before.validate_requested(field, requested_raw)?;
    if before.raw(field) != expected_raw || sample_guard(&before, field)? != expected_guard {
        return Err("Native player value or identity conflicts with this edit".into());
    }
    if field == PlayerEditField::Condition {
        // The exact field is embedded, two-byte aligned and in an ordinary
        // writable, non-executable mapping. No page protection is changed.
        let address = add(before.identity.player, LAYOUT.condition)?;
        scope.memory().writable(address, 2)?;
        scope.check_idle()?;
        if sample(scope, uid, index, field)? != before {
            return Err("Native player changed before the fixed condition update".into());
        }
        scope.check_before_scalar_write()?;
        scope
            .memory()
            .write_i16(address, requested_raw)
            .map_err(|_| {
                "Game update was attempted; condition outcome is unknown; do not retry".to_owned()
            })?;
    } else {
        invoke_model(scope, &before, field, requested_raw)?;
    }
    let after = stable(scope, uid, index, field).map_err(|error| format!(
        "Game update was dispatched; independent native acknowledgement is unknown; do not retry: {error}"))?;
    if after.raw(field) != requested_raw || !preserved(&before, &after, field) {
        return Err("Game update was dispatched; native value or neighbouring fields disagree; do not retry".into());
    }
    Ok(
        json!({"phase":"verified","field":field.name(),"playerId":uid,
        "guard":expected_guard,"before":field.display(expected_raw)?,"after":field.display(requested_raw)?,
        "nativeBefore":expected_raw,"nativeAfter":requested_raw,"nativeReadbackVerified":true,
        "nativeOwnerThread":true,"nativeModelUpdate":field != PlayerEditField::Condition,
        "fixedConditionDataUpdate":field == PlayerEditField::Condition,
        "neighbouringFieldsPreserved":true,"beforeState":before.state(),"afterState":after.state()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_boundary_never_promotes_partial_throw_or_unexpected_handling_to_readback() {
        // Mirrors the documented C++ outcome protocol, including an exception
        // after the model may already have changed state/audit queues. Only a
        // returned, attempted, handled call may proceed to independent proof.
        assert!(model_dispatch_returned(0, 1, 1));
        for outcome in [
            (1, 1, 0), // caught after entry, including partial effects
            (1, 1, 1), // exception status cannot be overruled by a stale result
            (0, 1, 0), // normal call did not establish handled
            (0, 1, 2), // unexpected native return
            (0, 0, 1), // a result without entry is not a model acknowledgment
            (2, 0, 0), // invalid boundary args never establish an outcome
            (u32::MAX, 1, 1),
            (0, u32::MAX, 1),
        ] {
            assert!(!model_dispatch_returned(outcome.0, outcome.1, outcome.2));
        }
    }

    #[test]
    fn byte_model_return_stays_non_ack_while_u32_handling_is_not_truncated() {
        // Club/finance historically ignore the byte Boolean and must still
        // perform their complete independent state read for either0 or1.
        assert!(model_dispatch_completed(0, 1));
        assert!(!model_dispatch_returned(0, 1, 0));
        assert!(!model_dispatch_returned(0, 1, 0xff));
        assert!(!model_dispatch_returned(0, 1, 0xa500_0001));
        assert!(model_dispatch_returned(0, 1, 1));
        // A completed-looking Boolean never overrules a throw or a missing
        // invocation. The raw-write Condition/Balance paths do not use this.
        for state in [(1, 1), (2, 0), (0, 0), (0, 2), (u32::MAX, 1)] {
            assert!(!model_dispatch_completed(state.0, state.1));
        }
    }
    const ATTRIBUTE_FIXTURE: &[u8] =
        include_bytes!("../tests/fixtures/player-attribute-handler.raw");
    const PERSONALITY_FIXTURE: &[u8] = include_bytes!("../tests/fixtures/personality-handler.raw");
    const POSITION_MODEL_FIXTURE: &[u8] =
        include_bytes!("../tests/fixtures/player-position-model-setter.raw");

    fn sample_fixture() -> Sample {
        let mut neighbours = [0x55; NEIGHBOUR_BYTES];
        for (offset, value) in [
            (LAYOUT.condition, 9127i16),
            (LAYOUT.current_ability, 165),
            (LAYOUT.potential_ability, 170),
        ] {
            let at = (offset - NEIGHBOUR_START) as usize;
            neighbours[at..at + 2].copy_from_slice(&value.to_le_bytes());
        }
        neighbours[(ATTRIBUTE_SCALE_FLAG - NEIGHBOUR_START) as usize] = 0;
        let derived = neighbours[(LAYOUT.derived_ability - NEIGHBOUR_START) as usize];
        Sample {
            identity: Identity {
                base: 0x100000000,
                game: 0x200000000,
                manager: 0x300000000,
                mode: 0,
                header: 0x300000068,
                begin: 0x400000000,
                end: 0x400100000,
                row: 0x400000010,
                person: 0x500000388,
                player: 0x500000000,
                uid: 42,
                index: 2,
                prefix: None,
            },
            neighbours,
            attributes: [10; ATTRIBUTE_BYTES],
            personality: [10; PERSONALITY_BYTES],
            position_auxiliary: None,
            health_mode: None,
            body: None,
            scale_flag: 0,
            condition: 9127,
            ca: 165,
            pa: 170,
            derived,
        }
    }

    #[test]
    fn shifted_scalar_layouts_disagree_with_independent_native_loads() {
        for (word, register, offset) in [
            (0x79c4b800, 0, LAYOUT.current_ability),
            (0x79c4bc00, 0, LAYOUT.potential_ability),
            (0x79c4aa60, 19, LAYOUT.condition),
        ] {
            assert!(halfword_load_layout(word, register, offset));
            assert!(!halfword_load_layout(word, register, offset + 2));
            assert!(!halfword_load_layout(word, register + 1, offset));
        }
    }

    #[test]
    fn raw_condition_undo_keeps_precision_instead_of_rounding_the_old_value() {
        let field = PlayerEditField::Condition;
        assert_eq!(field.display(9127).unwrap(), 91);
        assert_ne!(9127, field.display(9127).unwrap() * 100);
        assert_eq!(field.display(0).unwrap(), 1);
        for raw in [-1, 10001] {
            assert!(field.validate_raw(raw).is_err());
        }
    }

    #[test]
    fn ability_pair_policy_denies_invalid_companion_and_incompatible_changes() {
        let mut before = sample_fixture();
        assert!(before
            .validate_requested(PlayerEditField::CurrentAbility, 166)
            .is_ok());
        assert!(before
            .validate_requested(PlayerEditField::CurrentAbility, 171)
            .is_err());
        assert!(before
            .validate_requested(PlayerEditField::PotentialAbility, 164)
            .is_err());
        before.pa = -10;
        assert!(before.eligible(PlayerEditField::CurrentAbility).is_err());
        assert!(before.eligible(PlayerEditField::Condition).is_ok());
    }

    #[test]
    fn acknowledgement_allows_only_selected_halfword_and_native_derived_byte() {
        let before = sample_fixture();
        let mut after = before.clone();
        let ca = (LAYOUT.current_ability - NEIGHBOUR_START) as usize;
        after.neighbours[ca..ca + 2].copy_from_slice(&166i16.to_le_bytes());
        after.neighbours[(LAYOUT.derived_ability - NEIGHBOUR_START) as usize] ^= 1;
        assert!(preserved(&before, &after, PlayerEditField::CurrentAbility));
        assert!(!preserved(&before, &after, PlayerEditField::Condition));
        after.neighbours[(LAYOUT.potential_ability - NEIGHBOUR_START) as usize] ^= 1;
        assert!(!preserved(&before, &after, PlayerEditField::CurrentAbility));
        after = before.clone();
        after.identity.game += 8;
        assert!(!preserved(&before, &after, PlayerEditField::CurrentAbility));
    }

    #[test]
    fn native_integer_carrier_layout_is_not_the_managed_typed_value() {
        assert_eq!(std::mem::size_of::<NativeIntValue>(), 16);
        assert_eq!(std::mem::align_of::<NativeIntValue>(), 8);
        assert_eq!(std::mem::offset_of!(NativeIntValue, handler), 0);
        assert_eq!(std::mem::offset_of!(NativeIntValue, payload), 8);
    }

    #[test]
    fn player_wire_fields_are_closed_and_identity_guards_ignore_editable_values() {
        for field in ["currentAbility", "potentialAbility", "conditionPercent"] {
            assert_eq!(PlayerEditField::parse(field).unwrap().name(), field);
        }
        for field in ["address", "PCAB", "SetProperty", "history", "Condition"] {
            assert!(PlayerEditField::parse(field).is_err());
        }
        let before = sample_fixture();
        let mut after = before.clone();
        after.ca += 1;
        after.pa += 1;
        after.condition -= 100;
        assert_eq!(
            guard(&before.identity).unwrap(),
            guard(&after.identity).unwrap()
        );
        after.identity.person += 8;
        assert_ne!(
            guard(&before.identity).unwrap(),
            guard(&after.identity).unwrap()
        );
    }

    #[test]
    fn all_fixed_attribute_offsets_match_the_independent_handler_tree_and_drift_is_denied() {
        assert_eq!(
            format!("{:x}", Sha256::digest(ATTRIBUTE_FIXTURE)),
            ATTRIBUTE_HANDLER_SHA
        );
        let fields = player_attribute_fields::FIELDS
            .iter()
            .filter(|spec| spec.storage == AttributeStorage::PlayerBlock)
            .collect::<Vec<_>>();
        assert_eq!(fields.len(), 54);
        for spec in fields {
            assert_eq!(
                attribute_offset(ATTRIBUTE_FIXTURE, spec.property).unwrap(),
                spec.offset
            );
            assert_ne!(
                attribute_offset(ATTRIBUTE_FIXTURE, spec.property).unwrap(),
                spec.offset + 1
            );
            assert_eq!(
                PlayerEditField::parse(spec.key).unwrap(),
                PlayerEditField::Attribute(*spec)
            );
        }
        assert!(attribute_offset(ATTRIBUTE_FIXTURE, 0x50434142).is_err());
        let mut changed = ATTRIBUTE_FIXTURE.to_vec();
        changed[0x738] ^= 1;
        assert!(attribute_offset(&changed, player_attribute_fields::FIELDS[0].property).is_err());
    }

    #[test]
    fn attribute_ack_preserves_every_other_byte_and_all_existing_scalar_state() {
        let before = sample_fixture();
        let spec = player_attribute_fields::find("acceleration").unwrap();
        let field = PlayerEditField::Attribute(spec);
        assert!(before.eligible(field).is_ok());
        for value in [-4, 0, 21, 100, 200] {
            assert!(field.validate_raw(value).is_err());
        }
        let mut after = before.clone();
        after.attributes[(spec.offset - ATTRIBUTE_START) as usize] = 11;
        assert!(preserved(&before, &after, field));
        after.attributes[(spec.offset - ATTRIBUTE_START + 1) as usize] ^= 1;
        assert!(!preserved(&before, &after, field));
        let mut after = before.clone();
        after.neighbours[(LAYOUT.derived_ability - NEIGHBOUR_START) as usize] ^= 1;
        assert!(!preserved(&before, &after, field));
        let mut scaled = before.clone();
        scaled.scale_flag = -1;
        assert!(scaled.eligible(field).is_err());
        scaled.scale_flag = 1;
        assert!(scaled.eligible(field).is_err());
    }

    #[test]
    fn personality_model_selector_matches_all_eight_private_offsets_and_direct_units() {
        assert_eq!(
            format!("{:x}", Sha256::digest(PERSONALITY_FIXTURE)),
            PERSONALITY_HANDLER_SHA
        );
        let fields = player_attribute_fields::FIELDS
            .iter()
            .filter(|spec| spec.storage == AttributeStorage::Personality)
            .collect::<Vec<_>>();
        assert_eq!(fields.len(), 8);
        for spec in fields {
            assert!(spec.hidden);
            assert_eq!(
                personality_offset(PERSONALITY_FIXTURE, spec.property).unwrap(),
                spec.offset
            );
            assert_ne!(
                personality_offset(PERSONALITY_FIXTURE, spec.property).unwrap(),
                spec.offset + 1
            );
            let field = PlayerEditField::Attribute(*spec);
            let mut before = sample_fixture();
            before.scale_flag = -1;
            assert!(before.eligible(field).is_ok());
            let mut after = before.clone();
            after.personality[(spec.offset - PERSONALITY_START) as usize] = 11;
            assert!(preserved(&before, &after, field));
            after.attributes[0] ^= 1;
            assert!(!preserved(&before, &after, field));
        }
        assert!(personality_offset(PERSONALITY_FIXTURE, 0x50446163).is_err());
    }

    #[test]
    fn player_scalar_selectors_bind_all_fourteen_fixed_model_properties_and_getter_units() {
        assert_eq!(
            format!("{:x}", Sha256::digest(POSITION_MODEL_FIXTURE)),
            PLAYER_SETTER_SHA
        );
        assert_eq!(player_attribute_fields::POSITIONS.len(), 14);
        for spec in player_attribute_fields::POSITIONS {
            assert_eq!(
                player_scalar_selector(POSITION_MODEL_FIXTURE, spec.property).unwrap(),
                (spec.setter_index_pc, u16::from(spec.index))
            );
            let load = 0x39c00000 | ((spec.offset() as u32) << 10);
            let selected = 0x52800001 | (u32::from(spec.index) << 5);
            assert!(position_load_layout(*spec, load, 0xd65f03c0, selected));
            assert!(!position_load_layout(
                *spec,
                load + (1 << 10),
                0xd65f03c0,
                selected
            ));
            assert!(!position_load_layout(
                *spec,
                load,
                0xd65f03c0,
                selected ^ (1 << 5)
            ));
            let mut shifted = *spec;
            shifted.index = if spec.index == 0 { 2 } else { 0 };
            assert!(!position_load_layout(shifted, load, 0xd65f03c0, selected));
            assert_eq!(
                PlayerEditField::parse(spec.key).unwrap(),
                PlayerEditField::Position(*spec)
            );
        }
        assert!(player_scalar_selector(POSITION_MODEL_FIXTURE, 0x50434142).is_err());
        let mut changed = POSITION_MODEL_FIXTURE.to_vec();
        changed[(0xd3b418 - PLAYER_SETTER) as usize] ^= 1;
        assert!(player_scalar_selector(&changed, 0x506d6c73).is_err());
        assert_eq!(
            PlayerEditField::parse("pace").unwrap(),
            PlayerEditField::Attribute(player_attribute_fields::find("pace").unwrap())
        );
    }

    fn position_sample() -> Sample {
        let mut sample = sample_fixture();
        sample.attributes[8..23].fill(1);
        sample.attributes[8 + 3] = 20;
        sample.attributes[8 + 7] = 20;
        sample.position_auxiliary = Some(PositionAuxiliary {
            pointer: 0,
            begin: 0,
            end: 0,
        });
        sample
    }

    #[test]
    fn position_scalar_admission_requires_every_positive_forward_and_inverse_to_be_uncoupled() {
        let spec = player_attribute_fields::position("positionMidfielderCentre").unwrap();
        let field = PlayerEditField::Position(spec);
        let mut sample = position_sample();
        assert!(sample.position_scalar_available(spec));
        for requested in 1..=20 {
            assert!(sample.validate_requested(field, requested).is_ok());
            assert!(position_pair_safe(
                &sample.position_values(),
                spec.index,
                requested as u8
            ));
        }
        assert!(sample.validate_requested(field, 0).is_err());
        sample.attributes[8 + 7] = 0;
        assert_eq!(sample.raw(field), 0);
        assert_eq!(field.display(0).unwrap(), 0);
        assert!(sample.eligible(field).is_ok());
        assert!(!sample.position_scalar_available(spec));
        sample = position_sample();
        sample.attributes[8 + 3] = 1; // selected is now the last natural position.
        assert!(!sample.position_scalar_available(spec));
        assert!(sample.validate_requested(field, 10).is_err());
        sample = position_sample();
        sample.attributes[8] = 2; // outfield changes would reset goalkeeper.
        assert!(!sample.position_scalar_available(spec));
        sample = position_sample();
        assert!(!sample.position_scalar_available(
            player_attribute_fields::position("positionGoalkeeper").unwrap()
        ));
        sample.position_auxiliary = Some(PositionAuxiliary {
            pointer: 0x1000,
            begin: 0x2000,
            end: 0x2018,
        });
        assert!(!sample.position_scalar_available(spec));
        sample.position_auxiliary = None;
        assert!(!sample.position_scalar_available(spec));
    }

    #[test]
    fn position_ack_preserves_all_companions_auxiliary_headers_and_other_scalar_domains() {
        let before = position_sample();
        let spec = player_attribute_fields::position("positionMidfielderCentre").unwrap();
        let field = PlayerEditField::Position(spec);
        let mut after = before.clone();
        after.attributes[(spec.offset() - ATTRIBUTE_START) as usize] = 12;
        assert!(preserved(&before, &after, field));
        after.attributes[8 + 3] = 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.personality[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.neighbours[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.position_auxiliary = Some(PositionAuxiliary {
            pointer: 0x1000,
            begin: 0,
            end: 0,
        });
        assert!(!preserved(&before, &after, field));
        assert!(position_transition([1; 15], 3, 1).unwrap().1);
    }

    #[test]
    fn reputation_model_properties_and_direct_halfword_units_have_independent_drift_anchors() {
        let getters: [&[u8; 8]; 3] = [
            include_bytes!("../tests/fixtures/currentReputation-getter.raw"),
            include_bytes!("../tests/fixtures/homeReputation-getter.raw"),
            include_bytes!("../tests/fixtures/worldReputation-getter.raw"),
        ];
        assert_eq!(player_attribute_fields::REPUTATIONS.len(), 3);
        for (spec, getter) in player_attribute_fields::REPUTATIONS.iter().zip(getters) {
            assert_eq!(
                player_scalar_selector(POSITION_MODEL_FIXTURE, spec.property).unwrap(),
                (spec.setter_leaf, spec.offset as u16)
            );
            let load = u32::from_le_bytes(getter[..4].try_into().unwrap());
            let tail = u32::from_le_bytes(getter[4..].try_into().unwrap());
            assert!(reputation_load_layout(*spec, load, tail));
            let mut shifted = *spec;
            shifted.offset += 2;
            assert!(!reputation_load_layout(shifted, load, tail));
            assert_eq!(
                PlayerEditField::parse(spec.key).unwrap(),
                PlayerEditField::Reputation(*spec)
            );
            let mut changed = POSITION_MODEL_FIXTURE.to_vec();
            changed[(spec.setter_leaf + 8 - PLAYER_SETTER) as usize] ^= 1;
            assert!(player_scalar_selector(&changed, spec.property).is_err());
        }
        assert!(PlayerEditField::parse("PCRI").is_err());
        assert!(PlayerEditField::parse("PCRP").is_err());
    }

    #[test]
    fn reputation_raw_zero_is_observed_but_loaded_scalar_and_inverse_require_positive_values() {
        let mut before = sample_fixture();
        let spec = player_attribute_fields::reputation("currentReputation").unwrap();
        let field = PlayerEditField::Reputation(spec);
        let at = (spec.offset - NEIGHBOUR_START) as usize;
        before.neighbours[at..at + 2].copy_from_slice(&5000i16.to_le_bytes());
        assert_eq!(before.raw(field), 5000);
        assert_eq!(field.display(5000).unwrap(), 5000);
        for requested in [1, 7500, 10000] {
            assert!(before.validate_requested(field, requested).is_ok());
        }
        for requested in [-1, 0, 10001] {
            assert!(before.validate_requested(field, requested).is_err());
        }
        before.neighbours[at..at + 2].copy_from_slice(&0i16.to_le_bytes());
        assert!(before.eligible(field).is_ok());
        assert_eq!(before.raw(field), 0);
        assert!(before.validate_requested(field, 1).is_err());
    }

    #[test]
    fn reputation_ack_allows_only_the_selected_halfword_and_no_derived_recalculation() {
        let before = sample_fixture();
        let spec = player_attribute_fields::reputation("currentReputation").unwrap();
        let field = PlayerEditField::Reputation(spec);
        let selected = (spec.offset - NEIGHBOUR_START) as usize;
        let mut after = before.clone();
        after.neighbours[selected..selected + 2].copy_from_slice(&6000i16.to_le_bytes());
        assert!(preserved(&before, &after, field));
        after.neighbours[(LAYOUT.derived_ability - NEIGHBOUR_START) as usize] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.attributes[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.personality[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.neighbours[(0x256 - NEIGHBOUR_START) as usize] ^= 1;
        assert!(!preserved(&before, &after, field));
    }

    #[test]
    fn fatigue_and_centimetres_bind_exact_normal_model_leaves_and_actual_getter_fixtures() {
        assert_eq!(
            player_scalar_selector(POSITION_MODEL_FIXTURE, 0x506a6164).unwrap(),
            (0xd3d56c, 0x252)
        );
        assert_eq!(
            player_scalar_selector(POSITION_MODEL_FIXTURE, 0x50686573).unwrap(),
            (0xd3c5ec, 0x226)
        );
        let fatigue = include_bytes!("../tests/fixtures/fatigue-getter.raw");
        assert_eq!(format!("{:x}", Sha256::digest(fatigue)), FATIGUE_GETTER_SHA);
        let load = u32::from_le_bytes(fatigue[0x30..0x34].try_into().unwrap());
        assert!(halfword_load_layout(load, 19, LAYOUT.fatigue));
        assert!(!halfword_load_layout(load, 19, LAYOUT.fatigue + 2));
        for (fixture, sha) in [
            (
                &include_bytes!("../tests/fixtures/height-centimetres-getter.raw")[..],
                HEIGHT_GETTER_SHA,
            ),
            (
                &include_bytes!("../tests/fixtures/height-read-helper.raw")[..],
                HEIGHT_READ_HELPER_SHA,
            ),
        ] {
            assert_eq!(format!("{:x}", Sha256::digest(fixture)), sha);
        }
        for (property, leaf, delta) in [(0x506a6164, 0xd3d56c, 0x48), (0x50686573, 0xd3c5ec, 0x3c)]
        {
            let mut shifted = POSITION_MODEL_FIXTURE.to_vec();
            shifted[(leaf + delta - PLAYER_SETTER) as usize + 1] ^= 4;
            assert!(player_scalar_selector(&shifted, property).is_err());
        }
        assert!(PlayerEditField::parse("Pjad").is_err());
        assert!(PlayerEditField::parse("Phes").is_err());
    }

    #[test]
    fn fatigue_signed_zero_is_valid_and_forced_game_types_never_gain_scalar_authority() {
        let mut before = sample_fixture();
        let field = PlayerEditField::Fatigue;
        let at = (LAYOUT.fatigue - NEIGHBOUR_START) as usize;
        before.neighbours[at..at + 2].copy_from_slice(&(-125i16).to_le_bytes());
        for mode in [0, 3, 255] {
            before.health_mode = Some(mode);
            for requested in [-500, 0, 1000] {
                assert!(before.validate_requested(field, requested).is_ok());
            }
        }
        for mode in [1, 2] {
            before.health_mode = Some(mode);
            assert!(!before.fatigue_mode_available());
            assert!(before.validate_requested(field, 0).is_err());
        }
        before.health_mode = Some(3);
        let old = sample_guard(&before, field).unwrap();
        let condition_guard = sample_guard(&before, PlayerEditField::Condition).unwrap();
        before.health_mode = Some(4);
        assert_ne!(old, sample_guard(&before, field).unwrap());
        assert_eq!(
            condition_guard,
            sample_guard(&before, PlayerEditField::Condition).unwrap()
        );
        assert!(field.validate_raw(-501).is_err());
        assert!(field.validate_raw(1001).is_err());
        let mut after = before.clone();
        after.neighbours[at..at + 2].copy_from_slice(&0i16.to_le_bytes());
        assert!(preserved(&before, &after, field));
        after.health_mode = Some(3);
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.attributes[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.neighbours[(LAYOUT.derived_ability - NEIGHBOUR_START) as usize] ^= 1;
        assert!(!preserved(&before, &after, field));
    }

    #[test]
    fn centimetres_reject_zero_negative_random_templates_and_preserve_all_other_body_bytes() {
        let mut before = sample_fixture();
        let field = PlayerEditField::Height;
        let at = (LAYOUT.height - BODY_START) as usize;
        let mut body = [0x55; BODY_BYTES];
        body[at..at + 2].copy_from_slice(&180i16.to_le_bytes());
        before.body = Some(body);
        assert_eq!(before.raw(field), 180);
        for requested in [150, 190, 212] {
            assert!(before.validate_requested(field, requested).is_ok());
        }
        for requested in [-180, 0, 149, 213] {
            assert!(before.validate_requested(field, requested).is_err());
        }
        let mut after = before.clone();
        after.body.as_mut().unwrap()[at..at + 2].copy_from_slice(&190i16.to_le_bytes());
        assert!(preserved(&before, &after, field));
        after.body.as_mut().unwrap()[at + 2] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.neighbours[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        after = before.clone();
        after.personality[0] ^= 1;
        assert!(!preserved(&before, &after, field));
        before.body.as_mut().unwrap()[at..at + 2].copy_from_slice(&0i16.to_le_bytes());
        assert_eq!(before.raw(field), 0);
        assert!(before.eligible(field).is_ok());
        assert!(before.validate_requested(field, 180).is_err());
        before.body.as_mut().unwrap()[at..at + 2].copy_from_slice(&(-180i16).to_le_bytes());
        assert!(before.eligible(field).is_err());
        before.body = None;
        assert!(before.eligible(field).is_err());
    }
}
