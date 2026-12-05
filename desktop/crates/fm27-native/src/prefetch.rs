//! One-player diagnostic using the game's ordinary UI binding lifecycle.
//! Only fixed read paths are admitted. No gameplay setter, delegate callback,
//! manual binding Update or licence workflow is used. The production capture
//! can join a separately verified passive private-field read while its owned
//! source roots remain retained. Diagnostic JSON never supplies that join.
use super::{capture::Identity, load_guard, normalized_type, text, MainRuntime, Runtime, P};
use crate::record_resolver::{
    ObservedPlayer, ValidatedPrivateBatch, VerifiedNativeImage, VerifiedPassiveImage,
};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashSet},
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
#[path = "finance_read.rs"]
mod finance_read;
#[path = "game_edits.rs"]
mod game_edits;
#[path = "scalar_edits.rs"]
mod scalar_edits;
#[path = "staff_edits.rs"]
mod staff_edits;
#[path = "staff_read.rs"]
mod staff_read;
#[path = "tactic_catalog.rs"]
mod tactic_catalog;
#[path = "tactic_read.rs"]
mod tactic_read;
#[path = "typed_record.rs"]
mod typed_record;
// Closed first-subset normal Tempo coordinator. The trusted host persists the
// once-only intent before this fixed endpoint; no arbitrary event bridge exists.
#[path = "tactic_edit.rs"]
mod tactic_edit;
#[allow(dead_code)]
#[path = "tactic_event.rs"]
mod tactic_event;
#[path = "tactic_jobs.rs"]
mod tactic_jobs;
#[allow(dead_code)]
#[path = "tactic_tempo.rs"]
mod tactic_tempo;
// Closed own-code C++ exception boundary; no pointer or helper name is exposed
// by any request. Construct/copy remain unused until full clone admission.
#[allow(dead_code)]
#[path = "tactic_exception.rs"]
mod tactic_exception;

const DEADLINE: Duration = Duration::from_secs(10);
const DISPATCH_DEADLINE: Duration = Duration::from_secs(2);
const MAX_SAFE_ID: u64 = (1u64 << 53) - 1;
// Attribute values are references: PropertyValue is presentation text, while
// Min/Max preserve uncertainty. A range must not be reported as an exact value.
const PATHS: &[&str] = &[
    "Name",
    "UniqueId",
    "Age",
    "PositionCombinedString",
    "Condition",
    "Morale",
    "Minutes",
    "IsInjured",
    "AverageRating",
    "Fatigue",
    "Sharpness",
    "PlayerCurrentAbility",
    "PlayerPotentialAbility",
    "Footedness.PreferredFoot",
    "Footedness.PreferredFootString",
    "Footedness.LeftFootedness",
    "Footedness.RightFootedness",
    "Footedness.WeakFootAbility",
    "Footedness.WeakFootAbilityString",
    "AttributePace.PropertyValue",
    "AttributePace.AttributeMinValue",
    "AttributePace.AttributeMaxValue",
    "AttributeFinishing.PropertyValue",
    "AttributeFinishing.AttributeMinValue",
    "AttributeFinishing.AttributeMaxValue",
    "AttributeProfessionalism.PropertyValue",
    "AttributeProfessionalism.AttributeMinValue",
    "AttributeProfessionalism.AttributeMaxValue",
    "Consistency.PropertyValue",
    "Consistency.AttributeMinValue",
    "Consistency.AttributeMaxValue",
    "InjuryProneness.PropertyValue",
    "InjuryProneness.AttributeMinValue",
    "InjuryProneness.AttributeMaxValue",
    // Fixed, read-only domain diagnostics. Raw money is not assigned units or
    // admitted to a roster until runtime type/currency evidence is established.
    "Club.UniqueId",
    "Club.LongName",
    "Club.OverallBalance",
    "Club.TransferBudget",
    "Club.WageBudget",
    "Club.RemainingWageBudget",
    "Club.RemainingWageBudgetWithText",
    "Club.CurrentWageSpendingWithText",
    "Club.TotalDebt",
    "FullContract.IsValid",
    "FullContract.HasWage",
    "FullContract.Wage.DisplayValue",
    "FullContract.Wage.SortValue",
    "FullContract.HasEndDate",
    "FullContract.EndDateDescription",
    "FullContract.EndDateShortText",
    "FullContract.ContractTimeRemainingDecription",
];

#[derive(Clone, Debug)]
enum Command {
    GameEdit(game_edits::Command),
    ScalarEdit(scalar_edits::Command),
    Tactic(tactic_read::Command),
    TacticCatalog,
    Staff(staff_read::Command),
    Finance(finance_read::Command),
    Begin(u32),
    Poll(u64),
    Cancel(u64),
    Release,
    Expire(u64),
    CaptureBegin(bool),
    CaptureStep(u64),
    CapturePrivateTake(
        u64,
        mpsc::SyncSender<Result<production::PrivateTicket, String>>,
    ),
    CapturePrivateFinish(
        production::PrivateTicket,
        Arc<Result<ValidatedPrivateBatch, String>>,
    ),
    CaptureAbort(u64),
    CaptureExpire(u64),
    CaptureCleanup(u64),
    AnchorFingerprint,
    ContextFingerprint,
    RecordSources,
}

fn needs_fresh_dispatch(command: &Command) -> bool {
    if matches!(command, Command::Finance(command) if finance_read::is_cleanup(command)) {
        return false;
    }
    if matches!(command, Command::Staff(command) if staff_read::is_cleanup(command)) {
        return false;
    }
    if matches!(command, Command::Tactic(command) if tactic_read::is_edit_cleanup(command)) {
        return false;
    }
    if matches!(
        command,
        Command::GameEdit(game_edits::Command::Cleanup(_))
            | Command::ScalarEdit(scalar_edits::Command::Cleanup(_))
            | Command::ScalarEdit(scalar_edits::Command::Expire(_))
            | Command::Tactic(tactic_read::Command::Cancel(_))
            | Command::Tactic(tactic_read::Command::Expire(_))
            | Command::Tactic(tactic_read::Command::Cleanup(_))
    ) {
        return false;
    }
    // A queued cleanup remains necessary after a busy main queue recovers.
    // Its immutable probe ID prevents it from cancelling a replacement probe.
    matches!(
        command,
        Command::Finance(_)
            | Command::Begin(_)
            | Command::Poll(_)
            | Command::CaptureBegin(_)
            | Command::CaptureStep(_)
            | Command::CapturePrivateTake(_, _)
            | Command::CapturePrivateFinish(_, _)
            | Command::AnchorFingerprint
            | Command::ContextFingerprint
            | Command::RecordSources
            | Command::GameEdit(_)
            | Command::ScalarEdit(_)
            | Command::Tactic(_)
            | Command::TacticCatalog
            | Command::Staff(_)
    )
}

fn parse(request: &Value) -> Result<Command, String> {
    let object = request.as_object().ok_or("Invalid prefetch request")?;
    if object.keys().any(|key| {
        !matches!(
            key.as_str(),
            "method" | "phase" | "playerId" | "probeId" | "id" | "token"
        )
    }) {
        return Err("Prefetch accepts only the fixed one-player diagnostic contract".into());
    }
    match request.get("phase").and_then(Value::as_str) {
        Some("begin") if request.get("probeId").is_none() => {
            let id = request
                .get("playerId")
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| *value > 0)
                .ok_or("A positive player UID is required")?;
            Ok(Command::Begin(id))
        }
        Some(phase @ ("poll" | "cancel")) if request.get("playerId").is_none() => {
            let id = request
                .get("probeId")
                .and_then(Value::as_u64)
                .filter(|value| (1..=MAX_SAFE_ID).contains(value))
                .ok_or("Invalid prefetch probe ID")?;
            Ok(if phase == "poll" {
                Command::Poll(id)
            } else {
                Command::Cancel(id)
            })
        }
        _ => Err("Unsupported or mixed prefetch phase".into()),
    }
}

fn parse_context_probe(request: &Value) -> Result<Command, String> {
    let object = request.as_object().ok_or("Invalid context probe request")?;
    if object.get("method").and_then(Value::as_str) != Some("contextProbe")
        || object
            .keys()
            .any(|key| !matches!(key.as_str(), "method" | "id" | "token"))
    {
        return Err("Context validation accepts only a fixed no-argument request".into());
    }
    Ok(Command::ContextFingerprint)
}

#[repr(C)]
struct CharSpan {
    pointer: *const u16,
    length: i32,
    padding: u32,
}

struct Methods {
    build: P,
    create: P,
    get: P,
    remove: P,
}

fn field_layout(
    runtime: &MainRuntime,
    class: P,
    name: &str,
    kind: &str,
    offset: usize,
) -> Result<P, String> {
    let field = runtime
        .runtime
        .fields(class)
        .into_iter()
        .find(|field| unsafe {
            text((runtime.runtime.api.field_name)(*field)) == name
                && (runtime.runtime.api.field_flags)(*field) & 0x10 == 0
        })
        .ok_or_else(|| format!("Required managed field {name} is unavailable"))?;
    let actual = runtime
        .runtime
        .type_name(unsafe { (runtime.runtime.api.field_type)(field) });
    if normalized_type(&actual) != normalized_type(kind)
        || unsafe { (runtime.runtime.api.field_offset)(field) } != offset
    {
        return Err(format!("Unsupported managed layout for {name}"));
    }
    Ok(field)
}

impl Methods {
    fn resolve(runtime: &mut MainRuntime) -> Result<Self, String> {
        let bindings = runtime.class("SI.Bindable.dll", "SI.Bindable.Bindings")?;
        let utils = runtime.class("SI.Bindable.dll", "SI.Bindable.BindingUtils")?;
        let build = runtime.exact_method(
            utils,
            "BuildRequest",
            &["SI.Bindable.Bindings", "SI.Core.TypedValue"],
            "SI.Bindable.BindingUtils.RequestBuilder",
            true,
        )?;
        let create = runtime.exact_method(
            bindings,
            "Create",
            &[
                "SI.Bindable.Bindings.Key&",
                "System.ReadOnlySpan<System.Char>&",
                "SI.Bindable.Bindings.NodeFlags",
            ],
            "SI.Bindable.Bindings.Key",
            false,
        )?;
        let get = runtime.exact_method(
            bindings,
            "Get",
            &["SI.Bindable.Bindings.Key&"],
            "SI.Core.TypedValue",
            false,
        )?;
        let remove = runtime.exact_method(
            bindings,
            "Remove",
            &["SI.Bindable.Bindings.Key&"],
            "System.Void",
            false,
        )?;
        for (method, token) in [
            (build, 0x06001cbd),
            (create, 0x06000100),
            (get, 0x06000123),
            (remove, 0x0600011d),
        ] {
            if unsafe { (runtime.runtime.api.method_token)(method) } != token {
                return Err("The verified binding method token does not match this game".into());
            }
        }
        let class_for = |kind: P| unsafe { (runtime.runtime.api.class_from_type)(kind) };
        let key_class = class_for(unsafe { (runtime.runtime.api.method_return)(create) });
        let span_class = class_for(unsafe { (runtime.runtime.api.method_param)(create, 1) });
        let flags_class = class_for(unsafe { (runtime.runtime.api.method_param)(create, 2) });
        let builder_class = class_for(unsafe { (runtime.runtime.api.method_return)(build) });
        if runtime.value_size(key_class)? != 8
            || runtime.value_size(span_class)? != 16
            || runtime.value_size(flags_class)? != 1
            || runtime.value_size(builder_class)? != 24
        {
            return Err("The verified binding value sizes do not match this game".into());
        }
        field_layout(runtime, key_class, "m_key", "System.UInt64", 16)?;
        field_layout(runtime, flags_class, "value__", "System.Byte", 16)?;
        field_layout(runtime, span_class, "_length", "System.Int32", 24)?;
        let pointer = field_layout(
            runtime,
            span_class,
            "_pointer",
            "System.ByReference<System.Char>",
            16,
        )?;
        let reference_class = class_for(unsafe { (runtime.runtime.api.field_type)(pointer) });
        if runtime.value_size(reference_class)? != 8 {
            return Err("Unsupported managed span reference size".into());
        }
        field_layout(runtime, reference_class, "_value", "System.IntPtr", 16)?;
        field_layout(
            runtime,
            builder_class,
            "m_bindings",
            "SI.Bindable.Bindings",
            16,
        )?;
        field_layout(
            runtime,
            builder_class,
            "m_hasContexts",
            "System.Boolean",
            24,
        )?;
        field_layout(runtime, builder_class, "m_bound", "System.Boolean", 25)?;
        field_layout(
            runtime,
            builder_class,
            "<Root>k__BackingField",
            "SI.Bindable.Bindings.Key",
            32,
        )?;
        Ok(Self {
            build,
            create,
            get,
            remove,
        })
    }
}

