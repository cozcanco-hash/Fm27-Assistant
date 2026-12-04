//! Closed fourteen-group normal instruction adapter for the pinned native build. Its first write
//!subset requires a current stored single full/IP slot, exact whole-value
//!source/projection equality, and proven absence of applicable set-piece
//!history. The fixed once/status coordinator is connected through the trusted
//!host journal; applicability is checked from actual values for every request.
//!
//! All addresses below come from the exact table/current-slot disassembly in
//! fm27-tactics-integration-20261107, rather than a copied Person/Club layout.
use crate::{
    engine_queue::{EngineScope, FrameIdentity},
    native_access::{add, NativeAccess},
};
use sha2::{Digest, Sha256};
use std::{marker::PhantomData, rc::Rc};
#[path = "tactic_allocator.rs"]
mod allocator;
#[path = "tactic_callback.rs"]
mod callback;
#[path = "tactic_canonical.rs"]
mod canonical;
#[path = "tactic_census.rs"]
mod census;
#[path = "tactic_channel.rs"]
mod channel;
#[path = "tactic_tempo_dependencies.rs"]
mod dependencies;
#[path = "tactic_direct.rs"]
mod direct;
#[path = "tactic_model_copy.rs"]
mod model_copy;
#[path = "tactic_model_shape.rs"]
mod model_shape;
#[path = "tactic_owner.rs"]
mod owner;
#[path = "tactic_set_piece.rs"]
mod set_piece;
#[path = "tactic_snapshot_clone.rs"]
mod snapshot_clone;
#[path = "tactic_snapshot_shape.rs"]
mod snapshot_shape;
#[path = "tactic_source.rs"]
mod source;
#[path = "tactic_write.rs"]
mod write;
pub(super) use canonical::CompleteModelImage;
pub(super) use direct::ScopeInspection;
pub(super) use model_copy::ModelEvidence;
pub(super) use write::VerifiedTempoPlan;
pub(super) fn resources_unresolved() -> bool {
    callback::unresolved()
        || owner::unresolved()
        || channel::unresolved()
        || snapshot_clone::unresolved()
        || model_copy::unresolved()
        || super::tactic_event::resources_unresolved()
}
pub(super) fn inspect_scope(
    scope: &mut EngineScope,
    binding: &super::tactic_read::OwnedTempoBinding,
    requested: TempoChoice,
) -> Result<super::tactic_edit::Inspection, String> {
    direct::inspect_scope(scope, binding, requested).map(|capture| capture.inspection)
}
pub(super) fn inspect_scope_with_model(
    scope: &mut EngineScope,
    binding: &super::tactic_read::OwnedTempoBinding,
    requested: TempoChoice,
) -> Result<ScopeInspection, String> {
    direct::inspect_scope(scope, binding, requested)
}
pub(super) fn submit_scope(
    scope: &mut EngineScope,
    binding: &super::tactic_read::OwnedTempoBinding,
    encoded: &super::tactic_event::EncodedTempoRecord,
    expected_guard: &str,
    original: Option<&super::tactic_edit::Receipt>,
    original_model: Option<&ModelEvidence>,
) -> Result<write::ScopeSubmission, String> {
    direct::submit_scope(
        scope,
        binding,
        encoded,
        expected_guard,
        original,
        original_model,
    )
}

const TABLE_SLOT: u64 = 0x56d2db0; // Registry 0x56d2d18 + Team(kind24) branch0x98.
const MODE: u64 = 0x56d34e0;
const TABLE_VPTR: u64 = 0x55a1c88;
const TABLE_RTTI: u64 = 0x55a30e8; // DATABASE_TABLE<db::TEAM_BASE>.
const TEAM_VPTR: u64 = 0x55c2e40;
const TEAM_RTTI: u64 = 0x55c3088; // db::TEAM, primary vtable.
pub(super) const HANDLER_VPTR: u64 = 0x54e4e48;
const HANDLER_RTTI: u64 = 0x54e5028;
const OWNED_MODEL: u64 = 0x5350;
const MAX_ROWS: u64 = 1_000_000;
struct Layout {
    fast_header: u64,
    fallback_header: u64,
    team_uid: u64,
    tactic_begin: u64,
    tactic_end: u64,
    current_slot: u64,
    numeric_image: u64,
}
const LAYOUT: Layout = Layout {
    fast_header: 0x68,
    fallback_header: 0x88,
    team_uid: 0x0c,
    tactic_begin: 0x1008,
    tactic_end: 0x1010,
    current_slot: 0x1020,
    numeric_image: 0xe0,
};
const NUMERIC_IMAGE_SIZE: usize = 21;
const TEMPO_BITS: [u8; 5] = [49, 48, 0, 47, 46];
const TEMPO_OPTIONS: [u32; 5] = [
    1_498_756_423,
    1_311_996_258,
    1_496_610_426,
    1_345_339_954,
    543_778_113,
];
const PASSING_BITS: [u8; 5] = [4, 3, 0, 2, 1];
const PASSING_OPTIONS: [u32; 5] = [
    1_985_571_685,
    1_146_434_657,
    1_483_944_022,
    2_019_653_698,
    1_867_543_624,
];
const WIDTH_BITS: [u8; 5] = [53, 52, 0, 51, 50];
const WIDTH_OPTIONS: [u32; 5] = [
    1_716_541_542,
    1_111_652_208,
    1_951_095_402,
    1_244_744_824,
    1_347_573_861,
];
const CREATIVE_BITS: [u8; 3] = [20, 0, 19];
const CREATIVE_OPTIONS: [u32; 3] = [1_752_052_821, 1_934_574_368, 1_297_429_358];
const TIME_WASTING_BITS: [u8; 3] = [0, 79, 78];
const TIME_WASTING_OPTIONS: [u32; 3] = [1_315_850_041, 1_329_030_726, 1_733_973_351];
const PASS_RECEPTION_BITS: [u8; 3] = [6, 0, 5];
const PASS_RECEPTION_OPTIONS: [u32; 3] = [1_817_268_034, 1_196_126_273, 1_987_666_283];
const BUILD_UP_BITS: [u8; 3] = [7, 0, 8];
const BUILD_UP_OPTIONS: [u32; 3] = [1_365_857_100, 1_732_331_848, 1_702_379_875];
const SET_PIECES_BITS: [u8; 2] = [0, 18];
const SET_PIECES_OPTIONS: [u32; 2] = [1_869_829_494, 896_626_297];
const PATIENCE_BITS: [u8; 3] = [9, 0, 17];
const PATIENCE_OPTIONS: [u32; 3] = [844_190_326, 1_364_668_513, 1_196_903_216];
const DRIBBLING_BITS: [u8; 3] = [14, 0, 13];
const DRIBBLING_OPTIONS: [u32; 3] = [946_684_999, 1_480_870_768, 1_313_559_094];
const CROSSING_BITS: [u8; 4] = [0, 10, 11, 12];
const CROSSING_OPTIONS: [u32; 4] = [1_817_334_343, 1_649_964_405, 1_850_439_286, 542_589_235];
const SHOTS_BITS: [u8; 3] = [16, 0, 15];
const SHOTS_OPTIONS: [u32; 3] = [2_021_157_752, 1_951_290_700, 1_799_907_952];
const GOAL_KICKS_BITS: [u8; 3] = [44, 0, 45];
const GOAL_KICKS_OPTIONS: [u32; 3] = [1_730_167_140, 1_248_478_788, 1_749_839_698];
const GOALKEEPER_UP_BITS: [u8; 2] = [0, 60];
const GOALKEEPER_UP_OPTIONS: [u32; 2] = [1_466_265_977, 1_968_654_134];

