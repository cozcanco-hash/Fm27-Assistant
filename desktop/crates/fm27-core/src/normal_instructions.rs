//! Finite normal-instruction data, not native or current-game authority.
//! The canonical IDs/keys restrict intent. Actual labels, phase, option order,
//! selectability, complete effects and dispatch/inverse require the trusted
//! adapter's fresh real-game observations on every request.
use crate::{
    tactics::{TacticChoice, TacticPhase},
    Error, Result,
};

const TEMPO_OPTIONS: [(u32, &str); 5] = [
    (1_498_756_423, "MuchLowerTempo"),
    (1_311_996_258, "LowerTempo"),
    (1_496_610_426, "TempoNone"),
    (1_345_339_954, "HigherTempo"),
    (543_778_113, "MuchHigherTempo"),
];
const PASSING_OPTIONS: [(u32, &str); 5] = [
    (1_985_571_685, "PassingStyleMuchShorter"),
    (1_146_434_657, "PassingStyleShorter"),
    (1_483_944_022, "PassingDirectnessNone"),
    (2_019_653_698, "PassingStyleMoreDirect"),
    (1_867_543_624, "PassingStyleMuchMoreDirect"),
];
const WIDTH_OPTIONS: [(u32, &str); 5] = [
    (1_716_541_542, "SetupMuchNarrowerInPossession"),
    (1_111_652_208, "SetupNarrowerInPossession"),
    (1_951_095_402, "TeamWidthNone"),
    (1_244_744_824, "SetupWiderInPossession"),
    (1_347_573_861, "SetupMuchWiderInPossession"),
];
const CREATIVE_FREEDOM_OPTIONS: [(u32, &str); 3] = [
    (1_752_052_821, "BeMoreDisciplined"),
    (1_934_574_368, "CreativeFreedomNone"),
    (1_297_429_358, "BeMoreExpressive"),
];
const TIME_WASTING_OPTIONS: [(u32, &str); 3] = [
    (1_315_850_041, "WasteTimeLessOften"),
    (1_329_030_726, "WasteTimeStandard"),
    (1_733_973_351, "WasteTimeMoreOften"),
];
const PASS_RECEPTION_OPTIONS: [(u32, &str); 3] = [
    (1_817_268_034, "PassingReceptionIntoFeet"),
    (1_196_126_273, "PassReceptionNone"),
    (1_987_666_283, "PassingReceptionIntoSpace"),
];
const BUILD_UP_STRATEGY_OPTIONS: [(u32, &str); 3] = [
    (1_365_857_100, "PlayThroughPress"),
    (1_732_331_848, "BuildUpStrategyNone"),
    (1_702_379_875, "BypassPress"),
];

const PLAY_FOR_SET_PIECES_OPTIONS: [(u32, &str); 2] = [
    (1_869_829_494, "PlayForSetPiecesNone"),
    (896_626_297, "PlayForSetPieces"),
];

const PATIENCE_OPTIONS: [(u32, &str); 3] = [
    (844_190_326, "HitEarlyCrosses"),
    (1_364_668_513, "PatienceNone"),
    (1_196_903_216, "WorkBallIntoBox"),
];

const DRIBBLING_OPTIONS: [(u32, &str); 3] = [
    (946_684_999, "DribbleLess"),
    (1_480_870_768, "DribblingNone"),
    (1_313_559_094, "RunAtDefence"),
];

const CROSSING_STYLE_OPTIONS: [(u32, &str); 4] = [
    (1_817_334_343, "CrossingNone"),
    (1_649_964_405, "FloatCrosses"),
    (1_850_439_286, "WhippedCrosses"),
    (542_589_235, "LowCrosses"),
];

const SHOTS_FROM_DISTANCE_OPTIONS: [(u32, &str); 3] = [
    (2_021_157_752, "ShotsFromDistanceStayPatient"),
    (1_951_290_700, "ShotsFromDistanceNone"),
    (1_799_907_952, "ShotsFromDistanceShootOnSight"),
];

const GOAL_KICKS_OPTIONS: [(u32, &str); 3] = [
    (1_730_167_140, "GoalKicksShort"),
    (1_248_478_788, "GoalKicksNone"),
    (1_749_839_698, "GoalKicksLong"),
];