#[derive(PartialEq, Eq)]
struct Anchor {
    manager: Identity,
    team: Identity,
    members: BTreeSet<Identity>,
    manager_pointer: usize,
    team_pointer: usize,
    list_pointer: usize,
    list_key: u64,
    list_version: i64,
    packed_date: u64,
    load_stamp: load_guard::LoadStamp,
}

impl Anchor {
    fn fingerprint(&self) -> Result<String, String> {
        let bytes=serde_json::to_vec(&json!({"manager":self.manager,"team":self.team,"members":self.members,
            "managerPointer":self.manager_pointer,"teamPointer":self.team_pointer,"listPointer":self.list_pointer,
            "listKey":self.list_key,"listVersion":self.list_version,"date":self.packed_date,
            "loadStamp":self.load_stamp})).map_err(|_|"Cannot encode game context guard")?;
        Ok(Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }

    fn report_load_id(&self) -> Result<String, String> {
        // The load guard changes on career transitions. Dates and the player
        // list can change during the same load without changing report identity.
        let bytes = serde_json::to_vec(&(&self.manager, &self.team, &self.load_stamp))
            .map_err(|_| "Cannot encode report load identity")?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}

fn current_anchor(runtime: &mut Runtime, system: P) -> Result<Anchor, String> {
    let root = runtime.field(system, "m_root")?;
    for path in ["game.GameProcessing", "game.GameSaving"] {
        let node = runtime.path_node(root, path)?;
        if runtime.node_value(system, node)? != json!(false) {
            return Err("Pause the game and wait until saving finishes".into());
        }
    }
    let manager_node = runtime.path_node(root, "game.GameCurrentManager")?;
    let manager = runtime.node_payload(system, manager_node)?;
    let manager_id = runtime
        .identity(manager)
        .ok_or("Current manager is unavailable")?;
    let team_node = runtime.path_node(root, "game.GameCurrentManagerClubTeam")?;
    let team = runtime.node_payload(system, team_node)?;
    let team_id = runtime
        .identity(team)
        .ok_or("Current team is unavailable")?;
    let date = runtime.path_node(root, "game.CurrentGameDate")?;
    let date = runtime.node_payload(system, date)?;
    let date = runtime.field(date, "m_packedDate")?;
    let packed_date = runtime.number(date)?;
    let mut candidate = runtime.field(root, "m_firstChild")?;
    let mut seen = HashSet::new();
    let mut sources = Vec::new();
    while !candidate.is_null() && seen.len() < 20_000 && seen.insert(candidate as usize) {
        let name = runtime.field(candidate, "m_name")?;
        if runtime
            .value(name)
            .as_str()
            .is_some_and(|name| name.starts_with("GameStateCache"))
        {
            if let (Ok(m), Ok(t), Ok(p)) = (
                runtime.path_node(candidate, "Manager"),
                runtime.path_node(candidate, "Manager.Club.MainTeam"),
                runtime.path_node(candidate, "Manager.Club.MainTeam.Players"),
            ) {
                let m = runtime.node_payload(system, m)?;
                let t = runtime.node_payload(system, t)?;
                if runtime.identity(m).as_ref() == Some(&manager_id)
                    && runtime.identity(t).as_ref() == Some(&team_id)
                {
                    sources.push((p, runtime.node_payload(system, p)?));
                }
            }
        }
        candidate = runtime.field(candidate, "m_nextSibling")?;
    }
    if !candidate.is_null() {
        return Err("The current-team root search was truncated or cyclic".into());
    }
    if sources.len() != 1 {
        return Err("Exactly one current first-team source is required".into());
    }
    let (node, list) = sources[0];
    let count = runtime.field(list, "_size")?;
    let count = runtime.number(count)?;
    if !(1..=500).contains(&count) {
        return Err("Invalid first-team list size".into());
    }
    let version = runtime.field(list, "_version")?;
    let version = runtime
        .value(version)
        .as_i64()
        .ok_or("Invalid first-team list version")?;
    let mut members = BTreeSet::new();
    for index in 0..count as usize {
        let member = runtime.list_item(list, index)?;
        let member = runtime.payload(member)?;
        let identity = runtime
            .identity(member)
            .ok_or("Invalid first-team player reference")?;
        if identity.0 != "FM.UI.PersonReference" || !members.insert(identity) {
            return Err("Duplicate or unsupported first-team player reference".into());
        }
    }
    let list_key = node_key(runtime, node, "m_key")?;
    Ok(Anchor {
        manager: manager_id,
        team: team_id,
        members,
        manager_pointer: manager as usize,
        team_pointer: team as usize,
        list_pointer: list as usize,
        list_key,
        list_version: version,
        packed_date,
        load_stamp: load_guard::read(runtime)?,
    })
}

fn player_source(
    runtime: &mut Runtime,
    system: P,
    anchor: &Anchor,
    player_id: u32,
) -> Result<(P, Identity), String> {
    let mapping = runtime.field(system, "m_contextMapping")?;
    let count = runtime.field(mapping, "_count")?;
    let count = runtime.number(count)?;
    if count > 100_000 {
        return Err("Context cache exceeds the diagnostic limit".into());
    }
    let entries = runtime.field(mapping, "_entries")?;
    let mut result: Option<(P, Identity)> = None;
    for index in 0..count as usize {
        let entry = runtime.array_item(entries, index)?;
        let next = runtime.field(entry, "next")?;
        if runtime.value(next).as_i64().is_some_and(|value| value < -1) {
            continue;
        }
        let key = runtime.field(entry, "key")?;
        let prop = runtime.field(key, "prop")?;
        if runtime.value(prop).as_str() != Some("UniqueId") {
            continue;
        }
        let source = runtime.field(key, "value")?;
        let person = runtime.payload(source)?;
        let Some(identity) = runtime.identity(person) else {
            continue;
        };
        if !anchor.members.contains(&identity) {
            continue;
        }
        let value = runtime.field(entry, "value")?;
        let data_key = runtime.field(value, "key")?;
        let data_key = runtime.field(data_key, "m_key")?;
        let data_key = runtime.number(data_key)?;
        if runtime.data_value(system, data_key)?.as_u64() != Some(player_id as u64) {
            continue;
        }
        if result
            .as_ref()
            .is_some_and(|(_, previous)| previous != &identity)
        {
            return Err("Conflicting current-team player UID".into());
        }
        result = Some((source, identity));
    }
    result.ok_or_else(|| "The requested UID has no verified current-team TypedValue source".into())
}

fn node_key(runtime: &mut Runtime, node: P, field: &str) -> Result<u64, String> {
    let key = runtime.field(node, field)?;
    // Node.m_key is a boxed Bindings.Key, just as m_dataKey is a boxed
    // DataKey. Both wrap UInt64 m_key; neither wrapper is an enum/scalar.
    let key = runtime.field(key, "m_key")?;
    runtime.number(key)
}

fn root_child(runtime: &mut Runtime, system: P, key: u64) -> Result<Option<P>, String> {
    let root = runtime.field(system, "m_root")?;
    let mut child = runtime.field(root, "m_firstChild")?;
    let mut seen = HashSet::new();
    while !child.is_null() && seen.len() < 20_000 && seen.insert(child as usize) {
        if node_key(runtime, child, "m_key")? == key {
            if runtime.field(child, "m_parent")? != root {
                return Err("Owned request root has an unexpected parent".into());
            }
            return Ok(Some(child));
        }
        child = runtime.field(child, "m_nextSibling")?;
    }
    if !child.is_null() {
        return Err(
            "Owned root absence cannot be established from a truncated or cyclic tree".into(),
        );
    }
    Ok(None)
}

struct Probe {
    runtime: MainRuntime,
    load_guard: load_guard::PinnedLoadGuard,
    methods: Methods,
    id: u64,
    player_id: u32,
    identity: Identity,
    anchor: Anchor,
    system: usize,
    source: usize,
    root: u64,
    root_name: String,
    root_data_key: u64,
    leaves: BTreeMap<&'static str, u64>,
    deadline: Instant,
}

fn formatted_cash(
    runtime: &mut MainRuntime,
    values: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    // The shipped cash translator performs this exact presentation call.
    // Values remain text in the product: no guessed exchange rate or period.
    let class = runtime.class("SI.Bindable.dll", "SI.Bindable.BindableTranslationUtils")?;
    let method = runtime.exact_method(
        class,
        "FormatCashValue",
        &["System.Double"],
        "System.String",
        true,
    )?;
    if unsafe { (runtime.runtime.api.method_token)(method) } != 0x06001c93 {
        return Err("The verified cash formatter token does not match this game".into());
    }
    let mut result = Map::new();
    for path in [
        "Club.OverallBalance",
        "Club.TransferBudget",
        "Club.WageBudget",
        "Club.RemainingWageBudget",
        "Club.TotalDebt",
    ] {
        let Some(raw) = values
            .get(path)
            .and_then(Value::as_i64)
            .and_then(|value| i32::try_from(value).ok())
        else {
            continue;
        };
        let mut amount = f64::from(raw);
        let formatted = runtime.invoke(
            method,
            ptr::null_mut(),
            &mut [(&mut amount as *mut f64).cast()],
        )?;
        let value = runtime.value(formatted);
        if let Some(text) = value.as_str().filter(|text| {
            !text.trim().is_empty()
                && text.chars().count() <= 200
                && !text.chars().any(char::is_control)
        }) {
            result.insert(path.into(), json!(text));
        }
    }
    Ok(result)
}

impl Probe {
    fn formatted_cash(
        &mut self,
        values: &Map<String, Value>,
    ) -> Result<Map<String, Value>, String> {
        formatted_cash(&mut self.runtime, values)
    }

    fn begin(player_id: u32) -> Result<Self, String> {
        Self::begin_paths(player_id, PATHS)
    }

    fn begin_paths(player_id: u32, paths: &'static [&'static str]) -> Result<Self, String> {
        if tactic_read::active() {
            return Err("A fixed tactic read or its owned cleanup is active".into());
        }
        let executable = std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
        let path = executable
            .parent()
            .and_then(std::path::Path::parent)
            .ok_or("Invalid game bundle path")?
            .join("Frameworks/GameAssembly.dylib");
        let mut runtime = MainRuntime::borrow(&path)?;
        let methods = Methods::resolve(&mut runtime)?;
        let system = runtime.runtime.binding_system()?;
        let anchor = current_anchor(&mut runtime.runtime, system)?;
        let load_guard = load_guard::pin(&mut runtime, &anchor.load_stamp)?;
        let (source, identity) = player_source(&mut runtime.runtime, system, &anchor, player_id)?;
        let system_handle = runtime.retain(system)?;
        let source_handle = runtime.retain(source)?;
        let builder = runtime.invoke(methods.build, ptr::null_mut(), &mut [system, source])?;
        let builder_handle = runtime.retain(builder)?;
        let key = runtime.field(builder, "<Root>k__BackingField")?;
        let key = runtime.field(key, "m_key")?;
        let root = runtime.runtime.number(key)?;
        if root == 0 {
            return Err("The game did not create an owned request root".into());
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mut probe = Self {
            runtime,
            load_guard,
            methods,
            id,
            player_id,
            identity,
            anchor,
            system: system_handle,
            source: source_handle,
            root,
            root_name: String::new(),
            root_data_key: 0,
            leaves: BTreeMap::new(),
            deadline: Instant::now() + DEADLINE,
        };
        // From this point every error drops Probe and cleans its own root.
        let node = root_child(&mut probe.runtime.runtime, system, root)?
            .ok_or("Owned request root is unavailable")?;
        let name = probe.runtime.field(node, "m_name")?;
        probe.root_name = probe
            .runtime
            .value(name)
            .as_str()
            .filter(|name| !name.is_empty() && name.len() <= 256)
            .ok_or("Owned request root has an invalid name")?
            .to_owned();
        probe.root_data_key = node_key(&mut probe.runtime.runtime, node, "m_dataKey")?;
        if probe.root_data_key == 0 {
            return Err("Owned source root has no data identity".into());
        }
        probe.runtime.release(builder_handle)?;
        for path in paths {
            let utf16: Vec<u16> = path.encode_utf16().collect();
            let mut span = CharSpan {
                pointer: utf16.as_ptr(),
                length: utf16.len() as i32,
                padding: 0,
            };
            let mut flags = 0u8; // Exact NodeFlags.None byte value.
            let mut root_key = root;
            let args = &mut [
                (&mut root_key as *mut u64).cast(),
                (&mut span as *mut CharSpan).cast(),
                (&mut flags as *mut u8).cast(),
            ];
            let key = probe.runtime.invoke(probe.methods.create, system, args)?;
            let key = probe.runtime.field(key, "m_key")?;
            let key = probe.runtime.runtime.number(key)?;
            if key == 0 || key == root {
                return Err("The game did not create the requested property leaf".into());
            }
            let leaf = probe.runtime.runtime.path_node(node, path)?;
            if node_key(&mut probe.runtime.runtime, leaf, "m_key")? != key {
                return Err("Requested leaf key does not match its owned path".into());
            }
            probe.leaves.insert(path, key);
        }
        if current_anchor(&mut probe.runtime.runtime, system)? != probe.anchor {
            return Err("Game context changed while opening the diagnostic".into());
        }
        Ok(probe)
    }

    fn owned_node(&mut self) -> Result<Option<P>, String> {
        self.runtime.require_main()?;
        let system = self.runtime.object(self.system)?;
        let Some(node) = root_child(&mut self.runtime.runtime, system, self.root)? else {
            return Ok(None);
        };
        let name = self.runtime.field(node, "m_name")?;
        if self.runtime.value(name).as_str() != Some(&self.root_name)
            || node_key(&mut self.runtime.runtime, node, "m_dataKey")? != self.root_data_key
        {
            return Err(
                "Owned binding identity changed; unrelated nodes will not be removed".into(),
            );
        }
        let source = self.runtime.object(self.source)?;
        let key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        let payload = self.runtime.runtime.data_payload(system, key)?;
        let original = self.runtime.runtime.payload(source)?;
        if payload != original {
            return Err("Owned binding source changed".into());
        }
        Ok(Some(node))
    }

    fn read(&mut self) -> Result<(Map<String, Value>, Vec<&'static str>), String> {
        self.runtime.require_main()?;
        let system = self.runtime.object(self.system)?;
        if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
            return Err("Game context changed during the diagnostic".into());
        }
        if self.owned_node()?.is_none() {
            return Err("The owned property request no longer exists".into());
        }
        let mut values = Map::new();
        let mut pending = Vec::new();
        for (&path, &key) in &self.leaves {
            let mut key = key;
            let value = self.runtime.invoke(
                self.methods.get,
                system,
                &mut [(&mut key as *mut u64).cast()],
            )?;
            let value = self.runtime.typed_value(value)?;
            // The probe reports only primitive data. Object handles are not a
            // substitute for a field value or a guessed numeric attribute.
            if value.is_null() || value.is_object() || value.is_array() {
                pending.push(path);
            } else {
                values.insert(path.to_owned(), value);
            }
        }
        if values
            .get("UniqueId")
            .and_then(Value::as_u64)
            .is_some_and(|id| id != self.player_id as u64)
        {
            return Err("Prefetched player UID does not match the selected player".into());
        }
        if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
            return Err("Game context changed while reading properties".into());
        }
        Ok((values, pending))
    }