/// Finite compiled instruction family. No wire numeric constructor and no
/// selector/property/ordinal supplied by an external request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstructionKind {
    Tempo,
    PassingDirectness,
    TeamWidth,
    CreativeFreedom,
    TimeWasting,
    PassReception,
    BuildUpStrategy,
    PlayForSetPieces,
    Patience,
    Dribbling,
    CrossingStyle,
    ShotsFromDistance,
    GoalKicks,
    GoalkeeperUpForAttackingSetPieces,
}
impl InstructionKind {
    const ALL: [Self; 14] = [
        Self::Tempo,
        Self::PassingDirectness,
        Self::TeamWidth,
        Self::CreativeFreedom,
        Self::TimeWasting,
        Self::PassReception,
        Self::BuildUpStrategy,
        Self::PlayForSetPieces,
        Self::Patience,
        Self::Dribbling,
        Self::CrossingStyle,
        Self::ShotsFromDistance,
        Self::GoalKicks,
        Self::GoalkeeperUpForAttackingSetPieces,
    ];

    pub(crate) fn selector(self) -> i8 {
        match self {
            Self::Tempo => 21,
            Self::PassingDirectness => 1,
            Self::TeamWidth => 4,
            Self::CreativeFreedom => 5,
            Self::TimeWasting => 7,
            Self::PassReception => 20,
            Self::BuildUpStrategy => 24,
            Self::PlayForSetPieces => 6,
            Self::Patience => 18,
            Self::Dribbling => 19,
            Self::CrossingStyle => 26,
            Self::ShotsFromDistance => 27,
            Self::GoalKicks => 29,
            Self::GoalkeeperUpForAttackingSetPieces => 32,
        }
    }
    pub(crate) fn property(self) -> u32 {
        match self {
            Self::Tempo => 0x3731394c,
            Self::PassingDirectness => 0x74755044,
            Self::TeamWidth => 0x58755037,
            Self::CreativeFreedom => 0x6f35324b,
            Self::TimeWasting => 0x4f505957,
            Self::PassReception => 0x54504f35,
            Self::BuildUpStrategy => 0x5049564c,
            Self::PlayForSetPieces => 0x38556445,
            Self::Patience => 0x7565566d,
            Self::Dribbling => 0x6e5a416b,
            Self::CrossingStyle => 0x50757364,
            Self::ShotsFromDistance => 0x32364d45,
            Self::GoalKicks => 0x6e336a6d,
            Self::GoalkeeperUpForAttackingSetPieces => 0x6878555a,
        }
    }
    pub(crate) fn path(self) -> &'static str {
        match self {
            Self::Tempo => "Tactic.Tempo",
            Self::PassingDirectness => "Tactic.PassingDirectness",
            Self::TeamWidth => "Tactic.TacticWidth",
            Self::CreativeFreedom => "Tactic.CreativeFreedom",
            Self::TimeWasting => "Tactic.TimeWasting",
            Self::PassReception => "Tactic.PassReception",
            Self::BuildUpStrategy => "Tactic.BuildUpStrategy",
            Self::PlayForSetPieces => "Tactic.StoppageStrategy",
            Self::Patience => "Tactic.Patience",
            Self::Dribbling => "Tactic.Dribbling",
            Self::CrossingStyle => "Tactic.CrossingStyle",
            Self::ShotsFromDistance => "Tactic.ShotsFromDistance",
            Self::GoalKicks => "Tactic.GoalKicks",
            Self::GoalkeeperUpForAttackingSetPieces => "Tactic.GoalkeeperUpForSetPieces",
        }
    }
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Tempo => "Tempo",
            Self::PassingDirectness => "PassingDirectness",
            Self::TeamWidth => "TeamWidth",
            Self::CreativeFreedom => "CreativeFreedom",
            Self::TimeWasting => "TimeWasting",
            Self::PassReception => "PassReception",
            Self::BuildUpStrategy => "BuildUpStrategy",
            Self::PlayForSetPieces => "PlayForSetPieces",
            Self::Patience => "Patience",
            Self::Dribbling => "Dribbling",
            Self::CrossingStyle => "CrossingStyle",
            Self::ShotsFromDistance => "ShotsFromDistance",
            Self::GoalKicks => "GoalKicks",
            Self::GoalkeeperUpForAttackingSetPieces => "GoalkeeperUpForAttackingSetPieces",
        }
    }
    fn bits(self) -> &'static [u8] {
        match self {
            Self::Tempo => &TEMPO_BITS,
            Self::PassingDirectness => &PASSING_BITS,
            Self::TeamWidth => &WIDTH_BITS,
            Self::CreativeFreedom => &CREATIVE_BITS,
            Self::TimeWasting => &TIME_WASTING_BITS,
            Self::PassReception => &PASS_RECEPTION_BITS,
            Self::BuildUpStrategy => &BUILD_UP_BITS,
            Self::PlayForSetPieces => &SET_PIECES_BITS,
            Self::Patience => &PATIENCE_BITS,
            Self::Dribbling => &DRIBBLING_BITS,
            Self::CrossingStyle => &CROSSING_BITS,
            Self::ShotsFromDistance => &SHOTS_BITS,
            Self::GoalKicks => &GOAL_KICKS_BITS,
            Self::GoalkeeperUpForAttackingSetPieces => &GOALKEEPER_UP_BITS,
        }
    }
    fn options(self) -> &'static [u32] {
        match self {
            Self::Tempo => &TEMPO_OPTIONS,
            Self::PassingDirectness => &PASSING_OPTIONS,
            Self::TeamWidth => &WIDTH_OPTIONS,
            Self::CreativeFreedom => &CREATIVE_OPTIONS,
            Self::TimeWasting => &TIME_WASTING_OPTIONS,
            Self::PassReception => &PASS_RECEPTION_OPTIONS,
            Self::BuildUpStrategy => &BUILD_UP_OPTIONS,
            Self::PlayForSetPieces => &SET_PIECES_OPTIONS,
            Self::Patience => &PATIENCE_OPTIONS,
            Self::Dribbling => &DRIBBLING_OPTIONS,
            Self::CrossingStyle => &CROSSING_OPTIONS,
            Self::ShotsFromDistance => &SHOTS_OPTIONS,
            Self::GoalKicks => &GOAL_KICKS_OPTIONS,
            Self::GoalkeeperUpForAttackingSetPieces => &GOALKEEPER_UP_OPTIONS,
        }
    }
    pub(crate) fn arity(self) -> usize {
        self.options().len()
    }
    fn default_ordinal(self) -> u8 {
        match self {
            Self::Tempo | Self::PassingDirectness | Self::TeamWidth => 2,
            Self::CreativeFreedom
            | Self::PassReception
            | Self::BuildUpStrategy
            | Self::Patience
            | Self::Dribbling
            | Self::ShotsFromDistance
            | Self::GoalKicks => 1,
            Self::TimeWasting
            | Self::PlayForSetPieces
            | Self::CrossingStyle
            | Self::GoalkeeperUpForAttackingSetPieces => 0,
        }
    }
    fn default_choice(self) -> TempoChoice {
        self.choice(self.default_ordinal())
    }
    fn property_row(self) -> [u8; 12] {
        let mut row = [0; 12];
        row[..4]
            .copy_from_slice(&self.options()[usize::from(self.default_ordinal())].to_le_bytes());
        row[4..8].copy_from_slice(&self.property().to_le_bytes());
        row[8] = self.selector() as u8;
        row
    }
    fn choice(self, ordinal: u8) -> TempoChoice {
        // Only this finite compiled group can mint a private native ordinal;
        // there is no wire/group-length constructor or packed five-wide index.
        assert!(usize::from(ordinal) < self.arity());
        TempoChoice {
            kind: self,
            ordinal,
        }
    }
}