const GOALKEEPER_UP_OPTIONS: [(u32, &str); 2] = [
    (1_466_265_977, "GoalkeeperUpForAttackingSetPiecesNone"),
    (1_968_654_134, "GoalkeeperUpForAttackingSetPieces"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormalInstruction {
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
impl NormalInstruction {
    pub const ALL: [Self; 14] = [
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

    pub const fn instruction_id(self) -> i8 {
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
    pub const fn key(self) -> &'static str {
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
    /// Fixed registry order only. This does not claim actual loaded UI order
    /// or supply a native ordinal to a caller or dispatch operation.
    pub const fn options(self) -> &'static [(u32, &'static str)] {
        match self {
            Self::Tempo => &TEMPO_OPTIONS,
            Self::PassingDirectness => &PASSING_OPTIONS,
            Self::TeamWidth => &WIDTH_OPTIONS,
            Self::CreativeFreedom => &CREATIVE_FREEDOM_OPTIONS,
            Self::TimeWasting => &TIME_WASTING_OPTIONS,
            Self::PassReception => &PASS_RECEPTION_OPTIONS,
            Self::BuildUpStrategy => &BUILD_UP_STRATEGY_OPTIONS,
            Self::PlayForSetPieces => &PLAY_FOR_SET_PIECES_OPTIONS,
            Self::Patience => &PATIENCE_OPTIONS,
            Self::Dribbling => &DRIBBLING_OPTIONS,
            Self::CrossingStyle => &CROSSING_STYLE_OPTIONS,
            Self::ShotsFromDistance => &SHOTS_FROM_DISTANCE_OPTIONS,
            Self::GoalKicks => &GOAL_KICKS_OPTIONS,
            Self::GoalkeeperUpForAttackingSetPieces => &GOALKEEPER_UP_OPTIONS,
        }
    }
    pub fn from_instruction_id(value: i8) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.instruction_id() == value)
            .ok_or_else(|| {
                Error::Invalid(
                    "Bu normal taktik yolu yalnız desteklenen on dört takım talimatını değiştirir."
                        .into(),
                )
            })
    }
    pub fn from_option_id(value: u32) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.options().iter().any(|(id, _)| *id == value))
            .ok_or_else(|| {
                Error::Invalid(
                    "Bu seçenek normal taktik yolunun desteklenen 47 seçeneğinden biri değil."
                        .into(),
                )
            })
    }
    pub fn from_choice(choice: &TacticChoice) -> Result<Self> {
        choice.validate()?;
        let kind = Self::from_option_id(choice.option_id)?;
        if choice.instruction.phase != TacticPhase::InPossession
            || choice.instruction.instruction_id != kind.instruction_id()
            || !kind
                .options()
                .iter()
                .any(|(id, key)| *id == choice.option_id && *key == choice.option_key)
        {
            return Err(Error::Invalid(
                "Normal taktik seçeneğinin gerçek kimliği, talimatı veya evresi eşleşmiyor.".into(),
            ));
        }
        Ok(kind)
    }
    pub fn from_single_change(changes: &[TacticChoice]) -> Result<Self> {
        let choice=changes.first().filter(|_|changes.len()==1).ok_or_else(||Error::Invalid(
            "Bu normal taktik yolu bir seferde tek bir desteklenen takım talimatını değiştirir.".into()))?;
        Self::from_choice(choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tactics::TacticInstructionKey;
    use std::collections::BTreeSet;

    #[test]
    fn finite_intent_registry_matches_all_forty_seven_pinned_source_identities() {
        let source: serde_json::Value = serde_json::from_str(include_str!(
            "../../fm27-native/src/native_tactic_options.json"
        ))
        .unwrap();
        let mut identities = BTreeSet::new();
        for kind in NormalInstruction::ALL {
            let group = source["selectors"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["instructionId"] == kind.instruction_id())
                .unwrap();
            assert_eq!(group["key"], kind.key());
            assert_eq!(
                group["options"].as_array().unwrap().len(),
                kind.options().len()
            );
            for (position, (id, key)) in kind.options().iter().enumerate() {
                assert!(identities.insert(*id));
                assert_eq!(NormalInstruction::from_option_id(*id).unwrap(), kind);
                assert_eq!(group["options"][position]["optionId"], *id);
                assert_eq!(group["options"][position]["key"], *key);
            }
        }
        assert_eq!(identities.len(), 47);
        for unknown in [0, 1, 4, 21, u32::MAX] {
            assert!(NormalInstruction::from_option_id(unknown).is_err());
        }
        for selector in [0, 2, 3, 8, 13, 14, 16, 28, 30, 31] {
            assert!(NormalInstruction::from_instruction_id(selector).is_err());
        }
    }
    #[test]
    fn normal_intent_keeps_exact_group_phase_key_and_single_change() {
        let choice = TacticChoice {
            instruction: TacticInstructionKey {
                phase: TacticPhase::InPossession,
                instruction_id: 4,
                phase_id: 9,
            },
            option_id: 1_244_744_824,
            option_key: "SetupWiderInPossession".into(),
        };
        assert_eq!(
            NormalInstruction::from_single_change(std::slice::from_ref(&choice)).unwrap(),
            NormalInstruction::TeamWidth
        );
        for changed in 0..4 {
            let mut bad = choice.clone();
            match changed {
                0 => bad.instruction.instruction_id = 21,
                1 => bad.instruction.phase = TacticPhase::OutOfPossession,
                2 => bad.option_key = "HigherTempo".into(),
                _ => bad.option_id = 1_345_339_954,
            }
            assert!(NormalInstruction::from_choice(&bad).is_err());
        }
        assert!(NormalInstruction::from_single_change(&[]).is_err());
        assert!(NormalInstruction::from_single_change(&[choice.clone(), choice]).is_err());
    }

    #[test]
    fn three_option_intents_keep_exact_identity_without_default_or_phase_authority() {
        for (kind, phase_id) in [
            (NormalInstruction::CreativeFreedom, 5),
            (NormalInstruction::TimeWasting, 11),
            (NormalInstruction::PassReception, 2),
            (NormalInstruction::BuildUpStrategy, 10),
            (NormalInstruction::Patience, 3),
            (NormalInstruction::Dribbling, 8),
            (NormalInstruction::ShotsFromDistance, 0),
            (NormalInstruction::GoalKicks, 12),
        ] {
            assert_eq!(kind.options().len(), 3);
            for (id, key) in kind.options() {
                let choice = TacticChoice {
                    instruction: TacticInstructionKey {
                        phase: TacticPhase::InPossession,
                        instruction_id: kind.instruction_id(),
                        phase_id,
                    },
                    option_id: *id,
                    option_key: (*key).into(),
                };
                assert_eq!(NormalInstruction::from_choice(&choice).unwrap(), kind);
                let mut other = choice.clone();
                other.instruction.instruction_id = if kind == NormalInstruction::CreativeFreedom {
                    7
                } else {
                    5
                };
                assert!(NormalInstruction::from_choice(&other).is_err());
                // A data-only choice validates shape, not real phase membership.
                let mut no_authority = choice;
                no_authority.instruction.phase_id = 0;
                assert!(NormalInstruction::from_choice(&no_authority).is_ok());
            }
        }
    }
    #[test]
    fn two_and_four_option_intents_keep_one_exact_group_without_native_parameters() {
        for (kind, arity) in [
            (NormalInstruction::PlayForSetPieces, 2),
            (NormalInstruction::CrossingStyle, 4),
            (NormalInstruction::GoalkeeperUpForAttackingSetPieces, 2),
        ] {
            assert_eq!(kind.options().len(), arity);
            for (id, key) in kind.options() {
                let choice = TacticChoice {
                    instruction: TacticInstructionKey {
                        phase: TacticPhase::InPossession,
                        instruction_id: kind.instruction_id(),
                        phase_id: 6,
                    },
                    option_id: *id,
                    option_key: (*key).into(),
                };
                assert_eq!(
                    NormalInstruction::from_single_change(std::slice::from_ref(&choice)).unwrap(),
                    kind
                );
                let mut wrong = choice.clone();
                wrong.option_key = "InventedAlias".into();
                assert!(NormalInstruction::from_choice(&wrong).is_err());
                wrong = choice.clone();
                wrong.instruction.instruction_id = 21;
                assert!(NormalInstruction::from_choice(&wrong).is_err());
                assert!(NormalInstruction::from_single_change(&[choice.clone(), choice]).is_err());
            }
        }
    }
}