    fn native_load_watch(&mut self) -> Result<crate::runtime::NativeLoadWatch, String> {
        self.runtime.require_main()?;
        let system = self.runtime.object(self.system)?;
        if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
            return Err("The scalar source changed before its engine handoff".into());
        }
        self.load_guard
            .native_watch(&mut self.runtime, &self.anchor.load_stamp)
    }

    fn cleanup(&mut self) -> Result<(), String> {
        if self.root == 0 {
            return Ok(());
        }
        self.runtime.require_main()?;
        let system = self.runtime.object(self.system)?;
        // If setup failed before ownership metadata was captured, the unique
        // root key was just created in this same main-thread call. No tick or
        // other caller has run yet; this is still this probe's own branch.
        let exists = if self.root_name.is_empty() || self.root_data_key == 0 {
            root_child(&mut self.runtime.runtime, system, self.root)?.is_some()
        } else {
            self.owned_node()?.is_some()
        };
        if exists {
            let mut key = self.root;
            self.runtime.invoke(
                self.methods.remove,
                system,
                &mut [(&mut key as *mut u64).cast()],
            )?;
            if root_child(&mut self.runtime.runtime, system, self.root)?.is_some() {
                return Err("Owned property root was not removed".into());
            }
        }
        self.root = 0;
        Ok(())
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

#[derive(Default)]
struct State {
    active: Option<Probe>,
    last: Option<(u64, Value)>,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn complete(
    state: &mut State,
    mut probe: Probe,
    status: &str,
    reason: Option<String>,
    values: Map<String, Value>,
    pending: Vec<&'static str>,
) -> Result<Value, String> {
    let formatted = probe.formatted_cash(&values);
    probe.cleanup()?;
    let (formatted, formatter_error) = match formatted {
        Ok(values) => (values, None),
        Err(error) => (Map::new(), Some(error)),
    };
    let report = json!({"probeId":probe.id,"playerId":probe.player_id,"status":status,
        "reason":reason,"values":values,"pending":pending,"requested":PATHS.len(),
        "formattedByGame":formatted,"formatterError":formatter_error,
        "sourceClass":probe.identity.0,"sourceIndex":probe.identity.1,"rootRemoved":true,
        "diagnosticOnly":true});
    state.last = Some((probe.id, report.clone()));
    Ok(report)
}

fn execute(command: Command) -> Result<Value, String> {
    if let Command::Finance(command) = &command {
        if matches!(command, finance_read::Command::Begin(_)) {
            capture_allowed()?;
        }
        return finance_read::execute(command.clone());
    }
    if finance_read::active()
        && match &command {
            Command::Staff(command) => !staff_read::is_cleanup(command),
            Command::Tactic(command) => !tactic_read::is_edit_cleanup(command),
            Command::GameEdit(command) => !matches!(command, game_edits::Command::Cleanup(_)),
            Command::ScalarEdit(command) => !matches!(
                command,
                scalar_edits::Command::Cleanup(_) | scalar_edits::Command::Expire(_)
            ),
            Command::Begin(_)
            | Command::Poll(_)
            | Command::CaptureBegin(_)
            | Command::CaptureStep(_)
            | Command::CapturePrivateTake(_, _)
            | Command::CapturePrivateFinish(_, _)
            | Command::TacticCatalog => true,
            _ => false,
        }
    {
        return Err("An ordinary financial read or its owned cleanup is active".into());
    }
    if let Command::Staff(command) = command {
        return staff_read::execute(command);
    }
    if matches!(
        &command,
        Command::Begin(_)
            | Command::CaptureBegin(_)
            | Command::GameEdit(
                game_edits::Command::Begin(_) | game_edits::Command::Dispatch { .. }
            )
            | Command::ScalarEdit(scalar_edits::Command::Begin { .. })
    ) || matches!(&command, Command::Tactic(command) if !tactic_read::is_edit_cleanup(command))
    {
        // An uncertain staff setter cannot be cleared by an ordinary roster
        //capture or a different editor domain. The private current-target
        //worker above deliberately uses its own sealed admission path.
        staff_edits::capture_allowed()?;
    }
    if staff_read::active()
        && (matches!(
            &command,
            Command::Begin(_)
                | Command::CaptureBegin(_)
                | Command::TacticCatalog
                | Command::GameEdit(game_edits::Command::Begin(_))
                | Command::ScalarEdit(scalar_edits::Command::Begin { .. })
        ) || matches!(&command, Command::Tactic(command) if !tactic_read::is_edit_cleanup(command)))
    {
        return Err("An ordinary staff read or its owned cleanup is active".into());
    }
    if let Command::Tactic(command) = command {
        return tactic_read::execute(command);
    }
    if let Command::TacticCatalog = command {
        return tactic_catalog::read_loaded();
    }
    if let Command::ScalarEdit(command) = command {
        return scalar_edits::execute(command);
    }
    if let Command::GameEdit(command) = command {
        return game_edits::execute(command);
    }
    if matches!(
        command,
        Command::AnchorFingerprint | Command::ContextFingerprint | Command::RecordSources
    ) {
        let executable = std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
        let path = executable
            .parent()
            .and_then(std::path::Path::parent)
            .ok_or("Invalid game bundle path")?
            .join("Frameworks/GameAssembly.dylib");
        let mut runtime = MainRuntime::borrow(&path)?;
        let system = runtime.runtime.binding_system()?;
        let anchor = current_anchor(&mut runtime.runtime, system)?;
        // The coordinator compares opaque equality guards, never mutable
        // managed pointers or handles across threads.
        let digest = anchor.fingerprint()?;
        if current_anchor(&mut runtime.runtime, system)? != anchor {
            return Err("Game context changed during fixed context validation".into());
        }
        // A quarantined mutation registry cannot disable read-only context
        //validation. The capture/edit gates remain independently closed.
        let _ = tactic_jobs::observe_context(&digest);
        if matches!(command, Command::ContextFingerprint) {
            return Ok(json!({"fingerprint":digest,"reportLoad":anchor.report_load_id()?}));
        }
        let guarded = json!({"fingerprint":digest,"loadStamp":anchor.load_stamp});
        if matches!(command, Command::AnchorFingerprint) {
            return Ok(guarded);
        }
        let cache = runtime
            .runtime
            .passive_properties(system, &anchor.members)?;
        let mut players = Vec::new();
        let mut uids = HashSet::new();
        for identity in &anchor.members {
            if identity.0 != "FM.UI.PersonReference" || !(0..=0x7fffff).contains(&identity.1) {
                return Err("Unsupported native person database reference".into());
            }
            let uid = cache
                .get(identity)
                .and_then(|fields| fields.get("UniqueId"))
                .and_then(Value::as_u64)
                .and_then(|uid| u32::try_from(uid).ok())
                .filter(|uid| *uid > 0)
                .ok_or("A diagnostic person reference has no current UID observation")?;
            if !uids.insert(uid) {
                return Err("Conflicting diagnostic person UID".into());
            }
            players.push(json!({"id":uid,"index":identity.1}));
        }
        if current_anchor(&mut runtime.runtime, system)? != anchor {
            return Err("Game context changed during diagnostic reference selection".into());
        }
        return Ok(json!({"anchor":guarded,"players":players}));
    }
    if matches!(
        command,
        Command::CaptureBegin(_)
            | Command::CaptureStep(_)
            | Command::CapturePrivateTake(_, _)
            | Command::CapturePrivateFinish(_, _)
            | Command::CaptureAbort(_)
            | Command::CaptureExpire(_)
            | Command::CaptureCleanup(_)
    ) {
        return production::execute(command);
    }
    STATE.with(|cell| {
        let mut state = cell.try_borrow_mut().map_err(|_| "Another main-thread diagnostic is executing")?;
        match command {
            Command::Begin(player_id) => {
                if game_edits::active() { return Err("A verified game edit is active".into()); }
                if production::active() { return Err("A native first-team capture is active".into()); }
                if state.active.is_some() { return Err("A one-player diagnostic is already active; poll or cancel it first".into()); }
                if NEXT_ID.load(Ordering::Relaxed) > MAX_SAFE_ID { return Err("Diagnostic identifier limit reached".into()); }
                let probe = Probe::begin(player_id)?;
                let report = json!({"probeId":probe.id,"playerId":player_id,"status":"pending","requested":PATHS.len(),"deadlineMs":DEADLINE.as_millis(),"diagnosticOnly":true});
                let id = probe.id;
                state.last = None;
                state.active = Some(probe);
                schedule_expiry(id);
                Ok(report)
            }
            Command::Poll(id) | Command::Expire(id) => {
                if let Some((previous, report)) = &state.last { if *previous == id { return Ok(report.clone()); } }
                if !state.active.as_ref().is_some_and(|probe| probe.id == id) { return Err("Unknown or replaced diagnostic probe".into()); }
                let mut probe = state.active.take().ok_or("Diagnostic is unavailable")?;
                match probe.read() {
                    Ok((values, pending)) if pending.is_empty() => complete(&mut state, probe, "complete", None, values, pending),
                    Ok((values, pending)) if Instant::now() >= probe.deadline => complete(&mut state, probe, "partial", Some("Some fixed read paths did not yield primitive values before the deadline".into()), values, pending),
                    Ok((values, pending)) => {
                        let result = json!({"probeId":id,"playerId":probe.player_id,"status":"pending","values":values,"pending":pending,"requested":PATHS.len(),"diagnosticOnly":true});
                        state.active = Some(probe);
                        Ok(result)
                    }
                    Err(reason) => complete(&mut state, probe, "failed", Some(reason), Map::new(), Vec::new()),
                }
            }
            Command::Cancel(id) => {
                if !state.active.as_ref().is_some_and(|probe| probe.id == id) {
                    if let Some((previous, report)) = &state.last { if *previous == id { return Ok(report.clone()); } }
                    return Err("Unknown or replaced diagnostic probe".into());
                }
                let probe = state.active.take().ok_or("Diagnostic is unavailable")?;
                complete(&mut state, probe, "cancelled", None, Map::new(), Vec::new())
            }
            Command::Release => {
                let mut errors = Vec::new();
                if let Err(error) = game_edits::cancel() { errors.push(error); }
                // Retirement of one domain must not be skipped because a
                //different domain's owned cleanup remains uncertain.
                if let Err(error) = tactic_read::cancel() { errors.push(error); }
                if let Err(error) = staff_read::cancel() { errors.push(error); }
                if let Err(error) = finance_read::cancel() { errors.push(error); }
                if let Some(probe) = state.active.take() {
                    if let Err(error) = complete(&mut state, probe, "cancelled", Some("Native session released".into()), Map::new(), Vec::new()) { errors.push(error); }
                }
                if let Err(error) = production::cancel() { errors.push(error); }
                if errors.is_empty() { Ok(json!({"cancelled":true})) }
                else { Err(errors.join("; ")) }
            }
            _ => Err("Unsupported main-thread command".into()),
        }
    })
}

#[cfg(target_os = "macos")]
mod queue {
    use super::*;
    unsafe extern "C" {
        static _dispatch_main_q: u8;
        fn dispatch_async_f(queue: P, context: P, function: extern "C" fn(P));
        fn dispatch_after_f(when: u64, queue: P, context: P, function: extern "C" fn(P));
        fn dispatch_time(when: u64, delta: i64) -> u64;
        fn pthread_main_np() -> i32;
    }
    struct Job {
        command: Command,
        deadline: Instant,
        reply: Option<mpsc::SyncSender<Result<Value, String>>>,
    }
    extern "C" fn run(context: P) {
        let job = unsafe { Box::from_raw(context.cast::<Job>()) };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if needs_fresh_dispatch(&job.command) && Instant::now() > job.deadline {
                return Err("Main-thread diagnostic dispatch expired before execution".into());
            }
            execute(job.command.clone())
        }))
        .unwrap_or_else(|_| Err("Main-thread diagnostic failed and unwound".into()));
        if let Some(reply) = job.reply {
            let _ = reply.send(result);
        }
    }
    pub(super) fn call(command: Command) -> Result<Value, String> {
        if unsafe { pthread_main_np() } == 1 {
            return execute(command);
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        let job = Box::new(Job {
            command,
            deadline: Instant::now() + DISPATCH_DEADLINE,
            reply: Some(sender),
        });
        unsafe {
            dispatch_async_f(
                ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                Box::into_raw(job).cast(),
                run,
            );
        }
        receiver
            .recv_timeout(DISPATCH_DEADLINE)
            .map_err(|_| "The game main thread did not service the diagnostic in time")?
    }
    pub(super) fn on_main() -> bool {
        (unsafe { pthread_main_np() }) == 1
    }
    pub(super) fn post(command: Command, delay: Duration) {
        let job = Box::new(Job {
            command,
            deadline: Instant::now() + delay + DISPATCH_DEADLINE,
            reply: None,
        });
        unsafe {
            dispatch_after_f(
                dispatch_time(0, delay.as_nanos().min(i64::MAX as u128) as i64),
                ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                Box::into_raw(job).cast(),
                run,
            );
        }
    }
    pub(super) fn expiry(id: u64) {
        let job = Box::new(Job {
            command: Command::Expire(id),
            deadline: Instant::now() + DEADLINE + Duration::from_secs(30),
            reply: None,
        });
        unsafe {
            dispatch_after_f(
                dispatch_time(0, DEADLINE.as_nanos() as i64),
                ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
                Box::into_raw(job).cast(),
                run,
            );
        }
    }
}

