//! Admission of roster captures from an authenticated, identified game.
//!
//! The transport must obtain peer PID/UID from the operating system and verify
//! the expected game image itself. Fields reported by a client are not proof of
//! its identity. This module accepts no client-supplied data-source label and
//! never turns an ordinary file import into live game data.
use crate::{model::MAX_IMPORT_BYTES, ClubFinances, Error, Player, Result, Snapshot, Source};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{fmt, io::Read};

pub const PROTOCOL: u32 = 1;
pub const MAX_FRAME_BYTES: usize = MAX_IMPORT_BYTES + 16 * 1024;
pub const MAX_CAPTURE_AGE_SECONDS: i64 = 60;
pub const MAX_CLOCK_LEAD_SECONDS: i64 = 5;
pub const GAME_BUNDLE_ID: &str = "com.SportsInteractive.FootballManager27";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GameIdentity {
    pub bundle_id: String,
    pub build: String,
    pub architecture: Architecture,
    pub store: GameStore,
    pub image_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Architecture {
    #[serde(rename = "arm64")]
    Arm64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GameStore {
    Steam,
}

impl GameIdentity {
    fn validate(&self) -> Result<()> {
        if self.bundle_id != GAME_BUNDLE_ID
            || !self.build.starts_with("27.")
            || self.build.len() > 48
            || !self
                .build
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
            || !lower_hex(&self.image_sha256, 64)
        {
            return invalid("Oyun kimliği, sürümü veya dosya parmak izi geçersiz.");
        }
        Ok(())
    }
}

/// These values must come from the local socket's OS peer credentials, not JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedPeer {
    pub process_id: u32,
    pub user_id: u32,
}

/// Unknown player fields and an unavailable persistent career identity remain
/// absent. They are never filled with invented values or a session-as-career ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LiveRoster {
    pub club: String,
    pub season: String,
    pub captured_at: String,
    #[serde(default)]
    pub career_id: Option<String>,
    pub game_date: String,
    pub players: Vec<Player>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finances: Option<ClubFinances>,
}

impl LiveRoster {
    fn validate_fields(&self) -> Result<()> {
        if self.game_date.is_empty() {
            return invalid("Canlı kadro için gerçek oyun tarihi gerekli.");
        }
        // Reuse the exact existing roster checks. This temporary value is only
        // a structural validator, never imported/persisted or given live origin.
        Snapshot {
            schema_version: 1,
            club: self.club.clone(),
            season: self.season.clone(),
            captured_at: self.captured_at.clone(),
            source: Source::Manual,
            players: self.players.clone(),
            career_id: self.career_id.clone(),
            game_date: Some(self.game_date.clone()),
            finances: self.finances.clone(),
        }
        .validate()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    protocol: u32,
    session_id: String,
    token: String,
    sequence: u64,
    process_id: u32,
    game: GameIdentity,
    roster: LiveRoster,
}

/// Constructed only after session, peer, game, freshness and roster validation.
/// A successful admission still needs an atomic Store replacement by its caller.
pub struct ValidatedCapture {
    game: GameIdentity,
    roster: LiveRoster,
    process_id: u32,
    session_id: String,
    sequence: u64,
}

impl ValidatedCapture {
    pub fn game(&self) -> &GameIdentity {
        &self.game
    }

    pub fn roster(&self) -> &LiveRoster {
        &self.roster
    }

    pub fn process_id(&self) -> u32 {
        self.process_id
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn into_roster(self) -> LiveRoster {
        self.roster
    }

    /// Assign game origin only after admission. Persist with `Store::replace`
    /// inside `LiveSession::ingest` so a failed commit does not advance it.
    pub fn into_snapshot(self) -> Snapshot {
        let roster = self.roster;
        Snapshot {
            schema_version: 1,
            club: roster.club,
            season: roster.season,
            captured_at: roster.captured_at,
            source: Source::Live,
            players: roster.players,
            career_id: roster.career_id,
            game_date: Some(roster.game_date),
            finances: roster.finances,
        }
    }
}

impl fmt::Debug for ValidatedCapture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ValidatedCapture")
            .field("game", &self.game)
            .field("process_id", &self.process_id)
            .field("sequence", &self.sequence)
            .field("player_count", &self.roster.players.len())
            .finish_non_exhaustive()
    }
}