fn property_profile_matches(kind: InstructionKind, bytes: &[u8]) -> bool {
    bytes == kind.property_row()
}

/// Native ordinal is a verified position in the actual allowed array. It is
/// distinct from asset/catalog order and the UI option's UInt32 identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TempoChoice {
    kind: InstructionKind,
    ordinal: u8,
}

impl TempoChoice {
    pub(crate) fn from_option_id(value: u32) -> Result<Self, String> {
        for kind in InstructionKind::ALL {
            if let Some(ordinal) = kind
                .options()
                .iter()
                .position(|candidate| *candidate == value)
            {
                return Ok(kind.choice(ordinal as u8));
            }
        }
        Err("Unsupported fixed normal instruction option".into())
    }

    pub(crate) fn kind(self) -> InstructionKind {
        self.kind
    }

    pub(crate) fn native_ordinal(self) -> u8 {
        self.ordinal
    }

    pub(crate) fn option_id(self) -> u32 {
        self.kind().options()[usize::from(self.native_ordinal())]
    }

    pub(super) fn option_key(self) -> &'static str {
        let keys: &[&str] = match self.kind() {
            InstructionKind::Tempo => &[
                "MuchLowerTempo",
                "LowerTempo",
                "TempoNone",
                "HigherTempo",
                "MuchHigherTempo",
            ],
            InstructionKind::PassingDirectness => &[
                "PassingStyleMuchShorter",
                "PassingStyleShorter",
                "PassingDirectnessNone",
                "PassingStyleMoreDirect",
                "PassingStyleMuchMoreDirect",
            ],
            InstructionKind::TeamWidth => &[
                "SetupMuchNarrowerInPossession",
                "SetupNarrowerInPossession",
                "TeamWidthNone",
                "SetupWiderInPossession",
                "SetupMuchWiderInPossession",
            ],
            InstructionKind::CreativeFreedom => &[
                "BeMoreDisciplined",
                "CreativeFreedomNone",
                "BeMoreExpressive",
            ],
            InstructionKind::TimeWasting => &[
                "WasteTimeLessOften",
                "WasteTimeStandard",
                "WasteTimeMoreOften",
            ],
            InstructionKind::PassReception => &[
                "PassingReceptionIntoFeet",
                "PassReceptionNone",
                "PassingReceptionIntoSpace",
            ],
            InstructionKind::BuildUpStrategy => {
                &["PlayThroughPress", "BuildUpStrategyNone", "BypassPress"]
            }
            InstructionKind::PlayForSetPieces => &["PlayForSetPiecesNone", "PlayForSetPieces"],
            InstructionKind::Patience => &["HitEarlyCrosses", "PatienceNone", "WorkBallIntoBox"],
            InstructionKind::Dribbling => &["DribbleLess", "DribblingNone", "RunAtDefence"],
            InstructionKind::CrossingStyle => &[
                "CrossingNone",
                "FloatCrosses",
                "WhippedCrosses",
                "LowCrosses",
            ],
            InstructionKind::ShotsFromDistance => &[
                "ShotsFromDistanceStayPatient",
                "ShotsFromDistanceNone",
                "ShotsFromDistanceShootOnSight",
            ],
            InstructionKind::GoalKicks => &["GoalKicksShort", "GoalKicksNone", "GoalKicksLong"],
            InstructionKind::GoalkeeperUpForAttackingSetPieces => &[
                "GoalkeeperUpForAttackingSetPiecesNone",
                "GoalkeeperUpForAttackingSetPieces",
            ],
        };
        keys[usize::from(self.native_ordinal())]
    }

    fn bit(self) -> u8 {
        self.kind().bits()[usize::from(self.native_ordinal())]
    }
}

/// The complete numeric image copied by the ordinary instruction setter and
/// its normalization routine. No pointers, native strings or record addresses
/// may enter a journal as these bytes. Name/vector effects are separate and
/// unverified, so equality of this type alone is never full Undo proof.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NumericState([u8; NUMERIC_IMAGE_SIZE]);

impl NumericState {
    fn observed(bytes: &[u8], expected_option: u32) -> Result<Self, String> {
        let value = Self(bytes.try_into().map_err(|_| "Short numeric tactic image")?);
        let expected = TempoChoice::from_option_id(expected_option)?;
        if value.choice_for(expected.kind())? != expected {
            return Err(
                "The exact native Tempo image differs from the owned game option observation"
                    .into(),
            );
        }
        Ok(value)
    }

    fn bit(&self, index: u8) -> bool {
        self.0[usize::from(index / 8)] & (1 << (index % 8)) != 0
    }

    pub(crate) fn choice(&self) -> Result<TempoChoice, String> {
        self.choice_for(InstructionKind::Tempo)
    }

    pub(crate) fn choice_for(&self, kind: InstructionKind) -> Result<TempoChoice, String> {
        // Native bit0 is a shared default sentinel: selecting the default clears
        // this finite group's bits and deliberately never sets bit0. Reject it
        // rather than invent an inverse which cannot restore that state.
        if self.bit(0) {
            return Err(
                "Normal instruction default sentinel has an unsupported nonzero representation"
                    .into(),
            );
        }
        let mut selected = None;
        for (ordinal, bit) in kind.bits().iter().copied().enumerate() {
            if bit != 0 && self.bit(bit) && selected.replace(kind.choice(ordinal as u8)).is_some() {
                return Err("Normal instruction contains conflicting native option bits".into());
            }
        }
        Ok(selected.unwrap_or(kind.default_choice()))
    }

    pub(crate) fn transitioned(&self, requested: TempoChoice) -> Result<Self, String> {
        self.choice_for(requested.kind())?;
        let mut result = self.clone();
        for bit in requested.kind().bits().iter().copied() {
            result.0[usize::from(bit / 8)] &= !(1 << (bit % 8));
        }
        if requested.bit() != 0 {
            let bit = requested.bit();
            result.0[usize::from(bit / 8)] |= 1 << (bit % 8);
        }
        Ok(result)
    }

