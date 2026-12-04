//! Finite ordinary current-Club financial text reader, owned by Unity Main.
//! The actual GameRecordSerialisation override constructs DynamicReference
//! dictionaries for nested kind10 rows, not plain Record or Person references.
//! All wrappers are BORROWED; GC retention never permits Dispose or replay.
#[cfg(test)]
use super::typed_record::validate_entry_layout;
use super::typed_record::{
    integer, object_type, primitive_enum, unsigned, DictionaryShape, EntryShape,
};
use super::*;

const LIMIT: usize = 256;
const BYTES: usize = 128 * 1024;
const CELL_UTF16: usize = 512;
const READ_LIMIT: Duration = Duration::from_secs(25);
const GAP: Duration = Duration::from_millis(25);
const FRAME: Duration = Duration::from_millis(8);
const STEPS: usize = 8;
const MANAGER_PATHS: &[&str] = &["UniqueId", "Club", "Club.UniqueId"];
const SPONSOR_PATHS: &[&str] = &[
    "UniqueId",
    "Club",
    "Club.UniqueId",
    "Club.LongName",
    "Club.CanViewFinancesSponsorhips",
    "Club.SponsorshipsData",
];
const DEBT_PATHS: &[&str] = &[
    "UniqueId",
    "Club",
    "Club.UniqueId",
    "Club.LongName",
    "Club.CanViewFinancesDebtLoans",
    "Club.DebtsAndLoansData",
];
const SPONSOR_KEYS: &[u32] = &[
    0x70643668, 0x3673646c, 0x50636564, 0x4b4e4875, 0x6e616d65, 0x7074766c, 0x69642020,
];
const DEBT_KEYS: &[u32] = &[
    0x206a7551, 0x415a4932, 0x4b574b74, 0x686d4579, 0x50636564, 0x50635364, 0x324e7350, 0x59704477,
    0x7074766c, 0x6e616d66, 0x69642020,
];
const SPONSOR_TEXT: &[(&str, u32)] = &[
    ("name", 0x6e616d65),
    ("sponsorshipValuePerSeason", 0x70643668),
    ("duration", 0x3673646c),
    ("dateString", 0x4b4e4875),
];
const DEBT_TEXT: &[(&str, u32)] = &[
    ("title", 0x6e616d66),
    ("originalDebt", 0x415a4932),
    ("remainingDebt", 0x686d4579),
    ("payablePerMonth", 0x4b574b74),
    ("interest", 0x206a7551),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Sponsorships,
    DebtsAndLoans,
}
impl Kind {
    fn parse(value: &Value) -> Result<Self, String> {
        match value.as_str() {
            Some("sponsorships") => Ok(Self::Sponsorships),
            Some("debtsAndLoans") => Ok(Self::DebtsAndLoans),
            _ => Err("Only the two fixed current-Club financial tables are supported".into()),
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Sponsorships => "sponsorships",
            Self::DebtsAndLoans => "debtsAndLoans",
        }
    }
    fn paths(self) -> &'static [&'static str] {
        match self {
            Self::Sponsorships => SPONSOR_PATHS,
            Self::DebtsAndLoans => DEBT_PATHS,
        }
    }
    fn leaf(self) -> &'static str {
        match self {
            Self::Sponsorships => "Club.SponsorshipsData",
            Self::DebtsAndLoans => "Club.DebtsAndLoansData",
        }
    }
    fn visibility(self) -> &'static str {
        match self {
            Self::Sponsorships => "Club.CanViewFinancesSponsorhips",
            Self::DebtsAndLoans => "Club.CanViewFinancesDebtLoans",
        }
    }
    fn keys(self) -> &'static [u32] {
        match self {
            Self::Sponsorships => SPONSOR_KEYS,
            Self::DebtsAndLoans => DEBT_KEYS,
        }
    }
    fn text(self) -> &'static [(&'static str, u32)] {
        match self {
            Self::Sponsorships => SPONSOR_TEXT,
            Self::DebtsAndLoans => DEBT_TEXT,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Command {
    Begin(Kind),
    Poll(u64),
    Cancel(u64),
    Expire(u64),
    Cleanup(u64),
}
pub(super) fn is_cleanup(command: &Command) -> bool {
    matches!(
        command,
        Command::Cancel(_) | Command::Expire(_) | Command::Cleanup(_)
    )
}

struct Root {
    source: usize,
    identity: Identity,
    paths: &'static [&'static str],
    key: u64,
    node: Option<usize>,
    name: Option<String>,
    data_key: Option<u64>,
    builder: Option<usize>,
    removed: bool,
    opening: bool,
    leaves: BTreeMap<&'static str, u64>,
}
impl Root {
    fn new(source: usize, identity: Identity, paths: &'static [&'static str]) -> Self {
        Self {
            source,
            identity,
            paths,
            key: 0,
            node: None,
            name: None,
            data_key: None,
            builder: None,
            removed: false,
            opening: false,
            leaves: BTreeMap::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Owners {
    manager_uid: u32,
    team_uid: u32,
    club_uid: u32,
    club_identity: Identity,
    club_name: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum CellValue {
    Text(String),
    Integer(i32),
    Boolean(bool),
    PackedDate([u8; 4]),
}
struct Field {
    key: u32,
    wrapper: usize,
    flags: u64,
    value: CellValue,
    string: Option<usize>,
}
struct Member {
    wrapper: usize,
    record: usize,
    version: i32,
    entries: usize,
    buckets: usize,
    capacity: usize,
    structure: Vec<EntryShape>,
    item: P,
    fields: Vec<Field>,
}
struct LeafStamp {
    node: usize,
    data: usize,
    data_key: u64,
    version: u8,
    wrapper: usize,
    flags: u64,
}
struct List {
    wrapper: usize,
    value: usize,
    items: usize,
    size: usize,
    version: i32,
    members: Vec<Member>,
}
enum Stage {
    Open,
    List,
    Members,
    Read,
    Cleanup,
}
struct Batch {
    id: u64,
    kind: Kind,
    runtime: MainRuntime,
    methods: Methods,
    alive: P,
    typed_base: P,
    anchor: Anchor,
    load_guard: load_guard::PinnedLoadGuard,
    system: usize,
    roots: Vec<Root>,
    list: Option<List>,
    leaf: Option<LeafStamp>,
    owners: Option<Owners>,
    rows: Vec<Value>,
    stage: Stage,
    cursor: usize,
    round: usize,
    deadline: Instant,
    result: Option<Result<Value, String>>,
    cleanup_attempts: u8,
    guard_bytes: usize,
}
#[derive(Default)]
struct State {
    active: Option<Batch>,
    last: Option<(u64, String)>,
}
thread_local! { static FINANCE:RefCell<State> = RefCell::new(State::default()); }
static NEXT: AtomicU64 = AtomicU64::new(1);

pub(super) fn active() -> bool {
    FINANCE.with(|cell| {
        cell.try_borrow()
            .map_or(true, |state| state.active.is_some())
    })
}
fn read_allowed() -> Result<(), String> {
    tactic_jobs::capture_allowed()?;
    staff_edits::capture_allowed()?;
    if crate::engine_queue::busy()
        || game_edits::active()
        || scalar_edits::active()
        || production::active()
        || tactic_read::active()
        || staff_read::active()
        || STATE.with(|cell| cell.borrow().active.is_some())
    {
        return Err("Another game read or unresolved edit is active".into());
    }
    Ok(())
}
fn positive(value: Value) -> Result<u32, String> {
    value
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0 && *v <= i32::MAX as u32)
        .ok_or_else(|| "An independent current manager/Team/Club UniqueId is unavailable".into())
}
fn raw_string(runtime: &mut MainRuntime, object: P, maximum: usize) -> Result<String, String> {
    if runtime.class_name(runtime.object_class(object)) != "System.String" {
        return Err("A financial text cell is not an actual game String".into());
    }
    let length = unsafe { (runtime.runtime.api.string_length)(object) };
    if length < 0 || length as usize > maximum {
        return Err("A complete financial String exceeds its bounded length".into());
    }
    let chars = unsafe { (runtime.runtime.api.string_chars)(object) };
    if chars.is_null() && length != 0 {
        return Err("A financial String has no actual character storage".into());
    }
    let value = if length == 0 {
        String::new()
    } else {
        String::from_utf16(unsafe { std::slice::from_raw_parts(chars, length as usize) })
            .map_err(|_| "A financial String contains malformed UTF16")?
    };
    if value.len() > maximum * 4 {
        return Err("A complete financial String exceeds its bounded length".into());
    }
    Ok(value)
}
fn validate_text_cell(value: &str, maximum: usize) -> Result<(), String> {
    if value.len() > maximum * 4
        || value
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("A financial String contains unsupported control data".into());
    }
    Ok(())
}
fn validate_node_name(value: &str, maximum: usize) -> Result<(), String> {
    // BindingUtils.BuildRequest formats a fixed 12-char stack span ("OSR-" +
    // GetHashCode()), leaving trailing NUL padding when the hash is shorter
    // than 8 chars. Root m_name is used only for internal ownership equality
    // and never escapes to the wire.
    if value.len() > maximum * 4 || value.chars().any(|ch| ch.is_control() && ch != '\0') {
        return Err("An owned financial root name contains unsupported control data".into());
    }
    Ok(())
}
fn node_name(runtime: &mut MainRuntime, object: P, maximum: usize) -> Result<String, String> {
    let value = raw_string(runtime, object, maximum)?;
    validate_node_name(&value, maximum)?;
    Ok(value)
}
fn text_value(runtime: &mut MainRuntime, object: P, maximum: usize) -> Result<String, String> {
    let value = raw_string(runtime, object, maximum)?;
    validate_text_cell(&value, maximum)?;
    Ok(value)
}
fn list_shape(runtime: &mut MainRuntime, value: P) -> Result<(usize, i32, P), String> {
    if !object_type(
        runtime,
        value,
        "System.Collections.Generic.List<SI.Core.TypedValue>",
    ) {
        return Err("Financial data is not the actual managed List<TypedValue>".into());
    }
    let size = integer(runtime, value, "_size")?;
    if !(0..=LIMIT as i32).contains(&size) {
        return Err("The complete financial table exceeds256 rows".into());
    }
    let version = integer(runtime, value, "_version")?;
    let items = runtime.field(value, "_items")?;
    let class = runtime.object_class(items);
    if runtime.class_name(class) != "SI.Core.TypedValue[]" {
        return Err("Financial List backing array changed type".into());
    }
    let element = unsafe { (runtime.runtime.api.class_element)(class) };
    let length = unsafe { (runtime.runtime.api.array_length)(items) };
    if element.is_null()
        || runtime.class_name(element) != "SI.Core.TypedValue"
        || unsafe { (runtime.runtime.api.class_value)(element) }
        || unsafe { (runtime.runtime.api.array_element_size)(class) } as usize
            != std::mem::size_of::<P>()
        || length < size as usize
        || length > 4096
    {
        return Err(
            "Financial List does not own the bounded actual TypedValue reference array".into(),
        );
    }
    Ok((size as usize, version, items))
}

impl Batch {
    fn begin(kind: Kind) -> Result<Self, String> {
        read_allowed()?;
        let executable = std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
        let path = executable
            .parent()
            .and_then(std::path::Path::parent)
            .ok_or("Invalid game bundle path")?
            .join("Frameworks/GameAssembly.dylib");
        let mut runtime = MainRuntime::borrow(&path)?;
        let methods = Methods::resolve(&mut runtime)?;
        let typed_base = runtime.class("SI.Core.dll", "SI.Core.TypedValue")?;
        let alive =
            runtime.exact_method(typed_base, "get_IsAlive", &[], "System.Boolean", false)?;
        if unsafe { (runtime.runtime.api.method_token)(alive) } != 0x06000677 {
            return Err("The fixed TypedValue lifetime getter changed".into());
        }
        let system = runtime.runtime.binding_system()?;
        let anchor = current_anchor(&mut runtime.runtime, system)?;
        if anchor.manager.0 != "FM.UI.PersonReference"
            || !(0..0x7fffff).contains(&anchor.manager.1)
            || anchor.team.0 != "FM.UI.TeamReference"
            || !(0..0x7fffff).contains(&anchor.team.1)
        {
            return Err("The financial owner is not the actual current manager and Team".into());
        }
        let load_guard = load_guard::pin(&mut runtime, &anchor.load_stamp)?;
        let mut roots = Vec::with_capacity(2);
        for (path, expected, paths) in [
            (
                "game.GameCurrentManagerClubTeam",
                &anchor.team,
                kind.paths(),
            ),
            ("game.GameCurrentManager", &anchor.manager, MANAGER_PATHS),
        ] {
            let node = runtime
                .runtime
                .path_node(runtime.field(system, "m_root")?, path)?;
            let key = node_key(&mut runtime.runtime, node, "m_dataKey")?;
            let entry = runtime.runtime.list_item(
                runtime.field(system, "m_data")?,
                (key & 0xffff_ffff) as usize,
            )?;
            if key == 0 || node_key(&mut runtime.runtime, entry, "key")? != key {
                return Err("The current financial owner's typed source key changed".into());
            }
            let source = runtime.field(entry, "m_value")?;
            let source_handle = runtime.retain_pinned(source)?;
            let payload = runtime.runtime.payload(source)?;
            let payload_handle = runtime.retain_pinned(payload)?;
            let identity = runtime.runtime.identity(payload);
            runtime.release(payload_handle)?;
            if identity.as_ref() != Some(expected) {
                return Err(
                    "The financial owner differs from its actual manager/Team anchor".into(),
                );
            }
            roots.push(Root::new(source_handle, expected.clone(), paths));
        }
        let system = runtime.retain_pinned(system)?;
        let system_object = runtime.object(system)?;
        if current_anchor(&mut runtime.runtime, system_object)? != anchor {
            return Err("The financial source changed before opening interests".into());
        }
        #[allow(deprecated)]
        let id = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                if v >= MAX_SAFE_ID {
                    None
                } else {
                    Some(v + 1)
                }
            })
            .map_err(|_| "Financial read identity limit reached")?;
        Ok(Self {
            id,
            kind,
            runtime,
            methods,
            alive,
            typed_base,
            anchor,
            load_guard,
            system,
            roots,
            list: None,
            leaf: None,
            owners: None,
            rows: Vec::new(),
            stage: Stage::Open,
            cursor: 0,
            round: 0,
            deadline: Instant::now() + READ_LIMIT,
            result: None,
            cleanup_attempts: 0,
            guard_bytes: 0,
        })
    }
    fn fail(&mut self, reason: String) {
        self.result = Some(Err(reason));
        self.stage = Stage::Cleanup;
        self.cursor = 0;
    }
    fn guard(&mut self) -> Result<(), String> {
        self.runtime.require_main()?;
        read_allowed()?;
        self.load_guard
            .check(&mut self.runtime, &self.anchor.load_stamp)?;
        let system = self.runtime.object(self.system)?;
        if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
            return Err("The loaded game, date or current financial owner changed".into());
        }
        Ok(())
    }
    fn live(&mut self, value: P) -> Result<(), String> {
        if value.is_null() || !self.runtime.derives_from(value, self.typed_base)? {
            return Err("A financial value is not an actual retained TypedValue".into());
        }
        let result = self.runtime.invoke(self.alive, value, &mut [])?;
        if self.runtime.value(result) != json!(true) {
            return Err("A borrowed financial TypedValue was disposed or reset".into());
        }
        Ok(())
    }
    fn reference(&mut self, value: P) -> Result<Option<P>, String> {
        if value.is_null() {
            return Ok(None);
        }
        let pin = self.runtime.retain_pinned(value)?;
        let copied = (|| {
            let value = self.runtime.object(pin)?;
            self.live(value)?;
            let name = self.runtime.class_name(self.runtime.object_class(value));
            if name != "SI.Core.ReferenceTypedValue" && name != "SI.Core.TypedValue`1" {
                return Err("The financial source has an unsupported TypedValue carrier".into());
            }
            let payload = self.runtime.runtime.payload(value)?;
            Ok((!payload.is_null()).then_some(payload))
        })();
        self.runtime.release(pin)?;
        copied
    }
    fn checked_root(&mut self, owner: usize) -> Result<Option<P>, String> {
        let root = &self.roots[owner];
        if root.key == 0 {
            return Ok(None);
        }
        let system = self.runtime.object(self.system)?;
        let Some(current) = root_child(&mut self.runtime.runtime, system, root.key)? else {
            return Ok(None);
        };
        let node = self
            .runtime
            .object(root.node.ok_or("Financial root ownership is incomplete")?)?;
        let name = self.runtime.field(node, "m_name")?;
        let name = node_name(&mut self.runtime, name, 256)?;
        let data_key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        if current != node
            || self.runtime.field(node, "m_parent")? != self.runtime.field(system, "m_root")?
            || node_key(&mut self.runtime.runtime, node, "m_key")? != root.key
            || root.name.as_ref().is_some_and(|old| old != &name)
            || root.data_key.is_some_and(|old| old != data_key)
            || data_key == 0
        {
            return Err(
                "Owned financial root was replaced; unrelated interests are never removed".into(),
            );
        }
        let source = self.runtime.object(root.source)?;
        let expected_identity = root.identity.clone();
        let payload = self
            .reference(source)?
            .ok_or("Retained financial source expired")?;
        let payload_pin = self.runtime.retain_pinned(payload)?;
        let checked: Result<(), String> = (|| {
            let payload = self.runtime.object(payload_pin)?;
            if self.runtime.runtime.identity(payload).as_ref() != Some(&expected_identity)
                || self.runtime.runtime.data_payload(system, data_key)? != payload
            {
                return Err("Owned financial source changed".into());
            }
            Ok(())
        })();
        self.runtime.release(payload_pin)?;
        checked?;
        Ok(Some(node))
    }
    fn open_root(&mut self, owner: usize) -> Result<(), String> {
        let system = self.runtime.object(self.system)?;
        let source = self.runtime.object(self.roots[owner].source)?;
        self.live(source)?;
        self.roots[owner].opening = true;
        let builder =
            self.runtime
                .invoke(self.methods.build, ptr::null_mut(), &mut [system, source])?;
        self.roots[owner].builder = Some(self.runtime.retain_pinned(builder)?);
        self.roots[owner].key =
            node_key(&mut self.runtime.runtime, builder, "<Root>k__BackingField")?;
        let key = self.roots[owner].key;
        if key == 0 {
            return Err("The game did not create the owned financial request".into());
        }
        let node = root_child(&mut self.runtime.runtime, system, key)?
            .ok_or("Owned financial root is unavailable")?;
        self.roots[owner].node = Some(self.runtime.retain_pinned(node)?);
        self.roots[owner].opening = false;
        let name = self.runtime.field(node, "m_name")?;
        self.roots[owner].name = Some(node_name(&mut self.runtime, name, 256)?);
        let data_key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        if data_key == 0 {
            return Err("Owned financial root has no data identity".into());
        }
        self.roots[owner].data_key = Some(data_key);
        for path in self.roots[owner].paths {
            let utf16: Vec<u16> = path.encode_utf16().collect();
            let mut span = CharSpan {
                pointer: utf16.as_ptr(),
                length: utf16.len() as i32,
                padding: 0,
            };
            let mut root = key;
            let mut flags = 0u8;
            let leaf = self.runtime.invoke(
                self.methods.create,
                system,
                &mut [
                    (&mut root as *mut u64).cast(),
                    (&mut span as *mut CharSpan).cast(),
                    (&mut flags as *mut u8).cast(),
                ],
            )?;
            let leaf = self.runtime.field(leaf, "m_key")?;
            let leaf = self.runtime.runtime.number(leaf)?;
            if leaf == 0 || leaf == key {
                return Err("Invalid owned financial property leaf".into());
            }
            let actual = self.runtime.runtime.path_node(node, path)?;
            if node_key(&mut self.runtime.runtime, actual, "m_key")? != leaf {
                return Err("Fixed financial leaf belongs to another request".into());
            }
            self.roots[owner].leaves.insert(path, leaf);
        }
        Ok(())
    }
    fn get(&mut self, owner: usize, path: &str) -> Result<P, String> {
        let node = self
            .checked_root(owner)?
            .ok_or("Owned financial interest no longer exists")?;
        let mut key = *self.roots[owner]
            .leaves
            .get(path)
            .ok_or("Fixed financial leaf is unavailable")?;
        let leaf = self.runtime.runtime.path_node(node, path)?;
        if node_key(&mut self.runtime.runtime, leaf, "m_key")? != key {
            return Err("The fixed financial property path/key changed".into());
        }
        let system = self.runtime.object(self.system)?;
        self.runtime.invoke(
            self.methods.get,
            system,
            &mut [(&mut key as *mut u64).cast()],
        )
    }
    fn numeric(&mut self, value: P, allow_unsigned: bool) -> Result<Value, String> {
        super::typed_record::numeric(&mut self.runtime, value, allow_unsigned)
    }
    fn number(&mut self, owner: usize, path: &str) -> Result<Option<u32>, String> {
        let value = self.get(owner, path)?;
        if value.is_null() {
            return Ok(None);
        }
        let pin = self.runtime.retain_pinned(value)?;
        let copied = (|| {
            let value = self.runtime.object(pin)?;
            self.live(value)?;
            let value = if self.runtime.class_name(self.runtime.object_class(value))
                == "SI.Core.NumericTypedValue"
            {
                self.numeric(value, true)?
            } else {
                let Some(payload) = self.reference(value)? else {
                    return Ok(None);
                };
                if ![
                    "System.Int32",
                    "System.UInt32",
                    "System.Int64",
                    "System.UInt64",
                ]
                .contains(
                    &self
                        .runtime
                        .class_name(self.runtime.object_class(payload))
                        .as_str(),
                ) {
                    return Err("The current owner's UID has an unsupported integer type".into());
                }
                self.runtime.value(payload)
            };
            positive(value).map(Some)
        })();
        self.runtime.release(pin)?;
        copied
    }
    fn owners(&mut self) -> Result<Option<Owners>, String> {
        let Some(team_uid) = self.number(0, "UniqueId")? else {
            return Ok(None);
        };
        let Some(manager_uid) = self.number(1, "UniqueId")? else {
            return Ok(None);
        };
        let Some(club_uid) = self.number(0, "Club.UniqueId")? else {
            return Ok(None);
        };
        if self.number(1, "Club.UniqueId")? != Some(club_uid) {
            return Ok(None);
        }
        let mut club_identity = None;
        for owner in 0..2 {
            let value = self.get(owner, "Club")?;
            let Some(payload) = self.reference(value)? else {
                return Ok(None);
            };
            let payload_pin = self.runtime.retain_pinned(payload)?;
            let identity = self.runtime.runtime.identity(payload);
            self.runtime.release(payload_pin)?;
            let identity = identity.ok_or("Current owner Club reference is unavailable")?;
            if identity.0 != "FM.UI.ClubReference"
                || !(0..0x7fffff).contains(&identity.1)
                || club_identity.as_ref().is_some_and(|old| old != &identity)
            {
                return Err("The current manager and Team do not share the same Club".into());
            }
            club_identity = Some(identity);
        }
        let value = self.get(0, "Club.LongName")?;
        let Some(payload) = self.reference(value)? else {
            return Ok(None);
        };
        // Club.LongName can carry FM27's SOH+metadata+STX+visible+SOH link markup;
        // extract the exact visible club name using the established display_text decoder.
        let raw_club_name = raw_string(&mut self.runtime, payload, 512)?;
        let club_name = super::super::capture::display_text(&raw_club_name)?;
        if club_name.trim().is_empty()
            || club_name.len() > 512
            || club_name.chars().any(char::is_control)
        {
            return Err("The current Club's actual name is unavailable".into());
        }
        let visible = self.get(0, self.kind.visibility())?;
        if visible.is_null() {
            return Ok(None);
        }
        let pin = self.runtime.retain_pinned(visible)?;
        let copied: Result<Option<Value>, String> = (|| {
            let visible = self.runtime.object(pin)?;
            let Some(payload) = self.reference(visible)? else {
                return Ok(None);
            };
            if self.runtime.class_name(self.runtime.object_class(payload)) != "System.Boolean" {
                return Err("The financial visibility field changed exact type".into());
            }
            Ok(Some(self.runtime.value(payload)))
        })();
        self.runtime.release(pin)?;
        let Some(visible) = copied? else {
            return Ok(None);
        };
        if visible != json!(true) {
            return Err(
                "The current game does not permit this financial table to be viewed".into(),
            );
        }
        Ok(Some(Owners {
            manager_uid,
            team_uid,
            club_uid,
            club_identity: club_identity.ok_or("Missing current Club")?,
            club_name,
        }))
    }
}