/// A fresh guard is required for each launched game/session. The owner must
/// serialize ingress and call persistence inside `ingest`'s callback.
pub struct LiveSession {
    expected_game: GameIdentity,
    expected_peer: ObservedPeer,
    session_id: String,
    token: String,
    last_sequence: u64,
    last_captured_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for LiveSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LiveSession")
            .field("expected_game", &self.expected_game)
            .field("expected_peer", &self.expected_peer)
            .field("last_sequence", &self.last_sequence)
            .field("token", &"[redacted]")
            .finish_non_exhaustive()
    }
}

impl LiveSession {
    pub fn new(
        expected_game: GameIdentity,
        expected_peer: ObservedPeer,
        session_id: String,
        token: String,
    ) -> Result<Self> {
        expected_game.validate()?;
        if expected_peer.process_id == 0 || !lower_hex(&session_id, 32) || !lower_hex(&token, 64) {
            return invalid("Canlı bağlantı oturumu oluşturulamadı.");
        }
        Ok(Self {
            expected_game,
            expected_peer,
            session_id,
            token,
            last_sequence: 0,
            last_captured_at: None,
        })
    }

    pub fn last_sequence(&self) -> u64 {
        self.last_sequence
    }

    /// Admission is synchronous: a failed validation or persistence callback
    /// does not consume the sequence, so a failed transaction can be retried.
    /// The callback must use Store::replace with `capture.into_snapshot()`;
    /// Store::import deliberately rejects live-source claims in files.
    pub fn ingest<T>(
        &mut self,
        json: &[u8],
        peer: ObservedPeer,
        now: DateTime<Utc>,
        persist: impl FnOnce(ValidatedCapture) -> Result<T>,
    ) -> Result<T> {
        if json.is_empty() || json.len() > MAX_FRAME_BYTES {
            return invalid("Canlı kadro mesajının boyutu geçersiz.");
        }
        if peer != self.expected_peer {
            return invalid("Canlı veri beklenen oyun sürecinden gelmiyor.");
        }
        let envelope: Envelope = serde_json::from_slice(json)
            .map_err(|_| Error::Invalid("Canlı kadro mesajı geçersiz.".into()))?;
        if envelope.protocol != PROTOCOL
            || !equal_secret(&envelope.session_id, &self.session_id)
            || !equal_secret(&envelope.token, &self.token)
            || envelope.process_id != self.expected_peer.process_id
        {
            return invalid("Canlı bağlantı doğrulanamadı.");
        }
        envelope.game.validate()?;
        if envelope.game != self.expected_game {
            return invalid("Canlı veri farklı oyun sürümü veya dosyasına ait.");
        }
        if envelope.sequence <= self.last_sequence {
            return invalid("Eski veya yinelenen canlı kadro mesajı reddedildi.");
        }
        let captured_at = DateTime::parse_from_rfc3339(&envelope.roster.captured_at)
            .map_err(|_| Error::Invalid("Canlı veri zamanı geçersiz.".into()))?
            .with_timezone(&Utc);
        if captured_at < now - Duration::seconds(MAX_CAPTURE_AGE_SECONDS)
            || captured_at > now + Duration::seconds(MAX_CLOCK_LEAD_SECONDS)
            || self
                .last_captured_at
                .is_some_and(|previous| captured_at < previous)
        {
            return invalid("Canlı kadro verisi güncel değil.");
        }
        envelope.roster.validate_fields()?;
        let sequence = envelope.sequence;
        let result = persist(ValidatedCapture {
            game: envelope.game,
            roster: envelope.roster,
            process_id: envelope.process_id,
            session_id: envelope.session_id,
            sequence,
        })?;
        self.last_sequence = sequence;
        self.last_captured_at = Some(captured_at);
        Ok(result)
    }
}

/// Reads one exact length-prefixed frame without consuming the next frame.
/// Network callers must also enforce their own connection/read deadline.
pub fn read_frame(reader: &mut impl Read) -> Result<Vec<u8>> {
    let mut length = [0u8; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return invalid("Canlı kadro çerçevesinin boyutu geçersiz.");
    }
    let mut bytes = vec![0u8; length];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn lower_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn equal_secret(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |difference, (left, right)| difference | (left ^ right))
            == 0
}

fn invalid<T>(message: &str) -> Result<T> {
    Err(Error::Invalid(message.into()))
}
