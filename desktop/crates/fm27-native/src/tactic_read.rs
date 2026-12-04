//! Fixed diagnostic for the current managed team's tactic binding. This is an
//! observation probe, not a tactic adapter: possession contexts, roles, player
//! instructions and application are deliberately still unproven.
use super::*;

const SOURCE_PATH: &str = "game.GameCurrentManagerClubTeam";
const READ_PATHS: &[&str] = &[
    "Name", // Persistent interest pins BuildRequest's temporary root.
    "Tactic",
    "Tactic.HasTactic",
    "Tactic.CurrentTacticSlotName",
    "Tactic.CurrentTacticSlot",
    "Tactic.FormationName",
    "Tactic.MentalityString",
    "Tactic.TacticCount",
    "Tactic.Team",
    "Tactic.Mentality",
    "Tactic.Formation",
    "Tactic.CurrentTeamSelectionTactic",
    "Tactic.CurrentTeamSelectionTactic.Team",
    "Tactic.Tempo",
    "Tactic.PassingDirectness",
    "Tactic.DefensiveLine",
    "Tactic.AttackingTransition",
    "Tactic.TacticWidth",
    "Tactic.CreativeFreedom",
    "Tactic.StoppageStrategy",
    "Tactic.TimeWasting",
    "Tactic.LineOfEngagement",
    "Tactic.PressingTrigger",
    "Tactic.DefensiveTransition",
    "Tactic.Tackling",
    "Tactic.DefensiveLineBehaviour",
    "Tactic.GoalkeeperDistributionTarget",
    "Tactic.GoalkeeperDistributionSpeed",
    "Tactic.Patience",
    "Tactic.Dribbling",
    "Tactic.PassReception",
    "Tactic.CrossEngagement",
    "Tactic.PreventGKShort",
    "Tactic.BuildUpStrategy",
    "Tactic.PressingTrap",
    "Tactic.CrossingStyle",
    "Tactic.ShotsFromDistance",
    "Tactic.SupportingRuns",
    "Tactic.GoalKicks",
    "Tactic.ProgressThrough",
    "Tactic.SupportingRunsSecondary",
    "Tactic.GoalkeeperUpForSetPieces",
];
const CLEANUP_RETRIES: u8 = 10;

#[derive(Clone, Copy)]
struct ContextVariant {
    boolean: bool,
    in_possession: bool,
    selection_index: Option<u8>,
}
const CONTEXT_VARIANTS: [ContextVariant; 4] = [
    ContextVariant {
        boolean: false,
        in_possession: false,
        selection_index: None,
    },
    ContextVariant {
        boolean: false,
        in_possession: true,
        selection_index: None,
    },
    ContextVariant {
        boolean: true,
        in_possession: false,
        selection_index: None,
    },
    ContextVariant {
        boolean: true,
        in_possession: true,
        selection_index: None,
    },
];
impl ContextVariant {
    fn label(self) -> Value {
        let mut value = json!({"Boolean":self.boolean,"InPossession":self.in_possession});
        if let Some(index) = self.selection_index {
            value["TeamSelectionIndex"] = json!(index);
        }
        value
    }
}

#[derive(Clone, Debug)]
pub(super) enum Command {
    Edit(edit_main::MainCommand),
    Begin,
    Poll(u64),
    Cancel(u64),
    Expire(u64),
    Cleanup(u64),
    StoredTake(u64, mpsc::SyncSender<Result<OwnedTempoBinding, String>>),
    StoredFinish(u64, Arc<Result<Value, String>>),
}
#[path = "tactic_edit_main.rs"]
mod edit_main;
pub(super) fn edit_lease(
    requested: super::tactic_tempo::TempoChoice,
) -> Result<edit_main::Lease, String> {
    edit_main::acquire(requested)
}
pub(super) fn native_engine_became_idle() {
    edit_main::native_engine_became_idle();
}
pub(super) fn is_edit_cleanup(command: &Command) -> bool {
    matches!(
        command,
        Command::Edit(edit_main::MainCommand::Release(_) | edit_main::MainCommand::Expire(_))
    )
}

fn validate_request(request: &Value) -> Result<(), String> {
    let object = request
        .as_object()
        .ok_or("Invalid tactic diagnostic request")?;
    if request.get("method").and_then(Value::as_str) != Some("tacticProbe")
        || object
            .keys()
            .any(|key| !matches!(key.as_str(), "method" | "id" | "token"))
    {
        return Err("Tactic diagnostics accept only a fixed no-argument request".into());
    }
    Ok(())
}

fn scalar_class(name: &str) -> bool {
    matches!(
        name,
        "System.String"
            | "System.Boolean"
            | "System.Byte"
            | "System.SByte"
            | "System.Int16"
            | "System.UInt16"
            | "System.Char"
            | "System.Int32"
            | "System.UInt32"
            | "System.Int64"
            | "System.UInt64"
            | "System.Single"
            | "System.Double"
    )
}

fn bounded_scalar(value: Value) -> Option<Value> {
    match value {
        Value::String(text)
            if text.chars().count() <= 512 && !text.chars().any(char::is_control) =>
        {
            Some(Value::String(text))
        }
        Value::Bool(_) | Value::Number(_) => Some(value),
        _ => None,
    }
}

fn observed_scalar(path: &str, value: Value) -> Option<Value> {
    if path == "Name" {
        return value
            .as_str()
            .and_then(|text| super::super::capture::display_text(text).ok())
            .map(Value::String);
    }
    bounded_scalar(value)
}

fn typed_boolean(runtime: &mut MainRuntime, value: bool) -> Result<usize, String> {
    let class = runtime.class("SI.Core.dll", "SI.Core.TypedValue")?;
    if !unsafe { (runtime.runtime.api.class_inited)(class) } {
        return Err("The game's ordinary typed Boolean values are not initialized".into());
    }
    let name = if value {
        "s_trueValue" // Metadata field token 0x040002c1.
    } else {
        "s_falseValue" // Metadata field token 0x040002c2.
    };
    let mut selected = None;
    for field in runtime.runtime.fields(class) {
        if unsafe { text((runtime.runtime.api.field_name)(field)) } != name {
            continue;
        }
        if selected.is_some()
            || unsafe { (runtime.runtime.api.field_flags)(field) } != 0x31
            || normalized_type(
                &runtime
                    .runtime
                    .type_name(unsafe { (runtime.runtime.api.field_type)(field) }),
            ) != "SI.Core.TypedValue<System.Boolean>"
        {
            return Err("The game's shared typed Boolean field does not match its metadata".into());
        }
        selected = Some(field);
    }
    let field = selected.ok_or("The game's shared typed Boolean field is unavailable")?;
    let typed = unsafe { (runtime.runtime.api.field_object)(field, ptr::null_mut()) };
    let pin = runtime.retain_pinned(typed)?;
    let checked = (|| {
        let typed = runtime.object(pin)?;
        if runtime.typed_value(typed)? != Value::Bool(value)
            || unsafe { (runtime.runtime.api.field_object)(field, ptr::null_mut()) } != typed
        {
            return Err(
                "The game's shared typed Boolean value is not the requested observed Boolean"
                    .into(),
            );
        }
        Ok(pin)
    })();
    if checked.is_err() {
        runtime.release(pin)?;
    }
    checked
}

/// Internal read-context value only, never a public selection-index command.
/// Reuses the naturally initialized NumericTypedValue[] cache by actual signed
/// value, not array ordinal. No cctor, new TypedValue or pool reset is invoked.
fn typed_selection_index(runtime: &mut MainRuntime, index: u8) -> Result<usize, String> {
    if index > 10 {
        return Err("Only eleven genuine starting-position read contexts are supported".into());
    }
    let base = runtime.class("SI.Core.dll", "SI.Core.TypedValue")?;
    if !unsafe { (runtime.runtime.api.class_inited)(base) } {
        return Err("The ordinary numeric context cache is not initialized".into());
    }
    let mut selected = None;
    for field in runtime.runtime.fields(base) {
        if unsafe { text((runtime.runtime.api.field_name)(field)) } != "s_commonInts" {
            continue;
        }
        if selected.is_some()
            || unsafe { (runtime.runtime.api.field_flags)(field) } != 0x31
            || normalized_type(
                &runtime
                    .runtime
                    .type_name(unsafe { (runtime.runtime.api.field_type)(field) }),
            ) != "SI.Core.NumericTypedValue[]"
        {
            return Err("The genuine common signed-integer cache changed metadata".into());
        }
        selected = Some(field);
    }
    let field = selected.ok_or("The common signed-integer cache is unavailable")?;
    let array = unsafe { (runtime.runtime.api.field_object)(field, ptr::null_mut()) };
    let array_pin = runtime.retain_pinned(array)?;
    let copied = (|| {
        let array = runtime.object(array_pin)?;
        if !super::typed_record::object_type(runtime, array, "SI.Core.NumericTypedValue[]") {
            return Err("The common signed-integer cache changed array type".into());
        }
        let count = unsafe { (runtime.runtime.api.array_length)(array) };
        if !(1..=256).contains(&count) {
            return Err("The common integer array exceeds its finite bound".into());
        }
        let alive = runtime.exact_method(base, "get_IsAlive", &[], "System.Boolean", false)?;
        if unsafe { (runtime.runtime.api.method_token)(alive) } != 0x06000677 {
            return Err("The numeric context lifetime accessor changed metadata".into());
        }
        let mut values = Vec::with_capacity(count);
        for ordinal in 0..count {
            let value = runtime.runtime.array_item(array, ordinal)?;
            let pin = runtime.retain_pinned(value)?;
            let observed = (|| {
                let value = runtime.object(pin)?;
                let is_alive = runtime.invoke(alive, value, &mut [])?;
                if runtime.value(is_alive) != json!(true) {
                    return Err("An initialized common numeric context is no longer alive".into());
                }
                super::typed_record::numeric(runtime, value, false)?
                    .as_i64()
                    .ok_or_else(|| "The shared context is not an exact signed integer".to_owned())
            })();
            runtime.release(pin)?;
            values.push(observed?);
        }
        let ordinal = resolve_shared_integer(&values, index)?;
        let value = runtime.runtime.array_item(array, ordinal)?;
        let selected_pin = runtime.retain_pinned(value)?;
        let checked = (|| {
            let value = runtime.object(selected_pin)?;
            let is_alive = runtime.invoke(alive, value, &mut [])?;
            if runtime.value(is_alive) != json!(true)
                || super::typed_record::numeric(runtime, value, false)?.as_i64()
                    != Some(i64::from(index))
                || unsafe { (runtime.runtime.api.field_object)(field, ptr::null_mut()) } != array
                || unsafe { (runtime.runtime.api.array_length)(array) } != count
                || runtime.runtime.array_item(array, ordinal)? != value
            {
                return Err(
                    "The actual shared selection-index context changed during observation".into(),
                );
            }
            Ok(selected_pin)
        })();
        if checked.is_err() {
            runtime.release(selected_pin)?;
        }
        checked
    })();
    runtime.release(array_pin)?;
    copied
}

