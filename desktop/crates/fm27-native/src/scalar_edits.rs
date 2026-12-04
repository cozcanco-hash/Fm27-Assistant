//! Closed scalar coordination: managed reads retain the current roster source;
//! native inspection/update runs only in the engine's registered callback.
//! Neither diagnostic requests nor UI JSON can select an address or method.
use super::*;
use crate::{
    engine_queue, finance_edits,
    player_attribute_fields::{AttributeStorage, OrdinaryRead},
    player_edits,
};
use std::sync::{Mutex, OnceLock};

const PATHS: &[&str] = &["UniqueId", "Name", "Condition"];
const SHARPNESS_PATHS: &[&str] = &["UniqueId", "Name", "Condition", "Sharpness"];
const FINANCE_PATHS: &[&str] = &[
    "UniqueId",
    "Name",
    "Condition",
    "Club.UniqueId",
    "Club.OverallBalance",
    "Club.TransferBudget",
    "Club.WageBudget",
];
const CLUB_PROFILE_PATHS: &[&str] = &["UniqueId", "Name", "Condition"];
const LIMIT: Duration = Duration::from_secs(15);
static OPERATIONS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static CASH_UNITS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static SHARPNESS_UNITS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static ATTRIBUTE_UNITS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
// Only one scalar Probe can exist. This is a cleanup wakeup identity, never
//a native request/event authority. A stale wakeup cannot release a new Probe.
static DEFERRED_CLEANUP: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Player(player_edits::PlayerEditField),
    Club(finance_edits::Field),
    ClubProfile(crate::club_profile::Field),
    Contract(crate::contract_edits::Field),
    Sharpness,
    Morale,
    PreferredMove(crate::preferred_moves::Field),
}
impl Field {
    fn parse(name: &str) -> Result<Self, String> {
        if name.starts_with("trait") {
            return crate::preferred_moves::Field::parse_public(name).map(Self::PreferredMove);
        }
        if name == crate::morale_edits::FIELD {
            return Ok(Self::Morale);
        }
        if name == crate::match_sharpness::FIELD {
            return Ok(Self::Sharpness);
        }
        player_edits::PlayerEditField::parse(name)
            .map(Self::Player)
            .or_else(|_| finance_edits::Field::parse(name).map(Self::Club))
            .or_else(|_| crate::club_profile::Field::parse(name).map(Self::ClubProfile))
            .or_else(|_| crate::contract_edits::Field::parse(name).map(Self::Contract))
    }
    fn name(self) -> &'static str {
        match self {
            Self::Player(field) => field.name(),
            Self::Club(finance_edits::Field::Balance) => "clubBalance",
            Self::Club(finance_edits::Field::TransferBudget) => "clubTransferBudget",
            Self::Club(finance_edits::Field::WeeklyWageBudget) => "clubWeeklyWageBudget",
            Self::ClubProfile(field) => field.name(),
            Self::Contract(field) => field.name(),
            Self::Sharpness => crate::match_sharpness::FIELD,
            Self::Morale => crate::morale_edits::FIELD,
            Self::PreferredMove(field) => field.name(),
        }
    }
    fn is_club(self) -> bool {
        matches!(self, Self::Club(_) | Self::ClubProfile(_))
    }
    fn is_position(self) -> bool {
        matches!(
            self,
            Self::Player(player_edits::PlayerEditField::Position(_))
        )
    }
    fn is_reputation(self) -> bool {
        matches!(
            self,
            Self::Player(player_edits::PlayerEditField::Reputation(_))
        ) || matches!(self,Self::ClubProfile(field) if field.is_reputation())
    }
    fn is_fatigue(self) -> bool {
        self == Self::Player(player_edits::PlayerEditField::Fatigue)
    }
    fn is_height(self) -> bool {
        self == Self::Player(player_edits::PlayerEditField::Height)
    }
}

#[derive(Clone, Debug)]
pub(super) enum Command {
    Begin {
        uid: u32,
        field: String,
        club_id: Option<u32>,
    },
    Read(u64),
    Cleanup(u64),
    Expire(u64),
    EngineWatch {
        id: u64,
        reply: std::sync::mpsc::SyncSender<Result<crate::runtime::NativeLoadLease, String>>,
    },
}
struct Active {
    probe: Probe,
    field: Field,
    club_id: Option<u32>,
    expires: Instant,
    cleanup_attempts: u8,
    scalar_lease: Option<crate::runtime::NativeLoadLease>,
}
thread_local! { static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) }; }
pub(super) fn active() -> bool {
    ACTIVE.with(|state| state.borrow().is_some())
}
pub(super) fn cancel() -> Result<(), String> {
    ACTIVE.with(|state| {
        let mut slot = state.borrow_mut();
        if let Some(id) = slot.as_ref().map(|active| active.probe.id) {
            cleanup_active(&mut slot, id)?;
        }
        Ok(())
    })
}

pub(super) fn native_engine_became_idle() {
    let id = DEFERRED_CLEANUP.swap(0, Ordering::AcqRel);
    if id != 0 {
        // Thread-neutral GCD post only. Managed roots and pinned handles are
        //released later by the exact main-owned Probe, never on this thread.
        queue::post(
            super::Command::ScalarEdit(Command::Cleanup(id)),
            Duration::ZERO,
        );
    }
}

fn cleanup_active(slot: &mut Option<Active>, id: u64) -> Result<Value, String> {
    let Some(active) = slot.as_mut().filter(|active| active.probe.id == id) else {
        return Ok(json!({"editId":id,"cleaned":true,"stale":true}));
    };
    // Retire the same atomic handoff authority before observing the engine
    //permit. A worker paused between its main handoff and the next engine
    //call cannot revive an old watch after its pinned owner is cleaned.
    if let Some(lease) = &active.scalar_lease {
        lease.retire();
    }
    if engine_queue::busy() {
        match DEFERRED_CLEANUP.compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => {}
            Err(existing) if existing == id => {}
            Err(_) => return Err("A different scalar cleanup owner is still retained".into()),
        }
        // Close the race where the final Job dropped just before registration.
        //If it drops later, Permit.Drop supplies the same exact-ID wakeup.
        if !engine_queue::busy() {
            native_engine_became_idle();
        }
        return Ok(json!({"editId":id,"cleaned":false,"retained":true}));
    }
    if let Err(error) = active.probe.cleanup() {
        active.cleanup_attempts = active.cleanup_attempts.saturating_add(1);
        if active.cleanup_attempts <= 3 {
            queue::post(
                super::Command::ScalarEdit(Command::Cleanup(id)),
                Duration::from_secs(1),
            );
        }
        // Keep both root identity and main-owned pins if cleanup is uncertain.
        //After finite retries this single bounded owner is quarantined.
        return Err(error);
    }
    let _ = DEFERRED_CLEANUP.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire);
    slot.take();
    Ok(json!({"editId":id,"cleaned":true}))
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn uid(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0 && *v <= i32::MAX as u32)
}