fn schedule_expiry(id: u64) {
    #[cfg(target_os = "macos")]
    queue::expiry(id);
}
pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    let command = parse(request)?;
    #[cfg(target_os = "macos")]
    {
        queue::call(command)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = command;
        Err("Managed property diagnostics require macOS".into())
    }
}

pub(super) fn dispatch_game_edit(request: &Value) -> Result<Value, String> {
    game_edits::dispatch(request)
}
fn capture_allowed() -> Result<(), String> {
    tactic_jobs::capture_allowed()?;
    staff_edits::capture_allowed()?;
    if staff_read::active() {
        return Err("An ordinary staff read or cleanup is active".into());
    }
    if finance_read::active() {
        return Err("An ordinary financial read or cleanup is active".into());
    }
    if crate::engine_queue::busy() {
        return Err("nativeEngineActionUnresolved".into());
    }
    Ok(())
}
pub(super) fn native_engine_became_idle() {
    scalar_edits::native_engine_became_idle();
    tactic_read::native_engine_became_idle();
    staff_read::native_engine_became_idle();
}
pub(super) fn tactic_probe(request: &Value) -> Result<Value, String> {
    tactic_read::dispatch(request)
}
pub(super) fn staff_snapshot(request: &Value) -> Result<Value, String> {
    staff_read::dispatch(request)
}
pub(super) fn finance_snapshot(request: &Value) -> Result<Value, String> {
    finance_read::dispatch(request)
}
pub(super) fn staff_edit(request: &Value) -> Result<Value, String> {
    staff_edits::dispatch(request)
}
pub(super) fn tactic_snapshot(request: &Value) -> Result<Value, String> {
    tactic_read::snapshot(request)
}
pub(super) fn tactic_catalog(request: &Value) -> Result<Value, String> {
    tactic_catalog::dispatch(request)
}
pub(super) fn tactic_write_readiness(request: &Value) -> Result<Value, String> {
    tactic_catalog::readiness(request)
}
pub(super) fn tactic_edit(request: &Value) -> Result<Value, String> {
    tactic_jobs::dispatch(request)
}
pub(super) fn context_probe(request: &Value) -> Result<Value, String> {
    queue::call(parse_context_probe(request)?)
}
pub(super) fn cancel_on_release() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        queue::call(Command::Release).map(|_| ())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

pub(super) fn diagnostic_anchor() -> Result<Value, String> {
    queue::call(Command::AnchorFingerprint)
}

pub(super) fn diagnostic_sources() -> Result<Value, String> {
    queue::call(Command::RecordSources)
}

pub(super) fn capture_current_team() -> Result<Value, String> {
    #[cfg(target_os = "macos")]
    {
        // The opaque capability is constructed here, on the detached worker,
        // from the exact native image when available. When the optional C++
        // native layout has not been verified for this game build, ordinary
        // managed squad capture still succeeds while private/hidden fields
        // remain absent (fail-closed) and no native RVAs are dereferenced.
        let started = Instant::now();
        let image = VerifiedPassiveImage::current().ok();
        production::capture(image.as_ref(), started)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Live first-team capture requires macOS".into())
    }
}

mod production {
    use super::super::capture::{Properties, HIDDEN_ATTRIBUTES, NORMAL_ATTRIBUTES};
    use super::*;

