//! Closed public panel projection. These DTOs express user intent, never
//! native authority; the desktop host independently verifies every operation.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Context {
    career_id: Option<String>,
    session_id: String,
    native_context_id: String,
    capture_revision: String,
    player_uid: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    club_id: Option<u32>,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Field {
    #[default]
    #[serde(rename = "keepHistoryAfterRetirement")]
    History,
    CurrentAbility,
    PotentialAbility,
    ConditionPercent,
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
    #[serde(untagged)]
    PreferredMove(PreferredMoveField),
}
/// Closed names shared with the existing trait editor; arbitrary strings and
/// native IDs remain invalid. The host still enforces the current policy.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum PreferredMoveField {
    #[serde(rename = "traitRunsWithBallDownLeft")]
    RunsWithBallDownLeft,
    #[serde(rename = "traitRunsWithBallDownRight")]
    RunsWithBallDownRight,
    #[serde(rename = "traitRunsWithBallThroughTheCentre")]
    RunsWithBallThroughTheCentre,
    #[serde(rename = "traitGetsIntoOppositionArea")]
    GetsIntoOppositionArea,
    #[serde(rename = "traitMovesIntoChannels")]
    MovesIntoChannels,
    #[serde(rename = "traitGetsForwardWheneverPossible")]
    GetsForwardWheneverPossible,
    #[serde(rename = "traitPlaysShortSimplePasses")]
    PlaysShortSimplePasses,
    #[serde(rename = "traitTriesKillerBallsOften")]
    TriesKillerBallsOften,
    #[serde(rename = "traitShootsFromDistance")]
    ShootsFromDistance,
    #[serde(rename = "traitShootsWithPower")]
    ShootsWithPower,
    #[serde(rename = "traitPlacesShots")]
    PlacesShots,
    #[serde(rename = "traitCurlsBall")]
    CurlsBall,
    #[serde(rename = "traitLikesToRoundKeeper")]
    LikesToRoundKeeper,
    #[serde(rename = "traitLikesToTryToBreakOffsideTrap")]
    LikesToTryToBreakOffsideTrap,
    #[serde(rename = "traitArguesWithOfficials")]
    ArguesWithOfficials,
    #[serde(rename = "traitLikesToLobKeeper")]
    LikesToLobKeeper,
    #[serde(rename = "traitPlaysNoThroughBalls")]
    PlaysNoThroughBalls,
    #[serde(rename = "traitDwellsOnBall")]
    DwellsOnBall,
    #[serde(rename = "traitArrivesLateInOppositionArea")]
    ArrivesLateInOppositionArea,
    #[serde(rename = "traitTriesToPlayWayOutOfTrouble")]
    TriesToPlayWayOutOfTrouble,
    #[serde(rename = "traitStaysBackAtAllTimes")]
    StaysBackAtAllTimes,
    #[serde(rename = "traitDivesIntoTackles")]
    DivesIntoTackles,
    #[serde(rename = "traitDoesNotDiveIntoTackles")]
    DoesNotDiveIntoTackles,
    #[serde(rename = "traitHitsFreeKicksWithPower")]
    HitsFreeKicksWithPower,
    #[serde(rename = "traitRunsWithBallOften")]
    RunsWithBallOften,
    #[serde(rename = "traitRunsWithBallRarely")]
    RunsWithBallRarely,
    #[serde(rename = "traitAvoidsUsingWeakerFoot")]
    AvoidsUsingWeakerFoot,
    #[serde(rename = "traitTriesLongRangeFreeKicks")]
    TriesLongRangeFreeKicks,
    #[serde(rename = "traitCutsInsideFromBothWings")]
    CutsInsideFromBothWings,
    #[serde(rename = "traitPlaysOneTwos")]
    PlaysOneTwos,
    #[serde(rename = "traitDictatesTempo")]
    DictatesTempo,
    #[serde(rename = "traitAttemptsOverheadKicks")]
    AttemptsOverheadKicks,
    #[serde(rename = "traitKnocksBallPastOpponent")]
    KnocksBallPastOpponent,
    #[serde(rename = "traitTriesLongRangePasses")]
    TriesLongRangePasses,
    #[serde(rename = "traitLikesToSwitchBallToWideAreas")]
    LikesToSwitchBallToWideAreas,
    #[serde(rename = "traitComesDeepToGetBall")]
    ComesDeepToGetBall,
    #[serde(rename = "traitHugsLine")]
    HugsLine,
    #[serde(rename = "traitLooksForPassRatherThanAttemptingToScore")]
    LooksForPassRatherThanAttemptingToScore,
    #[serde(rename = "traitMarksOpponentTightly")]
    MarksOpponentTightly,
    #[serde(rename = "traitPlaysWithBackToGoal")]
    PlaysWithBackToGoal,
    #[serde(rename = "traitPossessesLongFlatThrow")]
    PossessesLongFlatThrow,
    #[serde(rename = "traitStopsPlay")]
    StopsPlay,
    #[serde(rename = "traitTriesFirstTimeShots")]
    TriesFirstTimeShots,
    #[serde(rename = "traitUsesLongThrowToStartCounterAttacks")]
    UsesLongThrowToStartCounterAttacks,
    #[serde(rename = "traitRefrainsFromTakingLongShots")]
    RefrainsFromTakingLongShots,
    #[serde(rename = "traitPenaltyBoxPlayer")]
    PenaltyBoxPlayer,
    #[serde(rename = "traitCutsInsideFromLeftWing")]
    CutsInsideFromLeftWing,
    #[serde(rename = "traitCutsInsideFromRightWing")]
    CutsInsideFromRightWing,
    #[serde(rename = "traitCrossesEarly")]
    CrossesEarly,
    #[serde(rename = "traitBringBallOutOfDefence")]
    BringBallOutOfDefence,
    #[serde(rename = "traitLikesBallPlayedIntoFeet")]
    LikesBallPlayedIntoFeet,
    #[serde(rename = "traitUsesOutsideOfFoot")]
    UsesOutsideOfFoot,
    #[serde(rename = "traitWindsUpOpponents")]
    WindsUpOpponents,
    #[serde(rename = "traitMovesBallToRightFootBeforeDribbleAttempt")]
    MovesBallToRightFootBeforeDribbleAttempt,
    #[serde(rename = "traitMovesBallToLeftFootBeforeDribbleAttempt")]
    MovesBallToLeftFootBeforeDribbleAttempt,
    #[serde(rename = "traitTriesTricks")]
    TriesTricks,
    #[serde(rename = "traitGetsCrowdGoing")]
    GetsCrowdGoing,
    #[serde(rename = "traitLikesToBeatOpponentRepeatedly")]
    LikesToBeatOpponentRepeatedly,
    #[serde(rename = "traitPlaysBallWithFeet")]
    PlaysBallWithFeet,
    #[serde(rename = "traitDemandsToTakeFreeKicks")]
    DemandsToTakeFreeKicks,
    #[serde(rename = "traitDemandsToTakePenalties")]
    DemandsToTakePenalties,
}
impl Field {
    fn is_attribute(self) -> bool {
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
    fn is_position(self) -> bool {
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
    fn is_facility(self) -> bool {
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
    fn is_reputation(self) -> bool {
        matches!(
            self,
            Self::CurrentReputation
                | Self::HomeReputation
                | Self::WorldReputation
                | Self::ClubReputation
        )
    }
    fn is_club(self) -> bool {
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
    fn unit(self) -> &'static str {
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
            Self::History | Self::PreferredMove(_) => "boolean",
            Self::CurrentAbility | Self::PotentialAbility => "ability",
            Self::ConditionPercent => "conditionPercent",
            Self::MatchSharpnessPercent => "sharpnessPercent",
            Self::Morale => "moraleLevel",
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
    fn accepts(self, value: &EditValue) -> bool {
        match (self, value) {
            (field, EditValue::FacilityLevel(v)) if field.is_facility() => (if matches!(
                field,
                Self::ClubTrainingFacilities | Self::ClubCorporateFacilities
            ) {
                0..=20
            } else {
                -1..=20
            })
            .contains(v),
            (Self::Fatigue, EditValue::Fatigue(v)) => (-500..=1000).contains(v),
            (Self::HeightCm, EditValue::Centimetres(v)) => *v <= 212,
            (field, EditValue::Reputation(v)) if field.is_reputation() => *v <= 10000,
            (field, EditValue::PositionProficiency(v)) if field.is_position() => *v <= 20,
            (field, EditValue::Attribute(v)) if field.is_attribute() => (1..=20).contains(v),
            (Self::History | Self::PreferredMove(_), EditValue::Boolean(_)) => true,
            (Self::CurrentAbility | Self::PotentialAbility, EditValue::Ability(v)) => {
                (1..=200).contains(v)
            }
            (Self::ConditionPercent, EditValue::ConditionPercent(v)) => (1..=100).contains(v),
            (Self::MatchSharpnessPercent, EditValue::SharpnessPercent(v)) => (1..=100).contains(v),
            (Self::Morale, EditValue::MoraleLevel(v)) => *v <= 20,
            (Self::ClubBalance, EditValue::MoneyGbp(_)) => true,
            (Self::ClubTransferBudget, EditValue::MoneyGbp(v)) => *v == 0 || *v >= 500,
            (Self::ClubWeeklyWageBudget, EditValue::WeeklyWageGbp(v)) => *v >= 0,
            (Self::PlayerWeeklyWage, EditValue::WeeklyWageGbp(v)) => *v >= 0,
            (Self::ContractEndDate, EditValue::CalendarDate(v)) => calendar_date(v).is_some(),
            _ => false,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "value", deny_unknown_fields)]
enum EditValue {
    #[serde(rename = "boolean")]
    Boolean(bool),
    #[serde(rename = "ability")]
    Ability(u16),
    #[serde(rename = "conditionPercent")]
    ConditionPercent(u8),
    #[serde(rename = "sharpnessPercent")]
    SharpnessPercent(u8),
    #[serde(rename = "moraleLevel")]
    MoraleLevel(u8),
    #[serde(rename = "moneyGbp")]
    MoneyGbp(i32),
    #[serde(rename = "weeklyWageGbp")]
    WeeklyWageGbp(i32),
    #[serde(rename = "attribute")]
    Attribute(u8),
    #[serde(rename = "positionProficiency")]
    PositionProficiency(u8),
    #[serde(rename = "reputation")]
    Reputation(u16),
    #[serde(rename = "fatigue")]
    Fatigue(i16),
    #[serde(rename = "centimetres")]
    Centimetres(u16),
    #[serde(rename = "facilityLevel")]
    FacilityLevel(i16),
    #[serde(rename = "calendarDate")]
    CalendarDate(String),
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    context: Context,
    field: Field,
    expected_before: EditValue,
    requested_after: EditValue,
}
#[derive(Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Action {
    Inspect {
        player_id: u32,
        #[serde(default)]
        field: Field,
    },
    Apply {
        request: Request,
    },
    Undo {
        operation_id: String,
    },
    Journal {
        player_id: u32,
    },
}
fn hex(v: &str, n: usize) -> bool {
    v.len() == n
        && v.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn text(v: &str, n: usize) -> bool {
    !v.trim().is_empty() && v.len() <= n && !v.chars().any(char::is_control)
}
fn uid(v: u32) -> bool {
    v > 0 && v <= i32::MAX as u32
}
fn calendar_date(value: &str) -> Option<chrono::NaiveDate> {
    use chrono::Datelike;
    if value.len() != 10
        || !value.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return None;
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .filter(|date| (1901..=9999).contains(&date.year()))
}
impl Context {
    fn valid(&self) -> bool {
        uid(self.player_uid)
            && hex(&self.session_id, 32)
            && hex(&self.native_context_id, 64)
            && text(&self.capture_revision, 128)
            && self.career_id.as_ref().is_none_or(|v| text(v, 128))
            && self.club_id.is_none_or(uid)
    }
}
impl Request {
    fn valid(&self) -> bool {
        self.context.valid()
            && self.field.is_club() == self.context.club_id.is_some()
            && self.field.accepts(&self.expected_before)
            && self.field.accepts(&self.requested_after)
            && !matches!(
                self.requested_after,
                EditValue::PositionProficiency(0)
                    | EditValue::Reputation(0)
                    | EditValue::MoraleLevel(0)
            )
            && !matches!((self.field,&self.requested_after),(Field::HeightCm,EditValue::Centimetres(v)) if *v<150)
            && !matches!(self.requested_after,EditValue::FacilityLevel(v) if v<=0)
            && !matches!((self.field,&self.requested_after),(Field::PlayerWeeklyWage,EditValue::WeeklyWageGbp(v)) if !(1..=1_000_000).contains(v))
            && self.expected_before != self.requested_after
    }
}
pub(super) fn request(value: Value) -> Result<Value, String> {
    let action: Action =
        serde_json::from_value(value).map_err(|_| "Düzenleme isteği desteklenmiyor.")?;
    let valid = match &action {
        Action::Inspect { player_id, .. } | Action::Journal { player_id } => uid(*player_id),
        Action::Apply { request } => request.valid(),
        Action::Undo { operation_id } => hex(operation_id, 32),
    };
    if !valid {
        return Err("Düzenleme kimliği veya değeri geçersiz.".into());
    }
    serde_json::to_value(action).map_err(|_| "Düzenleme isteği hazırlanamadı.".into())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preview {
    field: Field,
    player_id: u32,
    player_name: String,
    value: Value,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    minimum_calendar_date: Option<String>,
    can_edit: bool,
    context: Context,
    message: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum State {
    Pending,
    Confirmed,
    Indeterminate,
    Rejected,
    Undone,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Direction {
    Apply,
    Undo,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    operation_id: String,
    request: Request,
    state: State,
    direction: Direction,
    undo_of: Option<String>,
}
fn entry(value: Value) -> Result<Entry, String> {
    let value: Entry = serde_json::from_value(value).map_err(|_| "Değişiklik kaydı geçersiz.")?;
    if !hex(&value.operation_id, 32)
        || !value.request.valid()
        || value.undo_of.as_ref().is_some_and(|v| !hex(v, 32))
    {
        return Err("Değişiklik kimliği geçersiz.".into());
    }
    Ok(value)
}
pub(super) fn project(params: &Value, value: Value) -> Result<Value, String> {
    let action = params
        .get("action")
        .and_then(Value::as_str)
        .ok_or("Düzenleme eylemi eksik.")?;
    match action {
        "inspect" => {
            let preview: Preview =
                serde_json::from_value(value).map_err(|_| "Düzenleme alanı okunamadı.")?;
            let expected_field: Field = params
                .get("field")
                .cloned()
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| "Düzenleme alanı geçersiz.")?
                .unwrap_or_default();
            let displayed = serde_json::from_value::<EditValue>(
                serde_json::json!({"unit":preview.field.unit(),"value":preview.value}),
            )
            .ok();
            if preview.field != expected_field
                || displayed.as_ref().is_none_or(|v| !preview.field.accepts(v))
                || preview.field.is_club() != preview.context.club_id.is_some()
                || preview
                    .unit
                    .as_ref()
                    .is_some_and(|unit| unit != preview.field.unit())
                || !preview.context.valid()
                || !uid(preview.player_id)
                || preview.player_id != preview.context.player_uid
                || !text(&preview.player_name, 512)
                || !text(&preview.message, 1000)
                || (preview.field == Field::ContractEndDate)
                    != preview.minimum_calendar_date.is_some()
                || preview
                    .minimum_calendar_date
                    .as_ref()
                    .is_some_and(|minimum| {
                        calendar_date(minimum).is_none_or(|minimum| {
                            preview.can_edit
                                && preview
                                    .value
                                    .as_str()
                                    .and_then(calendar_date)
                                    .is_none_or(|value| value < minimum)
                        })
                    })
            {
                return Err("Düzenleme alanının kimliği geçersiz.".into());
            }
            serde_json::to_value(preview).map_err(|_| "Düzenleme alanı gösterilemedi.".into())
        }
        "journal" => {
            let rows = value
                .as_array()
                .filter(|r| r.len() <= 100)
                .ok_or("Değişiklik listesi sınırı aşıldı.")?;
            let player = params
                .get("playerId")
                .and_then(Value::as_u64)
                .ok_or("Oyuncu kimliği eksik.")?;
            let rows = rows
                .iter()
                .cloned()
                .map(entry)
                .collect::<Result<Vec<_>, _>>()?;
            if rows
                .iter()
                .any(|e| u64::from(e.request.context.player_uid) != player)
            {
                return Err("Değişiklik listesi bu oyuncuya ait değil.".into());
            }
            serde_json::to_value(rows).map_err(|_| "Değişiklik listesi gösterilemedi.".into())
        }
        "apply" | "undo" => serde_json::to_value(entry(value)?)
            .map_err(|_| "Değişiklik sonucu gösterilemedi.".into()),
        _ => Err("Desteklenmeyen düzenleme eylemi.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn panel_cannot_forward_raw_setters_or_expand_the_field_whitelist() {
        assert!(request(json!({"action":"inspect","playerId":42})).is_ok());
        for value in [
            json!({"action":"inspect","playerId":42,"address":1}),
            json!({"action":"invoke","method":"Set","playerId":42}),
            json!({"action":"undo","operationId":"../file"}),
            json!({"action":"inspect","playerId":0}),
        ] {
            assert!(request(value).is_err());
        }
    }
    #[test]
    fn all_fixed_attribute_previews_and_requests_share_core_units_without_raw_authority() {
        for key in fm27_core::model::ATTRIBUTES.iter().copied().chain([
            "consistency",
            "dirtiness",
            "importantMatches",
            "injuryProneness",
            "versatility",
            "adaptability",
            "ambition",
            "loyalty",
            "pressure",
            "professionalism",
            "sportsmanship",
            "temperament",
            "controversy",
        ]) {
            let inspect = serde_json::json!({"action":"inspect","playerId":42,"field":key});
            assert!(request(inspect.clone()).is_ok());
            let context = serde_json::json!({"careerId":null,"sessionId":"a".repeat(32),"nativeContextId":"b".repeat(64),"captureRevision":"1:fixture","playerUid":42});
            let preview = serde_json::json!({"field":key,"unit":"attribute","playerId":42,"playerName":"Fixture","value":14,"canEdit":true,"context":context,"message":"Fixture only"});
            assert!(project(&inspect, preview.clone()).is_ok());
            let mut wrong = preview;
            wrong["unit"] = serde_json::json!("ability");
            assert!(project(&inspect, wrong).is_err());
            let mut intent = serde_json::json!({"action":"apply","request":{"context":context,"field":key,"expectedBefore":{"unit":"attribute","value":14},"requestedAfter":{"unit":"attribute","value":15}}});
            assert!(request(intent.clone()).is_ok());
            for value in [0, 21, -1] {
                intent["request"]["requestedAfter"]["value"] = serde_json::json!(value);
                assert!(request(intent.clone()).is_err());
            }
            intent["request"]["requestedAfter"] = serde_json::json!({"unit":"ability","value":15});
            assert!(request(intent).is_err());
            let mut raw = inspect;
            raw["address"] = serde_json::json!(1);
            assert!(request(raw).is_err());
        }
        assert!(request(
            serde_json::json!({"action":"inspect","playerId":42,"field":"moralePercent"})
        )
        .is_err());
    }
    #[test]
    fn preferred_move_projection_accepts_only_the_closed_core_names_and_boolean_units() {
        for entry in fm27_core::preferred_moves::FIELDS {
            let key = entry.field.name();
            let field: Field = serde_json::from_value(serde_json::json!(key)).unwrap();
            assert_eq!(serde_json::to_value(field).unwrap(), serde_json::json!(key));
            assert_eq!(field.unit(), "boolean");
            assert!(field.accepts(&EditValue::Boolean(false)));
            assert!(field.accepts(&EditValue::Boolean(true)));
            assert!(!field.accepts(&EditValue::Attribute(1)));
        }
        for unknown in ["traitUnknown", "Pprm", "../traitRunsWithBallDownLeft"] {
            assert!(serde_json::from_value::<Field>(serde_json::json!(unknown)).is_err());
        }
    }
}
