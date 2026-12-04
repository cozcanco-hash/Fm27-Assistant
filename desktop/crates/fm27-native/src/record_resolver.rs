//! Private passive record identity diagnosis for one admitted in-process build.
//! The caller supplies fresh internal observations after the existing exact
//! game/plugin SHA gate, never request-provided addresses, PIDs or layouts.
//! Nothing here calls a game function or enables SourceLive/gameplay writes.
//!
//! Primary static evidence: native-model/write-interface-20261107.md, bounded
//! passive Person table section. SDK ABI: mach/mach_vm.h, mach/vm_region.h,
//! mach/mach_init.h and mach-o/{dyld.h,loader.h}. Foreign strings and records
//! are copied with Mach, never dereferenced. The 5s deadline is cooperative
//! between bounded system operations, not a kernel/scheduler preemption claim.
//! Private field evidence: native-model/player-private-fields-20261107.json.
//! The diagnostic report never admits data. A separate opaque typed batch can
//! fill snapshot fields only after image verification, two-pass native guards,
//! and an exact match to fresh internally captured observations. It provides
//! no gameplay write or record-lifetime capability.

use crate::preferred_moves::{PassiveObservation, PassiveProfile};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const NATIVE_SHA: &str = "774cacde63567fd3901c47719e7a6ed94cc3a0a62e9b94989dcac6b4890ec0e1";
const NATIVE_SIZE: u64 = 192_253_504;
const PASSIVE_NATIVE_SHA: &str = "eaaecdabeedb9fa6085b63e9709bc62ef1386e1e6346454a2d4c18fe4409e790";
const PASSIVE_NATIVE_SIZE: u64 = 193_975_920;
const UUID: [u8; 16] = [
    0xf5, 0x3e, 0xad, 0x40, 0xbd, 0x51, 0x30, 0x7f, 0x9b, 0xd8, 0xba, 0x24, 0x57, 0x7b, 0xf2, 0xaf,
];
const BYTE_LIMIT: u64 = 2 * 1024 * 1024;
const TIME_LIMIT: Duration = Duration::from_secs(5);
const MAX_READ: usize = 64 * 1024;
const MAX_PLAYERS: usize = 128;
const MAX_ROWS: u64 = 1_000_000;
const MAX_IMAGES: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ObservedPlayer {
    pub(crate) uid: u32,
    pub(crate) index: u32,
    pub(crate) condition: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NativeFileIdentity {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl NativeFileIdentity {
    #[cfg(unix)]
    fn metadata(value: &std::fs::Metadata) -> Result<Self, String> {
        use std::os::unix::fs::MetadataExt;
        if !value.is_file() {
            return Err("Expected a regular native image file".into());
        }
        Ok(Self {
            device: value.dev(),
            inode: value.ino(),
            size: value.len(),
            modified: (value.mtime(), value.mtime_nsec()),
            changed: (value.ctime(), value.ctime_nsec()),
        })
    }

    #[cfg(not(unix))]
    fn metadata(_: &std::fs::Metadata) -> Result<Self, String> {
        Err("Native file identity requires the admitted Unix host".into())
    }

    fn at(path: &Path) -> Result<Self, String> {
        let metadata =
            std::fs::symlink_metadata(path).map_err(|_| "Native image metadata is unavailable")?;
        if metadata.file_type().is_symlink() {
            return Err("Native image path must not be a symlink".into());
        }
        Self::metadata(&metadata)
    }
}

/// This seal is constructed from the current process's canonical plugin and
/// exact streamed file hash. It cannot be supplied over a serialized request.
#[derive(Clone, Debug)]
pub(crate) struct VerifiedNativeImage {
    path: PathBuf,
    identity: NativeFileIdentity,
}

impl VerifiedNativeImage {
    pub(crate) fn current() -> Result<Self, String> {
        if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return Err("Verified native images require the admitted ARM64 macOS host".into());
        }
        let executable = std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .map_err(|_| "Cannot resolve the current game executable")?;
        let path = executable
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid current game bundle path")?
            .join("PlugIns/game_plugin.bundle/Contents/MacOS/game_plugin");
        if std::fs::canonicalize(&path).map_err(|_| "Cannot resolve the canonical native plugin")?
            != path
        {
            return Err("Expected the exact canonical native plugin path".into());
        }
        Self::verify_file(path, NATIVE_SIZE, NATIVE_SHA)
    }

    fn verify_file(path: PathBuf, size: u64, sha256: &str) -> Result<Self, String> {
        let before = NativeFileIdentity::at(&path)?;
        if before.size != size {
            return Err("Native plugin size differs from the pinned image".into());
        }
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        // Protect the open itself in addition to canonical path checks.
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(0x100); // SDK O_NOFOLLOW
        }
        let mut file = options
            .open(&path)
            .map_err(|_| "Cannot open the native plugin for verification")?;
        if NativeFileIdentity::metadata(
            &file.metadata().map_err(|_| "Native file metadata failed")?,
        )? != before
        {
            return Err("Native image changed before hashing".into());
        }
        let hash = hash_stream(&mut file, size)?;
        if hash != sha256
            || NativeFileIdentity::at(&path)? != before
            || NativeFileIdentity::metadata(
                &file.metadata().map_err(|_| "Native file metadata failed")?,
            )? != before
        {
            return Err("Native image hash or identity changed during verification".into());
        }
        Ok(Self {
            path,
            identity: before,
        })
    }

    pub(crate) fn unchanged(&self) -> Result<(), String> {
        if std::fs::canonicalize(&self.path)
            .map_err(|_| "Verified native image path is unavailable")?
            != self.path
            || NativeFileIdentity::at(&self.path)? != self.identity
        {
            return Err("Verified native image identity changed; results discarded".into());
        }
        Ok(())
    }

    /// Returns only the verified current-process image base. This is internal
    /// address-resolution evidence, not native execution or mutation authority.
    /// Native edits additionally require the engine's own callback scope.
    pub(crate) fn loaded_base(&self) -> Result<u64, String> {
        self.unchanged()?;
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        let result = mac::loaded_base(&self.path);
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        let result = Err("Native image lookup requires the admitted ARM64 macOS host".into());
        self.unchanged()?;
        result
    }
}

fn hash_stream(input: impl Read, expected: u64) -> Result<String, String> {
    let started = Instant::now();
    hash_stream_checked(input, expected, || {
        if started.elapsed() >= TIME_LIMIT {
            return Err("Native image hashing reached its cooperative 5s deadline".into());
        }
        Ok(())
    })
}

fn hash_stream_checked(
    input: impl Read,
    expected: u64,
    mut check_deadline: impl FnMut() -> Result<(), String>,
) -> Result<String, String> {
    // The clock is checked around each bounded read and hash operation. This
    // cannot preempt a blocked filesystem/kernel operation; it rejects the
    // result immediately after control returns if the deadline was crossed.
    check_deadline()?;
    let mut input = input.take(expected.checked_add(1).ok_or("Native hash size overflow")?);
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        check_deadline()?;
        let count = input
            .read(&mut buffer)
            .map_err(|_| "Cannot stream the native image hash")?;
        check_deadline()?;
        if count == 0 {
            break;
        }
        total = add(total, count as u64)?;
        if total > expected {
            return Err("Native image exceeds its pinned hash size".into());
        }
        hash.update(&buffer[..count]);
        check_deadline()?;
    }
    if total != expected {
        return Err("Native image ended before its pinned hash size".into());
    }
    check_deadline()?;
    let digest = format!("{:x}", hash.finalize());
    check_deadline()?;
    Ok(digest)
}

#[derive(Debug)]
struct ValidatedPrivateRow {
    uid: u32,
    anchored: bool,
    readings: PrivateReadings,
}

/// Passive read-only seal for the verified 27.1.1.2511875 `game_plugin` image.
/// Distinct from `VerifiedNativeImage` so C++ write/engine-queue modules stay
/// strictly fail-closed unless their own RVAs are independently verified.
#[derive(Clone, Debug)]
pub(crate) struct VerifiedPassiveImage {
    path: PathBuf,
    identity: NativeFileIdentity,
}

impl VerifiedPassiveImage {
    pub(crate) fn current() -> Result<Self, String> {
        if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return Err(
                "Verified passive native images require the admitted ARM64 macOS host".into(),
            );
        }
        let executable = std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .map_err(|_| "Cannot resolve the current game executable")?;
        let path = executable
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid current game bundle path")?
            .join("PlugIns/game_plugin.bundle/Contents/MacOS/game_plugin");
        if std::fs::canonicalize(&path).map_err(|_| "Cannot resolve the canonical native plugin")?
            != path
        {
            return Err("Expected the exact canonical native plugin path".into());
        }
        let seal = VerifiedNativeImage::verify_file(path, PASSIVE_NATIVE_SIZE, PASSIVE_NATIVE_SHA)?;
        Ok(Self {
            path: seal.path,
            identity: seal.identity,
        })
    }

    #[cfg(test)]
    fn verify_file(path: PathBuf, size: u64, sha256: &str) -> Result<Self, String> {
        let seal = VerifiedNativeImage::verify_file(path, size, sha256)?;
        Ok(Self {
            path: seal.path,
            identity: seal.identity,
        })
    }

    pub(crate) fn unchanged(&self) -> Result<(), String> {
        if std::fs::canonicalize(&self.path)
            .map_err(|_| "Verified passive native image path is unavailable")?
            != self.path
            || NativeFileIdentity::at(&self.path)? != self.identity
        {
            return Err("Verified passive native image identity changed; results discarded".into());
        }
        Ok(())
    }
}

/// Not serializable/deserializable: raw pointers, image seals and observation
/// bindings stay inside the native capture lifecycle owned by the caller.
#[derive(Debug)]
pub(crate) struct ValidatedPrivateBatch {
    image: VerifiedPassiveImage,
    observations: Vec<ObservedPlayer>,
    rows: Vec<ValidatedPrivateRow>,
}

impl ValidatedPrivateBatch {
    pub(crate) fn merge(
        &self,
        current: &[ObservedPlayer],
        roster: &mut Value,
    ) -> Result<(), String> {
        observations(current)?;
        if self.observations != current || self.rows.len() != current.len() {
            return Err("Fresh player observations differ from the validated native batch".into());
        }
        self.image.unchanged()?;
        let players = roster
            .get("players")
            .and_then(Value::as_array)
            .filter(|players| players.len() == current.len())
            .ok_or("Snapshot roster does not match the validated player list")?;
        for (player, expected) in players.iter().zip(current) {
            if player.get("id").and_then(Value::as_u64) != Some(u64::from(expected.uid))
                || observed_condition(player)? != expected.condition
            {
                return Err("Snapshot player UID/order/Condition changed before merge".into());
            }
        }
        let mut staged = roster.clone();
        let players = staged
            .get_mut("players")
            .and_then(Value::as_array_mut)
            .ok_or("Invalid staged player list")?;
        for ((player, expected), row) in players.iter_mut().zip(current).zip(&self.rows) {
            if row.uid != expected.uid {
                return Err("Native batch row identity does not match its observations".into());
            }
            if !row.anchored {
                continue;
            }
            merge_readings(player, &row.readings)?;
        }
        self.image.unchanged()?;
        *roster = staged;
        Ok(())
    }
}