/// Select only the current manager's club reference. A loaned player's parent
/// club must not redirect a club-finance operation to another club.
fn manager_club(probe: &mut Probe) -> Result<Identity, String> {
    let runtime = &mut probe.runtime.runtime;
    let system = unsafe { (runtime.api.handle_get)(probe.system) };
    if system.is_null() {
        return Err("Current binding service expired".into());
    }
    let root = runtime.field(system, "m_root")?;
    let mut node = runtime.field(root, "m_firstChild")?;
    let mut seen = HashSet::new();
    let mut found = None;
    while !node.is_null() && seen.len() < 20_000 && seen.insert(node as usize) {
        let name = runtime.field(node, "m_name")?;
        if runtime
            .value(name)
            .as_str()
            .is_some_and(|v| v.starts_with("GameStateCache"))
        {
            if let (Ok(manager), Ok(team), Ok(club)) = (
                runtime.path_node(node, "Manager"),
                runtime.path_node(node, "Manager.Club.MainTeam"),
                runtime.path_node(node, "Manager.Club"),
            ) {
                let manager = runtime.node_payload(system, manager)?;
                let team = runtime.node_payload(system, team)?;
                if runtime.identity(manager).as_ref() == Some(&probe.anchor.manager)
                    && runtime.identity(team).as_ref() == Some(&probe.anchor.team)
                {
                    let payload = runtime.node_payload(system, club)?;
                    let identity = runtime
                        .identity(payload)
                        .ok_or("Current manager club reference is unavailable")?;
                    if identity.0 != "FM.UI.ClubReference" || found.replace(identity).is_some() {
                        return Err("Current manager club reference is ambiguous".into());
                    }
                }
            }
        }
        node = runtime.field(node, "m_nextSibling")?;
    }
    if !node.is_null() {
        return Err("Club reference search was truncated or cyclic".into());
    }
    found.ok_or_else(|| "Current manager club reference is not available".into())
}

fn ready(active: &mut Active) -> Result<Value, String> {
    let (values, _) = active.probe.read()?;
    let name = values
        .get("Name")
        .and_then(Value::as_str)
        .map(crate::runtime::capture::display_text)
        .transpose()?;
    let condition = values
        .get("Condition")
        .and_then(Value::as_u64)
        .filter(|v| (1..=100).contains(v));
    if values.get("UniqueId").and_then(Value::as_u64) != Some(u64::from(active.probe.player_id))
        || name.is_none()
        || condition.is_none()
    {
        return Ok(json!({"phase":"pending","editId":active.probe.id}));
    }
    let mut result = json!({"phase":"ready","editId":active.probe.id,"field":active.field.name(),
        "playerId":active.probe.player_id,"playerName":name,"personIndex":active.probe.identity.1,
        "condition":condition,"anchorGuard":active.probe.anchor.fingerprint()?});
    if active.field == Field::Sharpness {
        let runtime = &mut active.probe.runtime.runtime;
        let system = unsafe { (runtime.api.handle_get)(active.probe.system) };
        if system.is_null() {
            return Err("Current sharpness binding service expired".into());
        }
        let identities = BTreeSet::from([
            active.probe.anchor.team.clone(),
            active.probe.anchor.manager.clone(),
        ]);
        let cached = runtime.passive_properties(system, &identities)?;
        let owner_uid = |identity: &Identity| {
            cached.get(identity)
            .and_then(|fields| fields.get("UniqueId")).and_then(uid)
            .ok_or("Sharpness requires an existing independent current Team/manager UID observation")
        };
        result["teamId"] = json!(owner_uid(&active.probe.anchor.team)?);
        result["managerId"] = json!(owner_uid(&active.probe.anchor.manager)?);
        result["teamIndex"] = json!(u32::try_from(active.probe.anchor.team.1)
            .map_err(|_| "Invalid current sharpness Team index")?);
        result["managerIndex"] = json!(u32::try_from(active.probe.anchor.manager.1)
            .map_err(|_| "Invalid current sharpness manager index")?);
        result["ordinaryValue"] = values.get("Sharpness").cloned().unwrap_or(Value::Null);
    }
    if let Field::Player(player_edits::PlayerEditField::Attribute(spec)) = active.field {
        result["ordinaryValue"] = json!(spec.ordinary_value(&values));
    }
    if matches!(active.field, Field::Contract(_)) {
        // This is a PLAYER operation. Derive the current manager's Club only
        // inside the authenticated anchored read; never accept a wire Club ID.
        let club = manager_club(&mut active.probe)?;
        result["employerClubIndex"] = json!(club.1);
        return Ok(result);
    }
    if let Some(club_id) = active.club_id {
        let club = manager_club(&mut active.probe)?;
        result["clubId"] = json!(club_id);
        result["clubIndex"] = json!(club.1);
        if matches!(active.field, Field::ClubProfile(_)) {
            return Ok(result);
        }
        let path = match active.field {
            Field::Club(finance_edits::Field::Balance) => "Club.OverallBalance",
            Field::Club(finance_edits::Field::TransferBudget) => "Club.TransferBudget",
            Field::Club(finance_edits::Field::WeeklyWageBudget) => "Club.WageBudget",
            _ => return Err("Unexpected player field in club inspection".into()),
        };
        let formatted = active.probe.formatted_cash(&values)?;
        result["sourceClubId"] = values.get("Club.UniqueId").cloned().unwrap_or(Value::Null);
        result["ordinaryValue"] = values.get(path).cloned().unwrap_or(Value::Null);
        result["formattedValue"] = formatted.get(path).cloned().unwrap_or(Value::Null);
        if result["sourceClubId"].as_u64().is_none()
            || result["ordinaryValue"]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .is_none()
            || result["formattedValue"].as_str().is_none()
        {
            return Ok(json!({"phase":"pending","editId":active.probe.id}));
        }
    }
    Ok(result)
}

pub(super) fn execute(command: Command) -> Result<Value, String> {
    if let Command::Begin {
        uid,
        field,
        club_id,
    } = &command
    {
        if game_edits::history_active()
            || production::active()
            || STATE.with(|s| s.borrow().active.is_some())
        {
            return Err("Finish the active game read or edit first".into());
        }
        let field = Field::parse(field)?;
        if field.is_club() != club_id.is_some() {
            return Err("Club edit identity is missing or unexpected".into());
        }
        return ACTIVE.with(|state| {
            let mut slot = state.borrow_mut();
            if slot.is_some() {
                return Err("A native scalar edit is already active".into());
            }
            let probe = Probe::begin_paths(
                *uid,
                if field == Field::Sharpness {
                    SHARPNESS_PATHS
                } else if matches!(field, Field::ClubProfile(_) | Field::Contract(_)) {
                    CLUB_PROFILE_PATHS
                } else if field.is_club() {
                    FINANCE_PATHS
                } else if let Field::Player(player_edits::PlayerEditField::Attribute(spec)) = field
                {
                    spec.paths
                } else {
                    PATHS
                },
            )?;
            let id = probe.id;
            *slot = Some(Active {
                probe,
                field,
                club_id: *club_id,
                expires: Instant::now() + LIMIT,
                cleanup_attempts: 0,
                scalar_lease: None,
            });
            queue::post(super::Command::ScalarEdit(Command::Expire(id)), LIMIT);
            Ok(json!({"editId":id}))
        });
    }
    ACTIVE.with(|state| {
        let mut slot = state.borrow_mut();
        let id = match &command {
            Command::Read(id) | Command::Cleanup(id) | Command::Expire(id) => *id,
            Command::EngineWatch { id, .. } => *id,
            _ => return Err("Unsupported scalar callback".into()),
        };
        if matches!(command, Command::Cleanup(_) | Command::Expire(_))
            && !slot.as_ref().is_some_and(|s| s.probe.id == id)
        {
            return Ok(json!({"editId":id,"cleaned":true,"stale":true}));
        }
        if !slot.as_ref().is_some_and(|s| s.probe.id == id) {
            return Err("Scalar edit source expired or was replaced".into());
        }
        if matches!(command, Command::Expire(_))
            && slot
                .as_ref()
                .is_some_and(|active| Instant::now() < active.expires)
        {
            return Ok(json!({"editId":id,"retained":true}));
        }
        if matches!(command, Command::Cleanup(_) | Command::Expire(_)) {
            return cleanup_active(&mut slot, id);
        }
        if let Command::EngineWatch { reply, .. } = command {
            let active = slot.as_mut().ok_or("Missing scalar source")?;
            if active.scalar_lease.is_some() {
                return Err("The scalar engine handoff was already issued".into());
            }
            let watch = active.probe.native_load_watch()?;
            // Scope is constructed before try_start and retains its original
            //125ms deadline. Keep main-owned pinned pools beyond the entire
            //two5s callback handoffs; old setup expiry cannot release them.
            active.expires = Instant::now() + Duration::from_secs(60);
            let lease = active
                .probe
                .runtime
                .pinned_load_lease(watch, active.expires)?;
            active.scalar_lease = Some(lease.clone());
            queue::post(
                super::Command::ScalarEdit(Command::Expire(id)),
                Duration::from_secs(60),
            );
            reply
                .send(Ok(lease))
                .map_err(|_| "Scalar engine watch receiver expired")?;
            return Ok(json!({"editId":id,"watchReady":true}));
        }
        ready(slot.as_mut().ok_or("Missing scalar source")?)
    })
}