fn resolve_shared_integer(values: &[i64], requested: u8) -> Result<usize, String> {
    if requested > 10 || !(1..=256).contains(&values.len()) {
        return Err("The real common integer context is outside its finite bound".into());
    }
    let mut matches = values
        .iter()
        .enumerate()
        .filter(|(_, value)| **value == i64::from(requested));
    let ordinal = matches
        .next()
        .map(|(ordinal, _)| ordinal)
        .ok_or("The requested real integer context is missing; no fallback was created")?;
    if matches.next().is_some() {
        return Err("The requested common integer context is ambiguous".into());
    }
    Ok(ordinal)
}

struct VariantProbe {
    runtime: MainRuntime,
    methods: Methods,
    contexts: ContextVariant,
    add_context: P,
    anchor: Anchor,
    load_guard: load_guard::PinnedLoadGuard,
    system: usize,
    source: usize,
    builder: Option<usize>,
    root: u64,
    node: Option<usize>,
    name: Option<String>,
    data_key: Option<u64>,
    leaves: BTreeMap<&'static str, u64>,
}

/// Minted only from this retained, owner-checked full/IP request. It is a
/// read provenance seal; it does not authorize a gameplay event or native FFI.
#[derive(Clone, Eq, PartialEq)]
pub(super) struct OwnedTempoBinding {
    kind: super::tactic_tempo::InstructionKind,
    key: u64,
    context: String,
    slot: u8,
    option_id: u32,
    phase_id: u8,
    team_uid: u32,
    manager_uid: u32,
    team_index: u32,
    manager_index: u32,
    allowed_options: Vec<u32>,
    load_watch: load_guard::NativeLoadWatch,
}
impl OwnedTempoBinding {
    pub(super) fn kind(&self) -> super::tactic_tempo::InstructionKind {
        self.kind
    }
    pub(super) fn compiled_property(&self) -> u32 {
        self.kind.property()
    }
    pub(super) fn check_load(
        &self,
        scope: &mut crate::engine_queue::EngineScope,
    ) -> Result<(), String> {
        self.load_watch.check(scope)
    }
    pub(super) fn key(&self) -> u64 {
        self.key
    }
    pub(super) fn context(&self) -> &str {
        &self.context
    }
    pub(super) fn slot(&self) -> u8 {
        self.slot
    }
    pub(super) fn option_id(&self) -> u32 {
        self.option_id
    }
    pub(super) fn phase_id(&self) -> u8 {
        self.phase_id
    }
    pub(super) fn team_uid(&self) -> u32 {
        self.team_uid
    }
    pub(super) fn manager_uid(&self) -> u32 {
        self.manager_uid
    }
    pub(super) fn team_index(&self) -> u32 {
        self.team_index
    }
    pub(super) fn manager_index(&self) -> u32 {
        self.manager_index
    }
    pub(super) fn observed_options(&self) -> &[u32] {
        &self.allowed_options
    }
}
impl std::fmt::Debug for OwnedTempoBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OwnedTempoBinding(<private retained provenance>)")
    }
}

/// Pure validation of the freshly loaded actual association. This returns
/// primitive observations, never a native lifetime/dispatch capability. The
/// caller still binds context, owner, full/IP reference and Main load lease.
fn loaded_instruction_association(
    kind: super::tactic_tempo::InstructionKind,
    current_option: u32,
    catalog: &Value,
) -> Result<(u8, Vec<u32>), String> {
    let associations = catalog["associations"]
        .as_array()
        .filter(|values| !values.is_empty() && values.len() <= 256)
        .ok_or("The loaded normal instruction catalog is absent or oversized")?;
    let mut phases = associations.iter().filter(|value| {
        value["instruction"]["nativeValue"].as_i64() == Some(i64::from(kind.selector()))
    });
    let association = phases
        .next()
        .ok_or("The normal instruction has no actual loaded phase association")?;
    if phases.next().is_some() {
        return Err("The normal instruction has ambiguous loaded phases".into());
    }
    if association["instruction"]["key"] != kind.key() {
        return Err("The actual instruction association differs from its finite group".into());
    }
    let phase_id = association["phase"]["nativeValue"]
        .as_u64()
        .and_then(|value| u8::try_from(value).ok())
        .filter(|value| *value <= 12)
        .ok_or("The actual normal instruction catalog phase is invalid")?;
    let options = association["options"]
        .as_array()
        .filter(|values| values.len() == kind.arity())
        .ok_or("The normal instruction requires its complete finite actual loaded option group")?;
    let mut allowed_options = Vec::with_capacity(kind.arity());
    let mut seen = BTreeSet::new();
    for (catalog_ordinal, value) in options.iter().enumerate() {
        let option = value["nativeValue"]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or("The observed normal instruction option identity is invalid")?;
        let choice = super::tactic_tempo::TempoChoice::from_option_id(option)?;
        if choice.kind() != kind
            || value["key"] != choice.option_key()
            || value["nativeOrdinal"].as_u64() != Some(u64::from(choice.native_ordinal()))
            || value["ordinal"].as_u64() != Some(catalog_ordinal as u64)
            || value["catalogOrdinal"].as_u64() != Some(catalog_ordinal as u64)
            || !seen.insert(option)
        {
            return Err(
                "The actual normal instruction options have conflicting identity or order".into(),
            );
        }
        allowed_options.push(option);
    }
    if !allowed_options.contains(&current_option) {
        return Err(
            "The current normal instruction option is absent from its loaded association".into(),
        );
    }
    Ok((phase_id, allowed_options))
}

impl VariantProbe {
    fn tempo_binding(&mut self) -> Result<OwnedTempoBinding, String> {
        self.instruction_binding(super::tactic_tempo::InstructionKind::Tempo)
    }
    fn instruction_binding(
        &mut self,
        kind: super::tactic_tempo::InstructionKind,
    ) -> Result<OwnedTempoBinding, String> {
        if !self.contexts.boolean || !self.contexts.in_possession {
            return Err("Tempo requires the actual full in-possession owner context".into());
        }
        let (observations, owner, _) = self.read()?;
        if !owner {
            return Err("Tempo has no verified current Team owner".into());
        }
        let find = |path: &str| {
            observations
                .iter()
                .find(|value| value["path"] == path)
                .ok_or_else(|| format!("The owned {path} observation is absent"))
        };
        let tactic = find("Tactic")?;
        if tactic["runtimeClass"] != "FM.UI.TeamTacticReference" || tactic["fullTactic"] != true {
            return Err("Tempo source is not the actual full Team tactic reference".into());
        }
        let slot = find("Tactic.CurrentTacticSlot")?["value"]
            .as_u64()
            .and_then(|value| u8::try_from(value).ok())
            .filter(|value| *value <= 2)
            .ok_or("The owned tactic slot is unknown")?;
        let option = find(kind.path())?["value"]["optionId"]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or("The owned Tempo option is not an observed option identity")?;
        if super::tactic_tempo::TempoChoice::from_option_id(option)?.kind() != kind {
            return Err("Owned instruction option belongs to a different finite group".into());
        }
        let context = self.anchor.fingerprint()?;
        let catalog = tactic_catalog::read_loaded()?;
        if catalog["contextFingerprint"].as_str() != Some(context.as_str()) {
            return Err("Tempo catalog and owned tactic belong to different contexts".into());
        }
        let (phase_id, allowed_options) = loaded_instruction_association(kind, option, &catalog)?;
        let system = self.runtime.object(self.system)?;
        let identities = BTreeSet::from([self.anchor.team.clone(), self.anchor.manager.clone()]);
        let cache = self
            .runtime
            .runtime
            .passive_properties(system, &identities)?;
        let uid = |identity: &Identity| {
            cache
                .get(identity)
                .and_then(|fields| fields.get("UniqueId"))
                .and_then(Value::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| *value > 0 && *value <= i32::MAX as u32)
                .ok_or("The current tactic owner has no independent managed UID observation")
        };
        let load_watch = self
            .load_guard
            .native_watch(&mut self.runtime, &self.anchor.load_stamp)?;
        let result = OwnedTempoBinding {
            kind,
            key: *self
                .leaves
                .get(kind.path())
                .ok_or("The owned Tempo channel is absent")?,
            context,
            slot,
            option_id: option,
            phase_id,
            team_uid: uid(&self.anchor.team)?,
            manager_uid: uid(&self.anchor.manager)?,
            team_index: u32::try_from(self.anchor.team.1)
                .map_err(|_| "Invalid owned Team row identity")?,
            manager_index: u32::try_from(self.anchor.manager.1)
                .map_err(|_| "Invalid owned manager row identity")?,
            allowed_options,
            load_watch,
        };
        self.guard()?;
        self.checked_node()?
            .ok_or("The owned Tempo request disappeared during preparation")?;
        Ok(result)
    }