fn observed_condition(player: &Value) -> Result<Option<u8>, String> {
    player
        .get("condition")
        .filter(|value| !value.is_null())
        .map(|value| {
            value
                .as_u64()
                .filter(|value| *value <= 100)
                .map(|value| value as u8)
                .ok_or_else(|| "Snapshot Condition is malformed".into())
        })
        .transpose()
}

fn fill_known(fields: &mut Map<String, Value>, key: &str, value: Option<u8>) -> Result<(), String> {
    if let Some(value) = value {
        if fields
            .get(key)
            .is_some_and(|old| !old.is_null() && old.as_u64() != Some(u64::from(value)))
        {
            return Err(format!(
                "Native snapshot field {key} contradicts a known observation"
            ));
        }
        fields.insert(key.into(), Value::from(value));
    }
    Ok(())
}

fn merge_readings(player: &mut Value, values: &PrivateReadings) -> Result<(), String> {
    let fields = player
        .as_object_mut()
        .ok_or("Snapshot player is not an object")?;
    fill_known(fields, "currentAbility", values.current_ability.normalized)?;
    fill_known(
        fields,
        "potentialAbility",
        values.potential_ability.normalized,
    )?;
    merge_preferred_moves(fields, &values.preferred_moves)?;
    let hidden = &values.hidden;
    let personality = &values.personality;
    let values = [
        ("consistency", hidden.consistency.normalized),
        ("dirtiness", hidden.dirtiness.normalized),
        ("importantMatches", hidden.important_matches.normalized),
        ("injuryProneness", hidden.injury_proneness.normalized),
        ("versatility", hidden.versatility.normalized),
        ("adaptability", personality.adaptability.normalized),
        ("ambition", personality.ambition.normalized),
        ("loyalty", personality.loyalty.normalized),
        ("pressure", personality.pressure.normalized),
        ("professionalism", personality.professionalism.normalized),
        ("sportsmanship", personality.sportsmanship.normalized),
        ("temperament", personality.temperament.normalized),
        ("controversy", personality.controversy.normalized),
    ];
    if values.iter().any(|(_, value)| value.is_some()) {
        let target = fields.entry("hiddenAttributes").or_insert(Value::Null);
        if target.is_null() {
            *target = Value::Object(Map::new());
        }
        let target = target
            .as_object_mut()
            .ok_or("Snapshot hidden attributes are malformed")?;
        for (key, value) in values {
            fill_known(target, key, value)?;
        }
    }
    Ok(())
}

fn merge_preferred_moves(
    fields: &mut Map<String, Value>,
    readings: &PassiveObservation,
) -> Result<(), String> {
    if readings.values().len() != 61 {
        return Err("Passive preferred move observation is incomplete".into());
    }
    let target = fields
        .entry("preferredMoves")
        .or_insert_with(|| Value::Object(Map::new()));
    let target = target
        .as_object_mut()
        .ok_or("Snapshot preferred moves are not a Boolean map")?;
    if target.len() > 61
        || target
            .iter()
            .any(|(key, value)| !readings.values().contains_key(key) || !value.is_boolean())
    {
        return Err(
            "Snapshot preferred moves contain unsupported keys or non-Boolean values".into(),
        );
    }
    for (key, observed) in readings.values() {
        if target
            .get(key)
            .is_some_and(|old| old.as_bool() != Some(*observed))
        {
            return Err(
                "Passive preferred move contradicts an existing known Boolean observation".into(),
            );
        }
        target.insert(key.clone(), Value::Bool(*observed));
    }
    Ok(())
}

pub(crate) fn read_private(
    image: &VerifiedPassiveImage,
    values: &[ObservedPlayer],
) -> Result<ValidatedPrivateBatch, String> {
    image.unchanged()?;
    let report = resolve(&image.path, values)?;
    image.unchanged()?;
    batch_from_report(image.clone(), values, report)
}

/// Independent acknowledgement for the one ordinary, permission-gated update
/// supported by the game edit adapter. This only copies native memory; it is
/// never a setter and does not reuse Bindings.Set's optimistic managed cache.
pub(crate) fn read_keep_history(
    image: &VerifiedPassiveImage,
    observed: ObservedPlayer,
) -> Result<bool, String> {
    if !observed.condition.is_some_and(|value| value > 0) {
        return Err("A positive independent player identity anchor is required".into());
    }
    image.unchanged()?;
    let report = resolve(&image.path, &[observed])?;
    image.unchanged()?;
    let row = report
        .players
        .first()
        .ok_or("Missing native player acknowledgement")?;
    if !report.two_pass_samples_identical
        || !row.passive_record_identity_verified
        || row.uid != observed.uid
        || row.index != observed.index
    {
        return Err("Native history acknowledgement does not match the requested player".into());
    }
    Ok(row.keep_history_after_retirement)
}