    const READ_LIMIT: Duration = Duration::from_secs(15);
    const PRIVATE_LIMIT: Duration = Duration::from_secs(6);
    const CLEANUP_LIMIT: Duration = Duration::from_secs(10);
    const FRAME_BUDGET: Duration = Duration::from_millis(4);
    // Permit more inexpensive operations within the same 4ms frame budget.
    // The wall-clock guard is still checked before every operation; fields,
    // deadlines and context validation stay identical. Live timing is pending.
    const MAX_CALLS: usize = 64;
    const FRAME_GAP: Duration = Duration::from_millis(8);
    const TEAM: &[&str] = &[
        "Name",
        "Club.UniqueId",
        "Club.OverallBalance",
        "Club.TransferBudget",
        "Club.TotalDebt",
        "Club.RemainingWageBudgetWithText",
        "Club.CurrentWageSpendingWithText",
    ];
    const CONTRACT: &[&str] = &[
        "FullContract.IsValid",
        "FullContract.HasWage",
        "FullContract.Wage.DisplayValue",
        "FullContract.HasEndDate",
        "FullContract.EndDateShortText",
        "FullContract.ContractTimeRemainingDecription",
    ];
    const CORE: &[&str] = &[
        "Name",
        "UniqueId",
        "PositionCombinedString",
        "Age",
        "Condition",
        "IsInjured",
        "Footedness.LeftFootedness",
        "Footedness.RightFootedness",
        "Morale",
        "Minutes",
        "Footedness.PreferredFoot",
        "Footedness.PreferredFootString",
        "AverageRating",
        "PlayerCurrentAbility",
        "PlayerPotentialAbility",
    ];

    fn player_paths() -> Vec<String> {
        let mut paths: Vec<String> = CORE.iter().map(|path| (*path).to_owned()).collect();
        for (_, property) in NORMAL_ATTRIBUTES.iter().chain(HIDDEN_ATTRIBUTES) {
            for suffix in ["AttributeMinValue", "AttributeMaxValue"] {
                paths.push(format!("{property}.{suffix}"));
            }
        }
        paths.extend(CONTRACT.iter().map(|path| (*path).to_owned()));
        paths
    }

    struct Source {
        identity: Identity,
        uid: Option<u32>,
        handle: usize,
    }
    struct OwnedRoot {
        source: Source,
        key: u64,
        name: String,
        data_key: u64,
        node: usize,
    }
    struct Query {
        owner: usize,
        path: String,
        key: Option<u64>,
        value: Option<Value>,
    }