    // Deliberately unused until complete normal-gameplay effect admission and
    // the native UI handler's thread/lifetime boundary have been established.
    #[allow(dead_code)]
    fn prepare_tempo(
        &mut self,
        requested: super::tactic_tempo::TempoChoice,
    ) -> Result<(OwnedTempoBinding, super::tactic_event::EncodedTempoRecord), String> {
        let binding = self.instruction_binding(requested.kind())?;
        if !binding.allowed_options.contains(&requested.option_id()) {
            return Err("Requested Tempo is absent from the actual loaded game catalog".into());
        }
        let system = self.runtime.object(self.system)?;
        let mut tactic_key = *self
            .leaves
            .get("Tactic")
            .ok_or("The owned tactic channel is absent")?;
        let typed = self.runtime.invoke(
            self.methods.get,
            system,
            &mut [(&mut tactic_key as *mut u64).cast()],
        )?;
        let target = self.runtime.runtime.payload(typed)?;
        let mut prepared = super::tactic_event::PreparedTempoEvent::prepare(
            &mut self.runtime,
            target,
            binding.team_index,
            requested,
        )?;
        let encoded = prepared.encode_for_engine(&mut self.runtime);
        let cleanup = prepared.cleanup(&mut self.runtime);
        let encoded = match (encoded, cleanup) {
            (Ok(value), Ok(())) => value,
            (Err(error), _) | (_, Err(error)) => return Err(error),
        };
        if self.instruction_binding(requested.kind())? != binding {
            return Err("Tempo provenance changed while preparing its normal payload".into());
        }
        Ok((binding, encoded))
    }
    fn new(contexts: ContextVariant) -> Result<Self, String> {
        let executable = std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
        let path = executable
            .parent()
            .and_then(std::path::Path::parent)
            .ok_or("Invalid game bundle path")?
            .join("Frameworks/GameAssembly.dylib");
        let mut runtime = MainRuntime::borrow(&path)?;
        let methods = Methods::resolve(&mut runtime)?;
        let builder =
            runtime.class("SI.Bindable.dll", "SI.Bindable.BindingUtils.RequestBuilder")?;
        let add_context = runtime.exact_method(
            builder,
            "AddContext",
            &["System.ReadOnlySpan<System.Char>", "SI.Core.TypedValue"],
            "SI.Bindable.BindingUtils.RequestBuilder",
            false,
        )?;
        if unsafe { (runtime.runtime.api.method_token)(add_context) } != 0x06001cc9 {
            return Err("The verified read-context method token does not match this game".into());
        }
        let system = runtime.runtime.binding_system()?;
        let anchor = current_anchor(&mut runtime.runtime, system)?;
        let load_guard = load_guard::pin(&mut runtime, &anchor.load_stamp)?;
        let root = runtime.field(system, "m_root")?;
        let team_node = runtime.runtime.path_node(root, SOURCE_PATH)?;
        let key = node_key(&mut runtime.runtime, team_node, "m_dataKey")?;
        let data = runtime.field(system, "m_data")?;
        let entry = runtime
            .runtime
            .list_item(data, (key & 0xffff_ffff) as usize)?;
        let actual = runtime.field(entry, "key")?;
        let actual = runtime.field(actual, "m_key")?;
        if key == 0 || runtime.runtime.number(actual)? != key {
            return Err("The current managed-team TypedValue key changed".into());
        }
        let source = runtime.field(entry, "m_value")?;
        let payload = runtime.runtime.payload(source)?;
        if runtime.runtime.identity(payload).as_ref() != Some(&anchor.team) {
            return Err("The tactic source is not the current managed team".into());
        }
        let system = runtime.retain(system)?;
        let source = runtime.retain(source)?;
        Ok(Self {
            runtime,
            methods,
            contexts,
            add_context,
            anchor,
            load_guard,
            system,
            source,
            builder: None,
            root: 0,
            node: None,
            name: None,
            data_key: None,
            leaves: BTreeMap::new(),
        })
    }