    pub(crate) fn bytes(&self) -> &[u8; NUMERIC_IMAGE_SIZE] {
        &self.0
    }

    /// Exact gameplay comparator486b9d4 covers84 instruction bits and the
    /// trailing byte14hex. The other bits and word10hex are codec metadata
    /// (cdc08→485716c writes the version), not additional instruction state.
    /// Keep raw bytes for same-frame drift/clone checks; use this pointer-free
    /// logical value for source/projection/normal transport comparisons.
    pub(super) fn logical_bytes(&self) -> [u8; 12] {
        let mut result = [0u8; 12];
        result[..11].copy_from_slice(&self.0[..11]);
        result[10] &= 0x0f;
        result[11] = self.0[20];
        result
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Identity {
    frame: FrameIdentity,
    base: u64,
    manager: u64,
    mode: u8,
    table_header: u64,
    table_begin: u64,
    table_end: u64,
    table_slot: u64,
    team: u64,
    handler: u64,
    projection: u64,
    uid: u32,
    index: u32,
    tactic_begin: u64,
    tactic_end: u64,
    tactic_slot: u8,
    tactic: u64,
}

/// Supplied only by an owned current-team managed read, never as an arbitrary
/// native address. The caller must retain and revalidate its load/context seal
/// across this engine callback; a public Team UID is not a Club UID.
#[derive(Clone, Copy)]
pub(crate) struct ObservedTeam {
    pub(crate) uid: u32,
    pub(crate) index: u32,
    pub(crate) current_slot: u8,
    pub(crate) tempo_option_id: u32,
}

/// The normal TeamTactic handler owns an inline projection, built from the
/// real DB Team by2e4e168. Its offsets MUST NOT be read directly from db::TEAM.
/// Only a passive owned-channel observation constructs this callback-local
/// link. It is not lifetime or gameplay dispatch authority; a foreign native
/// call additionally requires the actual channel-owner exclusion proof.
/// Serialized requests cannot mint it or move it to another callback/thread.
pub(crate) struct VerifiedTacticProjection {
    frame: FrameIdentity,
    db_team: u64,
    handler: u64,
    model: u64,
    _private: (),
    _local: PhantomData<Rc<()>>,
}

#[derive(Clone, Debug)]
pub(crate) struct TempoSample {
    identity: Identity,
    pub(crate) numeric: NumericState,
    dependencies: dependencies::State,
}

impl TempoSample {
    /// Same-frame projection prediction only. Address identity deliberately
    /// cannot confirm an independent later frame or persistent gameplay write.
    /// Those comparisons require owned logical/canonical state instead.
    pub(crate) fn verify_same_frame_prediction(
        &self,
        after: &Self,
        requested: TempoChoice,
    ) -> Result<(), String> {
        if self.identity != after.identity {
            return Err("The native Team, active tactic slot or record generation changed".into());
        }
        if after.numeric != self.numeric.transitioned(requested)?
            || after.numeric.choice_for(requested.kind())? != requested
            || after.dependencies != self.dependencies.transitioned(requested)?
        {
            return Err(
                "Tempo or its complete numeric neighbor image differs from the fixed action".into(),
            );
        }
        Ok(())
    }

    pub(crate) fn dependency_bytes(&self) -> Result<Vec<u8>, String> {
        self.dependencies.canonical_bytes()
    }
}

fn pointer(value: u64) -> Result<u64, String> {
    if value == 0 || !value.is_multiple_of(8) {
        return Err("Invalid fixed tactic pointer".into());
    }
    Ok(value)
}

fn profile(
    memory: &mut NativeAccess,
    base: u64,
    value: u64,
    vptr: u64,
    rtti: u64,
) -> Result<(), String> {
    let actual = memory.u64(value)?;
    if actual != add(base, vptr)?
        || memory.u64(
            actual
                .checked_sub(16)
                .ok_or("Invalid tactic vtable header")?,
        )? != 0
        || memory.u64(actual.checked_sub(8).ok_or("Invalid tactic RTTI header")?)?
            != add(base, rtti)?
    {
        return Err("The fixed native Team table/concrete record type changed".into());
    }
    Ok(())
}

fn check_layout(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    // Whole exact helpers, not one matching load at a guessed offset. The
    // selector table and normal setter are also pinned before any preparation.
    for (relative, size, sha) in [
        (
            0x101ef7c,
            560,
            "1b0a43ea0d68cc1f78f142958854ed6e7781ecb28e3b7e98398be7354c63e253",
        ),
        (
            0x10b2000,
            16,
            "055f7683cdadc0bc5171754b7ee01ec7cca3de9b7c9e52c7e8bce98354f5570c",
        ),
        (
            0x10b24e8,
            28,
            "3b7e2e5295fc547283eabdaf9df2bccf208e15fbae7e21e630dd1683b3d91aa2",
        ),
        (
            0x2e4fcc4,
            104,
            "a5fae62d5faeba8ab8590829bc216b063d5387f9a53b74676da4303164bbb108",
        ),
        (
            0x50484c,
            1308,
            "c411cda44a4b8b558b90c5ea19031a93525dd3a6e973507ef38778aac3288ec2",
        ),
        (
            0x520a98,
            192,
            "0575c4ab1d36bdc0305ea9f592a2cf39a0fa58c573e380d7b1dd11a6176b9079",
        ),
        (
            0x486caec,
            12,
            "8b3e4462c37f838f01deaee36352aac1fbbc9fa7825e1d350388806c880b0319",
        ),
        (
            0x52d22c,
            64,
            "243b68279a9cb594108a396196990f12642f0c638e6f020f28b5e649bba081b1",
        ),
        (
            0x52e38c,
            36,
            "a42217f53294fb640d0950119493efca7c96c43e4d5c417b407fbb641ca964a3",
        ),
        (
            0x52e1dc,
            432,
            "080bb63f7853139374c4bdfd8907493359f6deadb276cb68d2750992e76fc383",
        ),
        (
            0x52d1b0,
            80,
            "d166a248af705df3b0176cc4b9c93305737690539936c4bcdbe574bc39a70675",
        ),
    ]
    .into_iter()
    .chain(dependencies::CODE_SPANS)
    {
        memory.tactic_code(base, relative, size, sha)?;
    }
    if memory.tactic_text_literal(base, 0x538f060 + 24, 1)? != [106] {
        return Err("The native Team table-kind route changed".into());
    }
    // Exact finite native spans/default properties and the full shared
    // mutual-exclusion table. No caller selects these native coordinates.
    for kind in InstructionKind::ALL {
        let (selector, span, bits, property_pointer, property_row) = match kind {
            InstructionKind::Tempo => (0x52f3478, 0x56a0b40, 0x5402f70, 0x54e0d18, 0x52f3280),
            InstructionKind::PassingDirectness => {
                (0x52f33d8, 0x56a0960, 0x5402e78, 0x54e0c78, 0x52f3274)
            }
            InstructionKind::TeamWidth => (0x52f33f0, 0x56a09a8, 0x5402e98, 0x54e0c90, 0x52f32a4),
            InstructionKind::CreativeFreedom => {
                (0x52f33f8, 0x56a09c0, 0x5402eac, 0x54e0c98, 0x52f32c8)
            }
            InstructionKind::TimeWasting => (0x52f3408, 0x56a09f0, 0x5402ec0, 0x54e0ca8, 0x52f328c),
            InstructionKind::PassReception => {
                (0x52f3470, 0x56a0b28, 0x5402f64, 0x54e0d10, 0x52f3334)
            }
            InstructionKind::BuildUpStrategy => {
                (0x52f3490, 0x56a0b88, 0x5402f98, 0x54e0d30, 0x52f32d4)
            }
            InstructionKind::PlayForSetPieces => {
                (0x52f3400, 0x56a09d8, 0x5402eb8, 0x54e0ca0, 0x52f32b0)
            }
            InstructionKind::Patience => (0x52f3460, 0x56a0af8, 0x5402f4c, 0x54e0d00, 0x52f3340),
            InstructionKind::Dribbling => (0x52f3468, 0x56a0b10, 0x5402f58, 0x54e0d08, 0x52f331c),
            InstructionKind::CrossingStyle => {
                (0x52f34a0, 0x56a0bb8, 0x5402fb0, 0x54e0d40, 0x52f3358)
            }
            InstructionKind::ShotsFromDistance => {
                (0x52f34a8, 0x56a0bd0, 0x5402fc0, 0x54e0d48, 0x52f334c)
            }
            InstructionKind::GoalKicks => (0x52f34b8, 0x56a0c00, 0x5402fdc, 0x54e0d58, 0x52f32e0),
            InstructionKind::GoalkeeperUpForAttackingSetPieces => {
                (0x52f34d0, 0x56a0c48, 0x540300c, 0x54e0d70, 0x52f32bc)
            }
        };
        if memory.tactic_text_literal(base, selector, 8)? != (kind.selector() as u64).to_le_bytes()
            || memory.u64(add(base, span)?)? != add(base, bits)?
            || memory.u64(add(base, span + 8)?)? != kind.arity() as u64
            || memory.u64(add(base, property_pointer)?)? != add(base, property_row)?
        {
            return Err("The fixed normal instruction native span/property changed".into());
        }
        if !property_profile_matches(kind, &memory.tactic_text_literal(base, property_row, 12)?) {
            return Err("The complete finite instruction property/default row changed".into());
        }
        let actual_bits = memory.tactic_text_literal(base, bits, kind.arity() * 4)?;
        for (ordinal, bit) in kind.bits().iter().copied().enumerate() {
            if actual_bits[ordinal * 4..ordinal * 4 + 4] != u32::from(bit).to_le_bytes()
                || bit != 0
                    && memory.tactic_text_literal(base, 0x52f34d8 + u64::from(bit) * 4, 4)?
                        != kind.options()[ordinal].to_le_bytes()
            {
                return Err("The fixed normal instruction option/hash order changed".into());
            }
        }
    }
    if !exclusion_profile_matches(&memory.tactic_text_literal(base, 0x54010e4, 788)?) {
        return Err("The complete native instruction mutual-exclusion table changed".into());
    }
    Ok(())
}

fn exclusion_profile_matches(bytes: &[u8]) -> bool {
    bytes.len() == 788
        && format!("{:x}", Sha256::digest(bytes))
            == "73e18383d9e19d2b04766a5fd3fc583dfa7eb7415b5917ebcb40ef7c1845e6d4"
}

fn sample(
    scope: &mut EngineScope,
    observed: ObservedTeam,
    projection: &VerifiedTacticProjection,
) -> Result<TempoSample, String> {
    if projection.frame != scope.frame_identity() {
        return Err("Native tactic projection belongs to another callback lifetime".into());
    }
    if observed.uid == 0
        || observed.uid > i32::MAX as u32
        || u64::from(observed.index) >= MAX_ROWS
        || observed.current_slot > 2
    {
        return Err("Unsupported current managed-team identity or tactic slot".into());
    }
    scope.check_idle()?;
    let base = scope.base();
    let memory = scope.memory();
    check_layout(memory, base)?;
    let manager = pointer(memory.u64(add(base, TABLE_SLOT)?)?)?;
    profile(memory, base, manager, TABLE_VPTR, TABLE_RTTI)?;
    let mode = memory.u8(add(base, MODE)?)?;
    let table_header = if mode & 1 == 0 {
        add(manager, LAYOUT.fast_header)?
    } else {
        pointer(memory.u64(add(manager, LAYOUT.fallback_header)?)?)?
    };
    let table_begin = pointer(memory.u64(table_header)?)?;
    let table_end = pointer(memory.u64(add(table_header, 8)?)?)?;
    let span = table_end
        .checked_sub(table_begin)
        .ok_or("Team table end precedes begin")?;
    if span == 0
        || !span.is_multiple_of(8)
        || span / 8 > MAX_ROWS
        || u64::from(observed.index) >= span / 8
    {
        return Err("The observed Team index is outside the exact native table".into());
    }
    let table_slot = add(table_begin, u64::from(observed.index) * 8)?;
    let team = pointer(memory.u64(table_slot)?)?;
    profile(memory, base, team, TEAM_VPTR, TEAM_RTTI)?;
    if memory.u32(add(team, LAYOUT.team_uid)?)? != observed.uid {
        return Err("Native Team UID differs from the owned managed Team".into());
    }
    if team != projection.db_team || projection.model != add(projection.handler, OWNED_MODEL)? {
        return Err("The owned tactic projection is not admitted for this DB Team".into());
    }
    profile(memory, base, projection.handler, HANDLER_VPTR, HANDLER_RTTI)?;
    let model = projection.model;
    let tactic_slot = memory.u8(add(model, LAYOUT.current_slot)?)?;
    if tactic_slot != observed.current_slot || tactic_slot > 2 {
        return Err("The selected native tactic slot differs from the owned managed read".into());
    }
    let tactic_begin = pointer(memory.u64(add(model, LAYOUT.tactic_begin)?)?)?;
    let tactic_end = pointer(memory.u64(add(model, LAYOUT.tactic_end)?)?)?;
    let length = tactic_end
        .checked_sub(tactic_begin)
        .ok_or("Tactic array end precedes begin")?;
    if length != 8 || tactic_slot != 0 {
        return Err("This Tempo candidate requires exactly one actual current tactic slot".into());
    }
    let tactic = pointer(memory.u64(add(tactic_begin, u64::from(tactic_slot) * 8)?)?)?;
    let numeric = NumericState::observed(
        &memory.bytes(add(tactic, LAYOUT.numeric_image)?, NUMERIC_IMAGE_SIZE)?,
        observed.tempo_option_id,
    )?;
    let dependencies = dependencies::read(memory, model, tactic, &numeric)?;
    Ok(TempoSample {
        identity: Identity {
            frame: scope.frame_identity(),
            base,
            manager,
            mode,
            table_header,
            table_begin,
            table_end,
            table_slot,
            team,
            handler: projection.handler,
            projection: model,
            uid: observed.uid,
            index: observed.index,
            tactic_begin,
            tactic_end,
            tactic_slot,
            tactic,
        },
        numeric,
        dependencies,
    })
}

/// Both reads execute in the same fresh, idle native callback. A shifted
/// layout or stale manager/slot/source fails rather than returning a candidate.
pub(crate) fn inspect(
    scope: &mut EngineScope,
    observed: ObservedTeam,
    projection: &VerifiedTacticProjection,
) -> Result<TempoSample, String> {
    let first = sample(scope, observed, projection)?;
    let second = sample(scope, observed, projection)?;
    if first.identity != second.identity
        || first.numeric != second.numeric
        || first.dependencies != second.dependencies
    {
        return Err("Current Team/tactic state changed within the native frame".into());
    }
    scope.check_idle()?;
    Ok(second)
}

/// Passive current stored selection. This is not match-active selection or a
/// write/inverse proof: the full snapshot and sibling Team settings still
/// require complete logical effect admission before any normal dispatch.
pub(super) fn stored_selection(
    scope: &mut EngineScope,
    binding: &super::tactic_read::OwnedTempoBinding,
) -> Result<serde_json::Value, String> {
    let observed = source::ObservedSource {
        team_uid: binding.team_uid(),
        team_index: binding.team_index(),
        manager_uid: binding.manager_uid(),
        manager_index: binding.manager_index(),
    };
    let before = source::inspect(scope, observed)?;
    let projection = channel::observe(scope, binding, &before)?;
    let projected = passive_projection_numeric(scope, binding, &projection)?;
    let slot = usize::from(binding.slot());
    let stored = before
        .stored
        .slots
        .get(slot)
        .ok_or("Stored current tactic slot is absent")?;
    let choice = stored.numeric.choice()?;
    if before.stored.selector != u16::from(binding.slot())
        || choice.option_id() != binding.option_id()
        || projected.logical_bytes() != stored.numeric.logical_bytes()
    {
        return Err("The stored and owned tactic slot/Tempo images differ".into());
    }
    let after = source::inspect(scope, observed)?;
    let final_projection = channel::observe(scope, binding, &after)?;
    if before != after
        || projection.handler != final_projection.handler
        || projection.model != final_projection.model
        || projected != passive_projection_numeric(scope, binding, &final_projection)?
    {
        return Err("Stored tactic owner/source changed during its passive observation".into());
    }
    scope.check_idle()?;
    Ok(
        serde_json::json!({"state":"observedStoredSelection", "teamId":binding.team_uid(),
        "managerId":binding.manager_uid(),"tacticId":after.identity_digest(binding.context(),binding.slot())?,
        "slot":binding.slot(),"contextFingerprint":binding.context(),
        "tempo":{"instruction":{"phase":"inPossession","instructionId":21,"phaseId":binding.phase_id()},
        "optionId":choice.option_id(),"optionKey":choice.option_key()},
        "nativeOrdinal":choice.native_ordinal(),"source":"verifiedCurrentHumanTeamStorage","writeEnabled":false}),
    )
}

fn passive_projection_numeric(
    scope: &mut EngineScope,
    binding: &super::tactic_read::OwnedTempoBinding,
    projection: &VerifiedTacticProjection,
) -> Result<NumericState, String> {
    let memory = scope.memory();
    let model = projection.model;
    let begin = pointer(memory.u64(add(model, LAYOUT.tactic_begin)?)?)?;
    let end = pointer(memory.u64(add(model, LAYOUT.tactic_end)?)?)?;
    let span = end
        .checked_sub(begin)
        .ok_or("Projected tactic vector is reversed")?;
    if span == 0
        || !span.is_multiple_of(8)
        || span > 24
        || u64::from(binding.slot()) >= span / 8
        || memory.u8(add(model, LAYOUT.current_slot)?)? != binding.slot()
    {
        return Err("Projected tactic slot does not match the owned current selection".into());
    }
    let tactic = pointer(memory.u64(add(begin, u64::from(binding.slot()) * 8)?)?)?;
    let result = NumericState::observed(
        &memory.bytes(add(tactic, LAYOUT.numeric_image)?, NUMERIC_IMAGE_SIZE)?,
        binding.option_id(),
    )?;
    if memory.u64(add(model, LAYOUT.tactic_begin)?)? != begin
        || memory.u64(add(model, LAYOUT.tactic_end)?)? != end
        || memory.u64(add(begin, u64::from(binding.slot()) * 8)?)? != tactic
    {
        return Err("Projected tactic generation changed during its passive copy".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_numeric_comparator_keeps_all84_instruction_bits_and_trailing_value_only() {
        let before = NumericState([0; NUMERIC_IMAGE_SIZE]);
        for bit in 0..84 {
            let mut changed = before.clone();
            changed.0[bit / 8] ^= 1 << (bit % 8);
            assert_ne!(before.logical_bytes(), changed.logical_bytes());
        }
        let mut changed = before.clone();
        changed.0[20] = 1;
        assert_ne!(before.logical_bytes(), changed.logical_bytes());
        let mut codec_only = before.clone();
        for bit in 84..160 {
            codec_only.0[bit / 8] ^= 1 << (bit % 8);
        }
        assert_eq!(before.logical_bytes(), codec_only.logical_bytes());
        assert_ne!(before.bytes(), codec_only.bytes());
    }

    #[test]
    fn tempo_all_normal_ordinals_restore_every_neighbor_byte() {
        for old in 0..5 {
            let mut bytes = [0xaau8; NUMERIC_IMAGE_SIZE];
            for bit in TEMPO_BITS {
                bytes[usize::from(bit / 8)] &= !(1 << (bit % 8));
            }
            let base = NumericState(bytes)
                .transitioned(InstructionKind::Tempo.choice(old))
                .unwrap();
            for next in 0..5 {
                let next = InstructionKind::Tempo.choice(next);
                let after = base.transitioned(next).unwrap();
                assert_eq!(after.choice().unwrap(), next);
                assert_eq!(
                    after
                        .transitioned(InstructionKind::Tempo.choice(old))
                        .unwrap(),
                    base
                );
                for bit in 0..(NUMERIC_IMAGE_SIZE * 8) {
                    if !TEMPO_BITS.contains(&(bit as u8)) {
                        assert_eq!(base.bit(bit as u8), after.bit(bit as u8));
                    }
                }
            }
        }
    }

    #[test]
    fn tempo_rejects_sentinel_conflicts_and_numeric_ordinal_as_option_id() {
        let mut bytes = [0; NUMERIC_IMAGE_SIZE];
        bytes[0] = 1;
        assert!(NumericState(bytes).choice().is_err());
        bytes[0] = 0;
        bytes[6] = 3;
        assert!(NumericState(bytes).choice().is_err());
        for ordinal in 0..5 {
            assert!(TempoChoice::from_option_id(ordinal).is_err());
        }
        for (ordinal, option) in TEMPO_OPTIONS.iter().enumerate() {
            assert_eq!(
                TempoChoice::from_option_id(*option)
                    .unwrap()
                    .native_ordinal(),
                ordinal as u8
            );
        }
    }

    #[test]
    fn fourteen_finite_instruction_groups_match_actual_source_map_and_keep_native_ordinals_separate(
    ) {
        let source: serde_json::Value =
            serde_json::from_str(include_str!("native_tactic_options.json")).unwrap();
        // The independent compiled full catalogue is used only as source data;
        // these fixtures do not make actual phase/membership/selectability claims.
        assert_eq!(source["runtimeValidated"], false);
        let mut ids = std::collections::BTreeSet::new();
        for kind in InstructionKind::ALL {
            let actual = source["selectors"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["instructionId"] == i32::from(kind.selector()))
                .unwrap();
            assert_eq!(actual["propertyId"], kind.property());
            assert_eq!(actual["key"], kind.key());
            assert_eq!(actual["options"].as_array().unwrap().len(), kind.arity());
            for (ordinal, id) in kind.options().iter().enumerate() {
                let choice = TempoChoice::from_option_id(*id).unwrap();
                assert_eq!(choice.kind(), kind);
                assert_eq!(choice.native_ordinal(), ordinal as u8);
                assert_eq!(choice.option_id(), *id);
                assert!(ids.insert(*id));
                let observed = &actual["options"][ordinal];
                assert_eq!(observed["optionId"], *id);
                assert_eq!(observed["key"], choice.option_key());
                assert_eq!(observed["nativeOrdinal"], choice.native_ordinal());
                assert_eq!(observed["nativeBit"], choice.bit());
            }
        }
        assert_eq!(ids.len(), 47);
        for value in [0, 1, 2, 3, 4, 5, 20, 21, u32::MAX] {
            assert!(TempoChoice::from_option_id(value).is_err());
        }
    }

    #[test]
    fn all_fourteen_instruction_groups_restore_full_image_and_preserve_all_other_groups() {
        for kind in InstructionKind::ALL {
            for old in 0..kind.arity() as u8 {
                let mut bytes = [0xa5; NUMERIC_IMAGE_SIZE];
                for group in InstructionKind::ALL {
                    for &bit in group.bits() {
                        bytes[usize::from(bit / 8)] &= !(1 << (bit % 8));
                    }
                }
                let mut base = NumericState(bytes);
                for (index, other) in InstructionKind::ALL.into_iter().enumerate() {
                    if other != kind {
                        base = base
                            .transitioned(
                                other.choice((old + index as u8 + 1) % other.arity() as u8),
                            )
                            .unwrap();
                    }
                }
                let base = base.transitioned(kind.choice(old)).unwrap();
                for next in 0..kind.arity() as u8 {
                    let requested = kind.choice(next);
                    let after = base.transitioned(requested).unwrap();
                    assert_eq!(after.choice_for(kind).unwrap(), requested);
                    for other in InstructionKind::ALL {
                        if other != kind {
                            assert_eq!(
                                after.choice_for(other).unwrap(),
                                base.choice_for(other).unwrap()
                            );
                        }
                    }
                    assert_eq!(after.transitioned(kind.choice(old)).unwrap(), base);
                    for bit in 0..NUMERIC_IMAGE_SIZE * 8 {
                        if !kind.bits().contains(&(bit as u8)) {
                            assert_eq!(base.bit(bit as u8), after.bit(bit as u8));
                        }
                    }
                }
            }
            let mut bytes = [0; NUMERIC_IMAGE_SIZE];
            bytes[0] = 1;
            assert!(NumericState(bytes).choice_for(kind).is_err());
            bytes[0] = 0;
            let nonzero: Vec<_> = kind
                .bits()
                .iter()
                .copied()
                .filter(|bit| *bit != 0)
                .collect();
            for &bit in nonzero.iter().take(2) {
                bytes[usize::from(bit / 8)] |= 1 << (bit % 8);
            }
            if nonzero.len() >= 2 {
                assert!(NumericState(bytes).choice_for(kind).is_err());
            } else {
                // A genuine two-option group has just one nonzero bit;
                // selecting it is valid, not a conflicting second choice.
                assert_eq!(
                    NumericState(bytes).choice_for(kind).unwrap(),
                    kind.choice(1)
                );
            }
        }
    }

    #[test]
    fn two_and_four_option_groups_keep_real_defaults_without_three_or_five_slot_assumptions() {
        for (kind, expected_bits, expected_row) in [
            (
                InstructionKind::PlayForSetPieces,
                &[0, 18][..],
                [0x76, 0x55, 0x73, 0x6f, 0x45, 0x64, 0x55, 0x38, 6, 0, 0, 0],
            ),
            (
                InstructionKind::CrossingStyle,
                &[0, 10, 11, 12][..],
                [0x47, 0x52, 0x52, 0x6c, 0x64, 0x73, 0x75, 0x50, 26, 0, 0, 0],
            ),
            (
                InstructionKind::GoalkeeperUpForAttackingSetPieces,
                &[0, 60][..],
                [0x79, 0x71, 0x65, 0x57, 0x5a, 0x55, 0x78, 0x68, 32, 0, 0, 0],
            ),
        ] {
            assert_eq!(kind.bits(), expected_bits);
            assert_eq!(kind.arity(), expected_bits.len());
            assert_eq!(kind.default_ordinal(), 0);
            assert_eq!(kind.property_row(), expected_row);
            let empty = NumericState([0; NUMERIC_IMAGE_SIZE]);
            assert_eq!(empty.choice_for(kind).unwrap(), kind.default_choice());
            for ordinal in 0..kind.arity() as u8 {
                let selected = kind.choice(ordinal);
                let changed = empty.transitioned(selected).unwrap();
                assert_eq!(changed.choice_for(kind).unwrap(), selected);
                assert_eq!(changed.transitioned(kind.default_choice()).unwrap(), empty);
                assert!(!changed.bit(0));
            }
        }
        assert_eq!(
            InstructionKind::PlayForSetPieces.path(),
            "Tactic.StoppageStrategy"
        );
        assert_eq!(
            InstructionKind::GoalkeeperUpForAttackingSetPieces.path(),
            "Tactic.GoalkeeperUpForSetPieces"
        );
    }

    #[test]
    fn seven_added_property_rows_reject_shifted_short_and_changed_default_or_property_layouts() {
        // Exact12B rows copied from the pinned image, independently retained in
        // fm27-normal-ip-expansion-20261108/INVENTORY-FACTS.json. There is no
        // inferred default hash for the shared native zero sentinel.
        for (kind, row) in [
            (
                InstructionKind::PlayForSetPieces,
                [0x76, 0x55, 0x73, 0x6f, 0x45, 0x64, 0x55, 0x38, 6, 0, 0, 0],
            ),
            (
                InstructionKind::Patience,
                [0x61, 0x30, 0x57, 0x51, 0x6d, 0x56, 0x65, 0x75, 18, 0, 0, 0],
            ),
            (
                InstructionKind::Dribbling,
                [0x70, 0x4b, 0x44, 0x58, 0x6b, 0x41, 0x5a, 0x6e, 19, 0, 0, 0],
            ),
            (
                InstructionKind::CrossingStyle,
                [0x47, 0x52, 0x52, 0x6c, 0x64, 0x73, 0x75, 0x50, 26, 0, 0, 0],
            ),
            (
                InstructionKind::ShotsFromDistance,
                [0x4c, 0x55, 0x4e, 0x74, 0x45, 0x4d, 0x36, 0x32, 27, 0, 0, 0],
            ),
            (
                InstructionKind::GoalKicks,
                [0x44, 0x46, 0x6a, 0x4a, 0x6d, 0x6a, 0x33, 0x6e, 29, 0, 0, 0],
            ),
            (
                InstructionKind::GoalkeeperUpForAttackingSetPieces,
                [0x79, 0x71, 0x65, 0x57, 0x5a, 0x55, 0x78, 0x68, 32, 0, 0, 0],
            ),
        ] {
            assert!(property_profile_matches(kind, &row));
            let mut fixture = [0xa5; 14];
            fixture[1..13].copy_from_slice(&row);
            assert!(property_profile_matches(kind, &fixture[1..13]));
            assert!(!property_profile_matches(kind, &fixture[..12]));
            assert!(!property_profile_matches(kind, &fixture[2..]));
            assert!(!property_profile_matches(kind, &row[..11]));
            for changed_byte in 0..12 {
                let mut changed = row;
                changed[changed_byte] ^= 1;
                assert!(!property_profile_matches(kind, &changed));
            }
        }
    }

    #[test]
    fn full_exclusion_source_anchor_retains_sentinel_and_has_no_cross_group_partner() {
        let bytes = include_bytes!("../tests/fixtures/instruction-mutual-exclusions.raw");
        assert!(exclusion_profile_matches(bytes));
        assert_eq!(&bytes[784..], &[0; 4]);
        for kind in InstructionKind::ALL {
            for pair in bytes[..784].as_chunks::<8>().0 {
                let left = u32::from_le_bytes(pair[..4].try_into().unwrap());
                let right = u32::from_le_bytes(pair[4..].try_into().unwrap());
                let member = |value: u32| {
                    value != 0 && kind.bits().iter().any(|bit| u32::from(*bit) == value)
                };
                if member(left) || member(right) {
                    assert!(member(left) && member(right));
                }
            }
        }
        assert!(!exclusion_profile_matches(&bytes[4..]));
        assert!(!exclusion_profile_matches(&bytes[..784]));
        let mut changed = *bytes;
        changed[0] ^= 1;
        assert!(!exclusion_profile_matches(&changed));
    }

    #[test]
    fn new_groups_bind_distinct_defaults_and_complete_property_rows() {
        for (kind, selector, property, default, bits, row) in [
            (
                InstructionKind::CreativeFreedom,
                5,
                0x6f35324b,
                1,
                [20, 0, 19],
                [0x20, 0x43, 0x4f, 0x73, 0x4b, 0x32, 0x35, 0x6f, 5, 0, 0, 0],
            ),
            (
                InstructionKind::TimeWasting,
                7,
                0x4f505957,
                0,
                [0, 79, 78],
                [0x39, 0x47, 0x6e, 0x4e, 0x57, 0x59, 0x50, 0x4f, 7, 0, 0, 0],
            ),
        ] {
            assert_eq!(kind.selector(), selector);
            assert_eq!(kind.property(), property);
            assert_eq!(kind.default_ordinal(), default);
            assert_eq!(kind.arity(), 3);
            assert_eq!(kind.bits(), bits);
            assert_eq!(kind.property_row(), row);
            assert_eq!(
                NumericState([0; NUMERIC_IMAGE_SIZE])
                    .choice_for(kind)
                    .unwrap(),
                kind.default_choice()
            );
            assert_eq!(kind.default_choice().bit(), 0);
        }
        assert_eq!(
            InstructionKind::TimeWasting.choice(1).option_key(),
            "WasteTimeStandard"
        );
        assert_eq!(InstructionKind::TimeWasting.choice(1).bit(), 79);
        assert_eq!(
            InstructionKind::TimeWasting.choice(0).option_key(),
            "WasteTimeLessOften"
        );
    }

    #[test]
    fn time_wasting_upper_word_is_in_full_logical_and_canonical_inverse() {
        let kind = InstructionKind::TimeWasting;
        let mut raw = [0xa5; NUMERIC_IMAGE_SIZE];
        raw[0] &= !1;
        raw[9] &= !0xc0;
        let base = NumericState(raw);
        for ordinal in 0..kind.arity() as u8 {
            let after = base.transitioned(kind.choice(ordinal)).unwrap();
            assert_eq!(
                after.0[9] & 0xc0,
                match ordinal {
                    0 => 0,
                    1 => 0x80,
                    2 => 0x40,
                    _ => unreachable!(),
                }
            );
            assert_eq!(after.logical_bytes()[9], after.0[9]);
            assert_eq!(after.transitioned(kind.default_choice()).unwrap(), base);
            for bit in 0..NUMERIC_IMAGE_SIZE * 8 {
                if !kind.bits().contains(&(bit as u8)) {
                    assert_eq!(after.bit(bit as u8), base.bit(bit as u8));
                }
            }
        }
    }

    #[test]
    fn pass_reception_and_build_up_have_exact_source_default_and_no_legacy_alias() {
        for (kind, selector, property, bits, row) in [
            (
                InstructionKind::PassReception,
                20,
                0x54504f35,
                [6, 0, 5],
                [0x41, 0x70, 0x4b, 0x47, 0x35, 0x4f, 0x50, 0x54, 20, 0, 0, 0],
            ),
            (
                InstructionKind::BuildUpStrategy,
                24,
                0x5049564c,
                [7, 0, 8],
                [0x48, 0x49, 0x41, 0x67, 0x4c, 0x56, 0x49, 0x50, 24, 0, 0, 0],
            ),
        ] {
            assert_eq!(kind.selector(), selector);
            assert_eq!(kind.property(), property);
            assert_eq!(kind.bits(), bits);
            assert_eq!(kind.property_row(), row);
            assert_eq!(kind.arity(), 3);
            assert_eq!(kind.default_ordinal(), 1);
            for ordinal in 0..kind.arity() as u8 {
                let choice = kind.choice(ordinal);
                assert_ne!(choice.option_key(), "PassIntoSpace");
                assert_ne!(choice.option_key(), "PlayOutOfDefence");
            }
        }
        assert_eq!(
            InstructionKind::PassReception.choice(2).option_key(),
            "PassingReceptionIntoSpace"
        );
        assert_eq!(
            InstructionKind::BuildUpStrategy.choice(0).option_key(),
            "PlayThroughPress"
        );
    }

    #[test]
    fn shifted_numeric_layout_fails_the_owned_option_anchor() {
        let mut fixture = [0u8; 64];
        let offset = 16;
        fixture[offset + 6] = 1; // Actual LowerTempo bit48.
        let expected = InstructionKind::Tempo.choice(1).option_id();
        assert_eq!(
            NumericState::observed(&fixture[offset..offset + NUMERIC_IMAGE_SIZE], expected)
                .unwrap()
                .choice()
                .unwrap(),
            InstructionKind::Tempo.choice(1)
        );
        for shifted in [offset - 1, offset + 1] {
            assert!(NumericState::observed(
                &fixture[shifted..shifted + NUMERIC_IMAGE_SIZE],
                expected
            )
            .is_err());
        }
        assert!(NumericState::observed(
            &fixture[offset..offset + NUMERIC_IMAGE_SIZE - 1],
            expected
        )
        .is_err());
    }
}
