//! Finite intent schema for the game's61 source-proven preferred moves.
//! This table does not observe a player, complete trait training, or authorize
//! a write. Native property keys are trusted adapter mappings only; public
//! requests use EditField and Boolean, never a mask, DataId or native ordinal.
use crate::edits::EditField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreferredMove {
    pub field: EditField,
    pub label: &'static str,
    pub requires_hidden_information: bool,
    native_key: &'static str,
}

/// Exact labelled source membership. No Serialize implementation deliberately
/// exposes the private native key as a frontend catalogue or wire authority.
pub const FIELDS: &[PreferredMove] = &[
    PreferredMove {
        field: EditField::TraitRunsWithBallDownLeft,
        label: "Runs With Ball Down Left",
        requires_hidden_information: false,
        native_key: "PMrl",
    },
    PreferredMove {
        field: EditField::TraitRunsWithBallDownRight,
        label: "Runs With Ball Down Right",
        requires_hidden_information: false,
        native_key: "PMrr",
    },
    PreferredMove {
        field: EditField::TraitRunsWithBallThroughTheCentre,
        label: "Runs With Ball Through The Centre",
        requires_hidden_information: false,
        native_key: "PMrc",
    },
    PreferredMove {
        field: EditField::TraitGetsIntoOppositionArea,
        label: "Gets Into Opposition Area",
        requires_hidden_information: false,
        native_key: "PMoa",
    },
    PreferredMove {
        field: EditField::TraitMovesIntoChannels,
        label: "Moves Into Channels",
        requires_hidden_information: false,
        native_key: "PMmc",
    },
    PreferredMove {
        field: EditField::TraitGetsForwardWheneverPossible,
        label: "Gets Forward Whenever Possible",
        requires_hidden_information: false,
        native_key: "PMgf",
    },
    PreferredMove {
        field: EditField::TraitPlaysShortSimplePasses,
        label: "Plays Short Simple Passes",
        requires_hidden_information: false,
        native_key: "PMss",
    },
    PreferredMove {
        field: EditField::TraitTriesKillerBallsOften,
        label: "Tries Killer Balls Often",
        requires_hidden_information: false,
        native_key: "PMkb",
    },
    PreferredMove {
        field: EditField::TraitShootsFromDistance,
        label: "Shoots From Distance",
        requires_hidden_information: false,
        native_key: "PMsl",
    },
    PreferredMove {
        field: EditField::TraitShootsWithPower,
        label: "Shoots With Power",
        requires_hidden_information: false,
        native_key: "PMsp",
    },
    PreferredMove {
        field: EditField::TraitPlacesShots,
        label: "Places Shots",
        requires_hidden_information: false,
        native_key: "PMps",
    },
    PreferredMove {
        field: EditField::TraitCurlsBall,
        label: "Curls Ball",
        requires_hidden_information: false,
        native_key: "PMcb",
    },
    PreferredMove {
        field: EditField::TraitLikesToRoundKeeper,
        label: "Likes To Round Keeper",
        requires_hidden_information: false,
        native_key: "PMrk",
    },
    PreferredMove {
        field: EditField::TraitLikesToTryToBreakOffsideTrap,
        label: "Likes To Try To Break Offside Trap",
        requires_hidden_information: false,
        native_key: "PMot",
    },
    PreferredMove {
        field: EditField::TraitArguesWithOfficials,
        label: "Argues With Officials",
        requires_hidden_information: false,
        native_key: "PMao",
    },
    PreferredMove {
        field: EditField::TraitLikesToLobKeeper,
        label: "Likes To Lob Keeper",
        requires_hidden_information: false,
        native_key: "PMlk",
    },
    PreferredMove {
        field: EditField::TraitPlaysNoThroughBalls,
        label: "Plays No Through Balls",
        requires_hidden_information: false,
        native_key: "PMnt",
    },
    PreferredMove {
        field: EditField::TraitDwellsOnBall,
        label: "Dwells On Ball",
        requires_hidden_information: false,
        native_key: "PMdb",
    },
    PreferredMove {
        field: EditField::TraitArrivesLateInOppositionArea,
        label: "Arrives Late In Opposition Area",
        requires_hidden_information: false,
        native_key: "PMaa",
    },
    PreferredMove {
        field: EditField::TraitTriesToPlayWayOutOfTrouble,
        label: "Tries To Play Way Out Of Trouble",
        requires_hidden_information: false,
        native_key: "PMpw",
    },
    PreferredMove {
        field: EditField::TraitStaysBackAtAllTimes,
        label: "Stays Back At All Times",
        requires_hidden_information: false,
        native_key: "PMsb",
    },
    PreferredMove {
        field: EditField::TraitDivesIntoTackles,
        label: "Dives Into Tackles",
        requires_hidden_information: false,
        native_key: "PMdt",
    },
    PreferredMove {
        field: EditField::TraitDoesNotDiveIntoTackles,
        label: "Does Not Dive Into Tackles",
        requires_hidden_information: false,
        native_key: "PMnd",
    },
    PreferredMove {
        field: EditField::TraitHitsFreeKicksWithPower,
        label: "Hits Free Kicks With Power",
        requires_hidden_information: false,
        native_key: "PMfp",
    },
    PreferredMove {
        field: EditField::TraitRunsWithBallOften,
        label: "Runs With Ball Often",
        requires_hidden_information: false,
        native_key: "PMro",
    },
    PreferredMove {
        field: EditField::TraitRunsWithBallRarely,
        label: "Runs With Ball Rarely",
        requires_hidden_information: false,
        native_key: "PMbr",
    },
    PreferredMove {
        field: EditField::TraitAvoidsUsingWeakerFoot,
        label: "Avoids Using Weaker Foot",
        requires_hidden_information: false,
        native_key: "PMaw",
    },
    PreferredMove {
        field: EditField::TraitTriesLongRangeFreeKicks,
        label: "Tries Long Range Free Kicks",
        requires_hidden_information: false,
        native_key: "PMlr",
    },
    PreferredMove {
        field: EditField::TraitCutsInsideFromBothWings,
        label: "Cuts Inside From Both Wings",
        requires_hidden_information: false,
        native_key: "PMci",
    },
    PreferredMove {
        field: EditField::TraitPlaysOneTwos,
        label: "Plays One-Twos",
        requires_hidden_information: false,
        native_key: "PM12",
    },
    PreferredMove {
        field: EditField::TraitDictatesTempo,
        label: "Dictates Tempo",
        requires_hidden_information: false,
        native_key: "PMdi",
    },
    PreferredMove {
        field: EditField::TraitAttemptsOverheadKicks,
        label: "Attempts Overhead Kicks",
        requires_hidden_information: false,
        native_key: "PMok",
    },
    PreferredMove {
        field: EditField::TraitKnocksBallPastOpponent,
        label: "Knocks Ball Past Opponent",
        requires_hidden_information: false,
        native_key: "PMpo",
    },
    PreferredMove {
        field: EditField::TraitTriesLongRangePasses,
        label: "Tries Long Range Passes",
        requires_hidden_information: false,
        native_key: "PMrp",
    },
    PreferredMove {
        field: EditField::TraitLikesToSwitchBallToWideAreas,
        label: "Likes To Switch Ball To Wide Areas",
        requires_hidden_information: false,
        native_key: "PMof",
    },
    PreferredMove {
        field: EditField::TraitComesDeepToGetBall,
        label: "Comes Deep To Get Ball",
        requires_hidden_information: false,
        native_key: "PMcd",
    },
    PreferredMove {
        field: EditField::TraitHugsLine,
        label: "Hugs Line",
        requires_hidden_information: false,
        native_key: "PMhl",
    },
    PreferredMove {
        field: EditField::TraitLooksForPassRatherThanAttemptingToScore,
        label: "Looks For Pass Rather Than Attempting To Score",
        requires_hidden_information: false,
        native_key: "PMlp",
    },
    PreferredMove {
        field: EditField::TraitMarksOpponentTightly,
        label: "Marks Opponent Tightly",
        requires_hidden_information: false,
        native_key: "PMmt",
    },
    PreferredMove {
        field: EditField::TraitPlaysWithBackToGoal,
        label: "Plays With Back To Goal",
        requires_hidden_information: false,
        native_key: "PMbg",
    },
    PreferredMove {
        field: EditField::TraitPossessesLongFlatThrow,
        label: "Possesses Long Flat Throw",
        requires_hidden_information: false,
        native_key: "PMlf",
    },
    PreferredMove {
        field: EditField::TraitStopsPlay,
        label: "Stops Play",
        requires_hidden_information: false,
        native_key: "PMst",
    },
    PreferredMove {
        field: EditField::TraitTriesFirstTimeShots,
        label: "Tries First Time Shots",
        requires_hidden_information: false,
        native_key: "PMft",
    },
    PreferredMove {
        field: EditField::TraitUsesLongThrowToStartCounterAttacks,
        label: "Uses Long Throw To Start Counter Attacks",
        requires_hidden_information: false,
        native_key: "PMul",
    },
    PreferredMove {
        field: EditField::TraitRefrainsFromTakingLongShots,
        label: "Refrains From Taking Long Shots",
        requires_hidden_information: false,
        native_key: "PMrf",
    },
    PreferredMove {
        field: EditField::TraitPenaltyBoxPlayer,
        label: "Penalty Box Player",
        requires_hidden_information: false,
        native_key: "PMbp",
    },
    PreferredMove {
        field: EditField::TraitCutsInsideFromLeftWing,
        label: "Cuts Inside From Left Wing",
        requires_hidden_information: false,
        native_key: "PMcl",
    },
    PreferredMove {
        field: EditField::TraitCutsInsideFromRightWing,
        label: "Cuts Inside From Right Wing",
        requires_hidden_information: false,
        native_key: "PMcr",
    },
    PreferredMove {
        field: EditField::TraitCrossesEarly,
        label: "Crosses Early",
        requires_hidden_information: false,
        native_key: "PMce",
    },
    PreferredMove {
        field: EditField::TraitBringBallOutOfDefence,
        label: "Bring Ball Out of Defence",
        requires_hidden_information: false,
        native_key: "PMbb",
    },
    PreferredMove {
        field: EditField::TraitLikesBallPlayedIntoFeet,
        label: "Likes Ball Played Into Feet",
        requires_hidden_information: false,
        native_key: "PMb2",
    },
    PreferredMove {
        field: EditField::TraitUsesOutsideOfFoot,
        label: "Uses Outside Of Foot",
        requires_hidden_information: false,
        native_key: "PMoo",
    },
    PreferredMove {
        field: EditField::TraitWindsUpOpponents,
        label: "Winds Up Opponents",
        requires_hidden_information: false,
        native_key: "PMWu",
    },
    PreferredMove {
        field: EditField::TraitMovesBallToRightFootBeforeDribbleAttempt,
        label: "Moves Ball To Right Foot Before Dribble Attempt",
        requires_hidden_information: false,
        native_key: "PMMR",
    },
    PreferredMove {
        field: EditField::TraitMovesBallToLeftFootBeforeDribbleAttempt,
        label: "Moves Ball To Left Foot Before Dribble Attempt",
        requires_hidden_information: false,
        native_key: "PMML",
    },
    PreferredMove {
        field: EditField::TraitTriesTricks,
        label: "Tries Tricks",
        requires_hidden_information: false,
        native_key: "PMtt",
    },
    PreferredMove {
        field: EditField::TraitGetsCrowdGoing,
        label: "Gets Crowd Going",
        requires_hidden_information: false,
        native_key: "PMGc",
    },
    PreferredMove {
        field: EditField::TraitLikesToBeatOpponentRepeatedly,
        label: "Likes To Beat Opponent Repeatedly",
        requires_hidden_information: false,
        native_key: "PMBM",
    },
    PreferredMove {
        field: EditField::TraitPlaysBallWithFeet,
        label: "Plays Ball With Feet",
        requires_hidden_information: false,
        native_key: "PMpf",
    },
    PreferredMove {
        field: EditField::TraitDemandsToTakeFreeKicks,
        label: "Demands to Take Free Kicks",
        requires_hidden_information: true,
        native_key: "PMdf",
    },
    PreferredMove {
        field: EditField::TraitDemandsToTakePenalties,
        label: "Demands to Take Penalties",
        requires_hidden_information: true,
        native_key: "PMdp",
    },
];

pub fn for_field(field: EditField) -> Option<&'static PreferredMove> {
    FIELDS.iter().find(|entry| entry.field == field)
}

/// Closed trusted-adapter lookup only. No request accepts a native key and no
/// field outside this finite enum map can select a native property.
pub fn native_key(field: EditField) -> Option<&'static str> {
    for_field(field).map(|entry| entry.native_key)
}