fn batch_from_report(
    image: VerifiedPassiveImage,
    values: &[ObservedPlayer],
    report: Report,
) -> Result<ValidatedPrivateBatch, String> {
    observations(values)?;
    if !report.two_pass_samples_identical || report.players.len() != values.len() {
        return Err("The native batch did not complete its full two-pass guards".into());
    }
    let rows = report
        .players
        .into_iter()
        .zip(values)
        .map(|(row, expected)| {
            if row.uid != expected.uid
                || row.index != expected.index
                || row.observed_condition != expected.condition
                || row.passive_record_identity_verified != expected.condition.is_some_and(|v| v > 0)
            {
                return Err("The native batch does not bind the original observation list".into());
            }
            Ok(ValidatedPrivateRow {
                uid: row.uid,
                anchored: row.passive_record_identity_verified,
                readings: row.private_readings,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(ValidatedPrivateBatch {
        image,
        observations: values.to_vec(),
        rows,
    })
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Layout {
    build: &'static str,
    manager_slot: u64,
    mode_byte: u64,
    manager_vptr: u64,
    manager_type_info: u64,
    fast_begin: u64,
    fallback_header: u64,
    person_vptr: u64,
    player_vptr: u64,
    player_type_info: u64,
    delta_before_person_vptr: u64,
    required_delta: i64,
    getter_slot: u64,
    getter_target: u64,
    uid_in_person: u64,
    history_flags_in_person: u64,
    condition_in_player: u64,
    private_readings: PrivateLayout,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivateLayout {
    current_ability: u64,
    potential_ability: u64,
    hidden: HiddenLayout,
    personality: PersonalityLayout,
    preferred_moves: PreferredMovesLayout,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreferredMovesLayout {
    value: u64,
    getter_slot: u64,
    getter_target: u64,
    getter_bytes: usize,
    selector_target: u64,
    selector_bytes: usize,
    disclosure_target: u64,
    disclosure_bytes: usize,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct HiddenLayout {
    scale_flag: u64,
    consistency: u64,
    dirtiness: u64,
    important_matches: u64,
    injury_proneness: u64,
    versatility: u64,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonalityLayout {
    adaptability: u64,
    ambition: u64,
    loyalty: u64,
    pressure: u64,
    professionalism: u64,
    sportsmanship: u64,
    temperament: u64,
    controversy: u64,
    delta_before_person_vptr: [u64; 8],
    required_delta: i64,
}

const LAYOUT: Layout = Layout {
    build: "27.1.1.2511875",
    manager_slot: 0x57b2f20,
    mode_byte: 0x57b3680,
    manager_vptr: 0x567de38,
    manager_type_info: 0x567f4d8,
    fast_begin: 0x68,
    fallback_header: 0x88,
    person_vptr: 0x5666c00,
    player_vptr: 0x5665368,
    player_type_info: 0x566b2e0,
    delta_before_person_vptr: 0x6f0,
    required_delta: -0x388,
    getter_slot: 0x6e0,
    getter_target: 0xd71a54,
    uid_in_person: 0xc,
    // Native ordinary KeepHistoryAfterRetirement consumer and reader use
    // bit27 of N+0x18. See ordinary-write-20261107; no raw store is admitted.
    history_flags_in_person: 0x18,
    condition_in_player: 0x254,
    private_readings: PrivateLayout {
        current_ability: 0x25c,
        potential_ability: 0x25e,
        hidden: HiddenLayout {
            scale_flag: 0x270,
            consistency: 0x183,
            dirtiness: 0x180,
            important_matches: 0x186,
            injury_proneness: 0x187,
            versatility: 0x188,
        },
        personality: PersonalityLayout {
            adaptability: 0x2b8,
            ambition: 0x2b9,
            loyalty: 0x2ba,
            pressure: 0x2bb,
            professionalism: 0x2bc,
            sportsmanship: 0x2bd,
            temperament: 0x2be,
            controversy: 0x2bf,
            // Corresponding to the field order above. Each word converts
            // the regular Person subobject N to AP=N-0x110=P+0x278.
            delta_before_person_vptr: [0x590, 0x598, 0x5b0, 0x5b8, 0x5c0, 0x5c8, 0x5d0, 0x5a0],
            required_delta: -0x110,
        },
        preferred_moves: PreferredMovesLayout {
            value: 0x308,
            getter_slot: 0x510,
            getter_target: 0xd2ebec,
            getter_bytes: 20,
            selector_target: 0x1508ae4,
            selector_bytes: 1920,
            disclosure_target: 0x1520638,
            disclosure_bytes: 924,
        },
    },
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct I16Reading {
    raw: i16,
    normalized: Option<u8>,
    raw_outside_expected_range: bool,
}

impl I16Reading {
    fn ability(raw: i16) -> Self {
        let ordinary = (1..=200).contains(&raw);
        Self {
            raw,
            normalized: ordinary.then_some(raw as u8),
            raw_outside_expected_range: !ordinary,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct I8Reading {
    raw: i8,
    normalized: Option<u8>,
    raw_outside_expected_range: bool,
}

impl I8Reading {
    fn direct(raw: i8) -> Self {
        let ordinary = (1..=20).contains(&raw);
        Self {
            raw,
            normalized: ordinary.then_some(raw as u8),
            raw_outside_expected_range: !ordinary,
        }
    }

    fn hidden(raw: i8, flag: i8) -> Self {
        if flag >= 0 {
            return Self::direct(raw);
        }
        // Exact positive-value native rounding. Zero/negative and values
        // outside the ordinary scaled domain stay unknown in diagnostics;
        // the native clamp is not evidence of a valid stored value.
        let ordinary = (1..=100).contains(&raw);
        Self {
            raw,
            normalized: ordinary.then(|| ((i16::from(raw) + 2) / 5).clamp(1, 20) as u8),
            raw_outside_expected_range: !ordinary,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct HiddenReadings {
    scale_flag: i8,
    consistency: I8Reading,
    dirtiness: I8Reading,
    important_matches: I8Reading,
    injury_proneness: I8Reading,
    versatility: I8Reading,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonalityReadings {
    adaptability: I8Reading,
    ambition: I8Reading,
    loyalty: I8Reading,
    pressure: I8Reading,
    professionalism: I8Reading,
    sportsmanship: I8Reading,
    temperament: I8Reading,
    controversy: I8Reading,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivateReadings {
    diagnostic_only: bool,
    independently_observed_values_verified: bool,
    current_ability: I16Reading,
    potential_ability: I16Reading,
    hidden: HiddenReadings,
    personality: PersonalityReadings,
    // This proof/raw bitset remains internal; only the61 finite Boolean
    // observations can enter the atomically validated Snapshot merge.
    #[serde(skip_serializing)]
    preferred_moves: PassiveObservation,
}

fn add(address: u64, offset: u64) -> Result<u64, String> {
    address
        .checked_add(offset)
        .ok_or_else(|| "Record address overflow".into())
}
fn pointer(address: u64) -> Result<u64, String> {
    if address == 0 || !address.is_multiple_of(8) {
        return Err("Null or unaligned record pointer".into());
    }
    Ok(address)
}
fn address_hex<S: Serializer>(address: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format!("0x{address:x}"))
}
fn normalized(raw: i16) -> Option<u8> {
    (raw >= 0).then(|| ((i32::from(raw) + 50) / 100).clamp(1, 100) as u8)
}

trait Memory {
    fn read(&mut self, address: u64, out: &mut [u8]) -> Result<usize, String>;
    fn mapped(&mut self, address: u64, size: u64) -> Result<(), String>;
    fn readable_prefix(&mut self, address: u64, maximum: usize) -> Result<usize, String> {
        self.mapped(address, 1)?;
        Ok(maximum.min(1))
    }
}

struct Reader<M> {
    memory: M,
    started: Instant,
    limit: u64,
    time_limit: Duration,
    bytes: u64,
    calls: u64,
    mapping_checks: u64,
}
impl<M: Memory> Reader<M> {
    fn new(memory: M) -> Self {
        Self {
            memory,
            started: Instant::now(),
            limit: BYTE_LIMIT,
            time_limit: TIME_LIMIT,
            bytes: 0,
            calls: 0,
            mapping_checks: 0,
        }
    }
    fn check(&self) -> Result<(), String> {
        if self.limit > BYTE_LIMIT || self.time_limit > TIME_LIMIT {
            return Err("Unsupported passive diagnostic budget".into());
        }
        if self.started.elapsed() >= self.time_limit {
            return Err("Passive record diagnosis reached its time budget".into());
        }
        Ok(())
    }
    fn mapped(&mut self, address: u64, size: u64) -> Result<(), String> {
        self.check()?;
        if address == 0 || size == 0 {
            return Err("Empty passive record span".into());
        }
        add(address, size)?;
        self.mapping_checks += 1;
        self.memory.mapped(address, size)?;
        self.check()
    }
    fn bytes(&mut self, address: u64, size: usize) -> Result<Vec<u8>, String> {
        self.check()?;
        if size == 0 || size > MAX_READ {
            return Err("Unsupported passive read size".into());
        }
        let next = add(self.bytes, size as u64)?;
        if next > self.limit {
            return Err("Passive record diagnosis reached its byte budget".into());
        }
        self.mapped(address, size as u64)?;
        let mut out = vec![0; size];
        self.bytes = next;
        self.calls += 1;
        if self.memory.read(address, &mut out)? != size {
            return Err("Short passive record read; results discarded".into());
        }
        self.check()?;
        Ok(out)
    }
    fn prefix(&mut self, address: u64, maximum: usize) -> Result<Vec<u8>, String> {
        self.check()?;
        if address == 0 || maximum == 0 || maximum > MAX_READ {
            return Err("Invalid passive prefix read bounds".into());
        }
        self.mapping_checks += 1;
        let length = self.memory.readable_prefix(address, maximum)?;
        if length == 0 || length > maximum {
            return Err("Unsupported passive prefix span".into());
        }
        // bytes() rechecks the actual span immediately before the strict
        // Mach copy. Mapping changes and short reads remain fatal.
        self.bytes(address, length)
    }
    fn u64(&mut self, address: u64) -> Result<u64, String> {
        Ok(u64::from_le_bytes(
            self.bytes(address, 8)?
                .try_into()
                .map_err(|_| "Invalid u64 read")?,
        ))
    }
    fn u32(&mut self, address: u64) -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            self.bytes(address, 4)?
                .try_into()
                .map_err(|_| "Invalid u32 read")?,
        ))
    }
    fn i16(&mut self, address: u64) -> Result<i16, String> {
        Ok(i16::from_le_bytes(
            self.bytes(address, 2)?
                .try_into()
                .map_err(|_| "Invalid i16 read")?,
        ))
    }
    fn i8(&mut self, address: u64) -> Result<i8, String> {
        Ok(i8::from_le_bytes([self.bytes(address, 1)?[0]]))
    }
}

fn image_path<M: Memory>(reader: &mut Reader<M>, address: u64) -> Result<Vec<u8>, String> {
    if address == 0 {
        return Err("Missing dyld image name".into());
    }
    let mut out = Vec::new();
    while out.len() < 4096 {
        let bytes = reader.prefix(add(address, out.len() as u64)?, (4096 - out.len()).min(128))?;
        if let Some(end) = bytes.iter().position(|&value| value == 0) {
            out.extend_from_slice(&bytes[..end]);
            return Ok(out);
        }
        out.extend_from_slice(&bytes);
    }
    Err("Loaded image path exceeds passive bounds".into())
}

fn private_readings<M: Memory>(
    reader: &mut Reader<M>,
    player: u64,
    layout: PrivateLayout,
    preferred_move_profile: &PassiveProfile,
) -> Result<PrivateReadings, String> {
    let flag = reader.i8(add(player, layout.hidden.scale_flag)?)?;
    let hidden = |reader: &mut Reader<M>, offset| {
        reader
            .i8(add(player, offset)?)
            .map(|raw| I8Reading::hidden(raw, flag))
    };
    let personality =
        |reader: &mut Reader<M>, offset| reader.i8(add(player, offset)?).map(I8Reading::direct);
    Ok(PrivateReadings {
        diagnostic_only: true,
        independently_observed_values_verified: false,
        current_ability: I16Reading::ability(reader.i16(add(player, layout.current_ability)?)?),
        potential_ability: I16Reading::ability(reader.i16(add(player, layout.potential_ability)?)?),
        hidden: HiddenReadings {
            scale_flag: flag,
            consistency: hidden(reader, layout.hidden.consistency)?,
            dirtiness: hidden(reader, layout.hidden.dirtiness)?,
            important_matches: hidden(reader, layout.hidden.important_matches)?,
            injury_proneness: hidden(reader, layout.hidden.injury_proneness)?,
            versatility: hidden(reader, layout.hidden.versatility)?,
        },
        personality: PersonalityReadings {
            adaptability: personality(reader, layout.personality.adaptability)?,
            ambition: personality(reader, layout.personality.ambition)?,
            loyalty: personality(reader, layout.personality.loyalty)?,
            pressure: personality(reader, layout.personality.pressure)?,
            professionalism: personality(reader, layout.personality.professionalism)?,
            sportsmanship: personality(reader, layout.personality.sportsmanship)?,
            temperament: personality(reader, layout.personality.temperament)?,
            controversy: personality(reader, layout.personality.controversy)?,
        },
        preferred_moves: preferred_move_profile
            .observe(reader.u64(add(player, layout.preferred_moves.value)?)?)?,
    })
}

fn observations(values: &[ObservedPlayer]) -> Result<(), String> {
    if values.is_empty() || values.len() > MAX_PLAYERS {
        return Err("Expected 1-128 fresh internal player observations".into());
    }
    for (i, p) in values.iter().enumerate() {
        if p.uid == 0
            || p.uid > i32::MAX as u32
            || u64::from(p.index) >= MAX_ROWS
            || p.condition.is_some_and(|v| v > 100)
            || values[..i]
                .iter()
                .any(|v| v.uid == p.uid || v.index == p.index)
        {
            return Err("Invalid, duplicate or unsupported internal player observation".into());
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct Sample {
    mode: u8,
    manager: u64,
    manager_vptr: u64,
    vector_header: u64,
    begin: u64,
    end: u64,
    personality_vbase_words: [i64; 8],
    rows: Vec<Row>,
}
#[derive(Debug, PartialEq, Eq)]
struct Row {
    slot: u64,
    person: u64,
    person_vptr: u64,
    delta: i64,
    player: u64,
    player_vptr: u64,
    uid: u32,
    history_flags: u64,
    raw: i16,
    mapped: Option<u8>,
    private_readings: PrivateReadings,
}

fn table_header<M: Memory>(
    reader: &mut Reader<M>,
    vptr: u64,
    top: i64,
    ti: u64,
) -> Result<(), String> {
    let at = vptr
        .checked_sub(16)
        .ok_or("Invalid vtable header address")?;
    let actual_top = reader.u64(at)? as i64;
    let actual_ti = reader.u64(add(at, 8)?)?;
    if actual_top != top || actual_ti != ti {
        return Err(format!("Concrete native header mismatch at 0x{vptr:x}: top={actual_top}, type=0x{actual_ti:x}; expected top={top}, type=0x{ti:x}"));
    }
    Ok(())
}

fn sample<M: Memory>(
    reader: &mut Reader<M>,
    base: u64,
    layout: Layout,
    values: &[ObservedPlayer],
) -> Result<Sample, String> {
    let manager = pointer(reader.u64(add(base, layout.manager_slot)?)?)?;
    let mode = reader.bytes(add(base, layout.mode_byte)?, 1)?[0];
    let manager_vptr = reader.u64(manager)?;
    if manager_vptr != add(base, layout.manager_vptr)? {
        return Err(format!(
            "Person database manager vptr mismatch: actual=0x{manager_vptr:x}, expected=0x{:x}",
            add(base, layout.manager_vptr)?
        ));
    }
    table_header(
        reader,
        manager_vptr,
        0,
        add(base, layout.manager_type_info)?,
    )?;
    // Native mode zero rechecks FAST bounds immediately before its row load.
    // A fallback count never authorizes an out-of-bounds fast-vector read.
    let vector_header = if mode & 1 == 0 {
        add(manager, layout.fast_begin)?
    } else {
        pointer(reader.u64(add(manager, layout.fallback_header)?)?)?
    };
    let begin = pointer(reader.u64(vector_header)?)?;
    let end = pointer(reader.u64(add(vector_header, 8)?)?)?;
    let size = end
        .checked_sub(begin)
        .ok_or("Native vector end precedes begin")?;
    if size == 0 || !size.is_multiple_of(8) || size / 8 > MAX_ROWS {
        return Err("Unsupported native Person vector bounds".into());
    }
    reader.mapped(begin, size)?;
    // These are shared pinned read-only vtable words, not per-record pointers.
    // Only the eight independently established words are interpreted.
    let mut personality_vbase_words = [0; 8];
    let person_vptr = add(base, layout.person_vptr)?;
    for (word, offset) in personality_vbase_words
        .iter_mut()
        .zip(layout.private_readings.personality.delta_before_person_vptr)
    {
        *word = reader.u64(
            person_vptr
                .checked_sub(offset)
                .ok_or("Invalid personality vbase word address")?,
        )? as i64;
        if *word != -0x110 || *word != layout.private_readings.personality.required_delta {
            return Err("Native personality conversion word mismatch".into());
        }
    }
    let moves = layout.private_readings.preferred_moves;
    if moves != LAYOUT.private_readings.preferred_moves
        || reader.u64(add(add(base, layout.player_vptr)?, moves.getter_slot)?)?
            != add(base, moves.getter_target)?
    {
        return Err(
            "Passive preferred move layout/getter slot differs from its exact source".into(),
        );
    }
    let preferred_move_profile = PassiveProfile::verify(
        moves.value,
        &reader.bytes(add(base, moves.getter_target)?, moves.getter_bytes)?,
        &reader.bytes(add(base, moves.selector_target)?, moves.selector_bytes)?,
        &reader.bytes(add(base, moves.disclosure_target)?, moves.disclosure_bytes)?,
    )?;
    let mut rows = Vec::with_capacity(values.len());
    for p in values {
        if u64::from(p.index) >= size / 8 {
            return Err("Internal player index exceeds the selected native vector".into());
        }
        let slot = add(
            begin,
            u64::from(p.index)
                .checked_mul(8)
                .ok_or("Native row index overflow")?,
        )?;
        let person = pointer(reader.u64(slot)?)?;
        let person_vptr = reader.u64(person)?;
        if person_vptr != add(base, layout.person_vptr)? {
            return Err(format!(
                "Unsupported Person profile for UID {}: vptr=0x{person_vptr:x}, expected=0x{:x}",
                p.uid,
                add(base, layout.person_vptr)?
            ));
        }
        table_header(
            reader,
            person_vptr,
            layout.required_delta,
            add(base, layout.player_type_info)?,
        )?;
        let delta = reader.u64(
            person_vptr
                .checked_sub(layout.delta_before_person_vptr)
                .ok_or("Invalid native vbase word")?,
        )? as i64;
        if delta != -0x388 || delta != layout.required_delta {
            return Err("Native Player conversion delta mismatch".into());
        }
        if reader.u64(add(person_vptr, layout.getter_slot)?)? != add(base, layout.getter_target)? {
            return Err("Native Player conversion slot mismatch".into());
        }
        let player = pointer(
            person
                .checked_add_signed(delta)
                .ok_or("Native Player address overflow")?,
        )?;
        let player_vptr = reader.u64(player)?;
        if player_vptr != add(base, layout.player_vptr)? {
            return Err(format!("Native Player primary vptr mismatch for UID {}: actual=0x{player_vptr:x}, expected=0x{:x}",p.uid,add(base,layout.player_vptr)?));
        }
        table_header(reader, player_vptr, 0, add(base, layout.player_type_info)?)?;
        let uid = reader.u32(add(person, layout.uid_in_person)?)?;
        if uid != p.uid {
            return Err("Native record UID does not match the fresh owned observation".into());
        }
        let history_flags = reader.u64(add(person, layout.history_flags_in_person)?)?;
        let raw = reader.i16(add(player, layout.condition_in_player)?)?;
        let mapped = normalized(raw);
        if let Some(expected) = p.condition.filter(|v| *v > 0) {
            // This range is a conservative diagnostic anchor gate, not a
            // claimed setter constraint or maximum of the stored integer.
            if !(0..=10000).contains(&raw) || mapped != Some(expected) {
                return Err("Native Condition cannot anchor the fresh positive observation".into());
            }
        }
        let private_readings = private_readings(
            reader,
            player,
            layout.private_readings,
            &preferred_move_profile,
        )?;
        rows.push(Row {
            slot,
            person,
            person_vptr,
            delta,
            player,
            player_vptr,
            uid,
            history_flags,
            raw,
            mapped,
            private_readings,
        });
    }
    Ok(Sample {
        mode,
        manager,
        manager_vptr,
        vector_header,
        begin,
        end,
        personality_vbase_words,
        rows,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    diagnostic_only: bool,
    read_only: bool,
    source_live_eligible: bool,
    write_capability: bool,
    passive_record_identity_verified: bool,
    status: &'static str,
    required_native_sha256: &'static str,
    native_hash_verified_here: bool,
    image_uuid: &'static str,
    #[serde(serialize_with = "address_hex")]
    image_header: u64,
    #[serde(serialize_with = "address_hex")]
    manager: u64,
    mode_byte: u8,
    selected_vector_rows: u64,
    layout: Layout,
    two_pass_samples_identical: bool,
    personality_vbase_words: [i64; 8],
    lifetime_or_edit_ownership_verified: bool,
    requested_bytes: u64,
    read_calls: u64,
    mapping_checks: u64,
    byte_limit: u64,
    time_limit_ms: u64,
    elapsed_ms: u64,
    players: Vec<PlayerReport>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlayerReport {
    uid: u32,
    index: u32,
    observed_condition: Option<u8>,
    raw_condition: i16,
    mapped_condition: Option<u8>,
    raw_outside_expected_ordinary_range: bool,
    passive_record_identity_verified: bool,
    keep_history_after_retirement: bool,
    private_readings: PrivateReadings,
    status: &'static str,
    #[serde(serialize_with = "address_hex")]
    person_address: u64,
    #[serde(serialize_with = "address_hex")]
    player_address: u64,
}

fn records<M: Memory>(
    reader: &mut Reader<M>,
    base: u64,
    layout: Layout,
    values: &[ObservedPlayer],
) -> Result<Report, String> {
    observations(values)?;
    let before = sample(reader, base, layout, values)?;
    let after = sample(reader, base, layout, values)?;
    if before != after {
        return Err(
            "Native manager/vector/slot/type/UID/Condition/private field changed; results discarded".into(),
        );
    }
    let players: Vec<_> = after
        .rows
        .iter()
        .zip(values)
        .map(|(row, p)| {
            let anchored = p.condition.is_some_and(|v| v > 0);
            PlayerReport {
                uid: p.uid,
                index: p.index,
                observed_condition: p.condition,
                raw_condition: row.raw,
                mapped_condition: row.mapped,
                raw_outside_expected_ordinary_range: !(0..=10000).contains(&row.raw),
                passive_record_identity_verified: anchored,
                keep_history_after_retirement: row.history_flags & (1 << 27) != 0,
                private_readings: row.private_readings.clone(),
                status: if anchored {
                    "passive_identity_and_condition_matched"
                } else {
                    "identity_only_missing_positive_condition_anchor"
                },
                person_address: row.person,
                player_address: row.player,
            }
        })
        .collect();
    let verified = players.iter().all(|p| p.passive_record_identity_verified);
    Ok(Report {
        diagnostic_only: true,
        read_only: true,
        source_live_eligible: false,
        write_capability: false,
        passive_record_identity_verified: verified,
        status: if verified {
            "passive_record_identity_matched"
        } else {
            "identity_only_or_missing_condition_anchors"
        },
        required_native_sha256: PASSIVE_NATIVE_SHA,
        native_hash_verified_here: false,
        image_uuid: "f53ead40bd51307f9bd8ba24577bf2af",
        image_header: base,
        manager: after.manager,
        mode_byte: after.mode,
        selected_vector_rows: (after.end - after.begin) / 8,
        layout,
        two_pass_samples_identical: true,
        personality_vbase_words: after.personality_vbase_words,
        lifetime_or_edit_ownership_verified: false,
        requested_bytes: reader.bytes,
        read_calls: reader.calls,
        mapping_checks: reader.mapping_checks,
        byte_limit: BYTE_LIMIT,
        time_limit_ms: 5000,
        elapsed_ms: reader.started.elapsed().as_millis() as u64,
        players,
    })
}

fn image_commands(bytes: &[u8]) -> Result<(), String> {
    let mut at = 0usize;
    let mut uuid = None;
    let mut text = None;
    for _ in 0..32 {
        let command = bytes
            .get(at..at.checked_add(8).ok_or("Image command overflow")?)
            .ok_or("Short image command")?;
        let kind = u32::from_le_bytes(command[..4].try_into().map_err(|_| "Image command kind")?);
        let size =
            u32::from_le_bytes(command[4..].try_into().map_err(|_| "Image command size")?) as usize;
        if size < 8 || !size.is_multiple_of(8) {
            return Err("Unsupported loaded image command size".into());
        }
        let end = at.checked_add(size).ok_or("Image command span overflow")?;
        let command = bytes
            .get(at..end)
            .ok_or("Loaded image commands exceed bounds")?;
        if kind == 0x1b {
            if size != 24 || uuid.is_some() {
                return Err("Unsupported loaded image UUID command".into());
            }
            uuid = Some(command[8..24].to_vec());
        }
        if kind == 0x19 && command.get(8..24) == Some(b"__TEXT\0\0\0\0\0\0\0\0\0\0") {
            if size < 72 || text.is_some() {
                return Err("Unsupported loaded text segment".into());
            }
            let vm = u64::from_le_bytes(command[24..32].try_into().map_err(|_| "Text vmaddr")?);
            let fileoff =
                u64::from_le_bytes(command[40..48].try_into().map_err(|_| "Text fileoff")?);
            text = Some((vm, fileoff));
        }
        at = end;
    }
    if at != bytes.len() || uuid.as_deref() != Some(UUID.as_slice()) || text != Some((0, 0)) {
        return Err("Loaded native UUID/text geometry does not match the pinned image".into());
    }
    Ok(())
}

/// Canonical path must already have passed the caller's full universal-file SHA
/// gate. This function verifies loaded header/UUID identity, not the full hash.
pub(crate) fn resolve(plugin: &Path, values: &[ObservedPlayer]) -> Result<Report, String> {
    observations(values)?;
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        mac::resolve(plugin, values)
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        let _ = plugin;
        Err("Passive record resolution supports only the admitted ARM64 macOS build".into())
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod mac {
    use super::*;
    use std::{
        ffi::{c_char, c_void},
        os::unix::fs::MetadataExt,
    };
    #[link(name = "System")]
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn mach_vm_region(
            task: u32,
            address: *mut u64,
            size: *mut u64,
            flavor: i32,
            info: *mut i32,
            count: *mut u32,
            object: *mut u32,
        ) -> i32;
        fn mach_vm_read_overwrite(
            task: u32,
            address: u64,
            size: u64,
            data: u64,
            out: *mut u64,
        ) -> i32;
        fn mach_port_deallocate(task: u32, object: u32) -> i32;
        fn _dyld_image_count() -> u32;
        fn _dyld_get_image_header(index: u32) -> *const c_void;
        fn _dyld_get_image_name(index: u32) -> *const c_char;
    }
    struct SelfMemory(u32);
    impl SelfMemory {
        fn region_end(&self, address: u64, length: u64) -> Result<u64, String> {
            let mut found = address;
            let mut size = 0;
            let mut info = [0i32; 9];
            let mut count = 9;
            let mut object = 0;
            let code = unsafe {
                mach_vm_region(
                    self.0,
                    &mut found,
                    &mut size,
                    9,
                    info.as_mut_ptr(),
                    &mut count,
                    &mut object,
                )
            };
            if object != 0 && unsafe { mach_port_deallocate(self.0, object) } != 0 {
                return Err("Mach region port release failed".into());
            }
            if code != 0
                || count != 9
                || ![0, 1].contains(&info[3])
                || ![0, 1].contains(&info[4])
                || size == 0
                || info[0] & !7 != 0
                || info[0] & 1 == 0
                || found > address
                || add(address, length)? > add(found, size)?
            {
                return Err(format!("Passive mapping rejected at 0x{address:x} span {length}: code={code}, count={count}, region=0x{found:x}+0x{size:x}, protection=0x{:x}, shared={}, reserved={}",info[0],info[3],info[4]));
            }
            // Reserved/shared dyld cache regions can still be readable. This
            // targeted self-read requires the kernel's READ permission; it
            // neither scans regions nor changes protection or reservation.
            add(found, size)
        }
    }
    impl Memory for SelfMemory {
        fn mapped(&mut self, address: u64, length: u64) -> Result<(), String> {
            self.region_end(address, length).map(|_| ())
        }
        fn readable_prefix(&mut self, address: u64, maximum: usize) -> Result<usize, String> {
            let end = self.region_end(address, 1)?;
            usize::try_from((end - address).min(maximum as u64))
                .map_err(|_| "Unsupported passive region prefix".into())
        }
        fn read(&mut self, address: u64, out: &mut [u8]) -> Result<usize, String> {
            let mut size = 0;
            let code = unsafe {
                mach_vm_read_overwrite(
                    self.0,
                    address,
                    out.len() as u64,
                    out.as_mut_ptr() as usize as u64,
                    &mut size,
                )
            };
            if code != 0 {
                return Err(format!(
                    "Passive Mach read failed ({code}); results discarded"
                ));
            }
            usize::try_from(size).map_err(|_| "Unsupported Mach read length".into())
        }
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Image {
        count: u32,
        index: u32,
        header: u64,
        name: u64,
    }
    fn locate<M: Memory>(reader: &mut Reader<M>, expected: &[u8]) -> Result<Image, String> {
        let count = unsafe { _dyld_image_count() };
        if count == 0 || count > MAX_IMAGES {
            return Err(format!(
                "Unsupported loaded-image count ({count}); limit {MAX_IMAGES}"
            ));
        }
        let mut found = None;
        for index in 0..count {
            reader.check()?;
            let name = unsafe { _dyld_get_image_name(index) } as usize as u64;
            let header = unsafe { _dyld_get_image_header(index) } as usize as u64;
            if header == 0 {
                return Err("Loaded images changed during passive lookup".into());
            }
            if image_path(reader, name)
                .map_err(|error| format!("Loaded image path {index}/{count}: {error}"))?
                == expected
            {
                if found.is_some() {
                    return Err("Ambiguous loaded native image".into());
                }
                found = Some(Image {
                    count,
                    index,
                    header: pointer(header)?,
                    name,
                });
            }
        }
        if unsafe { _dyld_image_count() } != count {
            return Err("Loaded images changed during passive lookup".into());
        }
        found.ok_or_else(|| "Canonical native plugin is not loaded".into())
    }
    fn verify_image<M: Memory>(reader: &mut Reader<M>, image: Image) -> Result<(), String> {
        let h = reader.bytes(image.header, 32)?;
        let values: Vec<_> = h
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| u32::from_le_bytes(*v))
            .collect();
        if values != [0xfeedfacf, 0x100000c, 0, 8, 32, 4528, 8487045, 0] {
            return Err("Loaded native Mach-O header differs from the pinned build".into());
        }
        image_commands(&reader.bytes(add(image.header, 32)?, 4528)?)
    }
    fn file_identity(path: &Path) -> Result<(u64, u64, u64, i64, i64), String> {
        let metadata =
            std::fs::metadata(path).map_err(|_| "Native plugin metadata is unavailable")?;
        if !metadata.is_file() || metadata.len() != PASSIVE_NATIVE_SIZE {
            return Err("Unsupported native plugin file identity".into());
        }
        Ok((
            metadata.dev(),
            metadata.ino(),
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
        ))
    }
    pub(super) fn loaded_base(plugin: &Path) -> Result<u64, String> {
        let task = unsafe { mach_task_self_ };
        if task == 0 {
            return Err("Mach task-self is unavailable".into());
        }
        let mut reader = Reader::new(SelfMemory(task));
        let image = locate(&mut reader, plugin.as_os_str().as_encoded_bytes())?;
        verify_image(&mut reader, image)?;
        if locate(&mut reader, plugin.as_os_str().as_encoded_bytes())? != image {
            return Err("Loaded native image changed during verification".into());
        }
        verify_image(&mut reader, image)?;
        reader.check()?;
        Ok(image.header)
    }

    pub(super) fn resolve(plugin: &Path, values: &[ObservedPlayer]) -> Result<Report, String> {
        let task = unsafe { mach_task_self_ };
        if task == 0 {
            return Err("Mach task-self is unavailable".into());
        }
        let mut reader = Reader::new(SelfMemory(task));
        let canonical = std::fs::canonicalize(plugin)
            .map_err(|_| "Native plugin canonical path is unavailable")?;
        if canonical != plugin || plugin.file_name().is_none_or(|n| n != "game_plugin") {
            return Err("Expected the exact canonical native plugin path".into());
        }
        let file = file_identity(plugin)?;
        let image = locate(&mut reader, plugin.as_os_str().as_encoded_bytes())?;
        verify_image(&mut reader, image)
            .map_err(|error| format!("Loaded native header: {error}"))?;
        let mut report = records(&mut reader, image.header, LAYOUT, values).map_err(|error| {
            format!(
                "Passive Person table at image 0x{:x}: {error}",
                image.header
            )
        })?;
        if locate(&mut reader, plugin.as_os_str().as_encoded_bytes())? != image {
            return Err("Loaded native image changed; results discarded".into());
        }
        verify_image(&mut reader, image)?;
        if file_identity(plugin)? != file {
            return Err("Native plugin file changed; results discarded".into());
        }
        reader.check()?;
        report.requested_bytes = reader.bytes;
        report.read_calls = reader.calls;
        report.mapping_checks = reader.mapping_checks;
        report.elapsed_ms = reader.started.elapsed().as_millis() as u64;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    const ABC_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

    struct TestImage {
        seal: VerifiedPassiveImage,
    }
    impl TestImage {
        fn new() -> Self {
            use std::io::Write;
            let path = std::env::temp_dir().join(format!(
                "fm27-native-image-fixture-{}-{}",
                std::process::id(),
                NEXT_FILE.fetch_add(1, Ordering::Relaxed)
            ));
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
                .unwrap();
            file.write_all(b"abc").unwrap();
            drop(file);
            let path = std::fs::canonicalize(path).unwrap();
            Self {
                seal: VerifiedPassiveImage::verify_file(path, 3, ABC_SHA).unwrap(),
            }
        }
    }
    impl Drop for TestImage {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.seal.path);
        }
    }
    const BASE: u64 = 0x100000000;
    const MANAGER: u64 = 0x200000000;
    const VECTOR: u64 = 0x200001000;
    const PLAYER: u64 = 0x300000000;
    const PERSON: u64 = PLAYER + 0x388;
    struct Fixture {
        bytes: BTreeMap<u64, u8>,
        phase: usize,
        change: Option<(u64, Vec<u8>)>,
        short: bool,
    }
    impl Fixture {
        fn set(&mut self, a: u64, b: &[u8]) {
            for (i, &v) in b.iter().enumerate() {
                self.bytes.insert(a + i as u64, v);
            }
        }
        fn u64(&mut self, a: u64, v: u64) {
            self.set(a, &v.to_le_bytes());
        }
        fn new() -> Self {
            let mut f = Self {
                bytes: BTreeMap::new(),
                phase: 0,
                change: None,
                short: false,
            };
            // Independent field fixture: shifted reads see actual zero bytes,
            // rather than passing because a sparse fixture denies the read.
            f.set(PLAYER, &[0; 1024]);
            let moves = LAYOUT.private_readings.preferred_moves;
            f.set(
                BASE + moves.getter_target,
                include_bytes!("../tests/fixtures/preferred-move-getter.raw"),
            );
            f.set(
                BASE + moves.selector_target,
                include_bytes!("../tests/fixtures/preferred-move-selector.raw"),
            );
            f.set(
                BASE + moves.disclosure_target,
                include_bytes!("../tests/fixtures/preferred-move-disclosure.raw"),
            );
            f.u64(
                BASE + LAYOUT.player_vptr + moves.getter_slot,
                BASE + moves.getter_target,
            );
            f.u64(BASE + LAYOUT.manager_slot, MANAGER);
            f.set(BASE + LAYOUT.mode_byte, &[0]);
            f.u64(MANAGER, BASE + LAYOUT.manager_vptr);
            f.u64(MANAGER + 0x68, VECTOR);
            f.u64(MANAGER + 0x70, VECTOR + 16);
            f.u64(MANAGER + 0x88, VECTOR + 0x100);
            f.u64(VECTOR + 0x100, VECTOR);
            f.u64(VECTOR + 0x108, VECTOR + 16);
            f.u64(VECTOR, PERSON);
            f.u64(VECTOR + 8, PERSON);
            for (vt, top, ti) in [
                (LAYOUT.manager_vptr, 0, LAYOUT.manager_type_info),
                (LAYOUT.person_vptr, -904, LAYOUT.player_type_info),
                (LAYOUT.player_vptr, 0, LAYOUT.player_type_info),
            ] {
                f.u64(BASE + vt - 16, top as u64);
                f.u64(BASE + vt - 8, BASE + ti);
            }
            f.u64(PERSON, BASE + LAYOUT.person_vptr);
            f.u64(PLAYER, BASE + LAYOUT.player_vptr);
            f.u64(BASE + LAYOUT.person_vptr - 0x6f0, (-904i64) as u64);
            f.u64(
                BASE + LAYOUT.person_vptr + 0x6e0,
                BASE + LAYOUT.getter_target,
            );
            f.set(PERSON + 0xc, &13158205u32.to_le_bytes());
            f.set(PLAYER + 0x254, &8700i16.to_le_bytes());
            // Literal addresses/offsets and distinct values keep the fixture
            // independent of the descriptor consumed by the reader.
            for rva in [
                0x5666670, 0x5666668, 0x5666650, 0x5666648, 0x5666640, 0x5666638, 0x5666630,
                0x5666660,
            ] {
                f.u64(BASE + rva, (-0x110i64) as u64);
            }
            f.set(PLAYER + 0x25c, &150i16.to_le_bytes());
            f.set(PLAYER + 0x25e, &175i16.to_le_bytes());
            for (offset, raw) in [
                (0x270, 0),
                (0x183, 13),
                (0x180, 7),
                (0x186, 15),
                (0x187, 8),
                (0x188, 14),
                (0x2b8, 9),
                (0x2b9, 11),
                (0x2ba, 12),
                (0x2bb, 10),
                (0x2bc, 16),
                (0x2bd, 17),
                (0x2be, 18),
                (0x2bf, 6),
            ] {
                f.set(PLAYER + offset, &[raw]);
            }
            f
        }
    }
    impl Memory for Fixture {
        fn mapped(&mut self, a: u64, n: u64) -> Result<(), String> {
            if a == 0 || a.checked_add(n).is_none() {
                Err("fixture mapping".into())
            } else {
                Ok(())
            }
        }
        fn read(&mut self, a: u64, out: &mut [u8]) -> Result<usize, String> {
            if a == BASE + LAYOUT.manager_slot {
                self.phase += 1;
                if self.phase == 2 {
                    if let Some((at, bytes)) = self.change.take() {
                        self.set(at, &bytes);
                    }
                }
            }
            for (i, v) in out.iter_mut().enumerate() {
                *v = *self
                    .bytes
                    .get(&(a + i as u64))
                    .ok_or("fixture unreadable")?;
            }
            Ok(out.len() - usize::from(self.short))
        }
    }
    fn observed(condition: Option<u8>) -> [ObservedPlayer; 1] {
        [ObservedPlayer {
            uid: 13158205,
            index: 0,
            condition,
        }]
    }
    fn run(f: Fixture, layout: Layout, values: &[ObservedPlayer]) -> Result<Report, String> {
        records(&mut Reader::new(f), BASE, layout, values)
    }

    #[test]
    fn ordinary_history_acknowledgement_is_independent_and_rejects_changing_records() {
        let mut fixture = Fixture::new();
        // Literal storage location/bit from the game's native reader and
        // ordinary update consumer, independent of the layout descriptor.
        fixture.u64(PERSON + 0x18, (1u64 << 27) | 0x1234);
        assert!(
            run(fixture, LAYOUT, &observed(Some(87))).unwrap().players[0]
                .keep_history_after_retirement
        );
        let mut shifted = LAYOUT;
        shifted.history_flags_in_person += 8;
        let mut fixture = Fixture::new();
        fixture.u64(PERSON + 0x18, 1u64 << 27);
        assert!(
            !run(fixture, shifted, &observed(Some(87))).unwrap().players[0]
                .keep_history_after_retirement
        );
        let mut fixture = Fixture::new();
        fixture.change = Some((PERSON + 0x18, (1u64 << 27).to_le_bytes().to_vec()));
        assert!(run(fixture, LAYOUT, &observed(Some(87))).is_err());
    }

    fn roster(values: &[ObservedPlayer]) -> Value {
        json!({"players":values.iter().map(|value|json!({
            "id":value.uid,"condition":value.condition,"name":"fixture",
            "currentAbility":null,"potentialAbility":null,"hiddenAttributes":{}
        })).collect::<Vec<_>>(),"unrelated":{"keep":true}})
    }

    fn fixture_batch(
        image: &TestImage,
        fixture: Fixture,
        values: &[ObservedPlayer],
    ) -> ValidatedPrivateBatch {
        batch_from_report(
            image.seal.clone(),
            values,
            run(fixture, LAYOUT, values).unwrap(),
        )
        .unwrap()
    }

    fn two_players(second_condition: Option<u8>) -> (Fixture, [ObservedPlayer; 2]) {
        let mut fixture = Fixture::new();
        let second = PLAYER + 0x1000;
        let bytes: Vec<_> = (0..1024).map(|i| fixture.bytes[&(PLAYER + i)]).collect();
        fixture.set(second, &bytes);
        fixture.u64(VECTOR + 8, second + 0x388);
        fixture.set(second + 0x394, &99u32.to_le_bytes());
        let raw = second_condition.map_or(-1, |value| i16::from(value) * 100);
        fixture.set(second + 0x254, &raw.to_le_bytes());
        (
            fixture,
            [
                observed(Some(87))[0],
                ObservedPlayer {
                    uid: 99,
                    index: 1,
                    condition: second_condition,
                },
            ],
        )
    }

    #[test]
    fn image_seal_requires_exact_stream_size_hash_and_unchanged_file_identity() {
        assert_eq!(hash_stream(&b"abc"[..], 3).unwrap(), ABC_SHA);
        assert!(hash_stream(&b"ab"[..], 3).is_err());
        assert!(hash_stream(&b"abcd"[..], 3).is_err());
        assert!(hash_stream(&b"abc"[..], u64::MAX).is_err());
        let image = TestImage::new();
        assert!(VerifiedNativeImage::verify_file(image.seal.path.clone(), 4, ABC_SHA).is_err());
        assert!(VerifiedNativeImage::verify_file(image.seal.path.clone(), 3, NATIVE_SHA).is_err());
        image.seal.unchanged().unwrap();
        std::fs::write(&image.seal.path, b"changed fixture").unwrap();
        assert!(image.seal.unchanged().is_err());
    }

    #[test]
    fn native_hash_deadline_rejects_expired_input_without_sleep_or_an_extra_read() {
        use std::cell::Cell;
        struct ClockRead<'a> {
            bytes: &'a [u8],
            clock: &'a Cell<u64>,
            reads: &'a Cell<usize>,
        }
        impl Read for ClockRead<'_> {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                assert!(out.len() <= 64 * 1024);
                self.reads.set(self.reads.get() + 1);
                let count = self.bytes.read(out)?;
                // Stand in for a slow kernel read without sleeping: the
                // returned bytes are valid but its deadline has elapsed.
                self.clock.set(self.clock.get() + 1);
                Ok(count)
            }
        }
        for initial in [0, 1] {
            let clock = Cell::new(initial);
            let reads = Cell::new(0);
            let bytes = [0; 64 * 1024 + 1];
            let input = ClockRead {
                bytes: &bytes,
                clock: &clock,
                reads: &reads,
            };
            assert!(hash_stream_checked(input, bytes.len() as u64, || {
                if clock.get() >= 1 {
                    Err("fixture hash deadline".into())
                } else {
                    Ok(())
                }
            })
            .is_err());
            assert_eq!(reads.get(), usize::from(initial == 0));
        }
    }

    #[test]
    fn typed_merge_fills_only_bound_normalized_fields_and_preserves_other_data() {
        let image = TestImage::new();
        let values = observed(Some(87));
        let batch = fixture_batch(&image, Fixture::new(), &values);
        let mut snapshot = roster(&values);
        snapshot["players"][0]["currentAbility"] = json!(150);
        snapshot["players"][0]["hiddenAttributes"]["consistency"] = json!(13);
        batch.merge(&values, &mut snapshot).unwrap();
        assert_eq!(snapshot["players"][0]["currentAbility"], 150);
        assert_eq!(snapshot["players"][0]["potentialAbility"], 175);
        let hidden = snapshot["players"][0]["hiddenAttributes"]
            .as_object()
            .unwrap();
        assert_eq!(hidden.len(), 13);
        assert_eq!(hidden["professionalism"], 16);
        assert_eq!(snapshot["unrelated"], json!({"keep":true}));
        assert!(snapshot.get("sourceLive").is_none());
        assert!(snapshot.get("imageHeader").is_none());
        assert!(snapshot["players"][0].get("privateReadings").is_none());
    }

    #[test]
    fn typed_batch_rejects_changed_uid_index_condition_or_snapshot_list_atomically() {
        let image = TestImage::new();
        let values = observed(Some(87));
        let batch = fixture_batch(&image, Fixture::new(), &values);
        for current in [
            [ObservedPlayer {
                uid: 99,
                ..values[0]
            }],
            [ObservedPlayer {
                index: 1,
                ..values[0]
            }],
            [ObservedPlayer {
                condition: Some(86),
                ..values[0]
            }],
            [ObservedPlayer {
                condition: None,
                ..values[0]
            }],
        ] {
            let mut snapshot = roster(&values);
            let before = snapshot.clone();
            assert!(batch.merge(&current, &mut snapshot).is_err());
            assert_eq!(snapshot, before);
        }
        for malformed in [
            json!({"players":[]}),
            json!({"players":[{"id":99,"condition":87}]}),
            json!({"players":[{"id":13158205,"condition":86}]}),
            json!({"players":[{"id":13158205,"condition":"87"}]}),
            json!({"players":[{"id":13158205}]}),
            json!({"players":[{"id":13158205,"condition":87},{"id":13158205,"condition":87}]}),
        ] {
            let mut snapshot = malformed.clone();
            assert!(batch.merge(&values, &mut snapshot).is_err());
            assert_eq!(snapshot, malformed);
        }
    }

    #[test]
    fn missing_condition_skips_valid_private_values_without_rejecting_anchored_members() {
        let image = TestImage::new();
        for condition in [None, Some(0)] {
            let (fixture, values) = two_players(condition);
            let batch = fixture_batch(&image, fixture, &values);
            let mut snapshot = roster(&values);
            let unknown = snapshot["players"][1].clone();
            batch.merge(&values, &mut snapshot).unwrap();
            assert_eq!(snapshot["players"][0]["currentAbility"], 150);
            assert_eq!(snapshot["players"][1], unknown);
        }
    }

    #[test]
    fn malformed_private_values_are_ignored_in_typed_merge_without_fake_defaults() {
        let image = TestImage::new();
        let values = observed(Some(87));
        let mut fixture = Fixture::new();
        fixture.set(PLAYER + 0x25c, &(-50i16).to_le_bytes());
        fixture.set(PLAYER + 0x25e, &201i16.to_le_bytes());
        fixture.set(PLAYER + 0x183, &[0]);
        fixture.set(PLAYER + 0x270, &(-1i8).to_le_bytes());
        fixture.set(PLAYER + 0x2bc, &[127]);
        let batch = fixture_batch(&image, fixture, &values);
        let mut snapshot = roster(&values);
        batch.merge(&values, &mut snapshot).unwrap();
        let player = &snapshot["players"][0];
        assert!(player["currentAbility"].is_null());
        assert!(player["potentialAbility"].is_null());
        assert!(player["hiddenAttributes"].get("consistency").is_none());
        assert!(player["hiddenAttributes"].get("professionalism").is_none());
        assert_eq!(player["hiddenAttributes"]["adaptability"], 9);
    }

    #[test]
    fn contradictory_later_row_or_field_never_partially_updates_the_snapshot() {
        let image = TestImage::new();
        let (fixture, values) = two_players(Some(80));
        let batch = fixture_batch(&image, fixture, &values);
        for (key, value) in [
            ("currentAbility", json!(149)),
            ("potentialAbility", json!(176)),
            ("hiddenAttributes", json!({"dirtiness":8})),
            ("hiddenAttributes", json!("malformed")),
        ] {
            let mut snapshot = roster(&values);
            snapshot["players"][1][key] = value;
            let before = snapshot.clone();
            assert!(batch.merge(&values, &mut snapshot).is_err());
            assert_eq!(snapshot, before);
        }
    }

    #[test]
    fn typed_batch_rejects_native_drift_and_a_changed_verified_image() {
        let image = TestImage::new();
        let values = observed(Some(87));
        let mut fixture = Fixture::new();
        fixture.change = Some((PLAYER + 0x25c, 151i16.to_le_bytes().to_vec()));
        assert!(run(fixture, LAYOUT, &values).is_err());
        let mut report = run(Fixture::new(), LAYOUT, &values).unwrap();
        report.players[0].index = 1;
        assert!(batch_from_report(image.seal.clone(), &values, report).is_err());
        let batch = fixture_batch(&image, Fixture::new(), &values);
        std::fs::write(&image.seal.path, b"changed fixture").unwrap();
        let mut snapshot = roster(&values);
        let before = snapshot.clone();
        assert!(batch.merge(&values, &mut snapshot).is_err());
        assert_eq!(snapshot, before);
    }

    struct PathMemory {
        bytes: Vec<u8>,
        regions: Vec<(usize, usize)>,
        reads: Vec<(u64, usize)>,
        short: bool,
    }
    impl PathMemory {
        fn end(&self, address: u64) -> Result<usize, String> {
            let offset = usize::try_from(address.checked_sub(0x1000).ok_or("Path address")?)
                .map_err(|_| "Path address")?;
            self.regions
                .iter()
                .find(|&&(start, end)| start <= offset && offset < end)
                .map(|&(_, end)| end)
                .ok_or_else(|| "Unmapped fixture name".into())
        }
    }
    impl Memory for PathMemory {
        fn mapped(&mut self, address: u64, length: u64) -> Result<(), String> {
            let end = self.end(address)?;
            if add(address, length)? > 0x1000 + end as u64 {
                return Err("Fixture region tail".into());
            }
            Ok(())
        }
        fn readable_prefix(&mut self, address: u64, maximum: usize) -> Result<usize, String> {
            Ok((0x1000 + self.end(address)? as u64 - address).min(maximum as u64) as usize)
        }
        fn read(&mut self, address: u64, out: &mut [u8]) -> Result<usize, String> {
            self.mapped(address, out.len() as u64)?;
            let offset = (address - 0x1000) as usize;
            out.copy_from_slice(
                self.bytes
                    .get(offset..offset + out.len())
                    .ok_or("Fixture name span")?,
            );
            self.reads.push((address, out.len()));
            Ok(out.len() - usize::from(self.short))
        }
    }
    fn path_memory(bytes: &[u8], regions: &[(usize, usize)]) -> PathMemory {
        PathMemory {
            bytes: bytes.to_vec(),
            regions: regions.to_vec(),
            reads: vec![],
            short: false,
        }
    }

    #[test]
    fn image_path_stops_at_a_region_tail_nul_and_can_cross_readable_regions() {
        let mut reader = Reader::new(path_memory(b"abc\0", &[(0, 4)]));
        assert_eq!(image_path(&mut reader, 0x1000).unwrap(), b"abc");
        assert_eq!(reader.memory.reads, vec![(0x1000, 4)]);
        let mut reader = Reader::new(path_memory(b"abc\0", &[(0, 1), (1, 4)]));
        assert_eq!(image_path(&mut reader, 0x1000).unwrap(), b"abc");
        assert_eq!(reader.memory.reads, vec![(0x1000, 1), (0x1001, 3)]);
        let mut reader = Reader::new(path_memory(b"\0", &[(0, 1)]));
        assert_eq!(image_path(&mut reader, 0x1000).unwrap(), b"");
        assert_eq!(reader.memory.reads, vec![(0x1000, 1)]);
    }

    #[test]
    fn image_path_rejects_missing_nul_unreadable_bytes_short_reads_and_budget_exhaustion() {
        let mut reader = Reader::new(path_memory(b"abc\0", &[(0, 3)]));
        assert!(image_path(&mut reader, 0x1000).is_err());
        assert!(image_path(&mut reader, 0).is_err());
        let mut memory = path_memory(b"abc\0", &[(0, 4)]);
        memory.short = true;
        assert!(image_path(&mut Reader::new(memory), 0x1000).is_err());
        let mut reader = Reader::new(path_memory(&[b'a'; 4097], &[(0, 4097)]));
        assert!(image_path(&mut reader, 0x1000).is_err());
        assert_eq!(reader.bytes, 4096);
        let mut reader = Reader::new(path_memory(b"abc\0", &[(0, 4)]));
        reader.limit = 3;
        assert!(image_path(&mut reader, 0x1000).is_err());
        assert_eq!(reader.bytes, 0);
        let mut reader = Reader::new(path_memory(b"abc\0", &[(0, 4)]));
        reader.time_limit = Duration::ZERO;
        assert!(image_path(&mut reader, 0x1000).is_err());
    }
    #[test]
    fn exact_profile_and_both_selected_vectors_match_passively() {
        for mode in [0, 1] {
            let mut f = Fixture::new();
            f.set(BASE + LAYOUT.mode_byte, &[mode]);
            let r = run(f, LAYOUT, &observed(Some(87))).unwrap();
            assert!(r.passive_record_identity_verified);
            assert_eq!(r.players[0].player_address, PLAYER);
            assert!(!r.source_live_eligible);
            assert!(!r.write_capability);
            assert!(!r.lifetime_or_edit_ownership_verified);
        }
    }
    #[test]
    fn private_fields_match_the_independent_regular_player_fixture() {
        let r = run(Fixture::new(), LAYOUT, &observed(Some(87))).unwrap();
        let p = &r.players[0].private_readings;
        assert!(p.diagnostic_only);
        assert!(!p.independently_observed_values_verified);
        assert_eq!(
            (p.current_ability.raw, p.current_ability.normalized),
            (150, Some(150))
        );
        assert_eq!(
            (p.potential_ability.raw, p.potential_ability.normalized),
            (175, Some(175))
        );
        assert_eq!(p.hidden.scale_flag, 0);
        for (reading, raw) in [
            (&p.hidden.consistency, 13),
            (&p.hidden.dirtiness, 7),
            (&p.hidden.important_matches, 15),
            (&p.hidden.injury_proneness, 8),
            (&p.hidden.versatility, 14),
            (&p.personality.adaptability, 9),
            (&p.personality.ambition, 11),
            (&p.personality.loyalty, 12),
            (&p.personality.pressure, 10),
            (&p.personality.professionalism, 16),
            (&p.personality.sportsmanship, 17),
            (&p.personality.temperament, 18),
            (&p.personality.controversy, 6),
        ] {
            assert_eq!(reading.raw, raw);
            assert_eq!(reading.normalized, Some(raw as u8));
            assert!(!reading.raw_outside_expected_range);
        }
        assert_eq!(r.personality_vbase_words, [-0x110; 8]);
        assert!(!r.source_live_eligible);
        assert!(!r.write_capability);
    }

    #[test]
    fn passive_traits_observe_false_and_known_bits_without_publishing_raw_masks() {
        let report = run(Fixture::new(), LAYOUT, &observed(Some(87))).unwrap();
        let readings = &report.players[0].private_readings;
        assert_eq!(readings.preferred_moves.values().len(), 61);
        assert!(readings
            .preferred_moves
            .values()
            .values()
            .all(|value| !*value));
        let diagnostic = serde_json::to_value(readings).unwrap();
        assert!(diagnostic.get("preferredMoves").is_none());
        // Unknown48/49/53 are retained in two-pass guards, never keys.
        let mut fixture = Fixture::new();
        fixture.u64(
            PLAYER + 0x308,
            1 | (1u64 << 61) | (1u64 << 62) | (1u64 << 48) | (1u64 << 49) | (1u64 << 53),
        );
        let report = run(fixture, LAYOUT, &observed(Some(87))).unwrap();
        let values = report.players[0].private_readings.preferred_moves.values();
        assert_eq!(values.len(), 61);
        assert!(values["traitRunsWithBallDownLeft"]);
        assert!(!values["traitRunsWithBallDownRight"]);
        assert!(values["traitDemandsToTakeFreeKicks"]);
        assert!(values["traitDemandsToTakePenalties"]);
        assert_eq!(values.values().filter(|value| **value).count(), 3);
    }

    #[test]
    fn passive_trait_layout_code_and_all64bits_remain_exact_across_two_samples() {
        let mut shifted = LAYOUT;
        shifted.private_readings.preferred_moves.value += 1;
        assert!(run(Fixture::new(), shifted, &observed(Some(87))).is_err());
        for (at, bytes) in [
            (
                BASE + LAYOUT.private_readings.preferred_moves.getter_target,
                vec![0],
            ),
            (
                BASE + LAYOUT.private_readings.preferred_moves.selector_target,
                vec![0],
            ),
            (
                BASE + LAYOUT.private_readings.preferred_moves.disclosure_target,
                vec![0],
            ),
            (
                BASE + LAYOUT.player_vptr + LAYOUT.private_readings.preferred_moves.getter_slot,
                0u64.to_le_bytes().to_vec(),
            ),
            (PLAYER + 0x308, 1u64.to_le_bytes().to_vec()),
            (PLAYER + 0x308, (1u64 << 48).to_le_bytes().to_vec()),
        ] {
            let mut fixture = Fixture::new();
            fixture.change = Some((at, bytes));
            assert!(run(fixture, LAYOUT, &observed(Some(87))).is_err());
        }
    }

    #[test]
    fn trait_merge_is_atomic_strict_and_requires_the_positive_condition_anchor() {
        let image = TestImage::new();
        let values = observed(Some(87));
        let batch = fixture_batch(&image, Fixture::new(), &values);
        let mut snapshot = roster(&values);
        batch.merge(&values, &mut snapshot).unwrap();
        assert_eq!(
            snapshot["players"][0]["preferredMoves"]
                .as_object()
                .unwrap()
                .len(),
            61
        );
        assert_eq!(
            snapshot["players"][0]["preferredMoves"]["traitRunsWithBallDownLeft"],
            false
        );
        for invalid in [
            json!({"traitRunsWithBallDownLeft":true}),
            json!({"traitRunsWithBallDownLeft":0}),
            json!({"unknown":false}),
            Value::Null,
        ] {
            let mut snapshot = roster(&values);
            snapshot["players"][0]["preferredMoves"] = invalid;
            let before = snapshot.clone();
            assert!(batch.merge(&values, &mut snapshot).is_err());
            assert_eq!(snapshot, before);
        }
        let unanchored = observed(None);
        let batch = fixture_batch(&image, Fixture::new(), &unanchored);
        let mut snapshot = roster(&unanchored);
        batch.merge(&unanchored, &mut snapshot).unwrap();
        assert!(snapshot["players"][0].get("preferredMoves").is_none());
    }
    #[test]
    fn hidden_flag_and_five_point_rounding_use_only_positive_ordinary_values() {
        for flag in [-128i8, -1, 0, 1, 127] {
            for (raw, scaled) in [
                (1, 1),
                (2, 1),
                (3, 1),
                (7, 1),
                (8, 2),
                (12, 2),
                (13, 3),
                (20, 4),
                (97, 19),
                (98, 20),
                (100, 20),
            ] {
                let mut f = Fixture::new();
                f.set(PLAYER + 0x270, &flag.to_le_bytes());
                f.set(PLAYER + 0x183, &[raw]);
                let r = run(f, LAYOUT, &observed(Some(87))).unwrap();
                let h = &r.players[0].private_readings.hidden;
                let expected = if flag < 0 {
                    Some(scaled)
                } else {
                    (raw <= 20).then_some(raw)
                };
                assert_eq!(h.scale_flag, flag);
                assert_eq!(h.consistency.raw, raw as i8);
                assert_eq!(h.consistency.normalized, expected);
                assert_eq!(h.consistency.raw_outside_expected_range, expected.is_none());
            }
        }
    }
    #[test]
    fn malformed_private_values_keep_raw_bytes_and_never_manufacture_one() {
        for raw in [i16::MIN, -1, 0, 201, i16::MAX] {
            let mut f = Fixture::new();
            f.set(PLAYER + 0x25c, &raw.to_le_bytes());
            f.set(PLAYER + 0x25e, &raw.to_le_bytes());
            let r = run(f, LAYOUT, &observed(Some(87))).unwrap();
            for reading in [
                &r.players[0].private_readings.current_ability,
                &r.players[0].private_readings.potential_ability,
            ] {
                assert_eq!(reading.raw, raw);
                assert_eq!(reading.normalized, None);
                assert!(reading.raw_outside_expected_range);
            }
        }
        for flag in [-1i8, 0] {
            for raw in [-128i8, -1, 0, 21, 101, 127] {
                let mut f = Fixture::new();
                f.set(PLAYER + 0x270, &flag.to_le_bytes());
                f.set(PLAYER + 0x183, &raw.to_le_bytes());
                f.set(PLAYER + 0x2b8, &raw.to_le_bytes());
                let r = run(f, LAYOUT, &observed(Some(87))).unwrap();
                let p = &r.players[0].private_readings;
                if flag >= 0 || !(1..=100).contains(&raw) {
                    assert_eq!(p.hidden.consistency.normalized, None);
                    assert!(p.hidden.consistency.raw_outside_expected_range);
                }
                assert_eq!(p.hidden.consistency.raw, raw);
                assert_eq!(p.personality.adaptability.raw, raw);
                assert_eq!(p.personality.adaptability.normalized, None);
                assert!(p.personality.adaptability.raw_outside_expected_range);
            }
        }
    }
    #[test]
    fn shifted_private_fields_are_unknown_and_do_not_gain_admission() {
        let layout = Layout {
            private_readings: PrivateLayout {
                current_ability: 0x260,
                potential_ability: 0x262,
                hidden: HiddenLayout {
                    consistency: 0x184,
                    ..LAYOUT.private_readings.hidden
                },
                personality: PersonalityLayout {
                    adaptability: 0x2c0,
                    ..LAYOUT.private_readings.personality
                },
                preferred_moves: LAYOUT.private_readings.preferred_moves,
            },
            ..LAYOUT
        };
        let r = run(Fixture::new(), layout, &observed(Some(87))).unwrap();
        let p = &r.players[0].private_readings;
        assert_eq!(p.current_ability.normalized, None);
        assert_eq!(p.potential_ability.normalized, None);
        assert_eq!(p.hidden.consistency.normalized, None);
        assert_eq!(p.personality.adaptability.normalized, None);
        assert!(!p.independently_observed_values_verified);
        assert!(!r.source_live_eligible);
        assert!(!r.write_capability);
        // A plausible adjacent byte cannot be independently detected as a
        // shifted field by a range check; the pinned image/type/descriptor,
        // not a diagnostic normalization, supplies the structural evidence.
    }
    #[test]
    fn every_private_field_flag_and_vbase_mutation_discards_both_samples() {
        for (at, bytes) in [
            (PLAYER + 0x25c, 151i16.to_le_bytes().to_vec()),
            (PLAYER + 0x25e, 176i16.to_le_bytes().to_vec()),
            (PLAYER + 0x183, vec![14]),
            (PLAYER + 0x180, vec![8]),
            (PLAYER + 0x186, vec![16]),
            (PLAYER + 0x187, vec![9]),
            (PLAYER + 0x188, vec![15]),
            (PLAYER + 0x2b8, vec![10]),
            (PLAYER + 0x2b9, vec![12]),
            (PLAYER + 0x2ba, vec![13]),
            (PLAYER + 0x2bb, vec![11]),
            (PLAYER + 0x2bc, vec![17]),
            (PLAYER + 0x2bd, vec![18]),
            (PLAYER + 0x2be, vec![19]),
            (PLAYER + 0x2bf, vec![7]),
            // Flag changes from zero to positive leave every normalization
            // equal, but the selected raw flag must still match exactly.
            (PLAYER + 0x270, vec![1]),
        ] {
            let mut f = Fixture::new();
            f.change = Some((at, bytes));
            assert!(
                run(f, LAYOUT, &observed(Some(87))).is_err(),
                "address 0x{at:x}"
            );
        }
        for at in [
            0x5666670, 0x5666668, 0x5666650, 0x5666648, 0x5666640, 0x5666638, 0x5666630, 0x5666660,
        ] {
            let mut f = Fixture::new();
            f.change = Some((BASE + at, (-0x111i64).to_le_bytes().to_vec()));
            assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        }
        let mut f = Fixture::new();
        f.set(PLAYER + 0x270, &(-1i8).to_le_bytes());
        f.set(PLAYER + 0x183, &[50]);
        f.change = Some((PLAYER + 0x183, vec![51]));
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
    }
    #[test]
    fn missing_condition_stays_identity_only() {
        for v in [None, Some(0)] {
            let r = run(Fixture::new(), LAYOUT, &observed(v)).unwrap();
            assert_eq!(r.players[0].observed_condition, v);
            assert!(!r.players[0].passive_record_identity_verified);
            assert!(!r.passive_record_identity_verified);
            let mut f = Fixture::new();
            f.set(PLAYER + 0x254, &(-1i16).to_le_bytes());
            let r = run(f, LAYOUT, &observed(v)).unwrap();
            assert_eq!(r.players[0].mapped_condition, None);
            assert_eq!(r.players[0].observed_condition, v);
            assert!(!r.players[0].passive_record_identity_verified);
            assert!(!r.passive_record_identity_verified);
        }
    }

    #[test]
    fn clipping_does_not_anchor_out_of_ordinary_range() {
        let mut f = Fixture::new();
        f.set(PLAYER + 0x254, &20000i16.to_le_bytes());
        assert!(run(f, LAYOUT, &observed(Some(100))).is_err());
        let mut f = Fixture::new();
        f.set(PLAYER + 0x254, &20000i16.to_le_bytes());
        let r = run(f, LAYOUT, &observed(None)).unwrap();
        assert_eq!(r.players[0].mapped_condition, Some(100));
        assert!(r.players[0].raw_outside_expected_ordinary_range);
        assert!(!r.players[0].passive_record_identity_verified);
    }
    #[test]
    fn mixed_roster_keeps_negative_unknown_identity_separate() {
        let mut f = Fixture::new();
        let player = PLAYER + 0x1000;
        let person = player + 0x388;
        f.set(player, &[0; 1024]);
        f.u64(VECTOR + 8, person);
        f.u64(person, BASE + LAYOUT.person_vptr);
        f.u64(player, BASE + LAYOUT.player_vptr);
        f.set(person + 0xc, &99u32.to_le_bytes());
        f.set(player + 0x254, &(-1i16).to_le_bytes());
        let values = [
            observed(Some(87))[0],
            ObservedPlayer {
                uid: 99,
                index: 1,
                condition: None,
            },
        ];
        let r = run(f, LAYOUT, &values).unwrap();
        assert!(r.players[0].passive_record_identity_verified);
        assert!(!r.players[1].passive_record_identity_verified);
        assert_eq!(r.players[1].observed_condition, None);
        assert_eq!(r.players[1].mapped_condition, None);
        assert!(!r.passive_record_identity_verified);
    }
    #[test]
    fn shifted_layout_wrong_uid_type_negative_and_condition_are_rejected() {
        assert!(run(
            Fixture::new(),
            Layout {
                condition_in_player: 0x256,
                ..LAYOUT
            },
            &observed(Some(87))
        )
        .is_err());
        assert!(run(
            Fixture::new(),
            Layout {
                uid_in_person: 0x10,
                ..LAYOUT
            },
            &observed(Some(87))
        )
        .is_err());
        let mut f = Fixture::new();
        f.set(PERSON + 0xc, &99u32.to_le_bytes());
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        let mut f = Fixture::new();
        f.u64(PERSON, BASE + 0x55908e0);
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        let mut f = Fixture::new();
        f.set(PLAYER + 0x254, &(-1i16).to_le_bytes());
        assert!(run(f, LAYOUT, &observed(Some(1))).is_err());
        assert!(run(Fixture::new(), LAYOUT, &observed(Some(86))).is_err());
    }
    #[test]
    fn changed_manager_mode_vector_slot_uid_or_raw_condition_discards_results() {
        let cases = [
            (
                BASE + LAYOUT.manager_slot,
                (MANAGER + 8).to_le_bytes().to_vec(),
            ),
            (BASE + LAYOUT.mode_byte, vec![1]),
            (MANAGER + 0x70, (VECTOR + 8).to_le_bytes().to_vec()),
            (VECTOR, (PERSON + 8).to_le_bytes().to_vec()),
            (PERSON + 0xc, 99u32.to_le_bytes().to_vec()),
            (PLAYER + 0x254, 8701i16.to_le_bytes().to_vec()),
        ];
        for (at, bytes) in cases {
            let mut f = Fixture::new();
            f.change = Some((at, bytes));
            assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        }
    }
    #[test]
    fn fast_bounds_cannot_be_authorized_by_a_larger_fallback_count() {
        let mut f = Fixture::new();
        f.u64(MANAGER + 0x70, VECTOR + 8);
        let o = [ObservedPlayer {
            uid: 13158205,
            index: 1,
            condition: Some(87),
        }];
        assert!(run(f, LAYOUT, &o).is_err());
        let mut f = Fixture::new();
        f.u64(MANAGER + 0x70, VECTOR + MAX_ROWS * 8 + 8);
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        let mut f = Fixture::new();
        f.u64(MANAGER + 0x70, VECTOR - 8);
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        let mut f = Fixture::new();
        f.u64(VECTOR, 0);
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
    }
    #[test]
    fn short_reads_byte_time_budgets_and_overflow_fail_closed() {
        let mut f = Fixture::new();
        f.short = true;
        assert!(run(f, LAYOUT, &observed(Some(87))).is_err());
        let mut reader = Reader::new(Fixture::new());
        reader.limit = 7;
        assert!(records(&mut reader, BASE, LAYOUT, &observed(Some(87))).is_err());
        let mut reader = Reader::new(Fixture::new());
        reader.time_limit = Duration::ZERO;
        assert!(records(&mut reader, BASE, LAYOUT, &observed(Some(87))).is_err());
        assert!(run(
            Fixture::new(),
            Layout {
                manager_slot: u64::MAX,
                ..LAYOUT
            },
            &observed(Some(87))
        )
        .is_err());
        assert!(observations(&[observed(Some(87))[0]; 129]).is_err());
    }
    #[test]
    fn malformed_or_shifted_loaded_image_identity_is_rejected() {
        let mut valid = vec![0; 4528];
        valid[..4].copy_from_slice(&0x19u32.to_le_bytes());
        valid[4..8].copy_from_slice(&72u32.to_le_bytes());
        valid[8..24].copy_from_slice(b"__TEXT\0\0\0\0\0\0\0\0\0\0");
        valid[72..76].copy_from_slice(&0x1bu32.to_le_bytes());
        valid[76..80].copy_from_slice(&24u32.to_le_bytes());
        valid[80..96].copy_from_slice(&UUID);
        let mut at = 96;
        for i in 0..30 {
            let n = if i == 29 { 4528 - at } else { 8 };
            valid[at..at + 4].copy_from_slice(&0x31u32.to_le_bytes());
            valid[at + 4..at + 8].copy_from_slice(&(n as u32).to_le_bytes());
            at += n;
        }
        assert!(image_commands(&valid).is_ok());
        valid[80] ^= 1;
        assert!(image_commands(&valid).is_err());
        valid[80] ^= 1;
        valid[24] = 8;
        assert!(image_commands(&valid).is_err());
        assert!(image_commands(&[0; 4528]).is_err());
        assert!(image_commands(&[0x1b; 24]).is_err());
    }
}
