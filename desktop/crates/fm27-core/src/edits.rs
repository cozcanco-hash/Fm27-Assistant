//! Durable edit intent/readback journal. This module never calls a native
//! adapter, enables a field, writes game memory, or publishes a live snapshot.
//! Only trusted Rust adapter-verification callbacks can create the opaque
//! plans/readbacks accepted here; none are deserializable wire authorities.
use crate::calendar_date::CalendarDate;
use crate::{Error, Result, Source, Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Deserializer, Serialize};

const MAX_BODY: usize = 8192;
const MAX_ROWS: i64 = 10_000;
fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
fn hex(value: &str, size: usize) -> bool {
    value.len() == size
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}
fn label(value: &str, max: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= max
        && !value.chars().any(char::is_control)
        && !value.contains('/')
        && !value.contains('\\')
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct OperationId(String);
impl OperationId {
    pub fn parse(value: &str) -> Result<Self> {
        if !hex(value, 32) {
            return Err(invalid("Düzenleme kimliği geçersiz."));
        }
        Ok(Self(value.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub(crate) fn new() -> Result<Self> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|_| invalid("Düzenleme kimliği üretilemedi."))?;
        Ok(Self(bytes.iter().map(|v| format!("{v:02x}")).collect()))
    }
}
impl<'de> Deserialize<'de> for OperationId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditField {
    #[default]
    KeepHistoryAfterRetirement,
    ConditionPercent,
    CurrentAbility,
    PotentialAbility,
    ClubBalance,
    ClubTransferBudget,
    ClubWeeklyWageBudget,
    Acceleration,
    Pace,
    Stamina,
    Strength,
    Agility,
    Balance,
    JumpingReach,
    NaturalFitness,
    LeftFoot,
    RightFoot,
    Passing,
    FirstTouch,
    Technique,
    Dribbling,
    Finishing,
    Crossing,
    Tackling,
    Marking,
    Heading,
    Corners,
    FreeKickTaking,
    LongShots,
    LongThrows,
    PenaltyTaking,
    Positioning,
    Anticipation,
    Decisions,
    Vision,
    OffTheBall,
    Teamwork,
    WorkRate,
    Composure,
    Concentration,
    Aggression,
    Bravery,
    Determination,
    Flair,
    Leadership,
    Reflexes,
    Handling,
    AerialReach,
    OneOnOnes,
    Kicking,
    CommandOfArea,
    Communication,
    Eccentricity,
    RushingOut,
    TendencyToPunch,
    Throwing,
    Consistency,
    Dirtiness,
    ImportantMatches,
    InjuryProneness,
    Versatility,
    Adaptability,
    Ambition,
    Loyalty,
    Pressure,
    Professionalism,
    Sportsmanship,
    Temperament,
    Controversy,
    PositionGoalkeeper,
    PositionDefenderLeft,
    PositionDefenderCentre,
    PositionDefenderRight,
    PositionDefensiveMidfielder,
    PositionWingBackLeft,
    PositionWingBackRight,
    PositionMidfielderLeft,
    PositionMidfielderCentre,
    PositionMidfielderRight,
    PositionAttackingMidfielderLeft,
    PositionAttackingMidfielderCentre,
    PositionAttackingMidfielderRight,
    PositionStriker,
    CurrentReputation,
    HomeReputation,
    WorldReputation,
    Fatigue,
    HeightCm,
    ClubTrainingFacilities,
    ClubYouthFacilities,
    ClubYouthCoaching,
    ClubYouthRecruitment,
    ClubYouthImportance,
    ClubCorporateFacilities,
    ClubReputation,
    PlayerWeeklyWage,
    ContractEndDate,
    MatchSharpnessPercent,
    Morale,
    TraitRunsWithBallDownLeft,
    TraitRunsWithBallDownRight,
    TraitRunsWithBallThroughTheCentre,
    TraitGetsIntoOppositionArea,
    TraitMovesIntoChannels,
    TraitGetsForwardWheneverPossible,
    TraitPlaysShortSimplePasses,
    TraitTriesKillerBallsOften,
    TraitShootsFromDistance,
    TraitShootsWithPower,
    TraitPlacesShots,
    TraitCurlsBall,
    TraitLikesToRoundKeeper,
    TraitLikesToTryToBreakOffsideTrap,
    TraitArguesWithOfficials,
    TraitLikesToLobKeeper,
    TraitPlaysNoThroughBalls,
    TraitDwellsOnBall,
    TraitArrivesLateInOppositionArea,
    TraitTriesToPlayWayOutOfTrouble,
    TraitStaysBackAtAllTimes,
    TraitDivesIntoTackles,
    TraitDoesNotDiveIntoTackles,
    TraitHitsFreeKicksWithPower,
    TraitRunsWithBallOften,
    TraitRunsWithBallRarely,
    TraitAvoidsUsingWeakerFoot,
    TraitTriesLongRangeFreeKicks,
    TraitCutsInsideFromBothWings,
    TraitPlaysOneTwos,
    TraitDictatesTempo,
    TraitAttemptsOverheadKicks,
    TraitKnocksBallPastOpponent,
    TraitTriesLongRangePasses,
    TraitLikesToSwitchBallToWideAreas,
    TraitComesDeepToGetBall,
    TraitHugsLine,
    TraitLooksForPassRatherThanAttemptingToScore,
    TraitMarksOpponentTightly,
    TraitPlaysWithBackToGoal,
    TraitPossessesLongFlatThrow,
    TraitStopsPlay,
    TraitTriesFirstTimeShots,
    TraitUsesLongThrowToStartCounterAttacks,
    TraitRefrainsFromTakingLongShots,
    TraitPenaltyBoxPlayer,
    TraitCutsInsideFromLeftWing,
    TraitCutsInsideFromRightWing,
    TraitCrossesEarly,
    TraitBringBallOutOfDefence,
    TraitLikesBallPlayedIntoFeet,
    TraitUsesOutsideOfFoot,
    TraitWindsUpOpponents,
    TraitMovesBallToRightFootBeforeDribbleAttempt,
    TraitMovesBallToLeftFootBeforeDribbleAttempt,
    TraitTriesTricks,
    TraitGetsCrowdGoing,
    TraitLikesToBeatOpponentRepeatedly,
    TraitPlaysBallWithFeet,
    TraitDemandsToTakeFreeKicks,
    TraitDemandsToTakePenalties,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "unit",
    content = "value",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub enum EditValue {
    Boolean(bool),
    ConditionPercent(u8),
    Ability(u16),
    MoneyGbp(i32),
    WeeklyWageGbp(i32),
    Attribute(u8),
    PositionProficiency(u8),
    Reputation(u16),
    Fatigue(i16),
    Centimetres(u16),
    FacilityLevel(i16),
    CalendarDate(CalendarDate),
    SharpnessPercent(u8),
    MoraleLevel(u8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "unit",
    content = "value",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub enum NativeValue {
    Boolean(bool),
    ConditionRaw(i16),
    AbilityRaw(i16),
    MoneyGbpRaw(i32),
    WeeklyWageGbpRaw(i32),
    AttributeRaw(i16),
    PositionProficiencyRaw(i16),
    ReputationRaw(i16),
    FatigueRaw(i16),
    CentimetresRaw(i16),
    FacilityLevelRaw(i16),
    CalendarDateRaw(u32),
    SharpnessRaw(i16),
    MoraleRaw(i16),
}
impl EditField {
    pub fn name(self) -> &'static str {
        match self {
            Self::KeepHistoryAfterRetirement => "keepHistoryAfterRetirement",
            Self::ConditionPercent => "conditionPercent",
            Self::CurrentAbility => "currentAbility",
            Self::PotentialAbility => "potentialAbility",
            Self::ClubBalance => "clubBalance",
            Self::ClubTransferBudget => "clubTransferBudget",
            Self::ClubWeeklyWageBudget => "clubWeeklyWageBudget",
            Self::Acceleration => "acceleration",
            Self::Pace => "pace",
            Self::Stamina => "stamina",
            Self::Strength => "strength",
            Self::Agility => "agility",
            Self::Balance => "balance",
            Self::JumpingReach => "jumpingReach",
            Self::NaturalFitness => "naturalFitness",
            Self::LeftFoot => "leftFoot",
            Self::RightFoot => "rightFoot",
            Self::Passing => "passing",
            Self::FirstTouch => "firstTouch",
            Self::Technique => "technique",
            Self::Dribbling => "dribbling",
            Self::Finishing => "finishing",
            Self::Crossing => "crossing",
            Self::Tackling => "tackling",
            Self::Marking => "marking",
            Self::Heading => "heading",
            Self::Corners => "corners",
            Self::FreeKickTaking => "freeKickTaking",
            Self::LongShots => "longShots",
            Self::LongThrows => "longThrows",
            Self::PenaltyTaking => "penaltyTaking",
            Self::Positioning => "positioning",
            Self::Anticipation => "anticipation",
            Self::Decisions => "decisions",
            Self::Vision => "vision",
            Self::OffTheBall => "offTheBall",
            Self::Teamwork => "teamwork",
            Self::WorkRate => "workRate",
            Self::Composure => "composure",
            Self::Concentration => "concentration",
            Self::Aggression => "aggression",
            Self::Bravery => "bravery",
            Self::Determination => "determination",
            Self::Flair => "flair",
            Self::Leadership => "leadership",
            Self::Reflexes => "reflexes",
            Self::Handling => "handling",
            Self::AerialReach => "aerialReach",
            Self::OneOnOnes => "oneOnOnes",
            Self::Kicking => "kicking",
            Self::CommandOfArea => "commandOfArea",
            Self::Communication => "communication",
            Self::Eccentricity => "eccentricity",
            Self::RushingOut => "rushingOut",
            Self::TendencyToPunch => "tendencyToPunch",
            Self::Throwing => "throwing",
            Self::Consistency => "consistency",
            Self::Dirtiness => "dirtiness",
            Self::ImportantMatches => "importantMatches",
            Self::InjuryProneness => "injuryProneness",
            Self::Versatility => "versatility",
            Self::Adaptability => "adaptability",
            Self::Ambition => "ambition",
            Self::Loyalty => "loyalty",
            Self::Pressure => "pressure",
            Self::Professionalism => "professionalism",
            Self::Sportsmanship => "sportsmanship",
            Self::Temperament => "temperament",
            Self::Controversy => "controversy",
            Self::PositionGoalkeeper => "positionGoalkeeper",
            Self::PositionDefenderLeft => "positionDefenderLeft",
            Self::PositionDefenderCentre => "positionDefenderCentre",
            Self::PositionDefenderRight => "positionDefenderRight",
            Self::PositionDefensiveMidfielder => "positionDefensiveMidfielder",
            Self::PositionWingBackLeft => "positionWingBackLeft",
            Self::PositionWingBackRight => "positionWingBackRight",
            Self::PositionMidfielderLeft => "positionMidfielderLeft",
            Self::PositionMidfielderCentre => "positionMidfielderCentre",
            Self::PositionMidfielderRight => "positionMidfielderRight",
            Self::PositionAttackingMidfielderLeft => "positionAttackingMidfielderLeft",
            Self::PositionAttackingMidfielderCentre => "positionAttackingMidfielderCentre",
            Self::PositionAttackingMidfielderRight => "positionAttackingMidfielderRight",
            Self::PositionStriker => "positionStriker",
            Self::CurrentReputation => "currentReputation",
            Self::HomeReputation => "homeReputation",
            Self::WorldReputation => "worldReputation",
            Self::Fatigue => "fatigue",
            Self::HeightCm => "heightCm",
            Self::ClubTrainingFacilities => "clubTrainingFacilities",
            Self::ClubYouthFacilities => "clubYouthFacilities",
            Self::ClubYouthCoaching => "clubYouthCoaching",
            Self::ClubYouthRecruitment => "clubYouthRecruitment",
            Self::ClubYouthImportance => "clubYouthImportance",
            Self::ClubCorporateFacilities => "clubCorporateFacilities",
            Self::ClubReputation => "clubReputation",
            Self::PlayerWeeklyWage => "playerWeeklyWage",
            Self::ContractEndDate => "contractEndDate",
            Self::MatchSharpnessPercent => "matchSharpnessPercent",
            Self::Morale => "morale",
            Self::TraitRunsWithBallDownLeft => "traitRunsWithBallDownLeft",
            Self::TraitRunsWithBallDownRight => "traitRunsWithBallDownRight",
            Self::TraitRunsWithBallThroughTheCentre => "traitRunsWithBallThroughTheCentre",
            Self::TraitGetsIntoOppositionArea => "traitGetsIntoOppositionArea",
            Self::TraitMovesIntoChannels => "traitMovesIntoChannels",
            Self::TraitGetsForwardWheneverPossible => "traitGetsForwardWheneverPossible",
            Self::TraitPlaysShortSimplePasses => "traitPlaysShortSimplePasses",
            Self::TraitTriesKillerBallsOften => "traitTriesKillerBallsOften",
            Self::TraitShootsFromDistance => "traitShootsFromDistance",
            Self::TraitShootsWithPower => "traitShootsWithPower",
            Self::TraitPlacesShots => "traitPlacesShots",
            Self::TraitCurlsBall => "traitCurlsBall",
            Self::TraitLikesToRoundKeeper => "traitLikesToRoundKeeper",
            Self::TraitLikesToTryToBreakOffsideTrap => "traitLikesToTryToBreakOffsideTrap",
            Self::TraitArguesWithOfficials => "traitArguesWithOfficials",
            Self::TraitLikesToLobKeeper => "traitLikesToLobKeeper",
            Self::TraitPlaysNoThroughBalls => "traitPlaysNoThroughBalls",
            Self::TraitDwellsOnBall => "traitDwellsOnBall",
            Self::TraitArrivesLateInOppositionArea => "traitArrivesLateInOppositionArea",
            Self::TraitTriesToPlayWayOutOfTrouble => "traitTriesToPlayWayOutOfTrouble",
            Self::TraitStaysBackAtAllTimes => "traitStaysBackAtAllTimes",
            Self::TraitDivesIntoTackles => "traitDivesIntoTackles",
            Self::TraitDoesNotDiveIntoTackles => "traitDoesNotDiveIntoTackles",
            Self::TraitHitsFreeKicksWithPower => "traitHitsFreeKicksWithPower",
            Self::TraitRunsWithBallOften => "traitRunsWithBallOften",
            Self::TraitRunsWithBallRarely => "traitRunsWithBallRarely",
            Self::TraitAvoidsUsingWeakerFoot => "traitAvoidsUsingWeakerFoot",
            Self::TraitTriesLongRangeFreeKicks => "traitTriesLongRangeFreeKicks",
            Self::TraitCutsInsideFromBothWings => "traitCutsInsideFromBothWings",
            Self::TraitPlaysOneTwos => "traitPlaysOneTwos",
            Self::TraitDictatesTempo => "traitDictatesTempo",
            Self::TraitAttemptsOverheadKicks => "traitAttemptsOverheadKicks",
            Self::TraitKnocksBallPastOpponent => "traitKnocksBallPastOpponent",
            Self::TraitTriesLongRangePasses => "traitTriesLongRangePasses",
            Self::TraitLikesToSwitchBallToWideAreas => "traitLikesToSwitchBallToWideAreas",
            Self::TraitComesDeepToGetBall => "traitComesDeepToGetBall",
            Self::TraitHugsLine => "traitHugsLine",
            Self::TraitLooksForPassRatherThanAttemptingToScore => {
                "traitLooksForPassRatherThanAttemptingToScore"
            }
            Self::TraitMarksOpponentTightly => "traitMarksOpponentTightly",
            Self::TraitPlaysWithBackToGoal => "traitPlaysWithBackToGoal",
            Self::TraitPossessesLongFlatThrow => "traitPossessesLongFlatThrow",
            Self::TraitStopsPlay => "traitStopsPlay",
            Self::TraitTriesFirstTimeShots => "traitTriesFirstTimeShots",
            Self::TraitUsesLongThrowToStartCounterAttacks => {
                "traitUsesLongThrowToStartCounterAttacks"
            }
            Self::TraitRefrainsFromTakingLongShots => "traitRefrainsFromTakingLongShots",
            Self::TraitPenaltyBoxPlayer => "traitPenaltyBoxPlayer",
            Self::TraitCutsInsideFromLeftWing => "traitCutsInsideFromLeftWing",
            Self::TraitCutsInsideFromRightWing => "traitCutsInsideFromRightWing",
            Self::TraitCrossesEarly => "traitCrossesEarly",
            Self::TraitBringBallOutOfDefence => "traitBringBallOutOfDefence",
            Self::TraitLikesBallPlayedIntoFeet => "traitLikesBallPlayedIntoFeet",
            Self::TraitUsesOutsideOfFoot => "traitUsesOutsideOfFoot",
            Self::TraitWindsUpOpponents => "traitWindsUpOpponents",
            Self::TraitMovesBallToRightFootBeforeDribbleAttempt => {
                "traitMovesBallToRightFootBeforeDribbleAttempt"
            }
            Self::TraitMovesBallToLeftFootBeforeDribbleAttempt => {
                "traitMovesBallToLeftFootBeforeDribbleAttempt"
            }
            Self::TraitTriesTricks => "traitTriesTricks",
            Self::TraitGetsCrowdGoing => "traitGetsCrowdGoing",
            Self::TraitLikesToBeatOpponentRepeatedly => "traitLikesToBeatOpponentRepeatedly",
            Self::TraitPlaysBallWithFeet => "traitPlaysBallWithFeet",
            Self::TraitDemandsToTakeFreeKicks => "traitDemandsToTakeFreeKicks",
            Self::TraitDemandsToTakePenalties => "traitDemandsToTakePenalties",
        }
    }
    /// Finite source-proven Boolean trait domain; this is not observation or permission.
    pub fn is_preferred_move(self) -> bool {
        crate::preferred_moves::for_field(self).is_some()
    }
    /// Only the fixed, evidence-mapped 1–20 player attribute fields.
    pub fn is_attribute(self) -> bool {
        matches!(
            self,
            Self::Acceleration
                | Self::Pace
                | Self::Stamina
                | Self::Strength
                | Self::Agility
                | Self::Balance
                | Self::JumpingReach
                | Self::NaturalFitness
                | Self::LeftFoot
                | Self::RightFoot
                | Self::Passing
                | Self::FirstTouch
                | Self::Technique
                | Self::Dribbling
                | Self::Finishing
                | Self::Crossing
                | Self::Tackling
                | Self::Marking
                | Self::Heading
                | Self::Corners
                | Self::FreeKickTaking
                | Self::LongShots
                | Self::LongThrows
                | Self::PenaltyTaking
                | Self::Positioning
                | Self::Anticipation
                | Self::Decisions
                | Self::Vision
                | Self::OffTheBall
                | Self::Teamwork
                | Self::WorkRate
                | Self::Composure
                | Self::Concentration
                | Self::Aggression
                | Self::Bravery
                | Self::Determination
                | Self::Flair
                | Self::Leadership
                | Self::Reflexes
                | Self::Handling
                | Self::AerialReach
                | Self::OneOnOnes
                | Self::Kicking
                | Self::CommandOfArea
                | Self::Communication
                | Self::Eccentricity
                | Self::RushingOut
                | Self::TendencyToPunch
                | Self::Throwing
                | Self::Consistency
                | Self::Dirtiness
                | Self::ImportantMatches
                | Self::InjuryProneness
                | Self::Versatility
                | Self::Adaptability
                | Self::Ambition
                | Self::Loyalty
                | Self::Pressure
                | Self::Professionalism
                | Self::Sportsmanship
                | Self::Temperament
                | Self::Controversy
        )
    }
    pub fn is_position(self) -> bool {
        matches!(
            self,
            Self::PositionGoalkeeper
                | Self::PositionDefenderLeft
                | Self::PositionDefenderCentre
                | Self::PositionDefenderRight
                | Self::PositionDefensiveMidfielder
                | Self::PositionWingBackLeft
                | Self::PositionWingBackRight
                | Self::PositionMidfielderLeft
                | Self::PositionMidfielderCentre
                | Self::PositionMidfielderRight
                | Self::PositionAttackingMidfielderLeft
                | Self::PositionAttackingMidfielderCentre
                | Self::PositionAttackingMidfielderRight
                | Self::PositionStriker
        )
    }
    pub fn is_facility(self) -> bool {
        matches!(
            self,
            Self::ClubTrainingFacilities
                | Self::ClubYouthFacilities
                | Self::ClubYouthCoaching
                | Self::ClubYouthRecruitment
                | Self::ClubYouthImportance
                | Self::ClubCorporateFacilities
        )
    }
    pub fn is_reputation(self) -> bool {
        matches!(
            self,
            Self::CurrentReputation
                | Self::HomeReputation
                | Self::WorldReputation
                | Self::ClubReputation
        )
    }
    pub fn is_club(self) -> bool {
        matches!(
            self,
            Self::ClubBalance
                | Self::ClubTransferBudget
                | Self::ClubWeeklyWageBudget
                | Self::ClubTrainingFacilities
                | Self::ClubYouthFacilities
                | Self::ClubYouthCoaching
                | Self::ClubYouthRecruitment
                | Self::ClubYouthImportance
                | Self::ClubCorporateFacilities
                | Self::ClubReputation
        )
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::PositionGoalkeeper
            | Self::PositionDefenderLeft
            | Self::PositionDefenderCentre
            | Self::PositionDefenderRight
            | Self::PositionDefensiveMidfielder
            | Self::PositionWingBackLeft
            | Self::PositionWingBackRight
            | Self::PositionMidfielderLeft
            | Self::PositionMidfielderCentre
            | Self::PositionMidfielderRight
            | Self::PositionAttackingMidfielderLeft
            | Self::PositionAttackingMidfielderCentre
            | Self::PositionAttackingMidfielderRight
            | Self::PositionStriker => "positionProficiency",
            Self::CurrentReputation
            | Self::HomeReputation
            | Self::WorldReputation
            | Self::ClubReputation => "reputation",
            Self::ClubTrainingFacilities
            | Self::ClubYouthFacilities
            | Self::ClubYouthCoaching
            | Self::ClubYouthRecruitment
            | Self::ClubYouthImportance
            | Self::ClubCorporateFacilities => "facilityLevel",
            Self::Fatigue => "fatigue",
            Self::HeightCm => "centimetres",
            Self::KeepHistoryAfterRetirement
            | Self::TraitRunsWithBallDownLeft
            | Self::TraitRunsWithBallDownRight
            | Self::TraitRunsWithBallThroughTheCentre
            | Self::TraitGetsIntoOppositionArea
            | Self::TraitMovesIntoChannels
            | Self::TraitGetsForwardWheneverPossible
            | Self::TraitPlaysShortSimplePasses
            | Self::TraitTriesKillerBallsOften
            | Self::TraitShootsFromDistance
            | Self::TraitShootsWithPower
            | Self::TraitPlacesShots
            | Self::TraitCurlsBall
            | Self::TraitLikesToRoundKeeper
            | Self::TraitLikesToTryToBreakOffsideTrap
            | Self::TraitArguesWithOfficials
            | Self::TraitLikesToLobKeeper
            | Self::TraitPlaysNoThroughBalls
            | Self::TraitDwellsOnBall
            | Self::TraitArrivesLateInOppositionArea
            | Self::TraitTriesToPlayWayOutOfTrouble
            | Self::TraitStaysBackAtAllTimes
            | Self::TraitDivesIntoTackles
            | Self::TraitDoesNotDiveIntoTackles
            | Self::TraitHitsFreeKicksWithPower
            | Self::TraitRunsWithBallOften
            | Self::TraitRunsWithBallRarely
            | Self::TraitAvoidsUsingWeakerFoot
            | Self::TraitTriesLongRangeFreeKicks
            | Self::TraitCutsInsideFromBothWings
            | Self::TraitPlaysOneTwos
            | Self::TraitDictatesTempo
            | Self::TraitAttemptsOverheadKicks
            | Self::TraitKnocksBallPastOpponent
            | Self::TraitTriesLongRangePasses
            | Self::TraitLikesToSwitchBallToWideAreas
            | Self::TraitComesDeepToGetBall
            | Self::TraitHugsLine
            | Self::TraitLooksForPassRatherThanAttemptingToScore
            | Self::TraitMarksOpponentTightly
            | Self::TraitPlaysWithBackToGoal
            | Self::TraitPossessesLongFlatThrow
            | Self::TraitStopsPlay
            | Self::TraitTriesFirstTimeShots
            | Self::TraitUsesLongThrowToStartCounterAttacks
            | Self::TraitRefrainsFromTakingLongShots
            | Self::TraitPenaltyBoxPlayer
            | Self::TraitCutsInsideFromLeftWing
            | Self::TraitCutsInsideFromRightWing
            | Self::TraitCrossesEarly
            | Self::TraitBringBallOutOfDefence
            | Self::TraitLikesBallPlayedIntoFeet
            | Self::TraitUsesOutsideOfFoot
            | Self::TraitWindsUpOpponents
            | Self::TraitMovesBallToRightFootBeforeDribbleAttempt
            | Self::TraitMovesBallToLeftFootBeforeDribbleAttempt
            | Self::TraitTriesTricks
            | Self::TraitGetsCrowdGoing
            | Self::TraitLikesToBeatOpponentRepeatedly
            | Self::TraitPlaysBallWithFeet
            | Self::TraitDemandsToTakeFreeKicks
            | Self::TraitDemandsToTakePenalties => "boolean",
            Self::ConditionPercent => "conditionPercent",
            Self::MatchSharpnessPercent => "sharpnessPercent",
            Self::Morale => "moraleLevel",
            Self::CurrentAbility | Self::PotentialAbility => "ability",
            Self::ClubBalance | Self::ClubTransferBudget => "moneyGbp",
            Self::ClubWeeklyWageBudget | Self::PlayerWeeklyWage => "weeklyWageGbp",
            Self::ContractEndDate => "calendarDate",
            Self::Acceleration
            | Self::Pace
            | Self::Stamina
            | Self::Strength
            | Self::Agility
            | Self::Balance
            | Self::JumpingReach
            | Self::NaturalFitness
            | Self::LeftFoot
            | Self::RightFoot
            | Self::Passing
            | Self::FirstTouch
            | Self::Technique
            | Self::Dribbling
            | Self::Finishing
            | Self::Crossing
            | Self::Tackling
            | Self::Marking
            | Self::Heading
            | Self::Corners
            | Self::FreeKickTaking
            | Self::LongShots
            | Self::LongThrows
            | Self::PenaltyTaking
            | Self::Positioning
            | Self::Anticipation
            | Self::Decisions
            | Self::Vision
            | Self::OffTheBall
            | Self::Teamwork
            | Self::WorkRate
            | Self::Composure
            | Self::Concentration
            | Self::Aggression
            | Self::Bravery
            | Self::Determination
            | Self::Flair
            | Self::Leadership
            | Self::Reflexes
            | Self::Handling
            | Self::AerialReach
            | Self::OneOnOnes
            | Self::Kicking
            | Self::CommandOfArea
            | Self::Communication
            | Self::Eccentricity
            | Self::RushingOut
            | Self::TendencyToPunch
            | Self::Throwing
            | Self::Consistency
            | Self::Dirtiness
            | Self::ImportantMatches
            | Self::InjuryProneness
            | Self::Versatility
            | Self::Adaptability
            | Self::Ambition
            | Self::Loyalty
            | Self::Pressure
            | Self::Professionalism
            | Self::Sportsmanship
            | Self::Temperament
            | Self::Controversy => "attribute",
        }
    }
    pub fn parse_display(self, value: &serde_json::Value) -> Result<EditValue> {
        let bad = || invalid("Alan değeri veya birimi desteklenmiyor.");
        let value = match self {
            Self::PositionGoalkeeper
            | Self::PositionDefenderLeft
            | Self::PositionDefenderCentre
            | Self::PositionDefenderRight
            | Self::PositionDefensiveMidfielder
            | Self::PositionWingBackLeft
            | Self::PositionWingBackRight
            | Self::PositionMidfielderLeft
            | Self::PositionMidfielderCentre
            | Self::PositionMidfielderRight
            | Self::PositionAttackingMidfielderLeft
            | Self::PositionAttackingMidfielderCentre
            | Self::PositionAttackingMidfielderRight
            | Self::PositionStriker => EditValue::PositionProficiency(
                value
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::CurrentReputation
            | Self::HomeReputation
            | Self::WorldReputation
            | Self::ClubReputation => EditValue::Reputation(
                value
                    .as_u64()
                    .and_then(|v| u16::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::ClubTrainingFacilities
            | Self::ClubYouthFacilities
            | Self::ClubYouthCoaching
            | Self::ClubYouthRecruitment
            | Self::ClubYouthImportance
            | Self::ClubCorporateFacilities => EditValue::FacilityLevel(
                value
                    .as_i64()
                    .and_then(|v| i16::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::Fatigue => EditValue::Fatigue(
                value
                    .as_i64()
                    .and_then(|v| i16::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::HeightCm => EditValue::Centimetres(
                value
                    .as_u64()
                    .and_then(|v| u16::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::KeepHistoryAfterRetirement
            | Self::TraitRunsWithBallDownLeft
            | Self::TraitRunsWithBallDownRight
            | Self::TraitRunsWithBallThroughTheCentre
            | Self::TraitGetsIntoOppositionArea
            | Self::TraitMovesIntoChannels
            | Self::TraitGetsForwardWheneverPossible
            | Self::TraitPlaysShortSimplePasses
            | Self::TraitTriesKillerBallsOften
            | Self::TraitShootsFromDistance
            | Self::TraitShootsWithPower
            | Self::TraitPlacesShots
            | Self::TraitCurlsBall
            | Self::TraitLikesToRoundKeeper
            | Self::TraitLikesToTryToBreakOffsideTrap
            | Self::TraitArguesWithOfficials
            | Self::TraitLikesToLobKeeper
            | Self::TraitPlaysNoThroughBalls
            | Self::TraitDwellsOnBall
            | Self::TraitArrivesLateInOppositionArea
            | Self::TraitTriesToPlayWayOutOfTrouble
            | Self::TraitStaysBackAtAllTimes
            | Self::TraitDivesIntoTackles
            | Self::TraitDoesNotDiveIntoTackles
            | Self::TraitHitsFreeKicksWithPower
            | Self::TraitRunsWithBallOften
            | Self::TraitRunsWithBallRarely
            | Self::TraitAvoidsUsingWeakerFoot
            | Self::TraitTriesLongRangeFreeKicks
            | Self::TraitCutsInsideFromBothWings
            | Self::TraitPlaysOneTwos
            | Self::TraitDictatesTempo
            | Self::TraitAttemptsOverheadKicks
            | Self::TraitKnocksBallPastOpponent
            | Self::TraitTriesLongRangePasses
            | Self::TraitLikesToSwitchBallToWideAreas
            | Self::TraitComesDeepToGetBall
            | Self::TraitHugsLine
            | Self::TraitLooksForPassRatherThanAttemptingToScore
            | Self::TraitMarksOpponentTightly
            | Self::TraitPlaysWithBackToGoal
            | Self::TraitPossessesLongFlatThrow
            | Self::TraitStopsPlay
            | Self::TraitTriesFirstTimeShots
            | Self::TraitUsesLongThrowToStartCounterAttacks
            | Self::TraitRefrainsFromTakingLongShots
            | Self::TraitPenaltyBoxPlayer
            | Self::TraitCutsInsideFromLeftWing
            | Self::TraitCutsInsideFromRightWing
            | Self::TraitCrossesEarly
            | Self::TraitBringBallOutOfDefence
            | Self::TraitLikesBallPlayedIntoFeet
            | Self::TraitUsesOutsideOfFoot
            | Self::TraitWindsUpOpponents
            | Self::TraitMovesBallToRightFootBeforeDribbleAttempt
            | Self::TraitMovesBallToLeftFootBeforeDribbleAttempt
            | Self::TraitTriesTricks
            | Self::TraitGetsCrowdGoing
            | Self::TraitLikesToBeatOpponentRepeatedly
            | Self::TraitPlaysBallWithFeet
            | Self::TraitDemandsToTakeFreeKicks
            | Self::TraitDemandsToTakePenalties => {
                EditValue::Boolean(value.as_bool().ok_or_else(bad)?)
            }
            Self::ConditionPercent => EditValue::ConditionPercent(
                value
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::MatchSharpnessPercent => EditValue::SharpnessPercent(
                value
                    .as_u64()
                    .and_then(|value| u8::try_from(value).ok())
                    .ok_or_else(bad)?,
            ),
            Self::Morale => EditValue::MoraleLevel(
                value
                    .as_u64()
                    .and_then(|value| u8::try_from(value).ok())
                    .ok_or_else(bad)?,
            ),
            Self::CurrentAbility | Self::PotentialAbility => EditValue::Ability(
                value
                    .as_u64()
                    .and_then(|v| u16::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::ClubBalance | Self::ClubTransferBudget => EditValue::MoneyGbp(
                value
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::Acceleration
            | Self::Pace
            | Self::Stamina
            | Self::Strength
            | Self::Agility
            | Self::Balance
            | Self::JumpingReach
            | Self::NaturalFitness
            | Self::LeftFoot
            | Self::RightFoot
            | Self::Passing
            | Self::FirstTouch
            | Self::Technique
            | Self::Dribbling
            | Self::Finishing
            | Self::Crossing
            | Self::Tackling
            | Self::Marking
            | Self::Heading
            | Self::Corners
            | Self::FreeKickTaking
            | Self::LongShots
            | Self::LongThrows
            | Self::PenaltyTaking
            | Self::Positioning
            | Self::Anticipation
            | Self::Decisions
            | Self::Vision
            | Self::OffTheBall
            | Self::Teamwork
            | Self::WorkRate
            | Self::Composure
            | Self::Concentration
            | Self::Aggression
            | Self::Bravery
            | Self::Determination
            | Self::Flair
            | Self::Leadership
            | Self::Reflexes
            | Self::Handling
            | Self::AerialReach
            | Self::OneOnOnes
            | Self::Kicking
            | Self::CommandOfArea
            | Self::Communication
            | Self::Eccentricity
            | Self::RushingOut
            | Self::TendencyToPunch
            | Self::Throwing
            | Self::Consistency
            | Self::Dirtiness
            | Self::ImportantMatches
            | Self::InjuryProneness
            | Self::Versatility
            | Self::Adaptability
            | Self::Ambition
            | Self::Loyalty
            | Self::Pressure
            | Self::Professionalism
            | Self::Sportsmanship
            | Self::Temperament
            | Self::Controversy => EditValue::Attribute(
                value
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
            Self::ContractEndDate => {
                EditValue::CalendarDate(CalendarDate::parse(value.as_str().ok_or_else(bad)?)?)
            }
            Self::ClubWeeklyWageBudget | Self::PlayerWeeklyWage => EditValue::WeeklyWageGbp(
                value
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or_else(bad)?,
            ),
        };
        self.validate(value)?;
        Ok(value)
    }
    pub fn validate(self, value: EditValue) -> Result<()> {
        let valid = match (self, value) {
            (field, EditValue::FacilityLevel(v)) if field.is_facility() => (if matches!(
                field,
                Self::ClubTrainingFacilities | Self::ClubCorporateFacilities
            ) {
                0..=20
            } else {
                -1..=20
            })
            .contains(&v),
            (Self::Fatigue, EditValue::Fatigue(v)) => (-500..=1000).contains(&v),
            (Self::HeightCm, EditValue::Centimetres(v)) => v <= 212,
            (field, EditValue::Reputation(v)) if field.is_reputation() => v <= 10000,
            (field, EditValue::PositionProficiency(v)) if field.is_position() => v <= 20,
            (field, EditValue::Attribute(v)) if field.is_attribute() => (1..=20).contains(&v),
            (field, EditValue::Boolean(_))
                if field == Self::KeepHistoryAfterRetirement || field.is_preferred_move() =>
            {
                true
            }
            (Self::ConditionPercent, EditValue::ConditionPercent(v)) => (1..=100).contains(&v),
            (Self::MatchSharpnessPercent, EditValue::SharpnessPercent(v)) => (1..=100).contains(&v),
            (Self::Morale, EditValue::MoraleLevel(v)) => v <= 20,
            (Self::CurrentAbility | Self::PotentialAbility, EditValue::Ability(v)) => {
                (1..=200).contains(&v)
            }
            (Self::ClubBalance, EditValue::MoneyGbp(_)) => true,
            (Self::ClubTransferBudget, EditValue::MoneyGbp(v)) => v == 0 || v >= 500,
            (Self::ClubWeeklyWageBudget, EditValue::WeeklyWageGbp(v)) => v >= 0,
            (Self::PlayerWeeklyWage, EditValue::WeeklyWageGbp(v)) => v >= 0,
            (Self::ContractEndDate, EditValue::CalendarDate(_)) => true,
            _ => false,
        };
        if !valid {
            return Err(invalid("Alan değeri veya birimi desteklenmiyor."));
        }
        Ok(())
    }
    pub fn validate_requested(self, value: EditValue) -> Result<()> {
        self.validate(value)?;
        let denied = matches!(
            value,
            EditValue::PositionProficiency(0)
                | EditValue::Reputation(0)
                | EditValue::MoraleLevel(0)
        ) || matches!((self,value),(Self::HeightCm,EditValue::Centimetres(v)) if v<150);
        let denied = denied || matches!(value,EditValue::FacilityLevel(v) if v<=0);
        let denied = denied
            || matches!((self,value),(Self::PlayerWeeklyWage,EditValue::WeeklyWageGbp(v)) if !(1..=1_000_000).contains(&v));
        if denied {
            return Err(invalid(
                "Bu hedef değer mevcut oyun yazma yolunda geri yüklenebilir olarak desteklenmiyor.",
            ));
        }
        Ok(())
    }
    pub fn display(self, value: NativeValue) -> Result<EditValue> {
        let result = match (self, value) {
            (field, NativeValue::FacilityLevelRaw(v)) if field.is_facility() => {
                EditValue::FacilityLevel(v)
            }
            (Self::Fatigue, NativeValue::FatigueRaw(v)) if (-500..=1000).contains(&v) => {
                EditValue::Fatigue(v)
            }
            (Self::HeightCm, NativeValue::CentimetresRaw(v)) if (0..=212).contains(&v) => {
                EditValue::Centimetres(v as u16)
            }
            (field, NativeValue::ReputationRaw(v))
                if field.is_reputation() && (0..=10000).contains(&v) =>
            {
                EditValue::Reputation(v as u16)
            }
            (field, NativeValue::PositionProficiencyRaw(v))
                if field.is_position() && (0..=20).contains(&v) =>
            {
                EditValue::PositionProficiency(v as u8)
            }
            (field, NativeValue::AttributeRaw(v))
                if field.is_attribute() && (1..=20).contains(&v) =>
            {
                EditValue::Attribute(v as u8)
            }
            (Self::Morale, NativeValue::MoraleRaw(v)) if (0..=20).contains(&v) => {
                EditValue::MoraleLevel(v as u8)
            }
            (field, NativeValue::Boolean(v))
                if field == Self::KeepHistoryAfterRetirement || field.is_preferred_move() =>
            {
                EditValue::Boolean(v)
            }
            (Self::ConditionPercent, NativeValue::ConditionRaw(v)) if (0..=10000).contains(&v) => {
                EditValue::ConditionPercent(((i32::from(v) + 50) / 100).clamp(1, 100) as u8)
            }
            (Self::MatchSharpnessPercent, NativeValue::SharpnessRaw(v))
                if (0..=10000).contains(&v) =>
            {
                EditValue::SharpnessPercent(((i32::from(v) + 50) / 100).clamp(1, 100) as u8)
            }
            (Self::CurrentAbility | Self::PotentialAbility, NativeValue::AbilityRaw(v))
                if (1..=200).contains(&v) =>
            {
                EditValue::Ability(v as u16)
            }
            (Self::ClubBalance | Self::ClubTransferBudget, NativeValue::MoneyGbpRaw(v)) => {
                EditValue::MoneyGbp(v)
            }
            (
                Self::ClubWeeklyWageBudget | Self::PlayerWeeklyWage,
                NativeValue::WeeklyWageGbpRaw(v),
            ) => EditValue::WeeklyWageGbp(v),
            (Self::ContractEndDate, NativeValue::CalendarDateRaw(v)) => {
                EditValue::CalendarDate(CalendarDate::from_native(v)?)
            }
            _ => {
                return Err(invalid(
                    "Yerel alan okumasının birimi veya aralığı doğrulanamadı.",
                ))
            }
        };
        self.validate(result)?;
        Ok(result)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditContext {
    pub career_id: Option<String>,
    pub session_id: String,
    /// Trusted native world/session-epoch fingerprint, never a pointer, date,
    /// manager UID, credential, or an invented replacement for careerId.
    pub native_context_id: String,
    pub capture_revision: String,
    pub player_uid: u32,
    /// The player's current club is independently resolved for finance edits.
    /// Omitted on historical/player entries, preserving the 0.9.1 journal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub club_id: Option<u32>,
}
impl EditContext {
    fn validate(&self) -> Result<()> {
        if self.player_uid == 0
            || self.player_uid > i32::MAX as u32
            || !hex(&self.session_id, 32)
            || !hex(&self.native_context_id, 64)
            || !label(&self.capture_revision, 128)
            || self.career_id.as_ref().is_some_and(|v| !label(v, 128))
            || self.club_id.is_some_and(|v| v == 0 || v > i32::MAX as u32)
        {
            return Err(invalid(
                "Düzenlemenin oyun, oyuncu veya kadro kimliği geçersiz.",
            ));
        }
        Ok(())
    }
    fn target(&self, field: EditField) -> String {
        if field.is_club() {
            return format!(
                "{}:{}:club:{}:{}",
                self.session_id,
                self.native_context_id,
                self.club_id.unwrap_or(0),
                field.name()
            );
        }
        format!(
            "{}:{}:{}:{}",
            self.session_id,
            self.native_context_id,
            self.player_uid,
            field.name()
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditRequest {
    pub context: EditContext,
    pub field: EditField,
    pub expected_before: EditValue,
    pub requested_after: EditValue,
}
impl EditRequest {
    fn validate(&self) -> Result<()> {
        self.context.validate()?;
        if self.field.is_club() != self.context.club_id.is_some() {
            return Err(invalid("Kulüp alanı ve düzenleme kimliği eşleşmiyor."));
        }
        self.field.validate(self.expected_before)?;
        self.field.validate_requested(self.requested_after)?;
        if self.expected_before == self.requested_after {
            return Err(invalid("Yeni değer mevcut değerle aynı."));
        }
        Ok(())
    }
}
/// Describing a request is not permission to apply it. The verifier must be a
/// host-owned, authenticated native adapter with the exact field/unit enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterPlan {
    pub request: EditRequest,
    pub native_before: NativeValue,
    pub native_after: NativeValue,
}
#[derive(Debug)]
pub struct VerifiedPlan(AdapterPlan);

/// A host-owned fresh inspection of a particular undo. This cannot be
/// deserialized from a panel, journal export or imported snapshot.
#[derive(Debug)]
pub struct VerifiedUndoContinuation {
    operation_id: OperationId,
    plan: AdapterPlan,
}
impl VerifiedUndoContinuation {
    pub fn from_adapter(
        operation_id: OperationId,
        current_plan: &VerifiedPlan,
        verify: impl FnOnce(&AdapterPlan) -> Result<()>,
    ) -> Result<Self> {
        verify(&current_plan.0)?;
        Ok(Self {
            operation_id,
            plan: current_plan.0.clone(),
        })
    }
}
impl VerifiedPlan {
    pub fn from_adapter(
        plan: AdapterPlan,
        verify: impl FnOnce(&AdapterPlan) -> Result<()>,
    ) -> Result<Self> {
        plan.request.validate()?;
        if plan.request.field.display(plan.native_before)? != plan.request.expected_before
            || plan.request.field.display(plan.native_after)? != plan.request.requested_after
        {
            return Err(invalid(
                "Yerel alan planı istenen birim ve değerlerle eşleşmiyor.",
            ));
        }
        if matches!((plan.native_before,plan.native_after),(NativeValue::CalendarDateRaw(a),NativeValue::CalendarDateRaw(b)) if (a&0xfe00)!=(b&0xfe00))
        {
            return Err(invalid(
                "Tarih düzenlemesi yerel saat bitlerini değiştiremez.",
            ));
        }
        verify(&plan)?;
        Ok(Self(plan))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadbackOutcome {
    Applied,
    RejectedBeforeWrite,
    Unknown,
}
#[derive(Clone, Debug)]
pub struct Readback {
    pub operation_id: OperationId,
    pub context: EditContext,
    pub field: EditField,
    pub before: Option<NativeValue>,
    pub after: Option<NativeValue>,
    pub outcome: ReadbackOutcome,
}
#[derive(Debug)]
pub struct VerifiedReadback(Readback);
impl VerifiedReadback {
    pub fn from_adapter(
        readback: Readback,
        verify: impl FnOnce(&Readback) -> Result<()>,
    ) -> Result<Self> {
        readback.context.validate()?;
        verify(&readback)?;
        Ok(Self(readback))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditState {
    Pending,
    Confirmed,
    Indeterminate,
    Rejected,
    Undone,
}
impl EditState {
    fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::Indeterminate => "indeterminate",
            Self::Rejected => "rejected",
            Self::Undone => "undone",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndeterminateReason {
    Timeout,
    Disconnected,
    Restart,
    UnknownNativeOutcome,
    IdentityConflict,
    UnexpectedReadback,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditDirection {
    Apply,
    Undo,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordedReadback {
    pub before: Option<NativeValue>,
    pub after: Option<NativeValue>,
    pub outcome: ReadbackOutcome,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JournalEntry {
    pub operation_id: OperationId,
    pub request: EditRequest,
    pub native_before: NativeValue,
    pub native_after: NativeValue,
    pub direction: EditDirection,
    pub undo_of: Option<OperationId>,
    pub state: EditState,
    pub indeterminate_reason: Option<IndeterminateReason>,
    pub readback: Option<RecordedReadback>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditRefreshState {
    Refreshed,
    Required,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditRefresh {
    pub state: EditRefreshState,
    pub same_workspace: bool,
    pub captured_at: Option<String>,
    pub roster_revision: Option<String>,
    pub message: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditUndo {
    pub operation_id: OperationId,
    pub player_id: u32,
    pub capture_revision: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditCompletion {
    pub entry: JournalEntry,
    pub refresh: EditRefresh,
    pub undo: Option<EditUndo>,
}
/// Returned only after the pending intent transaction commits. This is not a
/// native dispatch or a serializable/deserializeable live-write capability.
#[derive(Debug)]
pub struct PendingEdit(JournalEntry);
impl PendingEdit {
    pub fn id(&self) -> &OperationId {
        &self.0.operation_id
    }
    pub fn entry(&self) -> &JournalEntry {
        &self.0
    }
}

fn body(entry: &JournalEntry) -> Result<String> {
    let body = serde_json::to_string(entry)?;
    if body.len() > MAX_BODY {
        return Err(invalid("Düzenleme kaydı boyut sınırını aşıyor."));
    }
    Ok(body)
}
fn load(connection: &Connection, id: &OperationId) -> Result<Option<JournalEntry>> {
    let stored:Option<(i64,Option<String>,String)>=connection.query_row(
        "SELECT length(CAST(body AS BLOB)),CASE WHEN length(CAST(body AS BLOB))<=? THEN body END,state FROM game_edit_journal WHERE operation_id=?",
        params![MAX_BODY as i64,id.as_str()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    let Some((length, body, state)) = stored else {
        return Ok(None);
    };
    let body = body.ok_or_else(|| invalid("Kayıtlı düzenleme izin verilen boyutu aşıyor."))?;
    if length > MAX_BODY as i64 {
        return Err(invalid("Kayıtlı düzenleme boyutu geçersiz."));
    }
    let entry: JournalEntry = serde_json::from_str(&body)?;
    entry.request.validate()?;
    if entry.operation_id != *id
        || entry.state.name() != state
        || entry.request.field.display(entry.native_before)? != entry.request.expected_before
        || entry.request.field.display(entry.native_after)? != entry.request.requested_after
        || matches!(entry.state, EditState::Confirmed | EditState::Undone)
            && entry.readback.as_ref().is_none_or(|readback| {
                readback.outcome != ReadbackOutcome::Applied
                    || readback.before != Some(entry.native_before)
                    || readback.after != Some(entry.native_after)
            })
    {
        return Err(invalid("Kayıtlı düzenleme sözleşmesi tutarsız."));
    }
    Ok(Some(entry))
}
fn save(connection: &Connection, entry: &JournalEntry) -> Result<()> {
    let changed = connection.execute(
        "UPDATE game_edit_journal SET state=?,body=? WHERE operation_id=?",
        params![
            entry.state.name(),
            body(entry)?,
            entry.operation_id.as_str()
        ],
    )?;
    if changed != 1 {
        return Err(invalid("Düzenleme kaydı bulunamadı."));
    }
    Ok(())
}
fn insert(connection: &Connection, entry: &JournalEntry) -> Result<()> {
    if connection.query_row("SELECT count(*) FROM game_edit_journal", [], |r| {
        r.get::<_, i64>(0)
    })? >= MAX_ROWS
    {
        return Err(invalid("Düzenleme günlüğü kayıt sınırına ulaştı."));
    }
    connection.execute("INSERT INTO game_edit_journal(operation_id,target_key,state,direction,undo_of,body) VALUES(?,?,?,?,?,?)",
        params![entry.operation_id.as_str(),entry.request.context.target(entry.request.field),entry.state.name(),
            if entry.direction==EditDirection::Apply {"apply"} else {"undo"},
            entry.undo_of.as_ref().map(OperationId::as_str),body(entry)?])?;
    Ok(())
}

impl Store {
    /// Call once during Store startup, before exposing any edit commands. Never
    /// re-dispatch a recovered row. A lost result is explicitly indeterminate.
    pub fn initialize_edit_journal(&mut self) -> Result<usize> {
        self.connection.execute_batch("PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS game_edit_journal(
                sequence INTEGER PRIMARY KEY,operation_id TEXT UNIQUE NOT NULL CHECK(length(operation_id)=32),
                target_key TEXT NOT NULL,state TEXT NOT NULL CHECK(state IN('pending','confirmed','indeterminate','rejected','undone')),
                direction TEXT NOT NULL CHECK(direction IN('apply','undo')),undo_of TEXT REFERENCES game_edit_journal(operation_id),
                body TEXT NOT NULL CHECK(length(CAST(body AS BLOB))<=8192));
            CREATE UNIQUE INDEX IF NOT EXISTS game_edit_open_target ON game_edit_journal(target_key) WHERE state IN('pending','indeterminate');
            CREATE UNIQUE INDEX IF NOT EXISTS game_edit_one_undo ON game_edit_journal(undo_of) WHERE direction='undo' AND state IN('pending','indeterminate','confirmed');")?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ids = {
            let mut statement=transaction.prepare("SELECT operation_id FROM game_edit_journal WHERE state='pending' ORDER BY sequence LIMIT 10001")?;
            let ids = statement
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        if ids.len() > MAX_ROWS as usize {
            return Err(invalid("Düzenleme günlüğü sınırı aşıldı."));
        }
        for id in &ids {
            let mut entry = load(&transaction, &OperationId::parse(id)?)?
                .ok_or_else(|| invalid("Düzenleme kaydı kayboldu."))?;
            entry.state = EditState::Indeterminate;
            entry.indeterminate_reason = Some(IndeterminateReason::Restart);
            save(&transaction, &entry)?;
        }
        transaction.commit()?;
        Ok(ids.len())
    }
    fn check_edit_context(&self, request: &EditRequest) -> Result<()> {
        request.validate()?;
        if !self.edit_context_is_current(&request.context) {
            return Err(invalid(
                "Düzenleme güncel doğrulanmış canlı kadroyla eşleşmiyor.",
            ));
        }
        Ok(())
    }
    fn edit_context_is_current(&self, context: &EditContext) -> bool {
        let snapshot = self.snapshot();
        snapshot.source == Source::Live
            && self.roster_revision() == context.capture_revision
            && !snapshot
                .career_id
                .as_ref()
                .is_some_and(|id| Some(id) != context.career_id.as_ref())
            && snapshot
                .players
                .iter()
                .any(|player| player.id == context.player_uid)
            && context.club_id.is_none_or(|id| {
                snapshot
                    .finances
                    .as_ref()
                    .is_some_and(|finance| finance.club_id == id)
            })
    }
    pub fn prepare_edit(
        &mut self,
        request: EditRequest,
        verified: &VerifiedPlan,
    ) -> Result<PendingEdit> {
        self.require_editor_for(request.field)?;
        self.require_current_observation()?;
        self.check_edit_context(&request)?;
        if request != verified.0.request {
            return Err(invalid("Yerel adaptör planı bu isteğe ait değil."));
        }
        let entry = JournalEntry {
            operation_id: OperationId::new()?,
            request,
            native_before: verified.0.native_before,
            native_after: verified.0.native_after,
            direction: EditDirection::Apply,
            undo_of: None,
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
        };
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        insert(&transaction, &entry)?;
        crate::observation::persist_status(
            &transaction,
            self.snapshot_id,
            crate::observation::ObservationState::RefreshRequired,
            Some(&entry.operation_id),
        )?;
        transaction.commit()?;
        self.observation_state = crate::observation::ObservationState::RefreshRequired;
        self.observation_operation = Some(entry.operation_id.clone());
        Ok(PendingEdit(entry))
    }
    pub fn prepare_undo(
        &mut self,
        id: &OperationId,
        verified: &VerifiedPlan,
    ) -> Result<PendingEdit> {
        self.prepare_undo_inner(id, verified, None)
    }

    pub fn prepare_undo_continued(
        &mut self,
        id: &OperationId,
        verified: &VerifiedPlan,
        continuation: &VerifiedUndoContinuation,
    ) -> Result<PendingEdit> {
        self.require_current_observation()?;
        if continuation.operation_id != *id || continuation.plan != verified.0 {
            return Err(invalid("Geri alma kanıtı bu işleme ait değil."));
        }
        self.prepare_undo_inner(id, verified, Some(continuation))
    }

    fn prepare_undo_inner(
        &mut self,
        id: &OperationId,
        verified: &VerifiedPlan,
        continuation: Option<&VerifiedUndoContinuation>,
    ) -> Result<PendingEdit> {
        self.check_edit_context(&verified.0.request)?;
        let admitted_original = if continuation.is_some() {
            Some(self.undo_candidate(id)?)
        } else {
            None
        };
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let original = load(&transaction, id)?
            .ok_or_else(|| invalid("Geri alınacak düzenleme bulunamadı."))?;
        let request = &verified.0.request;
        let mut original_context = original.request.context.clone();
        if admitted_original.as_ref() == Some(&original) {
            // No other identity component may be relaxed: the fresh native
            // guard, session, target and optional club still compare exactly.
            original_context.capture_revision = request.context.capture_revision.clone();
        }
        let last:Option<String>=transaction.query_row("SELECT operation_id FROM game_edit_journal WHERE target_key=? AND direction='apply' AND state='confirmed' ORDER BY sequence DESC LIMIT 1",
            [original.request.context.target(original.request.field)],|r|r.get(0)).optional()?;
        if original.state != EditState::Confirmed
            || original.direction != EditDirection::Apply
            || last.as_deref() != Some(id.as_str())
            || request.context != original_context
            || request.field != original.request.field
            || request.expected_before != original.request.requested_after
            || request.requested_after != original.request.expected_before
            || verified.0.native_before != original.native_after
            || verified.0.native_after != original.native_before
        {
            return Err(invalid(
                "Geri alma aynı oturumda, son değer değişmeden yapılabilir.",
            ));
        }
        let entry = JournalEntry {
            operation_id: OperationId::new()?,
            request: request.clone(),
            native_before: verified.0.native_before,
            native_after: verified.0.native_after,
            direction: EditDirection::Undo,
            undo_of: Some(id.clone()),
            state: EditState::Pending,
            indeterminate_reason: None,
            readback: None,
        };
        insert(&transaction, &entry)?;
        crate::observation::persist_status(
            &transaction,
            self.snapshot_id,
            crate::observation::ObservationState::RefreshRequired,
            Some(&entry.operation_id),
        )?;
        transaction.commit()?;
        self.observation_state = crate::observation::ObservationState::RefreshRequired;
        self.observation_operation = Some(entry.operation_id.clone());
        Ok(PendingEdit(entry))
    }

    /// Read-only admission for a current or specifically continued journal
    /// entry. The native adapter must still inspect its guard and exact scalar.
    pub fn undo_candidate(&self, id: &OperationId) -> Result<JournalEntry> {
        self.require_current_observation()?;
        let original = self
            .game_edit(id)?
            .ok_or_else(|| invalid("Geri alınacak düzenleme bulunamadı."))?;
        if original.state != EditState::Confirmed
            || original.direction != EditDirection::Apply
            || !self.edit_revision_is_current_or_continued(&original.request.context)
        {
            return Err(invalid(
                "Geri alma güncel doğrulanmış oyun bağlamıyla eşleşmiyor.",
            ));
        }
        let target = original.request.context.target(original.request.field);
        let last:Option<String> = self.connection.query_row(
            "SELECT operation_id FROM game_edit_journal WHERE target_key=? AND direction='apply' AND state='confirmed' ORDER BY sequence DESC LIMIT 1",
            [&target],|r|r.get(0)).optional()?;
        let open:bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM game_edit_journal WHERE target_key=? AND state IN('pending','indeterminate'))",
            [&target],|r|r.get(0))?;
        if last.as_deref() != Some(id.as_str()) || open {
            return Err(invalid(
                "Daha yeni, bekleyen veya belirsiz bir işlem geri almayı engelliyor.",
            ));
        }
        Ok(original)
    }

    pub fn undo_availability(&self, id: &OperationId) -> Result<Option<EditUndo>> {
        match self.undo_candidate(id) {
            Ok(entry) => Ok(Some(EditUndo {
                operation_id: entry.operation_id,
                player_id: entry.request.context.player_uid,
                capture_revision: self.roster_revision(),
            })),
            Err(Error::Invalid(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn edit_revision_is_current_or_continued(&self, context: &EditContext) -> bool {
        if self.require_current_observation().is_err() {
            return false;
        }
        let mut current = context.clone();
        current.capture_revision = self.roster_revision();
        self.edit_context_is_current(&current)
            && (context.capture_revision == current.capture_revision
                || self.continued_edit_context(context))
    }
    pub fn record_edit_readback(&mut self, verified: &VerifiedReadback) -> Result<JournalEntry> {
        let receipt = &verified.0;
        let current_context = self.edit_context_is_current(&receipt.context);
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut entry = load(&transaction, &receipt.operation_id)?
            .ok_or_else(|| invalid("Düzenleme kaydı bulunamadı."))?;
        if !matches!(entry.state, EditState::Pending | EditState::Indeterminate) {
            return Err(invalid("Düzenleme sonucu daha önce kesinleştirildi."));
        }
        let same = current_context
            && receipt.context == entry.request.context
            && receipt.field == entry.request.field;
        let matched = receipt.before == Some(entry.native_before)
            && receipt.after == Some(entry.native_after);
        let no_write = receipt.before.is_some()
            && receipt.before == receipt.after
            && receipt
                .before
                .is_some_and(|value| entry.request.field.display(value).is_ok());
        entry.readback = Some(RecordedReadback {
            before: receipt.before,
            after: receipt.after,
            outcome: receipt.outcome,
        });
        entry.state = if same && receipt.outcome == ReadbackOutcome::Applied && matched {
            EditState::Confirmed
        } else if same && receipt.outcome == ReadbackOutcome::RejectedBeforeWrite && no_write {
            EditState::Rejected
        } else {
            EditState::Indeterminate
        };
        entry.indeterminate_reason =
            (entry.state == EditState::Indeterminate).then_some(if !same {
                IndeterminateReason::IdentityConflict
            } else if receipt.outcome == ReadbackOutcome::Unknown {
                IndeterminateReason::UnknownNativeOutcome
            } else {
                IndeterminateReason::UnexpectedReadback
            });
        if entry.state == EditState::Confirmed && entry.direction == EditDirection::Undo {
            let mut original = load(
                &transaction,
                entry
                    .undo_of
                    .as_ref()
                    .ok_or_else(|| invalid("Geri alma kaynağı eksik."))?,
            )?
            .ok_or_else(|| invalid("Geri alma kaynağı bulunamadı."))?;
            if original.state != EditState::Confirmed {
                return Err(invalid("Geri alma kaynağının durumu değişti."));
            }
            original.state = EditState::Undone;
            save(&transaction, &original)?;
        }
        save(&transaction, &entry)?;
        transaction.commit()?;
        Ok(entry)
    }
    pub fn mark_edit_indeterminate(
        &mut self,
        id: &OperationId,
        reason: IndeterminateReason,
    ) -> Result<JournalEntry> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut entry =
            load(&transaction, id)?.ok_or_else(|| invalid("Düzenleme kaydı bulunamadı."))?;
        if !matches!(entry.state, EditState::Pending | EditState::Indeterminate) {
            return Err(invalid(
                "Kesinleşmiş düzenleme belirsiz olarak değiştirilemez.",
            ));
        }
        entry.state = EditState::Indeterminate;
        entry.indeterminate_reason = Some(reason);
        save(&transaction, &entry)?;
        transaction.commit()?;
        Ok(entry)
    }
    pub fn game_edit(&self, id: &OperationId) -> Result<Option<JournalEntry>> {
        load(&self.connection, id)
    }
    pub fn game_edits(&self, limit: usize) -> Result<Vec<JournalEntry>> {
        if !(1..=100).contains(&limit) {
            return Err(invalid("Günlük liste sınırı1..100 olmalıdır."));
        }
        let mut statement = self
            .connection
            .prepare("SELECT operation_id FROM game_edit_journal ORDER BY sequence DESC LIMIT ?")?;
        let ids = statement
            .query_map([limit as i64], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.into_iter()
            .map(|id| {
                load(&self.connection, &OperationId::parse(&id)?)?
                    .ok_or_else(|| invalid("Düzenleme kaydı kayboldu."))
            })
            .collect()
    }
}