    fn guard(&mut self) -> Result<(), String> {
        self.load_guard
            .check(&mut self.runtime, &self.anchor.load_stamp)?;
        let system = self.runtime.object(self.system)?;
        if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
            return Err("The current manager, team, roster, date or loaded career changed".into());
        }
        Ok(())
    }

    fn open(&mut self) -> Result<(), String> {
        self.guard()?;
        let system = self.runtime.object(self.system)?;
        let source = self.runtime.object(self.source)?;
        let builder =
            self.runtime
                .invoke(self.methods.build, ptr::null_mut(), &mut [system, source])?;
        self.builder = Some(self.runtime.retain(builder)?);
        let key = self.runtime.field(builder, "<Root>k__BackingField")?;
        let key = self.runtime.field(key, "m_key")?;
        self.root = self.runtime.runtime.number(key)?;
        if self.root == 0 {
            return Err("The game did not create an owned tactic request root".into());
        }
        let node = root_child(&mut self.runtime.runtime, system, self.root)?
            .ok_or("The owned tactic request root is unavailable")?;
        // Retain the exact node before collecting optional metadata. Cleanup
        // must never adopt a replacement merely because its key was reused.
        self.node = Some(self.runtime.retain(node)?);
        let name = self.runtime.field(node, "m_name")?;
        self.name = Some(
            self.runtime
                .value(name)
                .as_str()
                .filter(|name| !name.is_empty() && name.len() <= 256)
                .ok_or("The owned tactic root has an invalid name")?
                .to_owned(),
        );
        let data_key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        if data_key == 0 {
            return Err("The owned tactic root has no source identity".into());
        }
        self.data_key = Some(data_key);
        // AddContext only changes this owned read-interest root. The game's
        // ordinary context propagation then resolves the dependent properties.
        let mut context_values = Vec::with_capacity(3);
        for (context, value) in [
            ("Boolean", self.contexts.boolean),
            ("InPossession", self.contexts.in_possession),
        ] {
            let handle = typed_boolean(&mut self.runtime, value)?;
            context_values.push((context, handle));
        }
        if let Some(index) = self.contexts.selection_index {
            let handle = typed_selection_index(&mut self.runtime, index)?;
            context_values.push(("TeamSelectionIndex", handle));
        }
        for (context, handle) in context_values {
            let typed = self.runtime.object(handle)?;
            let utf16: Vec<u16> = context.encode_utf16().collect();
            let mut span = CharSpan {
                pointer: utf16.as_ptr(),
                length: utf16.len() as i32,
                padding: 0,
            };
            let this = self.runtime.value_argument(builder)?;
            let updated = self.runtime.invoke(
                self.add_context,
                this,
                &mut [(&mut span as *mut CharSpan).cast(), typed],
            )?;
            let updated_root = self.runtime.field(updated, "<Root>k__BackingField")?;
            let updated_root = self.runtime.field(updated_root, "m_key")?;
            if self.runtime.runtime.number(updated_root)? != self.root {
                return Err("Read context returned a different owned request root".into());
            }
        }
        let has_contexts = self.runtime.field(builder, "m_hasContexts")?;
        if self.runtime.value(has_contexts) != Value::Bool(true) {
            return Err("The owned tactic builder did not retain its explicit contexts".into());
        }
        if let Some(builder) = self.builder.take() {
            self.runtime.release(builder)?;
        }
        for &path in READ_PATHS {
            let utf16: Vec<u16> = path.encode_utf16().collect();
            let mut span = CharSpan {
                pointer: utf16.as_ptr(),
                length: utf16.len() as i32,
                padding: 0,
            };
            let mut flags = 0u8; // Verified NodeFlags.None; never a write flag.
            let mut root = self.root;
            let key = self.runtime.invoke(
                self.methods.create,
                system,
                &mut [
                    (&mut root as *mut u64).cast(),
                    (&mut span as *mut CharSpan).cast(),
                    (&mut flags as *mut u8).cast(),
                ],
            )?;
            let key = self.runtime.field(key, "m_key")?;
            let key = self.runtime.runtime.number(key)?;
            let leaf = self.runtime.runtime.path_node(node, path)?;
            if key == 0
                || key == self.root
                || node_key(&mut self.runtime.runtime, leaf, "m_key")? != key
            {
                return Err("An owned tactic read leaf does not match its fixed path".into());
            }
            self.leaves.insert(path, key);
        }
        self.guard()
    }

    fn checked_node(&mut self) -> Result<Option<P>, String> {
        let system = self.runtime.object(self.system)?;
        let Some(current) = root_child(&mut self.runtime.runtime, system, self.root)? else {
            return Ok(None);
        };
        let held = self
            .node
            .ok_or("Owned tactic root metadata is incomplete; ownership remains retained")?;
        let held = self.runtime.object(held)?;
        let parent = self.runtime.field(held, "m_parent")?;
        if current != held
            || parent != self.runtime.field(system, "m_root")?
            || node_key(&mut self.runtime.runtime, held, "m_key")? != self.root
        {
            return Err(
                "The owned tactic branch was replaced; no foreign branch will be removed".into(),
            );
        }
        if let Some(expected) = &self.name {
            let name = self.runtime.field(held, "m_name")?;
            if self.runtime.value(name).as_str() != Some(expected) {
                return Err("The owned tactic branch name changed".into());
            }
        }
        if let Some(expected) = self.data_key {
            if node_key(&mut self.runtime.runtime, held, "m_dataKey")? != expected {
                return Err("The owned tactic source key changed".into());
            }
            let source = self.runtime.object(self.source)?;
            let original = self.runtime.runtime.payload(source)?;
            if self.runtime.runtime.data_payload(system, expected)? != original {
                return Err("The owned tactic source payload changed".into());
            }
        }
        Ok(Some(held))
    }

    fn read(&mut self) -> Result<(Vec<Value>, bool, bool), String> {
        self.guard()?;
        self.checked_node()?
            .ok_or("The owned tactic request was removed")?;
        let system = self.runtime.object(self.system)?;
        let tactic_base = self.runtime.class("FM.UI.dll", "FM.UI.TacticReference")?;
        let mut observations = Vec::with_capacity(READ_PATHS.len());
        let mut complete = true;
        let mut tactic_observed = false;
        let mut team_verified = false;
        for (&path, &key) in &self.leaves {
            let mut key = key;
            let typed = self.runtime.invoke(
                self.methods.get,
                system,
                &mut [(&mut key as *mut u64).cast()],
            )?;
            let typed_class = self.runtime.class_name(self.runtime.object_class(typed));
            let payload = self.runtime.runtime.payload(typed)?;
            let class = self.runtime.class_name(self.runtime.object_class(payload));
            let mut observation = json!({"path":path,"typedValueClass":typed_class,
                "runtimeClass":class,"state":"unknown"});
            let observed = if payload.is_null() {
                false
            } else if matches!(path, "Tactic" | "Tactic.CurrentTeamSelectionTactic") {
                if !self.runtime.derives_from(payload, tactic_base)? {
                    return Err("The Tactic binding returned an unsupported reference type".into());
                }
                if path == "Tactic" {
                    tactic_observed = true;
                }
                let identity = self
                    .runtime
                    .runtime
                    .identity(payload)
                    .ok_or("Tactic reference has no metadata identity")?;
                let full = self.runtime.field(payload, "m_is_full_tactic")?;
                let full = self
                    .runtime
                    .value(full)
                    .as_bool()
                    .ok_or("Tactic completeness flag is not Boolean")?;
                let id_hash = self.runtime.field(payload, "m_idHash")?;
                let id_hash = self
                    .runtime
                    .value(id_hash)
                    .as_i64()
                    .ok_or("Tactic identity hash is not integral")?;
                let identity = serde_json::to_vec(&json!({"owner":self.anchor.fingerprint()?,"identity":identity,"full":full,"idHash":id_hash}))
                    .map_err(|_|"Cannot encode tactic reference identity")?;
                observation["identityDigest"] = json!(format!("{:x}", Sha256::digest(identity)));
                if path == "Tactic" && full != self.contexts.boolean {
                    return Err("The observed tactic's full-reference flag disagrees with its exact Boolean context".into());
                }
                observation["fullTactic"] = json!(full);
                observation["state"] = json!("reference");
                true
            } else if matches!(
                path,
                "Tactic.Team" | "Tactic.CurrentTeamSelectionTactic.Team"
            ) {
                if self.runtime.runtime.identity(payload).as_ref() != Some(&self.anchor.team) {
                    return Err(
                        "The observed tactic belongs to a different or unverified team".into(),
                    );
                }
                if path == "Tactic.Team" {
                    team_verified = true;
                }
                observation["state"] = json!("reference");
                observation["matchesManagedTeam"] = json!(true);
                true
            } else {
                // Never convert arbitrary objects into retained diagnostic
                // handles or interpret a named enum as a guessed integer.
                let scalar = if let Some(option) =
                    tactic_catalog::instruction_option(&mut self.runtime, path, payload)?
                {
                    Some(option)
                } else if path == "Tactic.Mentality" && class == "FM.UI.TacticMentalities" {
                    Some(tactic_catalog::observed_enum(
                        &mut self.runtime,
                        payload,
                        "mentality",
                        "FM.UI.TacticMentalities",
                    )?)
                } else if path == "Tactic.Formation" && class == "FM.UI.Formation" {
                    Some(tactic_catalog::observed_enum(
                        &mut self.runtime,
                        payload,
                        "formation",
                        "FM.UI.Formation",
                    )?)
                } else if typed_class == "SI.Core.NumericTypedValue" {
                    observed_scalar(path, self.runtime.typed_value(typed)?)
                } else if scalar_class(&class) {
                    observed_scalar(path, self.runtime.value(payload))
                } else {
                    None
                };
                if let Some(value) = scalar {
                    observation["state"] = json!("value");
                    observation["value"] = tactic_catalog::instruction_scalar(path, value)?;
                    true
                } else {
                    false
                }
            };
            complete &= observed;
            observations.push(observation);
        }
        self.guard()?;
        Ok((observations, tactic_observed && team_verified, complete))
    }

    fn cleanup(&mut self) -> Result<(), String> {
        self.runtime.require_main()?;
        if self.root == 0 {
            if let Some(builder) = self.builder {
                let builder = self.runtime.object(builder)?;
                let key = self.runtime.field(builder, "<Root>k__BackingField")?;
                let key = self.runtime.field(key, "m_key")?;
                self.root = self.runtime.runtime.number(key)?;
            }
        }
        if self.root != 0 && self.checked_node()?.is_some() {
            let system = self.runtime.object(self.system)?;
            let mut root = self.root;
            self.runtime.invoke(
                self.methods.remove,
                system,
                &mut [(&mut root as *mut u64).cast()],
            )?;
            if root_child(&mut self.runtime.runtime, system, self.root)?.is_some() {
                return Err("The owned tactic root has not been removed".into());
            }
        }
        self.root = 0;
        Ok(())
    }
}

type VariantObservation = (Vec<Value>, bool, bool);