    /// Owned primitives for exactly one suspended capture. No managed handle
    /// or native pointer crosses the worker boundary. This is not Deserialize.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct PrivateTicket {
        capture_id: u64,
        nonce: u64,
        observed: Vec<ObservedPlayer>,
    }

    fn check_private_ticket(
        expected: &PrivateTicket,
        returned: &PrivateTicket,
        current: &[ObservedPlayer],
        dispatched: bool,
        now: Instant,
        deadline: Instant,
    ) -> Result<(), String> {
        if !dispatched || expected != returned || expected.observed != current || now >= deadline {
            return Err("Private player read belongs to a changed or expired capture".into());
        }
        Ok(())
    }

    static NEXT_PRIVATE_NONCE: AtomicU64 = AtomicU64::new(1);

    fn next_private_nonce(counter: &AtomicU64) -> Result<u64, String> {
        let mut value = counter.load(Ordering::Relaxed);
        loop {
            let next = value
                .checked_add(1)
                .ok_or("Private capture nonce exhausted")?;
            match counter.compare_exchange_weak(value, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return Ok(value),
                Err(current) => value = current,
            }
        }
    }

    fn capture_time(now: Instant, deadline: Instant) -> Result<(), String> {
        if now >= deadline {
            return Err("Native capture cleanup exceeded its bounded response deadline".into());
        }
        Ok(())
    }

    fn capture_failure(result: &mut Option<Result<Value, String>>, reason: String) {
        if !matches!(result.as_ref(), Some(Err(_))) {
            *result = Some(Err(reason));
        }
    }

    enum Stage {
        Roots,
        Leaves,
        ReadCore,
        Read,
        PrivatePending,
        Cleanup,
    }

    fn expire_private_capture(
        stage: &mut Stage,
        cursor: &mut usize,
        result: &mut Option<Result<Value, String>>,
        deadline: Option<Instant>,
        now: Instant,
    ) {
        if matches!(stage, Stage::PrivatePending) && deadline.is_none_or(|deadline| now >= deadline)
        {
            capture_failure(
                result,
                "Private player read expired before admission".into(),
            );
            *stage = Stage::Cleanup;
            *cursor = 0;
        }
    }

    fn abort_capture(
        stage: &mut Stage,
        cursor: &mut usize,
        result: &mut Option<Result<Value, String>>,
    ) {
        capture_failure(
            result,
            "Native current-team capture was cancelled or reached its deadline".into(),
        );
        if !matches!(stage, Stage::Cleanup) {
            *stage = Stage::Cleanup;
            *cursor = 0;
        }
    }
    pub(super) fn should_enter_private_stage(enable_private: bool, root_count: usize) -> bool {
        enable_private && root_count <= 129
    }
    struct Batch {
        id: u64,
        enable_private: bool,
        runtime: MainRuntime,
        methods: Methods,
        system: usize,
        anchor: Anchor,
        load_guard: load_guard::PinnedLoadGuard,
        roots: Vec<OwnedRoot>,
        queries: Vec<Query>,
        stage: Stage,
        cursor: usize,
        core_end: usize,
        core_read: bool,
        read_rounds: usize,
        opened_at: Option<Instant>,
        last_progress: Instant,
        deadline: Instant,
        result: Option<Result<Value, String>>,
        private_ticket: Option<PrivateTicket>,
        private_deadline: Option<Instant>,
        private_dispatched: bool,
        cleanup_failures: Vec<String>,
    }
    #[derive(Default)]
    struct Batches {
        active: Option<Batch>,
        last: Option<(u64, Result<Value, String>)>,
    }
    thread_local! { static BATCHES: RefCell<Batches> = RefCell::new(Batches::default()); }

    fn typed_node(runtime: &mut Runtime, system: P, node: P) -> Result<P, String> {
        let key = node_key(runtime, node, "m_dataKey")?;
        let data = runtime.field(system, "m_data")?;
        let entry = runtime.list_item(data, (key & 0xffff_ffff) as usize)?;
        let actual = runtime.field(entry, "key")?;
        let actual = runtime.field(actual, "m_key")?;
        if runtime.number(actual)? != key {
            return Err("Current team data key changed".into());
        }
        runtime.field(entry, "m_value")
    }

    fn sources(
        runtime: &mut MainRuntime,
        system: P,
        anchor: &Anchor,
    ) -> Result<Vec<OwnedRoot>, String> {
        let root = runtime.field(system, "m_root")?;
        let node = runtime
            .runtime
            .path_node(root, "game.GameCurrentManagerClubTeam")?;
        let team = typed_node(&mut runtime.runtime, system, node)?;
        let payload = runtime.runtime.payload(team)?;
        if runtime.runtime.identity(payload).as_ref() != Some(&anchor.team) {
            return Err("Current team TypedValue does not match its anchor".into());
        }
        let mut roots = vec![OwnedRoot {
            source: Source {
                identity: anchor.team.clone(),
                uid: None,
                handle: runtime.retain(team)?,
            },
            key: 0,
            name: String::new(),
            data_key: 0,
            node: 0,
        }];
        let mapping = runtime.field(system, "m_contextMapping")?;
        let mapping_version = runtime.field(mapping, "_version")?;
        let mapping_version = runtime.value(mapping_version);
        let count = runtime.field(mapping, "_count")?;
        let count = runtime.runtime.number(count)?;
        if count > 100_000 {
            return Err("Current binding context count exceeds capture bounds".into());
        }
        let entries = runtime.field(mapping, "_entries")?;
        let mut players: BTreeMap<Identity, (u32, P)> = BTreeMap::new();
        let mut uids = BTreeMap::new();
        for index in 0..count as usize {
            let entry = runtime.runtime.array_item(entries, index)?;
            let next = runtime.field(entry, "next")?;
            if runtime.value(next).as_i64().is_some_and(|value| value < -1) {
                continue;
            }
            let key = runtime.field(entry, "key")?;
            let prop = runtime.field(key, "prop")?;
            if runtime.value(prop).as_str() != Some("UniqueId") {
                continue;
            }
            let wrapper = runtime.field(key, "value")?;
            let person = runtime.runtime.payload(wrapper)?;
            let Some(identity) = runtime.runtime.identity(person) else {
                continue;
            };
            if !anchor.members.contains(&identity) {
                continue;
            }
            let value = runtime.field(entry, "value")?;
            let key = runtime.field(value, "key")?;
            let key = runtime.field(key, "m_key")?;
            let key = runtime.runtime.number(key)?;
            let uid = runtime
                .runtime
                .data_value(system, key)?
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| *value > 0);
            let Some(uid) = uid else {
                continue;
            };
            if players.get(&identity).is_some_and(|(old, _)| *old != uid)
                || uids.get(&uid).is_some_and(|old| old != &identity)
            {
                return Err("Conflicting current-team player identity".into());
            }
            uids.insert(uid, identity.clone());
            players.insert(identity, (uid, wrapper));
        }
        let final_mapping_version = runtime.field(mapping, "_version")?;
        if runtime.value(final_mapping_version) != mapping_version {
            return Err("Current binding sources changed during UID selection".into());
        }
        if players.len() != anchor.members.len() {
            return Err("A current-team player has no verified UID source".into());
        }
        for (identity, (uid, wrapper)) in players {
            roots.push(OwnedRoot {
                source: Source {
                    identity,
                    uid: Some(uid),
                    handle: runtime.retain(wrapper)?,
                },
                key: 0,
                name: String::new(),
                data_key: 0,
                node: 0,
            });
        }
        Ok(roots)
    }

    impl Batch {
        fn begin(enable_private: bool) -> Result<Self, String> {
            if game_edits::active() {
                return Err("A verified game edit is active".into());
            }
            let executable =
                std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
            let path = executable
                .parent()
                .and_then(std::path::Path::parent)
                .ok_or("Invalid game bundle path")?
                .join("Frameworks/GameAssembly.dylib");
            let mut runtime = MainRuntime::borrow(&path)?;
            let methods = Methods::resolve(&mut runtime)?;
            let system = runtime.runtime.binding_system()?;
            let anchor = current_anchor(&mut runtime.runtime, system)?;
            if current_anchor(&mut runtime.runtime, system)? != anchor {
                return Err("Game context changed before capture admission".into());
            }
            tactic_jobs::observe_context(&anchor.fingerprint()?)?;
            super::capture_allowed()?;
            let load_guard = load_guard::pin(&mut runtime, &anchor.load_stamp)?;
            let roots = sources(&mut runtime, system, &anchor)?;
            let system_handle = runtime.retain(system)?;
            let mut queries: Vec<Query> = TEAM
                .iter()
                .map(|path| Query {
                    owner: 0,
                    path: (*path).into(),
                    key: None,
                    value: None,
                })
                .collect();
            // Round-robin setup opens mandatory paths for every member before
            // spending time on optional attributes for any one member.
            for path in player_paths() {
                for owner in 1..roots.len() {
                    queries.push(Query {
                        owner,
                        path: path.clone(),
                        key: None,
                        value: None,
                    });
                }
            }
            if queries.len() > 70_000 {
                return Err("First-team property plan exceeds capture bounds".into());
            }
            if current_anchor(&mut runtime.runtime, system)? != anchor {
                return Err("Game context changed while selecting player sources".into());
            }
            super::capture_allowed()?;
            let now = Instant::now();
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let core_end = TEAM.len() + CORE.len() * (roots.len() - 1);
            Ok(Self {
                id,
                enable_private,
                runtime,
                methods,
                system: system_handle,
                anchor,
                load_guard,
                roots,
                queries,
                stage: Stage::Roots,
                cursor: 0,
                core_end,
                core_read: false,
                read_rounds: 0,
                opened_at: None,
                last_progress: now,
                deadline: now + READ_LIMIT,
                result: None,
                private_ticket: None,
                private_deadline: None,
                private_dispatched: false,
                cleanup_failures: Vec::new(),
            })
        }

        fn fail(&mut self, reason: String) {
            // A composed roster is still provisional until every join and
            // cleanup guard passes. Never preserve Some(Ok) after a failure.
            capture_failure(&mut self.result, reason);
            self.stage = Stage::Cleanup;
            self.cursor = 0;
        }

        fn validate_load_guard(&mut self) -> Result<(), String> {
            let stamp = load_guard::read(&mut self.runtime.runtime)?;
            self.load_guard.check(&mut self.runtime, &stamp)
        }

        fn checked_root(&mut self, owner: usize) -> Result<Option<P>, String> {
            let system = self.runtime.object(self.system)?;
            let root = &self.roots[owner];
            let node = self.runtime.object(root.node)?;
            let parent = self.runtime.field(node, "m_parent")?;
            if parent.is_null() {
                return Ok(None);
            }
            if parent != self.runtime.field(system, "m_root")?
                || node_key(&mut self.runtime.runtime, node, "m_key")? != root.key
            {
                return Err("Owned capture root was replaced".into());
            }
            let name = self.runtime.field(node, "m_name")?;
            if self.runtime.value(name).as_str() != Some(&root.name)
                || node_key(&mut self.runtime.runtime, node, "m_dataKey")? != root.data_key
            {
                return Err(
                    "Owned capture root identity changed; unrelated nodes will not be removed"
                        .into(),
                );
            }
            let source = self.runtime.object(root.source.handle)?;
            let original = self.runtime.runtime.payload(source)?;
            let value = self.runtime.runtime.data_payload(system, root.data_key)?;
            if original != value {
                return Err("Owned capture root source changed".into());
            }
            Ok(Some(node))
        }

        fn open_root(&mut self, owner: usize) -> Result<(), String> {
            let system = self.runtime.object(self.system)?;
            let source = self.runtime.object(self.roots[owner].source.handle)?;
            let builder =
                self.runtime
                    .invoke(self.methods.build, ptr::null_mut(), &mut [system, source])?;
            let builder_handle = self.runtime.retain(builder)?;
            let key = self.runtime.field(builder, "<Root>k__BackingField")?;
            let key = self.runtime.field(key, "m_key")?;
            let key = self.runtime.runtime.number(key)?;
            if key == 0 {
                return Err("The game did not create an owned capture root".into());
            }
            self.roots[owner].key = key;
            let metadata: Result<(), String> = (|| {
                let node = root_child(&mut self.runtime.runtime, system, key)?
                    .ok_or("Owned capture root is unavailable")?;
                let name = self.runtime.field(node, "m_name")?;
                let name = self
                    .runtime
                    .value(name)
                    .as_str()
                    .filter(|name| !name.is_empty() && name.len() <= 256)
                    .ok_or("Owned capture root has an invalid name")?
                    .to_owned();
                let data_key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
                if data_key == 0 {
                    return Err("Owned capture source has no data identity".into());
                }
                self.roots[owner].name = name;
                self.roots[owner].data_key = data_key;
                self.roots[owner].node = self.runtime.retain(node)?;
                Ok(())
            })();
            self.runtime.release(builder_handle)?;
            if metadata.is_err() {
                // Ownership metadata failed in this same main-thread call, so
                // release this just-created branch before another tick runs.
                let mut key = key;
                self.runtime.invoke(
                    self.methods.remove,
                    system,
                    &mut [(&mut key as *mut u64).cast()],
                )?;
                self.roots[owner].key = 0;
            }
            metadata?;
            // BuildRequest makes a Temporary source node. Pin its interest
            // with a non-temporary Name child before this main callback can
            // yield to Bindings.Update; otherwise an empty root is pruned.
            let interest = self
                .queries
                .iter()
                .position(|query| query.owner == owner && query.path == "Name")
                .ok_or("Owned source root has no persistent Name request")?;
            self.open_leaf(interest)
        }

        fn open_leaf(&mut self, index: usize) -> Result<(), String> {
            if self.queries[index].key.is_some() {
                return Ok(());
            }
            let owner = self.queries[index].owner;
            self.checked_root(owner)?
                .ok_or("Owned capture source no longer exists")?;
            let utf16: Vec<u16> = self.queries[index].path.encode_utf16().collect();
            let mut span = CharSpan {
                pointer: utf16.as_ptr(),
                length: utf16.len() as i32,
                padding: 0,
            };
            let mut root_key = self.roots[owner].key;
            let mut flags = 0u8;
            let system = self.runtime.object(self.system)?;
            let key = self.runtime.invoke(
                self.methods.create,
                system,
                &mut [
                    (&mut root_key as *mut u64).cast(),
                    (&mut span as *mut CharSpan).cast(),
                    (&mut flags as *mut u8).cast(),
                ],
            )?;
            let key = self.runtime.field(key, "m_key")?;
            let key = self.runtime.runtime.number(key)?;
            if key == 0 || key == root_key {
                return Err("Invalid owned property leaf key".into());
            }
            // The exact Create MethodInfo, validated span ABI and fixed local
            // path define this child request. Avoid repeated UI-tree scans for
            // every attribute; the owned root and UID are checked separately.
            self.queries[index].key = Some(key);
            Ok(())
        }

        fn read_leaf(&mut self, index: usize) -> Result<(), String> {
            if self.queries[index].value.is_some() {
                return Ok(());
            }
            let Some(mut key) = self.queries[index].key else {
                return Ok(());
            };
            let system = self.runtime.object(self.system)?;
            let value = self.runtime.invoke(
                self.methods.get,
                system,
                &mut [(&mut key as *mut u64).cast()],
            )?;
            let value = self.runtime.typed_value(value)?;
            if value.is_null() || value.is_object() || value.is_array() {
                return Ok(());
            }
            let query = &self.queries[index];
            if query.path == "UniqueId"
                && value.as_u64() != self.roots[query.owner].source.uid.map(u64::from)
            {
                return Err(
                    "An owned player UID does not match the selected current-team source".into(),
                );
            }
            self.queries[index].value = Some(value);
            self.last_progress = Instant::now();
            Ok(())
        }

        fn required_ready(&self) -> bool {
            self.queries
                .iter()
                .filter(|query| {
                    matches!(
                        query.path.as_str(),
                        "Name" | "UniqueId" | "PositionCombinedString"
                    )
                })
                .all(|query| query.value.is_some())
        }

        fn observations(&self) -> Properties {
            let mut values = Properties::new();
            for query in &self.queries {
                if let Some(value) = &query.value {
                    values
                        .entry(self.roots[query.owner].source.identity.clone())
                        .or_default()
                        .insert(query.path.clone(), value.clone());
                }
            }
            values
        }

        fn fresh_leaf(&mut self, owner: usize, path: &str) -> Result<Value, String> {
            let mut key = self
                .queries
                .iter()
                .find(|query| query.owner == owner && query.path == path)
                .and_then(|query| query.key)
                .ok_or("A private-field identity interest is unavailable")?;
            let system = self.runtime.object(self.system)?;
            let value = self.runtime.invoke(
                self.methods.get,
                system,
                &mut [(&mut key as *mut u64).cast()],
            )?;
            self.runtime.typed_value(value)
        }

        fn private_observations(&mut self) -> Result<Vec<ObservedPlayer>, String> {
            self.validate_load_guard()?;
            let system = self.runtime.object(self.system)?;
            if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
                return Err("Game context changed around private player reads".into());
            }
            self.checked_root(0)?
                .ok_or("The owned team interest expired during private player reads")?;
            let roster = self
                .result
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .and_then(|roster| roster.get("players"))
                .and_then(Value::as_array)
                .filter(|players| players.len() + 1 == self.roots.len())
                .ok_or("Private player reads require the provisional current roster")?
                .clone();
            let mut players = Vec::with_capacity(roster.len());
            let mut seen = HashSet::new();
            for owner in 1..self.roots.len() {
                self.checked_root(owner)?
                    .ok_or("An owned player interest expired during private player reads")?;
                let identity = self.roots[owner].source.identity.clone();
                let uid = self.roots[owner]
                    .source
                    .uid
                    .filter(|uid| *uid > 0 && seen.insert(*uid))
                    .ok_or("Invalid private player source UID")?;
                let source = self.runtime.object(self.roots[owner].source.handle)?;
                let payload = self.runtime.runtime.payload(source)?;
                if identity.0 != "FM.UI.PersonReference"
                    || !(0..=0x7fffff).contains(&identity.1)
                    || self.runtime.runtime.identity(payload).as_ref() != Some(&identity)
                    || self.fresh_leaf(owner, "UniqueId")?.as_u64() != Some(u64::from(uid))
                {
                    return Err("The retained player source changed during private reads".into());
                }
                let player = roster
                    .iter()
                    .find(|player| player.get("id").and_then(Value::as_u64) == Some(u64::from(uid)))
                    .ok_or("A retained player does not belong to this provisional roster")?;
                let condition = self
                    .fresh_leaf(owner, "Condition")?
                    .as_u64()
                    .filter(|condition| *condition <= 100)
                    .map(|condition| condition as u8);
                let captured_condition = player
                    .get("condition")
                    .and_then(Value::as_u64)
                    .filter(|condition| *condition <= 100)
                    .map(|condition| condition as u8);
                if condition != captured_condition {
                    return Err("Player condition changed around private player reads".into());
                }
                players.push(ObservedPlayer {
                    uid,
                    index: identity.1 as u32,
                    condition,
                });
            }
            if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
                return Err("Game context changed during private source validation".into());
            }
            // The typed batch binds exact list order as well as membership.
            // Source discovery uses a sorted map, whereas the provisional
            // roster owns its own order; use the latter on both validations.
            roster
                .iter()
                .map(|player| {
                    let uid = player
                        .get("id")
                        .and_then(Value::as_u64)
                        .and_then(|uid| u32::try_from(uid).ok())
                        .ok_or("Invalid provisional roster UID")?;
                    players
                        .iter()
                        .find(|player| player.uid == uid)
                        .copied()
                        .ok_or_else(|| "Provisional roster UID has no retained source".into())
                })
                .collect()
        }

        fn compose(&mut self) -> Result<(), String> {
            self.validate_load_guard()?;
            let system = self.runtime.object(self.system)?;
            if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
                return Err("Game context changed before snapshot assembly".into());
            }
            let mut values = self.observations();
            if let Some(fields) = values.get_mut(&self.anchor.team) {
                let raw: Map<String, Value> = fields
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                for (path, formatted) in formatted_cash(&mut self.runtime, &raw)? {
                    fields.insert(format!("{path}.Formatted"), formatted);
                }
            }
            let snapshot = self.runtime.runtime.capture(&values)?;
            if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
                return Err("Game context changed after snapshot assembly".into());
            }
            self.result = Some(Ok(snapshot));
            // Retain all owned interests while the detached worker performs
            // the passive native reads. Only primitives and this capture's
            // unique ticket leave the main queue; the result returns through
            // a typed internal command, never diagnostic JSON.
            if should_enter_private_stage(self.enable_private, self.roots.len()) {
                let observed = self.private_observations()?;
                let nonce = next_private_nonce(&NEXT_PRIVATE_NONCE)?;
                self.private_ticket = Some(PrivateTicket {
                    capture_id: self.id,
                    nonce,
                    observed,
                });
                self.private_deadline = Some(Instant::now() + PRIVATE_LIMIT);
                self.stage = Stage::PrivatePending;
                // The worker may stall after taking the ticket. Give this
                // phase its own main-queue expiry: the original read expiry
                // can fire before this later deadline and is not recurring.
                queue::post(Command::CaptureExpire(self.id), PRIVATE_LIMIT);
            } else {
                // The optional native layout has a stricter bound than the
                // ordinary property adapter. Larger rosters keep those fields
                // unknown rather than truncating the private read's membership.
                self.stage = Stage::Cleanup;
            }
            self.cursor = 0;
            Ok(())
        }

        fn take_private(&mut self) -> Result<PrivateTicket, String> {
            if !matches!(self.stage, Stage::PrivatePending) || self.private_dispatched {
                return Err("This capture has no unclaimed private read".into());
            }
            let current = self.private_observations()?;
            let ticket = self
                .private_ticket
                .as_ref()
                .ok_or("Missing private capture ticket")?;
            check_private_ticket(
                ticket,
                ticket,
                &current,
                true,
                Instant::now(),
                self.private_deadline
                    .ok_or("Missing private capture deadline")?,
            )?;
            self.private_dispatched = true;
            Ok(ticket.clone())
        }

        fn finish_private(
            &mut self,
            ticket: &PrivateTicket,
            result: &Result<ValidatedPrivateBatch, String>,
        ) -> Result<(), String> {
            if !matches!(self.stage, Stage::PrivatePending) {
                return Err("The private read's capture is no longer pending".into());
            }
            let current = self.private_observations()?;
            check_private_ticket(
                self.private_ticket
                    .as_ref()
                    .ok_or("Missing private capture ticket")?,
                ticket,
                &current,
                self.private_dispatched,
                Instant::now(),
                self.private_deadline
                    .ok_or("Missing private capture deadline")?,
            )?;
            let fields = result.as_ref().map_err(Clone::clone)?;
            let roster = self
                .result
                .as_mut()
                .ok_or("Missing provisional capture")?
                .as_mut()
                .map_err(|error| error.clone())?;
            fields.merge(&current, roster)?;
            let system = self.runtime.object(self.system)?;
            if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
                return Err("Game context changed before private-field admission".into());
            }
            self.validate_load_guard()?;
            // File-identity checks inside merge and the post-anchor read may
            // themselves cross the deadline. This roster is still provisional.
            check_private_ticket(
                self.private_ticket
                    .as_ref()
                    .ok_or("Missing private capture ticket")?,
                ticket,
                &current,
                self.private_dispatched,
                Instant::now(),
                self.private_deadline
                    .ok_or("Missing private capture deadline")?,
            )?;
            self.private_ticket = None;
            self.stage = Stage::Cleanup;
            self.cursor = 0;
            Ok(())
        }

        fn cleanup_one(&mut self, owner: usize) -> Result<(), String> {
            if self.roots[owner].key == 0 {
                return Ok(());
            }
            let system = self.runtime.object(self.system)?;
            // Loading a world can remove the entire old request graph. Prove
            // absence in the current bounded tree before checking the old
            // retained node's parent/source metadata; there is then no current
            // branch to remove, and the old handles can be released normally.
            if root_child(&mut self.runtime.runtime, system, self.roots[owner].key)?.is_none() {
                self.roots[owner].key = 0;
                return Ok(());
            }
            if self.checked_root(owner)?.is_some() {
                let mut key = self.roots[owner].key;
                self.runtime.invoke(
                    self.methods.remove,
                    system,
                    &mut [(&mut key as *mut u64).cast()],
                )?;
                if root_child(&mut self.runtime.runtime, system, self.roots[owner].key)?.is_some() {
                    return Err("An owned capture root was not removed".into());
                }
            }
            self.roots[owner].key = 0;
            Ok(())
        }

        fn advance(&mut self) -> Result<bool, String> {
            let started = Instant::now();
            self.runtime.require_main()?;
            if !matches!(self.stage, Stage::Cleanup) {
                super::capture_allowed()?;
                self.validate_load_guard()?;
                let system = self.runtime.object(self.system)?;
                if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
                    self.fail("Game context changed during native capture".into());
                }
                if matches!(self.stage, Stage::PrivatePending) {
                    expire_private_capture(
                        &mut self.stage,
                        &mut self.cursor,
                        &mut self.result,
                        self.private_deadline,
                        Instant::now(),
                    );
                } else if Instant::now() >= self.deadline && !matches!(self.stage, Stage::Cleanup) {
                    if self.required_ready() {
                        self.compose()?;
                    } else {
                        self.fail("The game did not return a complete current-team identity before the capture deadline".into());
                    }
                }
            }
            for _ in 0..MAX_CALLS {
                if started.elapsed() >= FRAME_BUDGET {
                    break;
                }
                match self.stage {
                    Stage::Roots => {
                        if self.cursor < self.roots.len() {
                            self.open_root(self.cursor)?;
                            self.cursor += 1;
                        } else {
                            self.stage = Stage::Leaves;
                            self.cursor = 0;
                        }
                    }
                    Stage::Leaves => {
                        if self.cursor == self.core_end && !self.core_read {
                            self.stage = Stage::ReadCore;
                            self.cursor = 0;
                        } else if self.cursor < self.queries.len() {
                            self.open_leaf(self.cursor)?;
                            self.cursor += 1;
                        } else {
                            self.stage = Stage::Read;
                            self.cursor = 0;
                            self.opened_at = Some(Instant::now());
                        }
                    }
                    Stage::ReadCore => {
                        if self.cursor < self.core_end {
                            self.read_leaf(self.cursor)?;
                            self.cursor += 1;
                        } else {
                            self.core_read = true;
                            self.stage = Stage::Leaves;
                            self.cursor = self.core_end;
                        }
                    }
                    Stage::Read => {
                        if self.cursor < self.queries.len() {
                            self.read_leaf(self.cursor)?;
                            self.cursor += 1;
                        } else {
                            self.cursor = 0;
                            self.read_rounds += 1;
                            let settled = self.opened_at.is_some_and(|opened| {
                                opened.elapsed() >= Duration::from_millis(750)
                            }) && self.last_progress.elapsed()
                                >= Duration::from_millis(200);
                            if self.read_rounds >= 2 && self.required_ready() && settled {
                                self.compose()?;
                            }
                            break;
                        }
                    }
                    Stage::PrivatePending => break,
                    Stage::Cleanup => {
                        if self.cursor < self.roots.len() {
                            if let Err(error) = self.cleanup_one(self.cursor) {
                                self.cleanup_failures.push(error);
                            }
                            self.cursor += 1;
                        } else {
                            if !self.cleanup_failures.is_empty() {
                                return Err(format!(
                                    "Owned capture cleanup did not complete: {}",
                                    self.cleanup_failures.join("; ")
                                ));
                            }
                            if self.result.as_ref().is_some_and(Result::is_ok) {
                                super::capture_allowed()?;
                                self.validate_load_guard()?;
                                let system = self.runtime.object(self.system)?;
                                if current_anchor(&mut self.runtime.runtime, system)? != self.anchor
                                {
                                    self.result = Some(Err(
                                        "Game context changed while releasing capture interests"
                                            .into(),
                                    ));
                                }
                            }
                            return Ok(true);
                        }
                    }
                }
            }
            Ok(false)
        }
    }

    pub(super) fn active() -> bool {
        BATCHES.with(|cell| cell.borrow().active.is_some())
    }

    fn step(state: &mut Batches, id: u64) -> Result<Value, String> {
        if let Some((previous, result)) = &state.last {
            if *previous == id {
                super::capture_allowed()?;
                return result
                    .clone()
                    .map(|roster| json!({"complete":true,"roster":roster}));
            }
        }
        let batch = state
            .active
            .as_mut()
            .filter(|batch| batch.id == id)
            .ok_or("Unknown current-team capture")?;
        let complete = match batch.advance() {
            Ok(complete) => complete,
            Err(error) if !matches!(batch.stage, Stage::Cleanup) => {
                batch.fail(error);
                false
            }
            Err(error) => {
                // Keep failed-owned state and retry cleanup rather than silently
                // dropping the source handles while its interests remain open.
                batch.result = Some(Err(error.clone()));
                batch.cursor = 0;
                batch.cleanup_failures.clear();
                queue::post(Command::CaptureCleanup(id), FRAME_GAP);
                return Err(error);
            }
        };
        if complete {
            let batch = state
                .active
                .take()
                .ok_or("Current-team capture disappeared")?;
            let result = batch
                .result
                .ok_or("Native capture ended without a result")?;
            state.last = Some((id, result.clone()));
            return result.map(|roster| json!({"complete":true,"roster":roster}));
        }
        if matches!(batch.stage, Stage::Cleanup) {
            queue::post(Command::CaptureCleanup(id), FRAME_GAP);
        }
        Ok(json!({"complete":false,"captureId":id,
            "privatePending":matches!(batch.stage,Stage::PrivatePending)}))
    }

    pub(super) fn execute(command: Command) -> Result<Value, String> {
        BATCHES.with(|cell| {
            let mut state = cell
                .try_borrow_mut()
                .map_err(|_| "A native capture step is already executing")?;
            match command {
                Command::CaptureBegin(enable_private) => {
                    let diagnostic_active = STATE.with(|cell| cell.borrow().active.is_some());
                    if state.active.is_some() || diagnostic_active || tactic_read::active() {
                        return Err("A native read request is already active".into());
                    }
                    let batch = Batch::begin(enable_private)?;
                    let id = batch.id;
                    state.last = None;
                    state.active = Some(batch);
                    queue::post(Command::CaptureExpire(id), READ_LIMIT);
                    Ok(json!({"captureId":id}))
                }
                Command::CaptureStep(id) | Command::CaptureCleanup(id) => step(&mut state, id),
                Command::CapturePrivateTake(id, sender) => {
                    let batch = state
                        .active
                        .as_mut()
                        .filter(|batch| batch.id == id)
                        .ok_or("The private read's capture was replaced")?;
                    let ticket = batch.take_private()?;
                    sender
                        .send(Ok(ticket))
                        .map_err(|_| "The private read coordinator expired")?;
                    Ok(json!({"privateDispatched":true}))
                }
                Command::CapturePrivateFinish(ticket, fields) => {
                    let batch = state
                        .active
                        .as_mut()
                        .filter(|batch| batch.id == ticket.capture_id)
                        .ok_or("The private read's capture was replaced")?;
                    if let Err(error) = batch.finish_private(&ticket, fields.as_ref()) {
                        batch.fail(error);
                    }
                    step(&mut state, ticket.capture_id)
                }
                Command::CaptureExpire(id) => step(&mut state, id),
                Command::CaptureAbort(id) => {
                    if let Some((_, result)) =
                        state.last.as_mut().filter(|(previous, _)| *previous == id)
                    {
                        if result.is_ok() {
                            *result = Err(
                                "Native current-team capture was cancelled or reached its deadline"
                                    .into(),
                            );
                        }
                    }
                    if let Some(batch) = state.active.as_mut().filter(|batch| batch.id == id) {
                        abort_capture(&mut batch.stage, &mut batch.cursor, &mut batch.result);
                    }
                    step(&mut state, id)
                }
                _ => Err("Invalid native capture command".into()),
            }
        })
    }

    pub(super) fn cancel() -> Result<(), String> {
        BATCHES.with(|cell| {
            let mut state = cell
                .try_borrow_mut()
                .map_err(|_| "A native capture step is executing")?;
            if let Some(batch) = state.active.as_mut() {
                let id = batch.id;
                batch.fail("Native session released during capture".into());
                queue::post(Command::CaptureCleanup(id), Duration::ZERO);
            }
            Ok(())
        })
    }

    pub(super) fn capture(
        image: Option<&VerifiedPassiveImage>,
        started: Instant,
    ) -> Result<Value, String> {
        if queue::on_main() {
            return Err("The capture coordinator must run outside the game main thread".into());
        }
        let deadline = started + READ_LIMIT + PRIVATE_LIMIT + CLEANUP_LIMIT;
        capture_time(Instant::now(), deadline)?;
        let begin = queue::call(Command::CaptureBegin(image.is_some()))?;
        let id = begin
            .get("captureId")
            .and_then(Value::as_u64)
            .ok_or("Native capture did not return an identifier")?;
        loop {
            if let Err(error) = capture_time(Instant::now(), deadline) {
                queue::post(Command::CaptureAbort(id), Duration::ZERO);
                return Err(error);
            }
            let response = queue::call(Command::CaptureStep(id)).and_then(|value| {
                if value.get("privatePending").and_then(Value::as_bool) != Some(true) {
                    return Ok(value);
                }
                let (sender, receiver) = mpsc::sync_channel(1);
                queue::call(Command::CapturePrivateTake(id, sender))?;
                let ticket = receiver
                    .recv_timeout(DISPATCH_DEADLINE)
                    .map_err(|_| "The private read did not return its capture ticket")??;
                capture_time(Instant::now(), deadline)?;
                let Some(image) = image else {
                    return Err("Private native image capability is unavailable".into());
                };
                let fields = crate::record_resolver::read_private(image, &ticket.observed);
                capture_time(Instant::now(), deadline)?;
                queue::call(Command::CapturePrivateFinish(ticket, Arc::new(fields)))
            });
            // A complete reply arriving late is also discarded. No timeout
            // path can publish a roster merely because assembly succeeded.
            if let Err(error) = capture_time(Instant::now(), deadline) {
                queue::post(Command::CaptureAbort(id), Duration::ZERO);
                return Err(error);
            }
            match response {
                Ok(value) if value.get("complete").and_then(Value::as_bool) == Some(true) => {
                    return value
                        .get("roster")
                        .cloned()
                        .ok_or_else(|| "Native capture did not return a roster".into());
                }
                Ok(_) => {}
                Err(error) => {
                    queue::post(Command::CaptureAbort(id), Duration::ZERO);
                    return Err(error);
                }
            }
            std::thread::sleep(FRAME_GAP);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn private_receipts_cannot_cross_captures_nonces_sources_or_deadlines() {
            let now = Instant::now();
            let deadline = now + PRIVATE_LIMIT;
            let ticket = PrivateTicket {
                capture_id: 1,
                nonce: 4,
                observed: vec![ObservedPlayer {
                    uid: 42,
                    index: 7,
                    condition: Some(87),
                }],
            };
            assert!(
                check_private_ticket(&ticket, &ticket, &ticket.observed, true, now, deadline)
                    .is_ok()
            );
            for changed in [
                PrivateTicket {
                    capture_id: 2,
                    ..ticket.clone()
                },
                PrivateTicket {
                    nonce: 5,
                    ..ticket.clone()
                },
            ] {
                assert!(check_private_ticket(
                    &ticket,
                    &changed,
                    &ticket.observed,
                    true,
                    now,
                    deadline
                )
                .is_err());
            }
            for observed in [
                vec![ObservedPlayer {
                    uid: 43,
                    ..ticket.observed[0]
                }],
                vec![ObservedPlayer {
                    index: 8,
                    ..ticket.observed[0]
                }],
                vec![ObservedPlayer {
                    condition: Some(88),
                    ..ticket.observed[0]
                }],
                vec![ObservedPlayer {
                    condition: None,
                    ..ticket.observed[0]
                }],
                vec![],
            ] {
                assert!(
                    check_private_ticket(&ticket, &ticket, &observed, true, now, deadline).is_err()
                );
            }
            assert!(
                check_private_ticket(&ticket, &ticket, &ticket.observed, false, now, deadline)
                    .is_err()
            );
            assert!(check_private_ticket(
                &ticket,
                &ticket,
                &ticket.observed,
                true,
                deadline,
                deadline
            )
            .is_err());
        }

        #[test]
        fn provisional_success_is_discarded_on_join_or_cleanup_failure() {
            let mut result = Some(Ok(json!({"players":[{"id":42}]})));
            capture_failure(&mut result, "world changed".into());
            assert_eq!(result, Some(Err("world changed".into())));
            capture_failure(&mut result, "later cleanup failure".into());
            assert_eq!(result, Some(Err("world changed".into())));
            let mut result = None;
            capture_failure(&mut result, "cancelled".into());
            assert_eq!(result, Some(Err("cancelled".into())));
        }

        #[test]
        fn private_phase_expires_independently_when_worker_never_returns() {
            let started = Instant::now();
            let private_started = started + READ_LIMIT - Duration::from_secs(1);
            let private_deadline = private_started + PRIVATE_LIMIT;
            let mut stage = Stage::PrivatePending;
            let mut cursor = 23;
            let mut result = Some(Ok(json!({"players":[{"id":42}]})));
            // The original read-expiry job is too early for this phase.
            expire_private_capture(
                &mut stage,
                &mut cursor,
                &mut result,
                Some(private_deadline),
                started + READ_LIMIT,
            );
            assert!(matches!(stage, Stage::PrivatePending));
            assert!(result.as_ref().is_some_and(Result::is_ok));
            // The separately scheduled job reaches cleanup without a receipt
            // or another coordinator poll. Cleanup starts at the first root.
            expire_private_capture(
                &mut stage,
                &mut cursor,
                &mut result,
                Some(private_deadline),
                private_deadline,
            );
            assert!(matches!(stage, Stage::Cleanup));
            assert_eq!(cursor, 0);
            assert_eq!(
                result,
                Some(Err("Private player read expired before admission".into()))
            );
            assert!(!needs_fresh_dispatch(&Command::CaptureExpire(1)));
        }

        #[test]
        fn abort_during_cleanup_invalidates_provisional_success_and_keeps_cleanup_progress() {
            let mut stage = Stage::Cleanup;
            let mut cursor = 4;
            let mut result = Some(Ok(json!({"players":[{"id":42}]})));
            abort_capture(&mut stage, &mut cursor, &mut result);
            assert!(matches!(stage, Stage::Cleanup));
            assert_eq!(cursor, 4);
            assert!(result.as_ref().is_some_and(Result::is_err));
            // Finishing cleanup forwards this same failed result into last;
            // no successful roster remains to be returned or cached.
            let last = (7, result.take().unwrap());
            assert!(last.1.is_err());
        }

        #[test]
        fn a_late_complete_receipt_is_rejected_by_the_capture_response_deadline() {
            let started = Instant::now();
            let deadline = started + READ_LIMIT + PRIVATE_LIMIT + CLEANUP_LIMIT;
            assert!(capture_time(deadline - Duration::from_nanos(1), deadline).is_ok());
            assert!(capture_time(deadline, deadline).is_err());
            assert!(capture_time(deadline + Duration::from_millis(2), deadline).is_err());
            let counter = AtomicU64::new(u64::MAX - 1);
            assert_eq!(next_private_nonce(&counter).unwrap(), u64::MAX - 1);
            assert!(next_private_nonce(&counter).is_err());
            assert_eq!(counter.load(Ordering::Relaxed), u64::MAX);
        }

        #[test]
        fn production_paths_are_fixed_and_include_the_verified_movement_field() {
            let paths = player_paths();
            assert_eq!(NORMAL_ATTRIBUTES.len(), 47);
            assert_eq!(HIDDEN_ATTRIBUTES.len(), 13);
            assert!(paths.len() < 256);
            assert_eq!(paths.iter().collect::<HashSet<_>>().len(), paths.len());
            assert!(paths.contains(&"AttributeMovement.AttributeMinValue".to_owned()));
            assert!(paths.contains(&"AttributeMovement.AttributeMaxValue".to_owned()));
            assert!(paths.contains(&"AttributeAdaptability.AttributeMinValue".to_owned()));
            assert!(paths.contains(&"Footedness.LeftFootedness".to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_rejects_arbitrary_paths_cross_phase_ids_and_inexact_numbers() {
        assert!(
            parse(&json!({"phase":"begin","playerId":42,"properties":["Any.Write.Path"]})).is_err()
        );
        assert!(parse(&json!({"phase":"begin","playerId":42,"probeId":1})).is_err());
        assert!(parse(&json!({"phase":"poll","probeId":1,"playerId":42})).is_err());
        assert!(parse(&json!({"phase":"begin","playerId":0})).is_err());
        assert!(parse(&json!({"phase":"begin","playerId":4294967296u64})).is_err());
        assert!(parse(&json!({"phase":"poll","probeId":MAX_SAFE_ID+1})).is_err());
        assert!(matches!(
            parse(&json!({"phase":"begin","playerId":42})),
            Ok(Command::Begin(42))
        ));
        assert_eq!(std::mem::size_of::<CharSpan>(), 16);
        assert_eq!(std::mem::align_of::<CharSpan>(), 8);
    }

    #[test]
    fn a_stalled_main_queue_cannot_expire_owned_cleanup() {
        assert!(needs_fresh_dispatch(&Command::Begin(42)));
        assert!(needs_fresh_dispatch(&Command::Poll(1)));
        assert!(!needs_fresh_dispatch(&Command::Expire(1)));
        assert!(!needs_fresh_dispatch(&Command::Cancel(1)));
        assert!(!needs_fresh_dispatch(&Command::Release));
        assert!(!needs_fresh_dispatch(&Command::CaptureAbort(1)));
        assert!(!needs_fresh_dispatch(&Command::CaptureExpire(1)));
        assert!(!needs_fresh_dispatch(&Command::CaptureCleanup(1)));
    }

    #[test]
    fn context_probe_is_fixed_and_cannot_select_a_path_or_supply_an_anchor() {
        assert!(matches!(
            parse_context_probe(&json!({"method":"contextProbe","id":1,"token":"fixture"})),
            Ok(Command::ContextFingerprint)
        ));
        assert!(needs_fresh_dispatch(&Command::ContextFingerprint));
        for field in [
            "path",
            "handle",
            "address",
            "fingerprint",
            "teamId",
            "loadStamp",
        ] {
            let mut request = json!({"method":"contextProbe"});
            request[field] = json!("caller supplied");
            assert!(parse_context_probe(&request).is_err(), "accepted {field}");
        }
        assert!(parse_context_probe(&json!({"method":"capture"})).is_err());
    }

    #[test]
    fn unverified_native_image_skips_private_stage_without_blocking_managed_capture() {
        assert!(production::should_enter_private_stage(true, 31));
        assert!(production::should_enter_private_stage(true, 129));
        assert!(!production::should_enter_private_stage(true, 130));
        assert!(!production::should_enter_private_stage(false, 31));
        assert!(!production::should_enter_private_stage(false, 1));
    }
}