impl Batch {
    fn flags(&mut self, value: P) -> Result<u64, String> {
        self.live(value)?;
        let flags = self.runtime.field(value, "m_flags")?;
        let value = primitive_enum(
            &mut self.runtime,
            flags,
            "SI.Core.TypedValue.ValueFlags",
            "System.Byte",
        )?;
        if value > u8::MAX as u64 {
            return Err("TypedValue lifetime flags changed storage".into());
        }
        Ok(value)
    }
    fn sample(&mut self, value: P, key: u32) -> Result<(u64, CellValue, Option<P>), String> {
        let flags = self.flags(value)?;
        if self
            .kind
            .text()
            .iter()
            .any(|(_, expected)| *expected == key)
        {
            let payload = self
                .reference(value)?
                .ok_or("A financial String is missing, not empty")?;
            let text = text_value(&mut self.runtime, payload, CELL_UTF16)?;
            return Ok((flags, CellValue::Text(text), Some(payload)));
        }
        if matches!(key, 0x50636564 | 0x50635364) {
            let payload = self
                .reference(value)?
                .ok_or("An opaque financial date is missing")?;
            if self.runtime.class_name(self.runtime.object_class(payload))
                != "FM.GamePlugin.GameDate"
                || self
                    .runtime
                    .value_size(self.runtime.object_class(payload))?
                    != 4
            {
                return Err(
                    "Financial date guard is not the exact four-byte GameDate value".into(),
                );
            }
            // Metadata proves one readonly UInt32 value. Copy opaque bytes;
            // never infer an epoch, stringify it, or expose it to the wire.
            let pin = self.runtime.retain_pinned(payload)?;
            let copied = (|| {
                let owner = self.runtime.object(pin)?;
                let source = self.runtime.value_argument(owner)?;
                Ok::<_, String>(unsafe { std::ptr::read_unaligned(source.cast::<[u8; 4]>()) })
            })();
            self.runtime.release(pin)?;
            let bytes = copied?;
            return Ok((flags, CellValue::PackedDate(bytes), None));
        }
        if matches!(key, 0x324e7350 | 0x59704477) {
            let payload = self
                .reference(value)?
                .ok_or("A financial date-presence flag is missing")?;
            if self.runtime.class_name(self.runtime.object_class(payload)) != "System.Boolean" {
                return Err("Financial date presence changed actual type".into());
            }
            let boolean = self
                .runtime
                .value(payload)
                .as_bool()
                .ok_or("Invalid financial Boolean")?;
            return Ok((flags, CellValue::Boolean(boolean), None));
        }
        if matches!(key, 0x7074766c | 0x69642020) {
            let number = if self.runtime.class_name(self.runtime.object_class(value))
                == "SI.Core.NumericTypedValue"
            {
                self.numeric(value, false)?
            } else {
                let payload = self
                    .reference(value)?
                    .ok_or("Financial integer guard is missing")?;
                if self.runtime.class_name(self.runtime.object_class(payload)) != "System.Int32" {
                    return Err("Financial integer guard changed actual type".into());
                }
                self.runtime.value(payload)
            };
            let number = number
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .ok_or("Financial integer guard exceeds its proven Int32 storage")?;
            return Ok((flags, CellValue::Integer(number), None));
        }
        Err("An unregistered financial record key was requested".into())
    }
    fn dictionary(&mut self, record: P) -> Result<DictionaryShape, String> {
        super::typed_record::dictionary(
            &mut self.runtime,
            self.typed_base,
            record,
            Some(self.kind.keys()),
        )
    }
    fn item(&mut self, method: P, record: P, key: u32) -> Result<P, String> {
        let mut key = key;
        self.runtime
            .invoke(method, record, &mut [(&mut key as *mut u32).cast()])
    }
    fn observe_list(&mut self) -> Result<bool, String> {
        let Some(owners) = self.owners()? else {
            return Ok(false);
        };
        let wrapper = self.get(0, self.kind.leaf())?;
        if wrapper.is_null() {
            return Ok(false);
        }
        let wrapper_handle = self.runtime.retain_pinned(wrapper)?;
        let Some(value) = self.reference(wrapper)? else {
            self.runtime.release(wrapper_handle)?;
            return Ok(false);
        };
        let value_handle = self.runtime.retain_pinned(value)?;
        let (size, version, items) = list_shape(&mut self.runtime, value)?;
        let items_handle = self.runtime.retain_pinned(items)?;
        self.list = Some(List {
            wrapper: wrapper_handle,
            value: value_handle,
            items: items_handle,
            size,
            version,
            members: Vec::with_capacity(size),
        });
        self.owners = Some(owners);
        self.capture_leaf()?;
        self.list_guard()?;
        Ok(true)
    }
    fn capture_leaf(&mut self) -> Result<(), String> {
        let root = self
            .checked_root(0)?
            .ok_or("The financial root is unavailable")?;
        let node = self.runtime.runtime.path_node(root, self.kind.leaf())?;
        let node_handle = self.runtime.retain_pinned(node)?;
        let key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        if key == 0 {
            return Err("The financial leaf has no actual source DataKey".into());
        }
        let system = self.runtime.object(self.system)?;
        let data = self.runtime.field(system, "m_data")?;
        let data = self
            .runtime
            .runtime
            .list_item(data, (key & 0xffff_ffff) as usize)?;
        let data_handle = self.runtime.retain_pinned(data)?;
        let wrapper = self
            .list
            .as_ref()
            .ok_or("Financial list is unavailable")?
            .wrapper;
        let expected = self.runtime.object(wrapper)?;
        if node_key(&mut self.runtime.runtime, data, "key")? != key
            || self.runtime.field(data, "m_value")? != expected
        {
            return Err("The financial leaf source differs from its admitted wrapper".into());
        }
        let version = self.runtime.field(data, "m_version")?;
        let version = u8::try_from(unsigned(&mut self.runtime, version, "System.Byte")?)
            .map_err(|_| "Invalid financial data version")?;
        let flags = self.flags(expected)?;
        self.leaf = Some(LeafStamp {
            node: node_handle,
            data: data_handle,
            data_key: key,
            version,
            wrapper,
            flags,
        });
        self.leaf_guard()
    }
    fn leaf_guard(&mut self) -> Result<(), String> {
        let stamp = self
            .leaf
            .as_ref()
            .ok_or("The financial leaf source has not been admitted")?;
        let (node_handle, data_handle, data_key, version, wrapper_handle, flags) = (
            stamp.node,
            stamp.data,
            stamp.data_key,
            stamp.version,
            stamp.wrapper,
            stamp.flags,
        );
        let root = self
            .checked_root(0)?
            .ok_or("The financial root is unavailable")?;
        let node = self.runtime.runtime.path_node(root, self.kind.leaf())?;
        if node != self.runtime.object(node_handle)?
            || node_key(&mut self.runtime.runtime, node, "m_key")?
                != *self.roots[0]
                    .leaves
                    .get(self.kind.leaf())
                    .ok_or("Missing fixed leaf")?
            || node_key(&mut self.runtime.runtime, node, "m_dataKey")? != data_key
        {
            return Err("The actual financial leaf identity or DataKey was replaced".into());
        }
        let system = self.runtime.object(self.system)?;
        let data = self.runtime.field(system, "m_data")?;
        let data = self
            .runtime
            .runtime
            .list_item(data, (data_key & 0xffff_ffff) as usize)?;
        if data != self.runtime.object(data_handle)?
            || node_key(&mut self.runtime.runtime, data, "key")? != data_key
        {
            return Err("The actual financial Data entry was recycled".into());
        }
        let current = self.runtime.field(data, "m_version")?;
        let current = unsigned(&mut self.runtime, current, "System.Byte")?;
        let wrapper = self.runtime.object(wrapper_handle)?;
        if current != u64::from(version)
            || self.runtime.field(data, "m_value")? != wrapper
            || self.flags(wrapper)? != flags
        {
            return Err(
                "The financial leaf value, version or complete lifetime flags changed".into(),
            );
        }
        Ok(())
    }
    fn list_guard(&mut self) -> Result<(), String> {
        let (wrapper, value, items, size, version) = self
            .list
            .as_ref()
            .map(|list| {
                (
                    list.wrapper,
                    list.value,
                    list.items,
                    list.size,
                    list.version,
                )
            })
            .ok_or("Financial table has not been observed")?;
        let wrapper = self.runtime.object(wrapper)?;
        if self.get(0, self.kind.leaf())? != wrapper {
            return Err("The current financial table wrapper was replaced".into());
        }
        let value = self.runtime.object(value)?;
        if self.reference(wrapper)? != Some(value) {
            return Err("The actual financial List payload was replaced or reset".into());
        }
        let actual = list_shape(&mut self.runtime, value)?;
        if actual != (size, version, self.runtime.object(items)?) {
            return Err("Financial List size, generation or storage changed".into());
        }
        self.leaf_guard()?;
        let observed: Vec<_> = self
            .list
            .as_ref()
            .ok_or("Financial list disappeared")?
            .members
            .iter()
            .map(|member| (member.wrapper, member.record))
            .collect();
        for (index, (wrapper, record)) in observed.into_iter().enumerate() {
            let item = self.runtime.runtime.array_item(actual.2, index)?;
            if item != self.runtime.object(wrapper)?
                || self.reference(item)? != Some(self.runtime.object(record)?)
            {
                return Err("Financial row order, wrapper or payload identity changed".into());
            }
            self.checked_fields(index, false)?;
        }
        self.leaf_guard()?;
        Ok(())
    }
    fn dictionary_guard(&mut self, index: usize) -> Result<(), String> {
        let member = self
            .list
            .as_ref()
            .and_then(|list| list.members.get(index))
            .ok_or("Missing admitted financial row")?;
        let (record, version, entries, buckets, capacity, structure) = (
            member.record,
            member.version,
            member.entries,
            member.buckets,
            member.capacity,
            member.structure.clone(),
        );
        let record = self.runtime.object(record)?;
        let now = self.dictionary(record)?;
        if now.version != version
            || now.entries != self.runtime.object(entries)?
            || now.buckets != self.runtime.object(buckets)?
            || now.capacity != capacity
            || now.structure != structure
        {
            return Err("The complete financial dictionary structure changed".into());
        }
        Ok(())
    }
    fn observe_member(&mut self, index: usize) -> Result<(), String> {
        let list = self.list.as_ref().ok_or("Missing financial list")?;
        let items = self.runtime.object(list.items)?;
        let wrapper = self.runtime.runtime.array_item(items, index)?;
        let wrapper_handle = self.runtime.retain_pinned(wrapper)?;
        let record = self.reference(wrapper)?.ok_or("Financial row is missing")?;
        let record_handle = self.runtime.retain_pinned(record)?;
        let shape = self.dictionary(record)?;
        let entries = self.runtime.retain_pinned(shape.entries)?;
        let buckets = self.runtime.retain_pinned(shape.buckets)?;
        let item = self.runtime.exact_method(
            shape.dictionary,
            "get_Item",
            &["System.UInt32"],
            "SI.Core.TypedValue",
            false,
        )?;
        self.guard_bytes = self
            .guard_bytes
            .checked_add(shape.structure.len() * 12)
            .filter(|bytes| *bytes <= BYTES)
            .ok_or("Financial record structures exceed the complete guard budget")?;
        let mut fields = Vec::with_capacity(self.kind.keys().len());
        for key in self.kind.keys() {
            let field = self.item(item, record, *key)?;
            let handle = self.runtime.retain_pinned(field)?;
            let (flags, value, string) = self.sample(field, *key)?;
            let string = string
                .map(|object| self.runtime.retain_pinned(object))
                .transpose()?;
            let cost = match &value {
                CellValue::Text(value) => value.len(),
                _ => 8,
            };
            self.guard_bytes = self
                .guard_bytes
                .checked_add(cost)
                .filter(|bytes| *bytes <= BYTES)
                .ok_or("The complete financial table exceeds its text/guard budget")?;
            // The native id is retained only as an opaque Int32 guard. The
            // public ordinal follows this actual List's order, not that id.
            fields.push(Field {
                key: *key,
                wrapper: handle,
                flags,
                value,
                string,
            });
        }
        let member = Member {
            wrapper: wrapper_handle,
            record: record_handle,
            version: shape.version,
            entries,
            buckets,
            capacity: shape.capacity,
            structure: shape.structure,
            item,
            fields,
        };
        let list = self.list.as_mut().ok_or("Financial list disappeared")?;
        if list.members.len() != index {
            return Err("Financial admission order changed".into());
        }
        list.members.push(member);
        self.checked_fields(index, false)?;
        Ok(())
    }
    fn checked_fields(
        &mut self,
        index: usize,
        project: bool,
    ) -> Result<Map<String, Value>, String> {
        self.dictionary_guard(index)?;
        let member = self
            .list
            .as_ref()
            .and_then(|list| list.members.get(index))
            .ok_or("Financial member has not been admitted")?;
        let record = self.runtime.object(member.record)?;
        let item = member.item;
        let expected: Vec<_> = member
            .fields
            .iter()
            .map(|field| {
                (
                    field.key,
                    field.wrapper,
                    field.flags,
                    field.value.clone(),
                    field.string,
                )
            })
            .collect();
        let mut text = Map::new();
        for (key, wrapper, flags, value, string) in expected {
            let actual = self.item(item, record, key)?;
            if actual != self.runtime.object(wrapper)? {
                return Err("Financial record key or actual field wrapper changed".into());
            }
            let (current, current_value, current_string) = self.sample(actual, key)?;
            if current != flags
                || current_value != value
                || match (current_string, string) {
                    (Some(actual), Some(expected)) => actual != self.runtime.object(expected)?,
                    (None, None) => false,
                    _ => true,
                }
            {
                return Err(
                    "Financial field lifetime, payload type or observed value changed".into(),
                );
            }
            if let (true, CellValue::Text(value)) = (project, current_value) {
                let name = self
                    .kind
                    .text()
                    .iter()
                    .find(|(_, expected)| *expected == key)
                    .map(|(name, _)| *name)
                    .ok_or("Unregistered financial text projection")?;
                text.insert(name.into(), json!(value));
            }
        }
        self.dictionary_guard(index)?;
        if project && text.len() != self.kind.text().len() {
            return Err("Financial text projection is incomplete".into());
        }
        Ok(text)
    }
    fn row(&mut self, index: usize) -> Result<Value, String> {
        let text = self.checked_fields(index, true)?;
        Ok(json!({"ordinal":index,"value":{"kind":self.kind.key(),"text":text}}))
    }
    fn cleanup_one(&mut self, owner: usize) -> Result<(), String> {
        let root = &self.roots[owner];
        if root.removed {
            return Ok(());
        }
        if root.opening && root.builder.is_none() {
            return Err("Financial request creation returned no retained ownership; cleanup remains quarantined".into());
        }
        if root.key == 0 {
            if let Some(builder) = root.builder {
                let builder = self.runtime.object(builder)?;
                self.roots[owner].key =
                    node_key(&mut self.runtime.runtime, builder, "<Root>k__BackingField")?;
            }
        }
        let key = self.roots[owner].key;
        if key == 0 {
            self.roots[owner].removed = true;
            return Ok(());
        }
        let system = self.runtime.object(self.system)?;
        if let Some(actual) = root_child(&mut self.runtime.runtime, system, key)? {
            // Cleanup authenticates only the exact owned node metadata. Its
            // borrowed source may already have expired; never dereference an
            // expired value merely to release our interest, nor adopt a node
            // by its potentially recycled numeric key alone.
            let root = &self.roots[owner];
            let node = self
                .runtime
                .object(root.node.ok_or("Financial cleanup has no retained node")?)?;
            let name = self.runtime.field(node, "m_name")?;
            let name = node_name(&mut self.runtime, name, 256)?;
            if actual != node
                || node_key(&mut self.runtime.runtime, node, "m_key")? != key
                || self.runtime.field(node, "m_parent")? != self.runtime.field(system, "m_root")?
                || root.name.as_ref() != Some(&name)
                || root.data_key != Some(node_key(&mut self.runtime.runtime, node, "m_dataKey")?)
            {
                return Err(
                    "Financial cleanup ownership changed; unrelated roots remain untouched".into(),
                );
            }
            let mut key = key;
            self.runtime.invoke(
                self.methods.remove,
                system,
                &mut [(&mut key as *mut u64).cast()],
            )?;
            if root_child(&mut self.runtime.runtime, system, key)?.is_some() {
                return Err("An owned financial interest root was not removed".into());
            }
        }
        self.roots[owner].key = 0;
        self.roots[owner].removed = true;
        Ok(())
    }
    fn compose(&mut self) -> Result<(), String> {
        self.guard()?;
        self.list_guard()?;
        if self.owners()? != self.owners {
            return Err("Independent current financial owner facts changed".into());
        }
        if Instant::now() >= self.deadline {
            return Err("The complete financial read reached its fixed deadline".into());
        }
        let owners = self
            .owners
            .as_ref()
            .ok_or("Missing current financial owners")?;
        let size = self
            .list
            .as_ref()
            .ok_or("Missing complete financial list")?
            .size;
        if self.rows.len() != size {
            return Err("Financial table is incomplete; no partial rows are returned".into());
        }
        let value = json!({"kind":self.kind.key(),"contextFingerprint":self.anchor.fingerprint()?,
            "managerUid":owners.manager_uid,"teamUid":owners.team_uid,"clubUid":owners.club_uid,
            "clubName":owners.club_name,"rows":self.rows,"rootRemoved":false});
        if serde_json::to_vec(&value)
            .map_err(|_| "Financial table encoding failed")?
            .len()
            > BYTES
        {
            return Err("The complete financial table exceeds128KiB".into());
        }
        self.result = Some(Ok(value));
        self.stage = Stage::Cleanup;
        self.cursor = 0;
        Ok(())
    }
    fn advance(&mut self) -> Result<bool, String> {
        self.runtime.require_main()?;
        if !matches!(self.stage, Stage::Cleanup) {
            self.guard()?;
            if Instant::now() >= self.deadline {
                return Err("The complete financial read reached its fixed deadline".into());
            }
            if self.list.is_some() {
                self.list_guard()?;
            }
            if self.owners.is_some() && self.owners()? != self.owners {
                return Err("Current financial visibility or owner facts changed".into());
            }
        }
        let started = Instant::now();
        for _ in 0..STEPS {
            if started.elapsed() >= FRAME {
                break;
            }
            match self.stage {
                Stage::Open => {
                    if self.cursor < 2 {
                        self.open_root(self.cursor)?;
                        self.cursor += 1;
                    } else {
                        self.stage = Stage::List;
                        self.cursor = 0;
                    }
                }
                Stage::List => {
                    if self.observe_list()? {
                        self.stage = Stage::Members;
                        self.cursor = 0;
                    } else {
                        break;
                    }
                }
                Stage::Members => {
                    let size = self.list.as_ref().ok_or("Missing financial list")?.size;
                    if self.cursor < size {
                        self.observe_member(self.cursor)?;
                        self.cursor += 1;
                    } else {
                        self.stage = Stage::Read;
                        self.cursor = 0;
                        break;
                    }
                }
                Stage::Read => {
                    let size = self.list.as_ref().ok_or("Missing financial list")?.size;
                    if self.cursor < size {
                        let row = self.row(self.cursor)?;
                        if self.round == 0 {
                            self.rows.push(row);
                        } else if self.rows.get(self.cursor) != Some(&row) {
                            return Err(
                                "Financial text changed between independent complete rounds".into(),
                            );
                        }
                        self.cursor += 1;
                    } else if self.round == 0 {
                        self.round = 1;
                        self.cursor = 0;
                        break;
                    } else {
                        self.compose()?;
                        break;
                    }
                }
                Stage::Cleanup => {
                    if self.result.as_ref().is_some_and(Result::is_ok) {
                        self.guard()?;
                        self.list_guard()?;
                        if self.owners()? != self.owners {
                            return Err("Financial source changed before cleanup".into());
                        }
                    }
                    self.cleanup_one(0)?;
                    self.cleanup_one(1)?;
                    // Last source interest removal may legitimately dispose
                    // pooled wrappers. Their primitive copies are already
                    // owned Rust data: only check world/load after release.
                    if self.result.as_ref().is_some_and(Result::is_ok) {
                        self.guard()?;
                        self.result
                            .as_mut()
                            .and_then(|value| value.as_mut().ok())
                            .ok_or("Financial result disappeared")?["rootRemoved"] = json!(true);
                    }
                    return Ok(true);
                }
            }
        }
        if self.list.is_some() && !matches!(self.stage, Stage::Cleanup) {
            self.list_guard()?;
        }
        Ok(false)
    }
}