fn cleanup_all<T>(
    owners: &mut [T],
    mut cleanup: impl FnMut(&mut T) -> Result<(), String>,
) -> Result<(), String> {
    let mut failure = None;
    for owner in owners {
        if let Err(error) = cleanup(owner) {
            failure.get_or_insert(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

struct TacticProbe {
    variants: Vec<VariantProbe>,
    opened: usize,
    cursor: usize,
    observations: Vec<Option<VariantObservation>>,
    id: u64,
    deadline: Instant,
    finishing: Option<Value>,
    cleanup_attempts: u8,
    stored_pending: Option<(Value, OwnedTempoBinding)>,
}
impl TacticProbe {
    fn new() -> Result<Self, String> {
        let mut variants: Vec<VariantProbe> = Vec::with_capacity(CONTEXT_VARIANTS.len());
        for contexts in CONTEXT_VARIANTS {
            let variant = VariantProbe::new(contexts)?;
            if variants
                .first()
                .is_some_and(|first| first.anchor != variant.anchor)
            {
                return Err(
                    "The managed-team context changed while preparing read variants".into(),
                );
            }
            variants.push(variant);
        }
        Ok(Self {
            variants,
            opened: 0,
            cursor: 0,
            observations: vec![None; CONTEXT_VARIANTS.len()],
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            deadline: Instant::now() + DEADLINE,
            finishing: None,
            cleanup_attempts: 0,
            stored_pending: None,
        })
    }

    fn open(&mut self) -> Result<(), String> {
        self.variants[self.opened].open()?;
        self.opened += 1;
        Ok(())
    }

    fn read(&mut self) -> Result<(Vec<Value>, bool, bool), String> {
        // One root setup or one nine-property variant per main callback. Every
        // root has its own persistent Name interest before yielding a frame.
        if self.opened < self.variants.len() {
            self.open()?;
        } else {
            self.observations[self.cursor] = Some(self.variants[self.cursor].read()?);
            self.cursor = (self.cursor + 1) % self.variants.len();
        }
        self.variants[0].guard()?;
        let owner = self
            .observations
            .iter()
            .all(|row| row.as_ref().is_some_and(|row| row.1));
        let complete = self
            .observations
            .iter()
            .all(|row| row.as_ref().is_some_and(|row| row.2));
        let values = self
            .variants
            .iter()
            .zip(&self.observations)
            .map(|(variant, observation)| match observation {
                Some((values, owner, complete)) => json!({"contexts":variant.contexts.label(),
                    "ownerVerified":owner,"fixedPathsComplete":complete,"observations":values}),
                None => json!({"contexts":variant.contexts.label(),"ownerVerified":false,
                    "fixedPathsComplete":false,"observations":[],"state":"unknown"}),
            })
            .collect();
        Ok((values, owner, complete))
    }

    fn report(
        &self,
        status: &str,
        reason: Option<String>,
        variants: Vec<Value>,
        owner_verified: bool,
    ) -> Result<Value, String> {
        let anchor = &self.variants[0].anchor;
        Ok(json!({"probeId":self.id,"status":status,"reason":reason,
            "diagnosticOnly":true,"readOnly":true,"sourcePath":SOURCE_PATH,
            "sourceClass":anchor.team.0,"contextFingerprint":anchor.fingerprint()?,
            "packedGameDate":anchor.packed_date,"requested":READ_PATHS,
            "variants":variants,"ownerVerified":owner_verified,"requestedVariants":4,
            "contextProvenance":{"Boolean":{"id":"0x4d695538","requiredBy":"TeamReference.Tactic","method":13718},
                "InPossession":{"id":"0x6b796454","requiredBy":"TacticReference.FormationName","method":13321},
                "application":"Owned RequestBuilder.AddContext, token 0x06001cc9; shared game Boolean TypedValues"},
            "booleanMeaning":"Native Boolean context is serialized as blen and controls m_is_full_tactic; it is not an active-slot selector",
            "tacticSnapshotAvailable":false,
            "unproven":["activeTacticSelection","formationPositions","roles",
                "playerInstructions","teamInstructions","tacticApplication"],"rootRemoved":false}))
    }

    fn cleanup(&mut self) -> Result<(), String> {
        cleanup_all(&mut self.variants, VariantProbe::cleanup)
    }
}

#[derive(Default)]
struct State {
    active: Option<TacticProbe>,
    last: Option<(u64, Value)>,
}
thread_local! { static TACTICS: RefCell<State> = RefCell::new(State::default()); }
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(super) fn active() -> bool {
    TACTICS.with(|cell| cell.borrow().active.is_some()) || edit_main::active()
}

fn finish(state: &mut State, report: Value) -> Result<Value, String> {
    state
        .active
        .as_mut()
        .ok_or("Tactic probe is unavailable")?
        .finishing = Some(report);
    cleanup(state)
}

fn retire_after_cleanup<T, R>(
    owner: &mut Option<T>,
    cleanup: impl FnOnce(&mut T) -> Result<R, String>,
) -> Result<R, String> {
    let result = cleanup(owner.as_mut().ok_or("Tactic ownership is unavailable")?)?;
    // The closure must have proved removal/absence before ownership can be
    // retired. Failure preserves the exact owner, not a reconstructed token.
    *owner = None;
    Ok(result)
}

fn cleanup(state: &mut State) -> Result<Value, String> {
    let result = retire_after_cleanup(&mut state.active, |probe| {
        probe.cleanup()?;
        let mut report = probe
            .finishing
            .take()
            .ok_or("Tactic result is unavailable")?;
        report["rootRemoved"] = json!(true);
        Ok((probe.id, report))
    });
    match result {
        Ok((id, report)) => {
            state.last = Some((id, report.clone()));
            Ok(report)
        }
        Err(error) => {
            let probe = state.active.as_mut().ok_or("Tactic probe is unavailable")?;
            probe.cleanup_attempts = probe.cleanup_attempts.saturating_add(1);
            if probe.cleanup_attempts <= CLEANUP_RETRIES {
                queue::post(
                    super::Command::Tactic(Command::Cleanup(probe.id)),
                    Duration::from_secs(1),
                );
            }
            Ok(json!({"probeId":probe.id,"status":"cleanupPending",
                "rootRemoved":false,"diagnosticOnly":true,"readOnly":true,
                "reason":error,"ownershipRetained":true}))
        }
    }
}

pub(super) fn execute(command: Command) -> Result<Value, String> {
    if let Command::Edit(command) = command {
        return edit_main::execute(command);
    }
    TACTICS.with(|cell| {
        let mut state = cell.try_borrow_mut().map_err(|_| "A tactic read step is already executing")?;
        if let Command::Begin = command {
            let player_probe = STATE.with(|cell| cell.borrow().active.is_some());
            if state.active.is_some() || edit_main::active() || player_probe || production::active() || game_edits::active() {
                return Err("Another owned game read or edit is active".into());
            }
            if NEXT_ID.load(Ordering::Relaxed) > MAX_SAFE_ID {
                return Err("Tactic diagnostic identifier limit reached".into());
            }
            let probe = TacticProbe::new()?;
            let id = probe.id;
            state.last = None;
            // Store ownership before opening: even setup errors and unwinds
            // must leave the owned branch reachable for verified cleanup.
            state.active = Some(probe);
            // Also covers a setup unwind before a caller obtains the ID.
            queue::post(super::Command::Tactic(Command::Expire(id)), DEADLINE);
            if let Err(reason) = state.active.as_mut().ok_or("Tactic probe is unavailable")?.open() {
                let report = state.active.as_ref().ok_or("Tactic probe is unavailable")?
                    .report("failed", Some(reason), Vec::new(), false)?;
                return finish(&mut state, report);
            }
            return Ok(json!({"probeId":id,"status":"pending","diagnosticOnly":true}));
        }
        let id = match &command {
            Command::Poll(id) | Command::Cancel(id) | Command::Expire(id) | Command::Cleanup(id)
                | Command::StoredTake(id, _) | Command::StoredFinish(id, _) => *id,
                Command::Edit(_) => unreachable!(),
            Command::Begin => return Err("Unsupported tactic read command".into()),
        };
        if let Some((previous, report)) = &state.last {
            if *previous == id { return Ok(report.clone()); }
        }
        let probe = state.active.as_mut().filter(|probe| probe.id == id)
            .ok_or("Unknown or replaced tactic diagnostic")?;
        if probe.finishing.is_some() { return cleanup(&mut state); }
        if let Command::StoredTake(_, reply) = command {
            let binding = probe.stored_pending.as_ref().map(|(_, binding)| binding.clone())
                .ok_or_else(|| "Stored tactic provenance is not pending".to_owned());
            let _ = reply.try_send(binding);
            return Ok(json!({"probeId":id,"status":"storedPending","diagnosticOnly":true}));
        }
        if let Command::StoredFinish(_, outcome) = command {
            let (mut report, expected) = probe.stored_pending.take().ok_or("Stored tactic provenance is not pending")?;
            let current = probe.variants[3].tempo_binding();
            match (current, outcome.as_ref()) {
                (Ok(current), Ok(stored)) if Instant::now() < probe.deadline
                    && corroborates_stored(&current, &expected, stored) => {
                        report["stored"] = stored.clone(); report["storedReason"] = Value::Null;
                    }
                _ => {
                    report["stored"] = Value::Null;
                    report["storedReason"] = json!("The stored tactic selection could not be corroborated in the same owned game context");
                }
            }
            return finish(&mut state, report);
        }
        if probe.stored_pending.is_some() {
            if matches!(command, Command::Cancel(_))
                || (matches!(command, Command::Expire(_)) && Instant::now() >= probe.deadline) {
                let (mut report, _) = probe.stored_pending.take().ok_or("Stored tactic provenance is not pending")?;
                report["stored"] = Value::Null;
                report["storedReason"] = json!("Stored tactic observation expired before final provenance validation");
                return finish(&mut state, report);
            }
            return Ok(json!({"probeId":id,"status":"storedPending","diagnosticOnly":true}));
        }
        if matches!(command, Command::Cleanup(_)) {
            return Err("A tactic cleanup cannot interrupt an active read".into());
        }
        if matches!(command, Command::Cancel(_)) {
            let report = probe.report("cancelled", Some("Tactic diagnostic cancelled".into()), Vec::new(), false)?;
            return finish(&mut state, report);
        }
        match probe.read() {
            Ok((values, owner, complete)) if complete || Instant::now() >= probe.deadline => {
                let mut report = probe.report(if complete { "complete" } else { "partial" },
                    (!complete).then(|| "Some fixed tactic paths did not yield an observed value before the deadline".into()), values, owner)?;
                match probe.variants[3].tempo_binding() {
                    Ok(binding) => {
                        probe.deadline = Instant::now() + Duration::from_secs(8);
                        probe.stored_pending = Some((report, binding));
                        queue::post(super::Command::Tactic(Command::Expire(id)), Duration::from_secs(8));
                        return Ok(json!({"probeId":id,"status":"storedPending","diagnosticOnly":true}));
                    }
                    Err(_) => {
                        report["stored"] = Value::Null;
                        report["storedReason"] = json!("The owned full in-possession tactic has no complete observed UID, slot, option and catalog provenance");
                    }
                }
                finish(&mut state, report)
            }
            Ok(_) => Ok(json!({"probeId":id,"status":"pending","diagnosticOnly":true})),
            Err(reason) => {
                let report = probe.report("failed", Some(reason), Vec::new(), false)?;
                finish(&mut state, report)
            }
        }
    })
}

fn corroborates_stored(
    current: &OwnedTempoBinding,
    expected: &OwnedTempoBinding,
    stored: &Value,
) -> bool {
    let Ok(choice) = super::tactic_tempo::TempoChoice::from_option_id(expected.option_id()) else {
        return false;
    };
    current == expected
        && stored["state"] == "observedStoredSelection"
        && stored["contextFingerprint"].as_str() == Some(expected.context())
        && stored["teamId"].as_u64() == Some(u64::from(expected.team_uid()))
        && stored["managerId"].as_u64() == Some(u64::from(expected.manager_uid()))
        && stored["slot"].as_u64() == Some(u64::from(expected.slot()))
        && stored["tempo"]["optionId"].as_u64() == Some(u64::from(expected.option_id()))
        && stored["tempo"]["optionKey"].as_str() == Some(choice.option_key())
        && stored["tempo"]["instruction"]["phase"] == "inPossession"
        && stored["tempo"]["instruction"]["instructionId"] == 21
        && stored["tempo"]["instruction"]["phaseId"].as_u64()
            == Some(u64::from(expected.phase_id()))
        && stored["nativeOrdinal"].as_u64() == Some(u64::from(choice.native_ordinal()))
        && stored["source"] == "verifiedCurrentHumanTeamStorage"
        && stored["writeEnabled"] == false
}

pub(super) fn cancel() -> Result<(), String> {
    let mut errors = Vec::new();
    if let Err(error) = edit_main::cancel() {
        errors.push(error);
    }
    let id = TACTICS.with(|cell| cell.borrow().active.as_ref().map(|probe| probe.id));
    if let Some(id) = id {
        match execute(Command::Cancel(id)) {
            Ok(report) if report.get("rootRemoved") == Some(&Value::Bool(true)) => {}
            Ok(_) => errors
                .push("Tactic diagnostic cleanup remains pending with ownership retained".into()),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    validate_request(request)?;
    dispatch_fixed()
}
fn dispatch_fixed() -> Result<Value, String> {
    if queue::on_main() {
        return Err("The tactic diagnostic coordinator must run off the game main thread".into());
    }
    let started = Instant::now();
    let mut report = queue::call(super::Command::Tactic(Command::Begin))?;
    let id = report
        .get("probeId")
        .and_then(Value::as_u64)
        .ok_or("Missing tactic diagnostic ID")?;
    loop {
        if report.get("rootRemoved") == Some(&Value::Bool(true)) {
            return Ok(report);
        }
        if report.get("status").and_then(Value::as_str) == Some("storedPending") {
            let (reply, receiver) = mpsc::sync_channel(1);
            let selected = queue::call(super::Command::Tactic(Command::StoredTake(id, reply)))
                .and_then(|_| {
                    receiver
                        .recv_timeout(Duration::from_secs(1))
                        .map_err(|_| "Stored tactic provenance handoff expired".to_owned())?
                });
            let outcome = selected.and_then(|binding| {
                let image = crate::record_resolver::VerifiedNativeImage::current()?;
                crate::engine_queue::call(image, move |scope| {
                    super::tactic_tempo::stored_selection(scope, &binding)
                })
            });
            report = match queue::call(super::Command::Tactic(Command::StoredFinish(
                id,
                Arc::new(outcome),
            ))) {
                Ok(report) => report,
                Err(error) => {
                    queue::post(super::Command::Tactic(Command::Cancel(id)), Duration::ZERO);
                    return Err(error);
                }
            };
            continue;
        }
        if started.elapsed() > DEADLINE + Duration::from_secs(18) {
            queue::post(super::Command::Tactic(Command::Cancel(id)), Duration::ZERO);
            return Err("Tactic diagnostic timed out; its owned cleanup remains scheduled".into());
        }
        std::thread::sleep(Duration::from_millis(150));
        report = match queue::call(super::Command::Tactic(Command::Poll(id))) {
            Ok(report) => report,
            Err(error) => {
                queue::post(super::Command::Tactic(Command::Cancel(id)), Duration::ZERO);
                return Err(error);
            }
        };
    }
}

/// A structured observation keeps every explicit context separate. Until the
/// Boolean selection and active slot are independently evidenced, callers may
/// preview these candidates but cannot claim a verified active tactic or write.
pub(super) fn snapshot(request: &Value) -> Result<Value, String> {
    if request["method"] != "tacticSnapshot"
        || request.as_object().is_none_or(|object| {
            object
                .keys()
                .any(|key| !["method", "id", "token"].contains(&key.as_str()))
        })
    {
        return Err("Tactic snapshot accepts only a fixed no-argument request".into());
    }
    project_snapshot(dispatch_fixed()?)
}
fn project_snapshot(report: Value) -> Result<Value, String> {
    if report["rootRemoved"] != true {
        return Err("Tactic observation cleanup is not verified".into());
    }
    let variants = report["variants"]
        .as_array()
        .ok_or("Tactic context observations are unavailable")?;
    if variants.len() != 4 {
        return Err("Tactic context observation matrix is incomplete".into());
    }
    let mut contexts = BTreeSet::new();
    let mut candidates = Vec::with_capacity(4);
    for variant in variants {
        let boolean = variant["contexts"]["Boolean"]
            .as_bool()
            .ok_or("Tactic Boolean context is missing")?;
        let possession = variant["contexts"]["InPossession"]
            .as_bool()
            .ok_or("Tactic possession context is missing")?;
        if !contexts.insert((boolean, possession)) {
            return Err("Duplicate tactic observation context".into());
        }
        let rows = variant["observations"]
            .as_array()
            .ok_or("Tactic observations are missing")?;
        let row = |path: &str| rows.iter().find(|value| value["path"] == path);
        let scalar = |path: &str| {
            row(path)
                .filter(|value| value["state"] == "value")
                .map(|value| value["value"].clone())
                .unwrap_or(Value::Null)
        };
        let reference = |path: &str| {
            row(path).filter(|value|value["state"]=="reference").map(|value|json!({
            "class":value["runtimeClass"],"identityDigest":value["identityDigest"],"fullTactic":value["fullTactic"]})).unwrap_or(Value::Null)
        };
        candidates.push(json!({"contexts":{"Boolean":boolean,"InPossession":possession},
            "phase":if possession {"inPossession"}else{"outOfPossession"},"referenceKind":if boolean {"fullTactic"}else{"nonFullTactic"},"ownerVerified":variant["ownerVerified"],
            "tactic":reference("Tactic"),"teamSelectionTactic":reference("Tactic.CurrentTeamSelectionTactic"),
            "teamSelectionOwnerVerified":row("Tactic.CurrentTeamSelectionTactic.Team").is_some_and(|value|value["matchesManagedTeam"]==true),
            "hasTactic":scalar("Tactic.HasTactic"),"slot":scalar("Tactic.CurrentTacticSlot"),"slotName":scalar("Tactic.CurrentTacticSlotName"),
            "formation":scalar("Tactic.Formation"),"formationName":scalar("Tactic.FormationName"),
            "mentality":scalar("Tactic.Mentality"),"mentalityName":scalar("Tactic.MentalityString"),
            "teamInstructions":{"tempo":scalar("Tactic.Tempo"),"passingDirectness":scalar("Tactic.PassingDirectness"),"defensiveLine":scalar("Tactic.DefensiveLine")},
            "instructionObservations":rows.iter().filter(|value|matches!(value["value"]["source"].as_str(),Some("observedOptionEntry"|"observedOptionHashScalar")))
                .map(|value|value["value"].clone()).collect::<Vec<_>>() }));
    }
    Ok(
        json!({"schemaVersion":1,"state":"runtimeVerificationRequired","contextFingerprint":report["contextFingerprint"],
        "ownerVerified":report["ownerVerified"],"rootRemoved":true,"activeSelectionVerified":false,"active":null,
        "candidates":candidates,"stored":report.get("stored").cloned().unwrap_or(Value::Null),
        "storedReason":report.get("storedReason").cloned().unwrap_or(Value::Null),
        "writeEnabled":false,"readiness":{
            "owner":"explicitManagedTeam","slot":"observedPerCandidate","ipOop":"explicitBooleanContexts",
            "activeSelection":"unverified","roles":"notObserved","instructionSelectability":"notObserved"}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_selection_context_resolves_value_and_never_uses_cache_ordinal_as_index() {
        let observed = [-1, 3, 0, 8, 2];
        assert_eq!(resolve_shared_integer(&observed, 0).unwrap(), 2);
        assert_eq!(resolve_shared_integer(&observed, 2).unwrap(), 4);
        assert!(resolve_shared_integer(&observed, 1).is_err());
        assert!(resolve_shared_integer(&[0, 2, 2], 2).is_err());
        assert!(resolve_shared_integer(&[], 0).is_err());
        assert!(resolve_shared_integer(&[0; 257], 0).is_err());
        assert!(resolve_shared_integer(&[11], 11).is_err());
        for variant in CONTEXT_VARIANTS {
            assert!(variant.label().get("TeamSelectionIndex").is_none());
        }
    }

    // Fictional JSON fixtures exercise pure validation only. They cannot mint
    // an owned Main binding, load lease, native frame or dispatch admission.
    fn instruction_catalog(
        kind: super::super::tactic_tempo::InstructionKind,
        phase: u8,
        options: &[u32],
    ) -> Value {
        json!({"associations":[{
            "instruction":{"nativeValue":kind.selector(),"key":kind.key()},
            "phase":{"nativeValue":phase},
            "options":options.iter().enumerate().map(|(ordinal,id)|{
                let choice = super::super::tactic_tempo::TempoChoice::from_option_id(*id).unwrap();
                json!({"nativeValue":id,"key":choice.option_key(),
                    "nativeOrdinal":choice.native_ordinal(),"ordinal":ordinal,"catalogOrdinal":ordinal})
            }).collect::<Vec<_>>()
        }]})
    }

    #[test]
    fn finite_association_keeps_actual_phase_and_asset_order_for_each_instruction() {
        use super::super::tactic_tempo::InstructionKind;
        for (kind, options) in [
            (
                InstructionKind::Tempo,
                [
                    543_778_113,
                    1_345_339_954,
                    1_496_610_426,
                    1_311_996_258,
                    1_498_756_423,
                ],
            ),
            (
                InstructionKind::PassingDirectness,
                [
                    1_867_543_624,
                    2_019_653_698,
                    1_483_944_022,
                    1_146_434_657,
                    1_985_571_685,
                ],
            ),
            (
                InstructionKind::TeamWidth,
                [
                    1_347_573_861,
                    1_244_744_824,
                    1_951_095_402,
                    1_111_652_208,
                    1_716_541_542,
                ],
            ),
        ] {
            for actual_phase in [0, 2, 11, 12] {
                let catalog = instruction_catalog(kind, actual_phase, &options);
                let (phase, observed) =
                    loaded_instruction_association(kind, options[2], &catalog).unwrap();
                assert_eq!(phase, actual_phase);
                assert_eq!(observed, options);
            }
        }
    }

    #[test]
    fn width_association_rejects_missing_ambiguous_foreign_and_spoofed_options() {
        use super::super::tactic_tempo::InstructionKind;
        let options = [
            1_716_541_542,
            1_111_652_208,
            1_951_095_402,
            1_244_744_824,
            1_347_573_861,
        ];
        let actual = instruction_catalog(InstructionKind::TeamWidth, 2, &options);
        let check = |value: &Value| {
            loaded_instruction_association(InstructionKind::TeamWidth, options[2], value)
        };
        assert!(check(&json!({"associations":[]})).is_err());
        let mut changed = actual.clone();
        changed["associations"]
            .as_array_mut()
            .unwrap()
            .push(actual["associations"][0].clone());
        assert!(check(&changed).is_err());
        for value in [json!(13), json!(-1), json!(true), Value::Null] {
            let mut changed = actual.clone();
            changed["associations"][0]["phase"]["nativeValue"] = value;
            assert!(check(&changed).is_err());
        }
        for (field, value) in [
            ("key", json!("TempoNone")),
            ("nativeOrdinal", json!(4)),
            ("ordinal", json!(4)),
            ("catalogOrdinal", json!(4)),
            ("nativeValue", json!(1_496_610_426u32)),
            ("nativeValue", json!(0)),
        ] {
            let mut changed = actual.clone();
            changed["associations"][0]["options"][0][field] = value;
            assert!(check(&changed).is_err());
        }
        let mut changed = actual.clone();
        changed["associations"][0]["options"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(check(&changed).is_err());
        let mut changed = actual.clone();
        changed["associations"][0]["options"][1] = actual["associations"][0]["options"][0].clone();
        changed["associations"][0]["options"][1]["ordinal"] = json!(1);
        changed["associations"][0]["options"][1]["catalogOrdinal"] = json!(1);
        assert!(check(&changed).is_err());
        assert!(
            loaded_instruction_association(InstructionKind::TeamWidth, 1_496_610_426, &actual)
                .is_err()
        );
    }

    #[test]
    fn three_option_groups_require_complete_fresh_phase_and_native_identity_mapping() {
        use super::super::tactic_tempo::InstructionKind;
        for (kind, options) in [
            (
                InstructionKind::CreativeFreedom,
                [1_297_429_358, 1_934_574_368, 1_752_052_821],
            ),
            (
                InstructionKind::TimeWasting,
                [1_733_973_351, 1_315_850_041, 1_329_030_726],
            ),
            (
                InstructionKind::PassReception,
                [1_987_666_283, 1_196_126_273, 1_817_268_034],
            ),
            (
                InstructionKind::BuildUpStrategy,
                [1_702_379_875, 1_732_331_848, 1_365_857_100],
            ),
        ] {
            for phase in [0, 5, 11, 12] {
                let actual = instruction_catalog(kind, phase, &options);
                let check = |value: &Value| loaded_instruction_association(kind, options[0], value);
                let (observed_phase, observed_options) = check(&actual).unwrap();
                assert_eq!(observed_phase, phase);
                assert_eq!(observed_options, options);
                let mut changed = actual.clone();
                changed["associations"][0]["options"]
                    .as_array_mut()
                    .unwrap()
                    .pop();
                assert!(check(&changed).is_err());
                let mut changed = actual.clone();
                let row = changed["associations"][0].clone();
                changed["associations"].as_array_mut().unwrap().push(row);
                assert!(check(&changed).is_err());
                for (key, bad) in [
                    ("nativeOrdinal", json!(5)),
                    ("catalogOrdinal", json!(5)),
                    ("ordinal", json!(5)),
                    ("key", json!("invented")),
                    ("key", json!("PassIntoSpace")),
                    ("key", json!("PlayOutOfDefence")),
                    ("nativeValue", json!(1_496_610_426)),
                ] {
                    let mut changed = actual.clone();
                    changed["associations"][0]["options"][0][key] = bad;
                    assert!(check(&changed).is_err());
                }
                let mut changed = actual.clone();
                changed["associations"][0]["phase"]["nativeValue"] = json!(13);
                assert!(check(&changed).is_err());
            }
        }
    }

    #[test]
    fn two_three_four_option_associations_require_exact_current_phase_membership_and_order() {
        use super::super::tactic_tempo::InstructionKind;
        let groups: &[(InstructionKind, &[u32])] = &[
            (
                InstructionKind::PlayForSetPieces,
                &[896_626_297, 1_869_829_494],
            ),
            (
                InstructionKind::Patience,
                &[1_196_903_216, 844_190_326, 1_364_668_513],
            ),
            (
                InstructionKind::Dribbling,
                &[1_313_559_094, 946_684_999, 1_480_870_768],
            ),
            (
                InstructionKind::CrossingStyle,
                &[542_589_235, 1_850_439_286, 1_817_334_343, 1_649_964_405],
            ),
            (
                InstructionKind::ShotsFromDistance,
                &[1_799_907_952, 2_021_157_752, 1_951_290_700],
            ),
            (
                InstructionKind::GoalKicks,
                &[1_749_839_698, 1_730_167_140, 1_248_478_788],
            ),
            (
                InstructionKind::GoalkeeperUpForAttackingSetPieces,
                &[1_968_654_134, 1_466_265_977],
            ),
        ];
        for &(kind, options) in groups {
            for phase in [0, 3, 10, 12] {
                let actual = instruction_catalog(kind, phase, options);
                let check = |value: &Value| loaded_instruction_association(kind, options[0], value);
                let (actual_phase, actual_options) = check(&actual).unwrap();
                assert_eq!(actual_phase, phase);
                assert_eq!(actual_options, options);
                let mut absent = actual.clone();
                absent["associations"][0]["options"]
                    .as_array_mut()
                    .unwrap()
                    .pop();
                assert!(check(&absent).is_err());
                let mut duplicate_group = actual.clone();
                duplicate_group["associations"]
                    .as_array_mut()
                    .unwrap()
                    .push(actual["associations"][0].clone());
                assert!(check(&duplicate_group).is_err());
                for (key, value) in [
                    ("nativeOrdinal", json!(kind.arity())),
                    ("ordinal", json!(1)),
                    ("catalogOrdinal", json!(1)),
                    ("nativeValue", json!(1_496_610_426)),
                    ("key", json!("inventedDefault")),
                ] {
                    let mut changed = actual.clone();
                    changed["associations"][0]["options"][0][key] = value;
                    assert!(check(&changed).is_err());
                }
                for bad_phase in [Value::Null, json!(13), json!(-1)] {
                    let mut changed = actual.clone();
                    changed["associations"][0]["phase"]["nativeValue"] = bad_phase;
                    assert!(check(&changed).is_err());
                }
            }
        }
    }

    fn stored_binding() -> OwnedTempoBinding {
        OwnedTempoBinding {
            kind: super::tactic_tempo::InstructionKind::Tempo,
            key: 11,
            context: "a".repeat(64),
            slot: 0,
            option_id: 1_496_610_426,
            phase_id: 4,
            team_uid: 56,
            manager_uid: 78,
            team_index: 9,
            manager_index: 10,
            allowed_options: vec![
                1_498_756_423,
                1_311_996_258,
                1_496_610_426,
                1_345_339_954,
                543_778_113,
            ],
            load_watch: load_guard::NativeLoadWatch::unverified_fixture(),
        }
    }
    fn stored_view() -> Value {
        json!({"state":"observedStoredSelection","teamId":56,"managerId":78,"tacticId":"b".repeat(64),
            "slot":0,"contextFingerprint":"a".repeat(64),"tempo":{"instruction":{"phase":"inPossession", "instructionId":21,"phaseId":4},
            "optionId":1_496_610_426u32,"optionKey":"TempoNone"},"nativeOrdinal":2,
            "source":"verifiedCurrentHumanTeamStorage","writeEnabled":false})
    }
    #[test]
    fn stored_result_requires_final_exact_uid_slot_option_world_and_owned_generation() {
        let expected = stored_binding();
        let current = stored_binding();
        let view = stored_view();
        assert!(corroborates_stored(&current, &expected, &view));
        let mut changed = stored_binding();
        changed.context = "c".repeat(64);
        assert!(!corroborates_stored(&changed, &expected, &view));
        let mut changed = stored_binding();
        changed.key += 1;
        assert!(!corroborates_stored(&changed, &expected, &view));
        for (field, value) in [
            ("teamId", json!(57)),
            ("managerId", json!(79)),
            ("slot", json!(1)),
            ("nativeOrdinal", json!(1_496_610_426u32)),
            ("contextFingerprint", json!("c".repeat(64))),
            ("writeEnabled", json!(true)),
        ] {
            let mut shifted = view.clone();
            shifted[field] = value;
            assert!(
                !corroborates_stored(&current, &expected, &shifted),
                "accepted {field}"
            );
        }
        let mut wrong_phase = view.clone();
        wrong_phase["tempo"]["instruction"]["phase"] = json!("outOfPossession");
        assert!(!corroborates_stored(&current, &expected, &wrong_phase));
        let mut wrong_option = view.clone();
        wrong_option["tempo"]["optionId"] = json!(543_778_113u32);
        assert!(!corroborates_stored(&current, &expected, &wrong_option));
    }
    #[test]
    fn stored_selection_does_not_promote_match_active_or_writer_authority() {
        let variants = CONTEXT_VARIANTS
            .iter()
            .map(|variant| {
                json!({"contexts":variant.label(),"ownerVerified":true,
            "observations":[]})
            })
            .collect::<Vec<_>>();
        let snapshot=project_snapshot(json!({"rootRemoved":true,"ownerVerified":true,
            "contextFingerprint":"a".repeat(64),"variants":variants,"stored":stored_view(),"storedReason":null})).unwrap();
        assert_eq!(snapshot["stored"]["state"], "observedStoredSelection");
        assert_eq!(snapshot["active"], Value::Null);
        assert_eq!(snapshot["activeSelectionVerified"], false);
        assert_eq!(snapshot["writeEnabled"], false);
        assert_eq!(snapshot["candidates"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn structured_candidates_preserve_unknowns_and_cannot_become_active_by_shape_alone() {
        let variants = CONTEXT_VARIANTS
            .iter()
            .map(|variant| {
                json!({"contexts":variant.label(),"ownerVerified":true,
            "observations":[{"path":"Tactic.HasTactic","state":"value","value":true}]})
            })
            .collect::<Vec<_>>();
        let report = json!({"rootRemoved":true,"ownerVerified":true,"contextFingerprint":"a".repeat(64),"variants":variants});
        let snapshot = project_snapshot(report.clone()).unwrap();
        assert_eq!(snapshot["active"], Value::Null);
        assert_eq!(snapshot["activeSelectionVerified"], false);
        assert_eq!(snapshot["writeEnabled"], false);
        assert_eq!(snapshot["candidates"][0]["slot"], Value::Null);
        assert_eq!(snapshot["candidates"][0]["hasTactic"], true);
        assert_eq!(snapshot["candidates"][0]["phase"], "outOfPossession");
        assert_eq!(snapshot["candidates"][1]["phase"], "inPossession");
        let mut duplicate = report.clone();
        duplicate["variants"][3] = duplicate["variants"][0].clone();
        assert!(project_snapshot(duplicate).is_err());
        let mut cleanup = report;
        cleanup["rootRemoved"] = json!(false);
        assert!(project_snapshot(cleanup).is_err());
    }
    #[test]
    fn fixed_tactic_protocol_rejects_arbitrary_selection_or_invocation() {
        assert!(validate_request(&json!({"method":"tacticProbe","id":1,"token":"test"})).is_ok());
        for (key, value) in [
            ("path", json!("game.OtherTeam.Tactic")),
            ("paths", json!(["Tactic.Team"])),
            ("address", json!(4096)),
            ("teamId", json!(1)),
            ("eventId", json!(1)),
            ("phase", json!("begin")),
            ("probeId", json!(1)),
        ] {
            let mut request = json!({"method":"tacticProbe"});
            request[key] = value;
            assert!(validate_request(&request).is_err(), "accepted {key}");
        }
        assert!(validate_request(&json!({"method":"sendEvent"})).is_err());
    }

    #[test]
    fn observed_projection_preserves_zero_false_and_unknown_without_handles() {
        assert_eq!(bounded_scalar(json!(false)), Some(json!(false)));
        assert_eq!(bounded_scalar(json!(0)), Some(json!(0)));
        assert_eq!(bounded_scalar(Value::Null), None);
        assert_eq!(
            bounded_scalar(json!({"handle":123,"class":"FM.UI.TacticReference"})),
            None
        );
        assert_eq!(bounded_scalar(json!("a".repeat(513))), None);
        assert_eq!(bounded_scalar(json!("line\nbreak")), None);
        assert!(!scalar_class("FM.UI.TacticReference"));
        assert!(!scalar_class("FM.UI.TacticSlot"));
    }

    #[test]
    fn linked_team_name_uses_the_observed_fm_decoder_without_relaxing_other_text() {
        let linked = "\u{1}observed-game-metadata\u{2}Galatasaray\u{1}";
        assert_eq!(
            observed_scalar("Name", json!(linked)),
            Some(json!("Galatasaray"))
        );
        assert_eq!(observed_scalar("Tactic.FormationName", json!(linked)), None);
        assert_eq!(
            observed_scalar("Name", json!("\u{2}missing terminator")),
            None
        );
        assert_eq!(observed_scalar("Name", json!("invalid\nname")), None);
        let pairs: BTreeSet<_> = CONTEXT_VARIANTS
            .iter()
            .map(|v| (v.boolean, v.in_possession))
            .collect();
        assert_eq!(
            pairs,
            BTreeSet::from([(false, false), (false, true), (true, false), (true, true)])
        );
        for extra in ["Boolean", "InPossession", "contexts"] {
            let mut request = json!({"method":"tacticProbe"});
            request[extra] = json!(true);
            assert!(validate_request(&request).is_err());
        }
    }

    #[test]
    fn variant_cleanup_visits_all_roots_and_retains_the_group_on_any_failure() {
        let mut owned = Some(vec![true, true, true, true]);
        let result = retire_after_cleanup(&mut owned, |roots| {
            let mut index = 0;
            cleanup_all(roots, |present| {
                index += 1;
                if index == 2 {
                    return Err("owned root still present".into());
                }
                *present = false;
                Ok(())
            })
        });
        assert!(result.is_err());
        assert_eq!(owned, Some(vec![false, true, false, false]));
        retire_after_cleanup(&mut owned, |roots| {
            cleanup_all(roots, |present| {
                *present = false;
                Ok(())
            })
        })
        .unwrap();
        assert!(owned.is_none());
    }

    #[test]
    fn tactic_cleanup_commands_survive_late_main_queue_dispatch() {
        assert!(needs_fresh_dispatch(&super::super::Command::Tactic(
            Command::Begin
        )));
        assert!(needs_fresh_dispatch(&super::super::Command::Tactic(
            Command::Poll(1)
        )));
        for command in [
            Command::Cancel(1),
            Command::Expire(1),
            Command::Cleanup(1),
            Command::Edit(edit_main::MainCommand::Release(1)),
            Command::Edit(edit_main::MainCommand::Expire(1)),
        ] {
            assert!(!needs_fresh_dispatch(&super::super::Command::Tactic(
                command
            )));
        }
    }

    #[test]
    fn failed_cleanup_retains_exact_owner_until_removal_is_proven() {
        use std::rc::Rc;
        struct Owner {
            node_identity: u64,
            drops: Rc<std::cell::Cell<u8>>,
        }
        impl Drop for Owner {
            fn drop(&mut self) {
                self.drops.set(self.drops.get() + 1);
            }
        }
        let drops = Rc::new(std::cell::Cell::new(0));
        let mut owner = Some(Owner {
            node_identity: 17,
            drops: drops.clone(),
        });
        for error in [
            "main queue unavailable",
            "branch replaced",
            "root still present",
        ] {
            let result = retire_after_cleanup(&mut owner, |_| Err::<Value, _>(error.into()));
            assert!(result.is_err());
            assert_eq!(owner.as_ref().map(|owner| owner.node_identity), Some(17));
            assert_eq!(drops.get(), 0);
        }
        assert_eq!(
            retire_after_cleanup(&mut owner, |owner| Ok(owner.node_identity)),
            Ok(17)
        );
        assert!(owner.is_none());
        assert_eq!(drops.get(), 1);
    }
}