#[derive(Debug)]
struct Request {
    player_id: u32,
    field: Field,
    club_id: Option<u32>,
    apply: Option<Apply>,
}
#[derive(Debug)]
struct Apply {
    operation_id: String,
    guard: String,
    expected: i32,
    requested: i32,
}
fn parse(value: &Value) -> Result<Request, String> {
    let obj = value.as_object().ok_or("Invalid scalar request")?;
    if obj.get("method").and_then(Value::as_str) != Some("gameEdit") {
        return Err("Unsupported scalar request".into());
    }
    let field = Field::parse(
        obj.get("field")
            .and_then(Value::as_str)
            .ok_or("Missing scalar field")?,
    )?;
    let player_id = obj
        .get("playerId")
        .and_then(uid)
        .ok_or("Invalid current-team player UID")?;
    let club_id = obj
        .get("clubId")
        .map(|v| uid(v).ok_or("Invalid club UID"))
        .transpose()?;
    if field.is_club() != club_id.is_some() {
        return Err("Unexpected or missing club identity".into());
    }
    let phase = obj
        .get("phase")
        .and_then(Value::as_str)
        .ok_or("Missing scalar phase")?;
    let allowed: &[&str] = match phase {
        "inspect" => &[
            "method", "phase", "field", "playerId", "clubId", "id", "token",
        ],
        "apply" => &[
            "method",
            "phase",
            "field",
            "playerId",
            "clubId",
            "operationId",
            "guard",
            "expectedNative",
            "requestedNative",
            "id",
            "token",
        ],
        _ => return Err("Unsupported scalar phase".into()),
    };
    if obj.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err("Only fixed scalar fields are supported".into());
    }
    let apply = if phase == "apply" {
        let text = |key: &str, len| {
            obj.get(key)
                .and_then(Value::as_str)
                .filter(|v| hex(v, len))
                .map(str::to_owned)
                .ok_or_else(|| format!("Invalid scalar {key}"))
        };
        let number = |key: &str| {
            if matches!(field, Field::PreferredMove(_)) {
                // A Boolean-to-bit conversion is internal only. Public numeric
                // 0/1, strings and null are never accepted as trait membership.
                return obj
                    .get(key)
                    .and_then(Value::as_bool)
                    .map(i32::from)
                    .ok_or_else(|| format!("Preferred move {key} requires Boolean"));
            }
            obj.get(key)
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .ok_or_else(|| format!("Invalid scalar {key}"))
        };
        let expected = number("expectedNative")?;
        let requested = number("requestedNative")?;
        if field == Field::Morale
            && (!crate::morale_edits::reversible(expected)
                || !crate::morale_edits::reversible(requested))
        {
            return Err("Morale forward/inverse require exact positive1-20 levels".into());
        }
        if field == Field::Sharpness
            && (!crate::match_sharpness::reversible(expected)
                || !crate::match_sharpness::reversible(requested))
        {
            return Err(
                "Sharpness forward/inverse require distinct exact positive native1-10000".into(),
            );
        }
        if let Field::Contract(contract) = field {
            if !contract.requested(expected)
                || !contract.requested(requested)
                || (contract == crate::contract_edits::Field::EndDate
                    && ((expected as u32 ^ requested as u32) & 0xfe00) != 0)
            {
                return Err("Current contract request/inverse bounds or preserved date time bits are invalid".into());
            }
        }
        if let Field::ClubProfile(field) = field {
            if !field.accepts_observed(expected) || !field.accepts_requested(requested) {
                return Err(
                    "Club profile values require their exact native scalar unit and target bounds"
                        .into(),
                );
            }
        }
        if matches!(
            field,
            Field::Player(player_edits::PlayerEditField::Attribute(_))
        ) && (!(1..=20).contains(&expected) || !(1..=20).contains(&requested))
        {
            return Err("Player attributes require exact positive 1-20 values".into());
        }
        if field.is_position() && (!(0..=20).contains(&expected) || !(1..=20).contains(&requested))
        {
            return Err(
                "Position proficiency observes 0-20; scalar writes require positive 1-20".into(),
            );
        }
        if field.is_reputation()
            && (!(0..=10000).contains(&expected) || !(1..=10000).contains(&requested))
        {
            return Err(
                "Reputation observes 0-10000; loaded-game scalar writes require 1-10000".into(),
            );
        }
        if field.is_fatigue()
            && (!(-500..=1000).contains(&expected) || !(-500..=1000).contains(&requested))
        {
            return Err("Fatigue uses exact signed -500..1000 units".into());
        }
        if field.is_height()
            && (!(0..=212).contains(&expected) || !(150..=212).contains(&requested))
        {
            return Err("Height observes0-212; scalar writes require150-212 centimetres".into());
        }
        if expected == requested {
            return Err("Scalar edit must change the exact value".into());
        }
        Some(Apply {
            operation_id: text("operationId", 32)?,
            guard: text("guard", 64)?,
            expected,
            requested,
        })
    } else {
        None
    };
    Ok(Request {
        player_id,
        field,
        club_id,
        apply,
    })
}
fn integer(value: &Value, key: &str) -> Result<u32, String> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| format!("Missing trusted scalar {key}"))
}
fn combined_guard(source: &Value, native: &Value) -> Result<String, String> {
    let managed = source
        .get("anchorGuard")
        .and_then(Value::as_str)
        .filter(|v| hex(v, 64))
        .ok_or("Missing managed source guard")?;
    let engine = native
        .get("guard")
        .and_then(Value::as_str)
        .filter(|v| hex(v, 64))
        .ok_or("Missing native identity guard")?;
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("fm27-scalar-v1:{managed}:{engine}"))
    ))
}
fn same_source(a: &Value, b: &Value) -> bool {
    a.get("phase").and_then(Value::as_str) == Some("ready")
        && b.get("phase").and_then(Value::as_str) == Some("ready")
        && [
            "field",
            "playerId",
            "personIndex",
            "playerName",
            "anchorGuard",
            "clubId",
            "clubIndex",
            "employerClubIndex",
            "teamId",
            "teamIndex",
            "managerId",
            "managerIndex",
        ]
        .iter()
        .all(|k| a.get(k) == b.get(k))
}
fn cash_units_verified(source: &Value, native: &Value, field: Field) -> Result<bool, String> {
    if !matches!(field, Field::Club(_)) {
        return Ok(true);
    }
    let native_guard = native
        .get("guard")
        .and_then(Value::as_str)
        .filter(|v| hex(v, 64))
        .ok_or("Missing club unit identity")?;
    let key = format!("{}:{native_guard}", field.name());
    let mut verified = CASH_UNITS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|_| "Cash unit verification unavailable")?;
    if verified.contains(&key) {
        return Ok(true);
    }
    // The exact game's cash translator consumes whole `poundsValue`. First
    // require its ordinary Int32 input to equal the independent raw field for
    // this same manager club. Never derive amounts from rounded display text.
    // Retain only this unit fact (not an amount) across our own edits, because
    // an ordinary binding cache may remain stale after a native data action.
    if source.get("sourceClubId") == source.get("clubId")
        && source.get("clubId").is_some_and(|v| v.is_u64())
        && source
            .get("ordinaryValue")
            .and_then(Value::as_i64)
            .is_some()
        && source.get("ordinaryValue") == native.get("nativeValue")
        && source
            .get("formattedValue")
            .and_then(Value::as_str)
            .is_some_and(|v| !v.trim().is_empty())
        && verified.len() < 96
    {
        verified.insert(key);
        return Ok(true);
    }
    Ok(false)
}
fn displayed_raw(field: Field, raw: i32) -> Result<Value, String> {
    match field {
        Field::PreferredMove(_) if matches!(raw, 0 | 1) => Ok(json!(raw == 1)),
        Field::Sharpness => crate::match_sharpness::displayed(raw),
        Field::Morale => crate::morale_edits::displayed(raw),
        Field::Contract(field) => field.displayed(raw),
        Field::ClubProfile(field) if field.accepts_observed(raw) => Ok(json!(raw)),
        Field::ClubProfile(_) => {
            Err("Native Club profile receipt is outside its exact unit domain".into())
        }
        Field::Player(player_edits::PlayerEditField::Fatigue) if (-500..=1000).contains(&raw) => {
            Ok(json!(raw))
        }
        Field::Player(player_edits::PlayerEditField::Fatigue) => {
            Err("Native fatigue receipt is outside its signed unit bounds".into())
        }
        Field::Player(player_edits::PlayerEditField::Height) if (0..=212).contains(&raw) => {
            Ok(json!(raw))
        }
        Field::Player(player_edits::PlayerEditField::Height) => {
            Err("Native height receipt is outside exact centimetres".into())
        }
        Field::Player(player_edits::PlayerEditField::Reputation(_))
            if (0..=10000).contains(&raw) =>
        {
            Ok(json!(raw))
        }
        Field::Player(player_edits::PlayerEditField::Reputation(_)) => {
            Err("Native reputation receipt is outside exact 0-10000 units".into())
        }
        Field::Player(player_edits::PlayerEditField::Position(_)) if (0..=20).contains(&raw) => {
            Ok(json!(raw))
        }
        Field::Player(player_edits::PlayerEditField::Position(_)) => {
            Err("Native position receipt is outside exact 0-20 proficiency units".into())
        }
        Field::Player(player_edits::PlayerEditField::Attribute(_)) if (1..=20).contains(&raw) => {
            Ok(json!(raw))
        }
        Field::Player(player_edits::PlayerEditField::Attribute(_)) => {
            Err("Native attribute receipt is outside exact 1-20 units".into())
        }
        Field::Player(player_edits::PlayerEditField::Condition) if (0..=10000).contains(&raw) => {
            Ok(json!(((raw + 50) / 100).clamp(1, 100)))
        }
        Field::Player(_) if (1..=200).contains(&raw) => Ok(json!(raw)),
        Field::Club(finance_edits::Field::Balance) => Ok(json!(raw)),
        Field::Club(_) if raw >= 0 => Ok(json!(raw)),
        _ => Err("Native receipt has an unsupported scalar unit or range".into()),
    }
}
fn attribute_units_verified(source: &Value, native: &Value, field: Field) -> Result<bool, String> {
    if matches!(field, Field::PreferredMove(_)) {
        return Ok(native["value"].is_boolean()
            && native["nativeValue"] == native["value"]
            && native["directBooleanMembership"] == true
            && native["field"] == field.name()
            && native["playerId"] == source["playerId"]
            && native["personIndex"] == source["personIndex"]);
    }
    if field == Field::Morale {
        let Some(raw) = native["nativeValue"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
        else {
            return Ok(false);
        };
        return Ok(crate::morale_edits::observed(raw)
            && native["value"] == json!(raw)
            && native["directMoraleLevelUnits"] == true
            && native["inverseRangeVerified"] == true);
    }
    if field == Field::Sharpness {
        let Some(raw) = native["nativeValue"]
            .as_i64()
            .and_then(|raw| i32::try_from(raw).ok())
        else {
            return Ok(false);
        };
        if !crate::match_sharpness::observed(raw)
            || native["value"] != crate::match_sharpness::displayed(raw)?
            || native["directSharpnessPercentUnits"] != true
            || native["historyInverseVerified"] != true
        {
            return Ok(false);
        }
        let key = combined_guard(source, native)?;
        let mut facts = SHARPNESS_UNITS
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .map_err(|_| "Sharpness unit verification is unavailable")?;
        if facts.contains(&key) {
            return Ok(true);
        }
        // Cache a bounded unit/identity fact, never a value. The game's ordinary
        // binding may still display the old percentage after our model edit.
        if source["ordinaryValue"] == native["value"] && facts.len() < 1024 {
            facts.insert(key);
            return Ok(true);
        }
        return Ok(false);
    }
    if let Field::Contract(contract) = field {
        let Some(raw) = native["nativeValue"]
            .as_i64()
            .and_then(|raw| i32::try_from(raw).ok())
        else {
            return Ok(false);
        };
        let displayed = contract.displayed(raw)?;
        return Ok(native["value"] == displayed
            && match contract {
                crate::contract_edits::Field::WeeklyWage => native["directWeeklyGbpUnits"] == true,
                crate::contract_edits::Field::EndDate => {
                    native["directCalendarDateUnits"] == true
                        && native["minimumCalendarDate"]
                            .as_str()
                            .is_some_and(crate::contract_edits::valid_calendar_text)
                }
            });
    }
    if let Field::ClubProfile(field) = field {
        return Ok(native["nativeValue"]
            .as_i64()
            .and_then(|raw| i32::try_from(raw).ok())
            .is_some_and(|raw| field.accepts_observed(raw))
            && native["value"] == native["nativeValue"]
            && native[if field.is_reputation() {
                "directReputationUnits"
            } else {
                "directFacilityUnits"
            }] == true);
    }
    if field.is_fatigue() {
        return Ok(native["nativeValue"]
            .as_i64()
            .is_some_and(|raw| (-500..=1000).contains(&raw))
            && native["value"] == native["nativeValue"]
            && native["directFatigueUnits"] == true);
    }
    if field.is_height() {
        return Ok(native["nativeValue"]
            .as_i64()
            .is_some_and(|raw| (0..=212).contains(&raw))
            && native["value"] == native["nativeValue"]
            && native["directCentimetresUnits"] == true);
    }
    if field.is_reputation() {
        return Ok(native["nativeValue"]
            .as_i64()
            .is_some_and(|raw| (0..=10000).contains(&raw))
            && native["value"] == native["nativeValue"]
            && native["directReputationUnits"] == true
            && native["forbiddenNativeValue"].as_i64() == Some(0));
    }
    if field.is_position() {
        // Exact native getter+setter proof supplies this distinct byte unit.
        // Neither coarse role names nor ordinary attribute-scale flags do.
        return Ok(native["nativeValue"]
            .as_i64()
            .is_some_and(|raw| (0..=20).contains(&raw))
            && native["value"] == native["nativeValue"]
            && native["directPositionUnits"] == true
            && native["forbiddenNativeValue"].as_i64() == Some(0));
    }
    let Field::Player(player_edits::PlayerEditField::Attribute(spec)) = field else {
        return Ok(true);
    };
    let valid_raw = native["nativeValue"]
        .as_i64()
        .is_some_and(|value| (1..=20).contains(&value));
    if spec.storage == AttributeStorage::Personality {
        return Ok(valid_raw
            && spec.hidden
            && matches!(spec.ordinary, OrdinaryRead::Private)
            && native["directPersonalityUnits"] == true);
    }
    if !valid_raw || native["attributeScaleFlag"].as_i64() != Some(0) {
        return Ok(false);
    }
    if spec.hidden {
        // These five exact offsets and flag-zero direct units are separately
        // evidenced by record_resolver; no hidden ordinary binding is guessed.
        return Ok(matches!(spec.ordinary, OrdinaryRead::Private));
    }
    let key = format!("{}:{}", spec.key, combined_guard(source, native)?);
    let mut verified = ATTRIBUTE_UNITS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|_| "Attribute unit verification unavailable")?;
    if verified.contains(&key) {
        return Ok(true);
    }
    // Keep a bounded unit fact only, never cached amounts. A game's ordinary
    // binding may retain its previous value after this model operation.
    if source["ordinaryValue"]
        .as_i64()
        .is_some_and(|value| (1..=20).contains(&value))
        && source.get("ordinaryValue") == native.get("nativeValue")
        && verified.len() < 4096
    {
        verified.insert(key);
        return Ok(true);
    }
    Ok(false)
}
#[derive(Clone, Copy)]
struct NativeTarget {
    field: Field,
    player_id: u32,
    club_id: Option<u32>,
    club_index: u32,
}
fn verify_receipt(
    receipt: &Value,
    target: NativeTarget,
    native_guard: &str,
    expected: i32,
    requested: i32,
) -> Result<(), String> {
    let NativeTarget {
        field,
        player_id,
        club_id,
        club_index,
    } = target;
    let correlated = receipt.get("phase").and_then(Value::as_str) == Some("verified")
        && receipt.get("field").and_then(Value::as_str) == Some(field.name())
        && receipt.get("guard").and_then(Value::as_str) == Some(native_guard)
        && receipt
            .get("nativeReadbackVerified")
            .and_then(Value::as_bool)
            == Some(true)
        && receipt.get("nativeOwnerThread").and_then(Value::as_bool) == Some(true)
        && receipt.get("nativeBefore") == Some(&native_raw_value(field, expected)?)
        && receipt.get("nativeAfter") == Some(&native_raw_value(field, requested)?)
        && receipt.get("before") == Some(&displayed_raw(field, expected)?)
        && receipt.get("after") == Some(&displayed_raw(field, requested)?);
    let route = match field {
        Field::PreferredMove(_) => {
            receipt.get("playerId").and_then(Value::as_u64) == Some(u64::from(player_id))
                && club_id.is_none()
                && receipt.get("clubId").is_none()
                && receipt["normalPreferredMoveModelUpdate"] == true
                && receipt["otherBitsAndNeighboursPreserved"] == true
                && receipt["auditHistoryReversed"] == false
        }
        Field::Player(f) => {
            receipt.get("playerId").and_then(Value::as_u64) == Some(u64::from(player_id))
                && receipt
                    .get("neighbouringFieldsPreserved")
                    .and_then(Value::as_bool)
                    == Some(true)
                && receipt.get("nativeModelUpdate").and_then(Value::as_bool)
                    == Some(f != player_edits::PlayerEditField::Condition)
                && receipt
                    .get("fixedConditionDataUpdate")
                    .and_then(Value::as_bool)
                    == Some(f == player_edits::PlayerEditField::Condition)
        }
        Field::Club(f) => {
            receipt.get("clubId").and_then(Value::as_u64) == club_id.map(u64::from)
                && receipt
                    .get("ordinaryReadbackVerified")
                    .and_then(Value::as_bool)
                    == Some(true)
                && receipt.get("clubIndex").and_then(Value::as_u64) == Some(u64::from(club_index))
                && receipt
                    .get("accountingCountersUnchanged")
                    .and_then(Value::as_bool)
                    == Some(true)
                && receipt.get("nativeUpdate").and_then(Value::as_str)
                    == Some(if f == finance_edits::Field::Balance {
                        "fixedBalanceScalar"
                    } else {
                        "typedPropertySetter"
                    })
        }
        Field::ClubProfile(_) => {
            receipt.get("clubId").and_then(Value::as_u64) == club_id.map(u64::from)
                && receipt.get("clubIndex").and_then(Value::as_u64) == Some(u64::from(club_index))
                && receipt["normalClubModelUpdate"] == true
                && receipt["neighbouringFieldsPreserved"] == true
                && receipt["accountingCountersUnchanged"] == true
        }
        Field::Morale => {
            receipt.get("playerId").and_then(Value::as_u64) == Some(u64::from(player_id))
                && club_id.is_none()
                && receipt.get("clubId").is_none()
                && receipt["normalMoraleModelUpdate"] == true
                && receipt["neighbouringFieldsPreserved"] == true
                && receipt["inverseRangeVerified"] == true
        }
        Field::Sharpness => {
            receipt.get("playerId").and_then(Value::as_u64) == Some(u64::from(player_id))
                && club_id.is_none()
                && receipt.get("clubId").is_none()
                && receipt["normalSharpnessModelUpdate"] == true
                && receipt["neighbouringFieldsPreserved"] == true
                && receipt["historyInverseVerified"] == true
        }
        Field::Contract(_) => {
            receipt.get("playerId").and_then(Value::as_u64) == Some(u64::from(player_id))
                && club_id.is_none()
                && receipt.get("clubId").is_none()
                && receipt.get("clubIndex").and_then(Value::as_u64) == Some(u64::from(club_index))
                && receipt["normalContractModelUpdate"] == true
                && receipt["neighbouringFieldsPreserved"] == true
                && receipt["accountingCountersUnchanged"] == true
        }
    };
    if !correlated || !route {
        return Err("Dispatched scalar receipt does not match the actual field, target, units or route; outcome unknown; do not retry".into());
    }
    Ok(())
}
fn native_raw_value(field: Field, raw: i32) -> Result<Value, String> {
    if matches!(field, Field::PreferredMove(_)) {
        if !matches!(raw, 0 | 1) {
            return Err("Preferred move internal membership is outside its Boolean domain".into());
        }
        return Ok(json!(raw == 1));
    }
    Ok(json!(raw))
}
pub(super) fn dispatch(value: &Value) -> Result<Value, String> {
    let request = parse(value)?;
    if queue::on_main() {
        return Err("Scalar coordination cannot block Unity main".into());
    }
    if let Some(apply) = &request.apply {
        let mut seen = OPERATIONS
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .map_err(|_| "Scalar operation registry unavailable")?;
        if seen.len() >= 256 || !seen.insert(apply.operation_id.clone()) {
            return Err("Scalar operation ID already attempted or limit reached; no retry".into());
        }
    }
    let image = VerifiedNativeImage::current()?;
    let started = Instant::now();
    let begin = queue::call(super::Command::ScalarEdit(Command::Begin {
        uid: request.player_id,
        field: request.field.name().into(),
        club_id: request.club_id,
    }))?;
    let id = begin
        .get("editId")
        .and_then(Value::as_u64)
        .ok_or("Missing scalar source ID")?;
    let operation = (|| {
        let source = loop {
            if started.elapsed() >= DEADLINE {
                return Err("Scalar inspection timed out".into());
            }
            let ready = queue::call(super::Command::ScalarEdit(Command::Read(id)))?;
            if ready.get("phase").and_then(Value::as_str) == Some("ready") {
                break ready;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let player_id = request.player_id;
        let person_index = integer(&source, "personIndex")?;
        let field = request.field;
        let club_id = request.club_id;
        let club_index = if field.is_club() {
            integer(&source, "clubIndex")?
        } else if matches!(field, Field::Contract(_)) {
            integer(&source, "employerClubIndex")?
        } else {
            0
        };
        let sharpness_target = if field == Field::Sharpness {
            Some(crate::match_sharpness::Target {
                player_uid: player_id,
                person_index,
                team_uid: integer(&source, "teamId")?,
                team_index: integer(&source, "teamIndex")?,
                manager_uid: integer(&source, "managerId")?,
                manager_index: integer(&source, "managerIndex")?,
            })
        } else {
            None
        };
        let (watch_sender, watch_receiver) = std::sync::mpsc::sync_channel(1);
        let acknowledgement = queue::call(super::Command::ScalarEdit(Command::EngineWatch {
            id,
            reply: watch_sender,
        }))?;
        if acknowledgement["editId"].as_u64() != Some(id) || acknowledgement["watchReady"] != true {
            return Err("The scalar engine handoff was not acknowledged".into());
        }
        let watch = watch_receiver
            .recv_timeout(Duration::from_secs(1))
            .map_err(|_| "The scalar engine load watch handoff expired")??;
        let inspect_watch = watch.clone();
        let native = engine_queue::call(image.clone(), move |scope| {
            scope.bind_load_lease(inspect_watch)?;
            match field {
                Field::PreferredMove(field) => crate::preferred_moves::inspect_scalar(
                    scope,
                    crate::preferred_moves::Target {
                        player_uid: player_id,
                        person_index,
                    },
                    field,
                ),
                Field::Morale => crate::morale_edits::inspect(
                    scope,
                    crate::morale_edits::Target {
                        player_uid: player_id,
                        person_index,
                    },
                ),
                Field::Sharpness => crate::match_sharpness::inspect(
                    scope,
                    sharpness_target.ok_or("Missing admitted sharpness owner")?,
                ),
                Field::Player(f) => player_edits::inspect(scope, player_id, person_index, f),
                Field::Club(f) => {
                    finance_edits::inspect(scope, club_id.ok_or("Missing club UID")?, club_index, f)
                }
                Field::ClubProfile(f) => crate::club_profile::inspect(
                    scope,
                    club_id.ok_or("Missing club UID")?,
                    club_index,
                    f,
                ),
                Field::Contract(f) => crate::contract_edits::inspect(
                    scope,
                    crate::contract_edits::Target {
                        player_uid: player_id,
                        person_index,
                        club_index,
                    },
                    f,
                ),
            }
        })?;
        let check = queue::call(super::Command::ScalarEdit(Command::Read(id)))?;
        if !same_source(&source, &check) || started.elapsed() >= LIMIT {
            return Err("Game source changed during native scalar inspection".into());
        }
        let guard = combined_guard(&source, &native)?;
        let units_verified = cash_units_verified(&source, &native, field)?
            && attribute_units_verified(&source, &native, field)?;
        let forbidden = if field.is_position() || field.is_reputation() {
            if native.get("forbiddenNativeValue").and_then(Value::as_i64) != Some(0) {
                return Err("Missing exact native scalar zero constraint".into());
            }
            Some(0)
        } else if field == Field::Club(finance_edits::Field::WeeklyWageBudget) {
            Some(
                native
                    .get("forbiddenNativeValue")
                    .and_then(Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or("Missing native weekly wage calculation sentinel")?,
            )
        } else {
            if native.get("forbiddenNativeValue").is_some() {
                return Err("Unexpected native scalar constraint".into());
            }
            None
        };
        let raw = if matches!(field, Field::PreferredMove(_)) {
            native
                .get("nativeValue")
                .and_then(Value::as_bool)
                .map(i32::from)
                .ok_or("Missing exact native Boolean membership")?
        } else {
            native
                .get("nativeValue")
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .ok_or("Missing exact native scalar value")?
        };
        if let Some(apply) = request.apply {
            if forbidden == Some(apply.requested)
                || !units_verified
                || guard != apply.guard
                || raw != apply.expected
                || native.get("canEdit").and_then(Value::as_bool) != Some(true)
            {
                return Err("Scalar identity, verified units or exact current value conflicts with this edit".into());
            }
            let native_guard = native
                .get("guard")
                .and_then(Value::as_str)
                .ok_or("Missing native guard")?
                .to_owned();
            let expected = apply.expected;
            let requested = apply.requested;
            let acknowledgement_guard = native_guard.clone();
            let receipt = engine_queue::call(image, move |scope| {
                scope.bind_load_lease(watch)?;
                match field {
                    Field::PreferredMove(field) => crate::preferred_moves::apply_scalar(
                        scope,
                        crate::preferred_moves::Target {
                            player_uid: player_id,
                            person_index,
                        },
                        field,
                        expected == 1,
                        requested == 1,
                        &native_guard,
                    ),
                    Field::Morale => crate::morale_edits::apply(
                        scope,
                        crate::morale_edits::Target {
                            player_uid: player_id,
                            person_index,
                        },
                        expected,
                        requested,
                        &native_guard,
                    ),
                    Field::Sharpness => crate::match_sharpness::apply(
                        scope,
                        sharpness_target.ok_or("Missing admitted sharpness owner")?,
                        expected,
                        requested,
                        &native_guard,
                    ),
                    Field::Player(f) => player_edits::apply(
                        scope,
                        player_id,
                        person_index,
                        f,
                        i16::try_from(expected).map_err(|_| "Invalid player raw unit")?,
                        i16::try_from(requested).map_err(|_| "Invalid player raw unit")?,
                        &native_guard,
                    ),
                    Field::Club(f) => finance_edits::apply(
                        scope,
                        club_id.ok_or("Missing club UID")?,
                        club_index,
                        f,
                        expected,
                        requested,
                        &native_guard,
                    ),
                    Field::ClubProfile(f) => crate::club_profile::apply(
                        scope,
                        club_id.ok_or("Missing club UID")?,
                        club_index,
                        f,
                        expected,
                        requested,
                        &native_guard,
                    ),
                    Field::Contract(f) => crate::contract_edits::apply(
                        scope,
                        crate::contract_edits::Target {
                            player_uid: player_id,
                            person_index,
                            club_index,
                        },
                        f,
                        expected,
                        requested,
                        &native_guard,
                    ),
                }
            })?;
            verify_receipt(
                &receipt,
                NativeTarget {
                    field,
                    player_id,
                    club_id,
                    club_index,
                },
                &acknowledgement_guard,
                expected,
                requested,
            )?;
            let check = queue::call(super::Command::ScalarEdit(Command::Read(id)))?;
            if !same_source(&source, &check)
                || started.elapsed() >= LIMIT
                || receipt
                    .get("nativeReadbackVerified")
                    .and_then(Value::as_bool)
                    != Some(true)
            {
                return Err(
                    "Scalar was dispatched; source or acknowledgement changed; do not retry".into(),
                );
            }
            let mut reply = json!({"phase":"verified","field":field.name(),"playerId":player_id,
                "operationId":apply.operation_id,"guard":guard,"before":receipt.get("before"),"after":receipt.get("after"),
                "nativeBefore":receipt.get("nativeBefore"),"nativeAfter":receipt.get("nativeAfter"),"nativeReadbackVerified":true,
                "ordinaryGameUpdate":false,"nativeOwnerThreadUpdate":true});
            if let Some(club_id) = club_id {
                reply["clubId"] = json!(club_id);
            }
            Ok(reply)
        } else {
            let mut reply = json!({"phase":"ready","editId":id,"field":field.name(),"playerId":player_id,
                "playerName":source.get("playerName"),"personIndex":person_index,"condition":source.get("condition"),
                "value":native.get("value"),"nativeValue":native_raw_value(field,raw)?,"canEdit":units_verified && native.get("canEdit").and_then(Value::as_bool)==Some(true),"guard":guard});
            if let Some(club_id) = club_id {
                reply["clubId"] = json!(club_id);
            }
            if let Some(forbidden) = forbidden {
                reply["forbiddenNativeValue"] = json!(forbidden);
            }
            if field == Field::Contract(crate::contract_edits::Field::EndDate) {
                reply["minimumCalendarDate"] = native["minimumCalendarDate"].clone();
            }
            Ok(reply)
        }
    })();
    let cleaned = queue::call(super::Command::ScalarEdit(Command::Cleanup(id)));
    match (operation, cleaned) {
        (Ok(value), Ok(_)) => Ok(value),
        (Err(e), _) => Err(e),
        (_, Err(_)) => Err("Scalar cleanup incomplete; outcome must be reconciled".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_move_bridge_is_boolean_only_and_checks_full_receipt_route() {
        let name = "traitRunsWithBallDownLeft";
        let field = Field::parse(name).unwrap();
        assert!(matches!(field, Field::PreferredMove(_)));
        assert!(Field::parse("PMrl").is_err());
        let mut request = json!({"method":"gameEdit","phase":"apply","field":name,
            "playerId":42,"operationId":"a".repeat(32),"guard":"b".repeat(64),
            "expectedNative":true,"requestedNative":false});
        let parsed = parse(&request).unwrap().apply.unwrap();
        assert_eq!((parsed.expected, parsed.requested), (1, 0));
        for invalid in [json!(0), json!(1), json!("false"), Value::Null] {
            request["requestedNative"] = invalid;
            assert!(parse(&request).is_err());
        }
        let target = NativeTarget {
            field,
            player_id: 42,
            club_id: None,
            club_index: 0,
        };
        let receipt = json!({"phase":"verified","field":name,"playerId":42,
            "guard":"b".repeat(64),"before":true,"after":false,"nativeBefore":true,
            "nativeAfter":false,"nativeOwnerThread":true,"nativeReadbackVerified":true,
            "normalPreferredMoveModelUpdate":true,"otherBitsAndNeighboursPreserved":true,
            "auditHistoryReversed":false});
        assert!(verify_receipt(&receipt, target, &"b".repeat(64), 1, 0).is_ok());
        for key in [
            "nativeReadbackVerified",
            "otherBitsAndNeighboursPreserved",
            "normalPreferredMoveModelUpdate",
            "auditHistoryReversed",
        ] {
            let mut changed = receipt.clone();
            changed[key] = json!(!receipt[key].as_bool().unwrap());
            assert!(verify_receipt(&changed, target, &"b".repeat(64), 1, 0).is_err());
        }
        let mut numeric = receipt;
        numeric["nativeAfter"] = json!(0);
        assert!(verify_receipt(&numeric, target, &"b".repeat(64), 1, 0).is_err());
    }
    #[test]
    fn morale_protocol_is_private_source_level_with_strict_positive_inverse() {
        let field = Field::parse("morale").unwrap();
        assert_eq!(field, Field::Morale);
        assert!(!field.is_club());
        assert_eq!(displayed_raw(field, 0).unwrap(), json!(0));
        let mut apply = json!({"method":"gameEdit","phase":"apply","playerId":42,"field":"morale","operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":12,"requestedNative":20});
        assert!(parse(&apply).is_ok());
        for invalid in [0, -1, 21] {
            apply["requestedNative"] = json!(invalid);
            assert!(parse(&apply).is_err());
        }
        apply["expectedNative"] = json!(0);
        apply["requestedNative"] = json!(20);
        assert!(parse(&apply).is_err());
        let native = json!({"nativeValue":0,"value":0,"directMoraleLevelUnits":true,"inverseRangeVerified":true});
        assert!(attribute_units_verified(&json!({}), &native, field).unwrap());
        for key in ["directMoraleLevelUnits", "inverseRangeVerified"] {
            let mut missing = native.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(!attribute_units_verified(&json!({}), &missing, field).unwrap());
        }
        let receipt = json!({"phase":"verified","field":"morale","playerId":42,"guard":"a".repeat(64),"before":12,"after":20,"nativeBefore":12,"nativeAfter":20,"nativeOwnerThread":true,"nativeReadbackVerified":true,"neighbouringFieldsPreserved":true,"normalMoraleModelUpdate":true,"inverseRangeVerified":true});
        let target = NativeTarget {
            field,
            player_id: 42,
            club_id: None,
            club_index: 0,
        };
        assert!(verify_receipt(&receipt, target, &"a".repeat(64), 12, 20).is_ok());
        for key in ["normalMoraleModelUpdate", "inverseRangeVerified"] {
            let mut missing = receipt.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(verify_receipt(&missing, target, &"a".repeat(64), 12, 20).is_err());
        }
    }
    #[test]
    fn sharpness_protocol_has_its_own_exact_units_and_normal_inverse() {
        let field = Field::parse("matchSharpnessPercent").unwrap();
        assert_eq!(field, Field::Sharpness);
        assert!(!field.is_club());
        assert_eq!(displayed_raw(field, 0).unwrap(), json!(1));
        assert_eq!(displayed_raw(field, 5949).unwrap(), json!(59));
        let mut apply = json!({"method":"gameEdit","phase":"apply","playerId":42,"field":"matchSharpnessPercent","operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":5949,"requestedNative":10000});
        assert!(parse(&apply).is_ok());
        apply["expectedNative"] = json!(10000);
        apply["requestedNative"] = json!(5949);
        assert!(parse(&apply).is_ok()); // exact journal inverse, not rounded59*100.
        for invalid in [0, -1, 10001] {
            apply["requestedNative"] = json!(invalid);
            assert!(parse(&apply).is_err());
        }
        apply["expectedNative"] = json!(0);
        apply["requestedNative"] = json!(10000);
        assert!(parse(&apply).is_err());
        let receipt = json!({"phase":"verified","field":"matchSharpnessPercent","playerId":42,"guard":"a".repeat(64),"before":59,"after":100,"nativeBefore":5949,"nativeAfter":10000,"nativeOwnerThread":true,"nativeReadbackVerified":true,"neighbouringFieldsPreserved":true,"normalSharpnessModelUpdate":true,"historyInverseVerified":true});
        let target = NativeTarget {
            field,
            player_id: 42,
            club_id: None,
            club_index: 0,
        };
        assert!(verify_receipt(&receipt, target, &"a".repeat(64), 5949, 10000).is_ok());
        for key in [
            "historyInverseVerified",
            "normalSharpnessModelUpdate",
            "neighbouringFieldsPreserved",
        ] {
            let mut invalid = receipt.clone();
            invalid.as_object_mut().unwrap().remove(key);
            assert!(verify_receipt(&invalid, target, &"a".repeat(64), 5949, 10000).is_err());
        }
    }
    #[test]
    fn fatigue_and_height_use_separate_signed_and_physical_units_before_dispatch() {
        for (key, expected, requested, proof) in [
            ("fatigue", -250, 0, "directFatigueUnits"),
            ("heightCm", 180, 190, "directCentimetresUnits"),
        ] {
            let field = Field::parse(key).unwrap();
            let mut native = json!({"nativeValue":expected,"value":expected});
            native[proof] = json!(true);
            assert!(attribute_units_verified(&json!({}), &native, field).unwrap());
            assert_eq!(displayed_raw(field, expected).unwrap(), json!(expected));
            native.as_object_mut().unwrap().remove(proof);
            assert!(!attribute_units_verified(&json!({}), &native, field).unwrap());
            let mut apply = json!({"method":"gameEdit","phase":"apply","playerId":42,"field":key,"operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":expected,"requestedNative":requested});
            assert!(parse(&apply).is_ok());
            for invalid in if key == "fatigue" {
                vec![-501, 1001]
            } else {
                vec![0, 149, 213]
            } {
                apply["requestedNative"] = json!(invalid);
                assert!(parse(&apply).is_err());
            }
        }
        assert_eq!(
            displayed_raw(Field::parse("fatigue").unwrap(), 0).unwrap(),
            json!(0)
        );
        assert_eq!(
            displayed_raw(Field::parse("heightCm").unwrap(), 0).unwrap(),
            json!(0)
        );
    }
    #[test]
    fn reputation_units_are_not_stars_ability_or_ordinary_attribute_units() {
        let field = Field::parse("currentReputation").unwrap();
        assert!(field.is_reputation());
        assert!(!field.is_position());
        let native = json!({"nativeValue":7543,"value":7543,"directReputationUnits":true,"forbiddenNativeValue":0});
        assert!(attribute_units_verified(&json!({}), &native, field).unwrap());
        for key in ["value", "directReputationUnits", "forbiddenNativeValue"] {
            let mut invalid = native.clone();
            invalid.as_object_mut().unwrap().remove(key);
            assert!(!attribute_units_verified(&json!({}), &invalid, field).unwrap());
        }
        assert_eq!(displayed_raw(field, 7543).unwrap(), json!(7543));
        assert_eq!(displayed_raw(field, 0).unwrap(), json!(0));
        assert!(displayed_raw(field, 10001).is_err());
        let mut apply = json!({"method":"gameEdit","phase":"apply","playerId":42,"field":"currentReputation","operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":7543,"requestedNative":8000});
        assert!(parse(&apply).is_ok());
        for invalid in [0, -1, 10001] {
            apply["requestedNative"] = json!(invalid);
            assert!(parse(&apply).is_err());
        }
    }
    #[test]
    fn position_units_are_distinct_observe_zero_and_never_dispatch_zero() {
        let field = Field::parse("positionStriker").unwrap();
        let native =
            json!({"nativeValue":0,"value":0,"directPositionUnits":true,"forbiddenNativeValue":0});
        assert!(field.is_position());
        assert_eq!(displayed_raw(field, 0).unwrap(), json!(0));
        assert!(displayed_raw(field, 21).is_err());
        assert!(attribute_units_verified(&json!({}), &native, field).unwrap());
        for key in ["value", "directPositionUnits", "forbiddenNativeValue"] {
            let mut invalid = native.clone();
            invalid.as_object_mut().unwrap().remove(key);
            assert!(!attribute_units_verified(&json!({}), &invalid, field).unwrap());
        }
        let mut apply = json!({"method":"gameEdit","phase":"apply","playerId":42,"field":"positionStriker","operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":0,"requestedNative":12});
        assert!(parse(&apply).is_ok()); // native canEdit rejects current0 independently.
        apply["requestedNative"] = json!(0);
        assert!(parse(&apply).is_err());
        apply["expectedNative"] = json!(12);
        assert!(parse(&apply).is_err());
        apply["requestedNative"] = json!(21);
        assert!(parse(&apply).is_err());
        apply["requestedNative"] = json!(20);
        assert!(parse(&apply).is_ok());
    }
    #[test]
    fn scalar_wire_accepts_only_fixed_fields_and_integer_units() {
        let inspect =
            json!({"method":"gameEdit","phase":"inspect","playerId":42,"field":"currentAbility"});
        assert!(parse(&inspect).is_ok());
        for key in ["address", "property", "methodName", "clubId"] {
            let mut invalid = inspect.clone();
            invalid[key] = json!(1);
            assert!(parse(&invalid).is_err());
        }
        let mut money = json!({"method":"gameEdit","phase":"inspect","playerId":42,"field":"clubBalance","clubId":1871});
        assert!(parse(&money).is_ok());
        money["field"] = json!("Any.Property");
        assert!(parse(&money).is_err());
        let mut apply = json!({"method":"gameEdit","phase":"apply","playerId":42,"field":"conditionPercent","operationId":"a".repeat(32),"guard":"b".repeat(64),"expectedNative":9740,"requestedNative":9900});
        assert!(parse(&apply).is_ok());
        apply["requestedNative"] = json!(99.5);
        assert!(parse(&apply).is_err());
    }
    #[test]
    fn same_cached_values_do_not_authorize_a_replaced_source() {
        let a = json!({"phase":"ready","field":"conditionPercent","playerId":42,"personIndex":7,"playerName":"Fixture","anchorGuard":"a".repeat(64),"condition":97});
        let mut b = a.clone();
        b["condition"] = json!(99);
        assert!(same_source(&a, &b));
        b["anchorGuard"] = json!("b".repeat(64));
        assert!(!same_source(&a, &b));
    }
    #[test]
    fn unit_learning_requires_exact_ordinary_native_amount_and_club_agreement() {
        let field = Field::Club(finance_edits::Field::Balance);
        let source = json!({"clubId":1871,"sourceClubId":1871,"ordinaryValue":12345,"formattedValue":"£12.3K"});
        let mut native = json!({"guard":"91".repeat(32),"nativeValue":12346});
        assert!(!cash_units_verified(&source, &native, field).unwrap());
        native["nativeValue"] = json!(12345);
        assert!(cash_units_verified(&source, &native, field).unwrap());
        native["nativeValue"] = json!(20000);
        assert!(cash_units_verified(&source, &native, field).unwrap());
        native["guard"] = json!("92".repeat(32));
        assert!(!cash_units_verified(&source, &native, field).unwrap());
    }
    #[test]
    fn scalar_receipts_cannot_manufacture_actual_raw_acknowledgement() {
        let field = Field::Player(player_edits::PlayerEditField::Condition);
        let target = NativeTarget {
            field,
            player_id: 42,
            club_id: None,
            club_index: 0,
        };
        let guard = "a".repeat(64);
        let mut receipt = json!({"phase":"verified","field":"conditionPercent","playerId":42,"guard":guard,
            "nativeReadbackVerified":true,"nativeOwnerThread":true,"nativeBefore":9740,"nativeAfter":9900,
            "before":97,"after":99,"neighbouringFieldsPreserved":true,"nativeModelUpdate":false,"fixedConditionDataUpdate":true});
        assert!(verify_receipt(&receipt, target, &guard, 9740, 9900).is_ok());
        receipt["nativeBefore"] = json!(9700);
        assert!(verify_receipt(&receipt, target, &guard, 9740, 9900).is_err());
        receipt["nativeBefore"] = json!(9740);
        receipt["playerId"] = json!(43);
        assert!(verify_receipt(&receipt, target, &guard, 9740, 9900).is_err());
        receipt["playerId"] = json!(42);
        receipt["nativeOwnerThread"] = json!(false);
        assert!(verify_receipt(&receipt, target, &guard, 9740, 9900).is_err());
    }

    #[test]
    fn attribute_units_need_exact_ordinary_value_once_for_the_same_guard_and_field() {
        let field = Field::parse("acceleration").unwrap();
        let mut source = json!({"anchorGuard":"81".repeat(32),"ordinaryValue":14});
        let mut native = json!({"guard":"82".repeat(32),"nativeValue":15,"attributeScaleFlag":0});
        assert!(!attribute_units_verified(&source, &native, field).unwrap());
        native["nativeValue"] = json!(14);
        assert!(attribute_units_verified(&source, &native, field).unwrap());
        native["nativeValue"] = json!(16);
        assert!(attribute_units_verified(&source, &native, field).unwrap());
        assert!(
            !attribute_units_verified(&source, &native, Field::parse("pace").unwrap()).unwrap()
        );
        source["anchorGuard"] = json!("83".repeat(32));
        assert!(!attribute_units_verified(&source, &native, field).unwrap());
        native["attributeScaleFlag"] = json!(-1);
        assert!(!attribute_units_verified(&source, &native, field).unwrap());
        let hidden = Field::parse("consistency").unwrap();
        native["attributeScaleFlag"] = json!(0);
        assert!(attribute_units_verified(&source, &native, hidden).unwrap());
        assert!(displayed_raw(hidden, 21).is_err());
        let personality = Field::parse("professionalism").unwrap();
        native["attributeScaleFlag"] = json!(-1);
        assert!(!attribute_units_verified(&source, &native, personality).unwrap());
        native["directPersonalityUnits"] = json!(true);
        assert!(attribute_units_verified(&source, &native, personality).unwrap());
        native["nativeValue"] = json!(21);
        assert!(!attribute_units_verified(&source, &native, personality).unwrap());
    }
}