fn step(state: &mut State, id: u64) -> Result<Value, String> {
    if let Some((previous, reason)) = &state.last {
        if *previous == id {
            return Err(reason.clone());
        }
    }
    let batch = state
        .active
        .as_mut()
        .filter(|batch| batch.id == id)
        .ok_or("Unknown or replaced financial read")?;
    match batch.advance() {
        Ok(true) => {
            let batch = state
                .active
                .take()
                .ok_or("Financial owner disappeared before cleanup")?;
            let result = batch
                .result
                .ok_or("Financial read completed without a result")?;
            let terminal = result.as_ref().err().cloned().unwrap_or_else(|| {
                "The financial snapshot was already delivered; do not replay it".into()
            });
            state.last = Some((id, terminal));
            result.map(|snapshot| json!({"complete":true,"snapshot":snapshot}))
        }
        Ok(false) => {
            if matches!(batch.stage, Stage::Cleanup)
                && batch.result.as_ref().is_some_and(Result::is_err)
            {
                queue::post(super::Command::Finance(Command::Cleanup(id)), GAP);
            }
            Ok(json!({"complete":false,"financeReadId":id}))
        }
        Err(error) => {
            let cleaning = matches!(batch.stage, Stage::Cleanup);
            batch.fail(error.clone());
            if cleaning {
                batch.cleanup_attempts = batch.cleanup_attempts.saturating_add(1);
            }
            if batch.cleanup_attempts <= 3 {
                queue::post(
                    super::Command::Finance(Command::Cleanup(id)),
                    if cleaning {
                        Duration::from_secs(1)
                    } else {
                        Duration::ZERO
                    },
                );
            }
            Err(error)
        }
    }
}
pub(super) fn execute(command: Command) -> Result<Value, String> {
    FINANCE.with(|cell| {
        let mut state = cell
            .try_borrow_mut()
            .map_err(|_| "A financial step is already executing")?;
        if let Command::Begin(kind) = command {
            if state.active.is_some() {
                return Err("A financial read or its owned cleanup is already active".into());
            }
            let batch = Batch::begin(kind)?;
            let id = batch.id;
            state.last = None;
            state.active = Some(batch);
            queue::post(super::Command::Finance(Command::Expire(id)), READ_LIMIT);
            return Ok(json!({"financeReadId":id}));
        }
        let id = match command {
            Command::Poll(id)
            | Command::Cancel(id)
            | Command::Expire(id)
            | Command::Cleanup(id) => id,
            Command::Begin(_) => unreachable!(),
        };
        if matches!(command, Command::Cancel(_) | Command::Expire(_)) {
            let reason = if matches!(command, Command::Expire(_)) {
                "Financial read expired before delivery"
            } else {
                "Financial read was cancelled before delivery"
            };
            if let Some(batch) = state.active.as_mut().filter(|batch| batch.id == id) {
                batch.fail(reason.into());
            }
            if let Some((_, last)) = state.last.as_mut().filter(|(previous, _)| *previous == id) {
                *last = reason.into();
            }
        }
        if is_cleanup(&command) && !state.active.as_ref().is_some_and(|batch| batch.id == id) {
            return Ok(json!({"financeReadId":id,"rootRemoved":true,"stale":true}));
        }
        step(&mut state, id)
    })
}
pub(super) fn cancel() -> Result<(), String> {
    FINANCE.with(|cell| {
        let mut state = cell
            .try_borrow_mut()
            .map_err(|_| "A financial read step is already executing")?;
        if let Some(batch) = state.active.as_mut() {
            let id = batch.id;
            batch.fail("The native session was released during the financial read".into());
            queue::post(
                super::Command::Finance(Command::Cleanup(id)),
                Duration::ZERO,
            );
        }
        state.last = None;
        Ok(())
    })
}
pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    if request["method"] != "financeSnapshot"
        || request.as_object().is_none_or(|object| {
            object
                .keys()
                .any(|key| !["method", "kind", "id", "token"].contains(&key.as_str()))
        })
    {
        return Err("Financial reads accept only two fixed current-Club table kinds".into());
    }
    let kind = Kind::parse(&request["kind"])?;
    if queue::on_main() {
        return Err("The financial coordinator must run outside Unity Main".into());
    }
    let begin = queue::call(super::Command::Finance(Command::Begin(kind)))?;
    let id = begin["financeReadId"]
        .as_u64()
        .filter(|id| *id > 0 && *id <= MAX_SAFE_ID)
        .ok_or("Financial read returned no immutable identity")?;
    let started = Instant::now();
    loop {
        if started.elapsed() >= READ_LIMIT + Duration::from_secs(8) {
            queue::post(super::Command::Finance(Command::Cancel(id)), Duration::ZERO);
            return Err("Financial read timed out; exact owned cleanup remains scheduled".into());
        }
        match queue::call(super::Command::Finance(Command::Poll(id))) {
            Ok(value) if value["complete"] == true => {
                return value
                    .get("snapshot")
                    .cloned()
                    .ok_or("Complete financial read returned no snapshot".into())
            }
            Ok(_) => std::thread::sleep(GAP),
            Err(error) => {
                queue::post(super::Command::Finance(Command::Cancel(id)), Duration::ZERO);
                return Err(error);
            }
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn shifted_or_differently_closed_entry_is_rejected_before_array_lookup() {
        // Fictional runtime metadata fixture with the layout independently
        // recovered from this build's actual closed Dictionary setter. This
        // exercises the validator used before any Entry boxing or get_Item.
        let source = [
            ("hashCode", "System.Int32", 16),
            ("next", "System.Int32", 20),
            ("key", "System.UInt32", 24),
            ("value", "SI.Core.TypedValue", 32),
        ];
        assert!(validate_entry_layout(24, 24, &source).is_ok());
        for index in 0..source.len() {
            let mut shifted = source;
            shifted[index].2 += 4;
            assert!(validate_entry_layout(24, 24, &shifted).is_err());
        }
        let mut wrong_key = source;
        wrong_key[2].1 = "System.UInt64";
        assert!(validate_entry_layout(24, 24, &wrong_key).is_err());
        assert!(validate_entry_layout(32, 32, &source).is_err());
        assert!(validate_entry_layout(24, 32, &source).is_err());
        assert!(validate_entry_layout(24, 24, &source[..3]).is_err());
    }

    #[test]
    fn build_request_nul_padded_root_name_is_admitted_while_cells_stay_strict() {
        assert!(validate_node_name("OSR-1234\0\0\0\0", 256).is_ok());
        assert!(validate_node_name("OSR-1234\x07", 256).is_err());
        assert!(validate_text_cell("OSR-1234\0\0\0\0", 512).is_err());
        assert!(validate_text_cell("4,95MR\u{00a0}₺\t(3 sezon)", 512).is_ok());
        assert!(validate_text_cell("bad\x1bcell", 512).is_err());
        assert_eq!(
            crate::runtime::capture::display_text("\x01metadata\x02Galatasaray A.Ş.\x01").unwrap(),
            "Galatasaray A.Ş."
        );
    }
}
