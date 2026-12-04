//! Fixed ordinary current-Team StaffAllList reader. Every managed operation
//! stays on main; no native list/vector, Person index or subtype is inferred.
//! Membership is the ordinary returned Club aggregate, never an employment or
//! staff-editing certificate. Results leave this owner only after root cleanup.
use super::*;

const LIMIT: usize = 256;
const READ_LIMIT: Duration = Duration::from_secs(25);
const GAP: Duration = Duration::from_millis(25);
const FRAME: Duration = Duration::from_millis(8);
const CALLS: usize = 8;
const TEAM_PATHS: &[&str] = &["Name", "UniqueId", "Club", "Club.UniqueId", "StaffAllList"];
const MANAGER_PATHS: &[&str] = &["Name", "UniqueId", "Club"];
const PERSON_PATHS: &[&str] = &["Name", "UniqueId"];

#[derive(Clone, Debug)]
pub(super) enum Command {
    Begin,
    Poll(u64),
    Cancel(u64),
    Expire(u64),
    Cleanup(u64),
    TargetBegin {
        uid: u32,
        permit: super::staff_edits::TargetPermit,
    },
    TargetTake(u64, mpsc::SyncSender<Result<PreparedTarget, String>>),
    TargetCheck(u64),
    TargetRelease(u64),
}
pub(super) fn is_cleanup(command: &Command) -> bool {
    matches!(
        command,
        Command::Cancel(_) | Command::Expire(_) | Command::Cleanup(_) | Command::TargetRelease(_)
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
struct Member {
    wrapper: usize,
    person: usize,
    identity: Identity,
}
struct List {
    wrapper: usize,
    value: usize,
    items: usize,
    size: usize,
    version: i32,
    members: Vec<Member>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Owners {
    manager_uid: u32,
    team_uid: u32,
    club_uid: u32,
    club_identity: Identity,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    uid: u32,
    name: String,
}
#[derive(Clone)]
enum Mode {
    Snapshot,
    Target {
        uid: u32,
        permit: super::staff_edits::TargetPermit,
    },
}
enum Stage {
    Open,
    List,
    Members,
    Read,
    Held,
    Cleanup,
}
struct Batch {
    id: u64,
    mode: Mode,
    runtime: MainRuntime,
    methods: Methods,
    anchor: Anchor,
    load_guard: load_guard::PinnedLoadGuard,
    system: usize,
    roots: Vec<Root>,
    list: Option<List>,
    owners: Option<Owners>,
    rows: Vec<Row>,
    stage: Stage,
    cursor: usize,
    round: usize,
    deadline: Instant,
    result: Option<Result<Value, String>>,
    cleanup_attempts: u8,
    target: Option<super::staff_edits::ObservedTarget>,
    target_lease: Option<crate::runtime::NativeLoadLease>,
}
#[derive(Default)]
struct State {
    active: Option<Batch>,
    // Terminal text only: this owner never retains completed staff rows.
    last: Option<(u64, String)>,
}
thread_local! { static STAFF: RefCell<State> = RefCell::new(State::default()); }
static NEXT: AtomicU64 = AtomicU64::new(1);
static DEFERRED_TARGET_CLEANUP: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub(super) struct PreparedTarget {
    pub(super) target: super::staff_edits::ObservedTarget,
    pub(super) lease: crate::runtime::NativeLoadLease,
}

pub(super) fn native_engine_became_idle() {
    let id = DEFERRED_TARGET_CLEANUP.swap(0, Ordering::AcqRel);
    if id != 0 {
        queue::post(
            super::Command::Staff(Command::TargetRelease(id)),
            Duration::ZERO,
        );
    }
}

pub(super) fn active() -> bool {
    STAFF.with(|cell| cell.borrow().active.is_some())
}

fn read_allowed() -> Result<(), String> {
    tactic_jobs::capture_allowed()?;
    if crate::engine_queue::busy()
        || game_edits::active()
        || production::active()
        || tactic_read::active()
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
        .ok_or_else(|| "An independent public Person/Team/Club UniqueId is unavailable".into())
}
fn person(identity: &Identity) -> Result<(), String> {
    if identity.0 != "FM.UI.PersonReference" || !(0..0x7fffff).contains(&identity.1) {
        return Err("StaffAllList returned an unsupported or sentinel Person reference".into());
    }
    Ok(())
}
fn string(runtime: &mut MainRuntime, object: P, maximum: usize) -> Result<String, String> {
    if runtime.class_name(runtime.object_class(object)) != "System.String" {
        return Err("The fixed public string field did not return a String".into());
    }
    let length = unsafe { (runtime.runtime.api.string_length)(object) };
    if length < 0 || length as usize > maximum {
        return Err("A public staff string exceeds its bounded source length".into());
    }
    runtime
        .value(object)
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "The public staff string is unavailable".into())
}
fn typed(runtime: &mut MainRuntime, value: P) -> Result<Option<P>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let name = runtime.class_name(runtime.object_class(value));
    if name != "SI.Core.ReferenceTypedValue" && name != "SI.Core.TypedValue`1" {
        return Err(
            "The ordinary staff property returned an unsupported TypedValue carrier".into(),
        );
    }
    let payload = runtime.runtime.payload(value)?;
    Ok((!payload.is_null()).then_some(payload))
}
fn bounded_size(size: i64) -> Result<usize, String> {
    if !(0..=LIMIT as i64).contains(&size) {
        return Err("The ordinary staff List exceeds the complete256-person limit".into());
    }
    Ok(size as usize)
}
fn validate_rows(rows: &[Row], size: usize) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    if size > LIMIT
        || rows.len() != size
        || rows.iter().any(|row| {
            row.uid == 0
                || row.uid > i32::MAX as u32
                || !seen.insert(row.uid)
                || row.name.trim().is_empty()
                || row.name.len() > 256
                || row.name.chars().count() > 120
                || row.name.chars().any(char::is_control)
        })
    {
        return Err("Staff List has duplicate UIDs or incomplete public identity; no partial list is returned".into());
    }
    Ok(())
}
fn list_shape(runtime: &mut MainRuntime, list: P) -> Result<(usize, i32, P), String> {
    if runtime.class_name(runtime.object_class(list)) != "System.Collections.Generic.List`1" {
        return Err("StaffAllList did not return the supported ordinary managed List".into());
    }
    let class = runtime.object_class(list);
    for name in ["_size", "_version"] {
        let field = runtime
            .runtime
            .fields(class)
            .into_iter()
            .find(|field| unsafe {
                text((runtime.runtime.api.field_name)(*field)) == name
                    && (runtime.runtime.api.field_flags)(*field) & 0x10 == 0
            })
            .ok_or("The ordinary staff List layout is unavailable")?;
        if runtime
            .runtime
            .type_name(unsafe { (runtime.runtime.api.field_type)(field) })
            != "System.Int32"
        {
            return Err("The ordinary staff List generation fields changed type".into());
        }
    }
    let size = runtime.field(list, "_size")?;
    let size = runtime
        .value(size)
        .as_i64()
        .ok_or("Invalid staff List size")?;
    let size = bounded_size(size)?;
    let version = runtime.field(list, "_version")?;
    let version = runtime
        .value(version)
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or("Invalid staff List generation")?;
    let items = runtime.field(list, "_items")?;
    if items.is_null() {
        return Err("Staff List has no actual backing array".into());
    }
    let array_class = runtime.object_class(items);
    // Admit the actual array class BEFORE calling APIs whose input contract
    //is an array object; an unsupported _items payload is never interpreted.
    if runtime.class_name(array_class) != "SI.Core.TypedValue[]" {
        return Err("Staff List backing storage is not an actual TypedValue array".into());
    }
    let element = unsafe { (runtime.runtime.api.class_element)(array_class) };
    let length = unsafe { (runtime.runtime.api.array_length)(items) };
    if element.is_null()
        || runtime.class_name(element) != "SI.Core.TypedValue"
        || unsafe { (runtime.runtime.api.class_value)(element) }
        || unsafe { (runtime.runtime.api.array_element_size)(array_class) } as usize
            != std::mem::size_of::<P>()
        || length < size
        || length > 4096
    {
        return Err("Staff List does not own a bounded actual TypedValue reference array".into());
    }
    Ok((size, version, items))
}

impl Batch {
    fn begin(mode: Mode) -> Result<Self, String> {
        match &mode {
            Mode::Snapshot => super::staff_edits::capture_allowed()?,
            Mode::Target { permit, .. } => permit.check()?,
        }
        read_allowed()?;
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
        person(&anchor.manager)?;
        if anchor.team.0 != "FM.UI.TeamReference" || !(0..0x7fffff).contains(&anchor.team.1) {
            return Err("The staff owner is not the current ordinary Team reference".into());
        }
        let load_guard = load_guard::pin(&mut runtime, &anchor.load_stamp)?;
        let mut roots = Vec::with_capacity(2);
        for (path, expected, paths) in [
            ("game.GameCurrentManagerClubTeam", &anchor.team, TEAM_PATHS),
            ("game.GameCurrentManager", &anchor.manager, MANAGER_PATHS),
        ] {
            let root = runtime.field(system, "m_root")?;
            let node = runtime.runtime.path_node(root, path)?;
            let key = node_key(&mut runtime.runtime, node, "m_dataKey")?;
            let data = runtime.field(system, "m_data")?;
            let entry = runtime
                .runtime
                .list_item(data, (key & 0xffff_ffff) as usize)?;
            if key == 0 || node_key(&mut runtime.runtime, entry, "key")? != key {
                return Err("The current staff owner's typed source key changed".into());
            }
            let source = runtime.field(entry, "m_value")?;
            let payload =
                typed(&mut runtime, source)?.ok_or("Current staff owner is unavailable")?;
            if runtime.runtime.identity(payload).as_ref() != Some(expected) {
                return Err("The staff owner differs from its current manager/Team anchor".into());
            }
            let source = runtime.retain_pinned(source)?;
            roots.push(Root::new(source, expected.clone(), paths));
        }
        let system = runtime.retain_pinned(system)?;
        let system_object = runtime.object(system)?;
        if current_anchor(&mut runtime.runtime, system_object)? != anchor {
            return Err("The staff owner changed before opening interests".into());
        }
        #[allow(deprecated)] // Keep the workspace1.90 MSRV.
        let id = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                if value >= MAX_SAFE_ID {
                    None
                } else {
                    Some(value + 1)
                }
            })
            .map_err(|_| "Staff read identity limit reached")?;
        Ok(Self {
            id,
            mode,
            runtime,
            methods,
            anchor,
            load_guard,
            system,
            roots,
            list: None,
            owners: None,
            rows: Vec::new(),
            stage: Stage::Open,
            cursor: 0,
            round: 0,
            deadline: Instant::now() + READ_LIMIT,
            result: None,
            cleanup_attempts: 0,
            target: None,
            target_lease: None,
        })
    }
    fn fail(&mut self, error: String) {
        if let Some(lease) = &self.target_lease {
            lease.retire();
        }
        self.result = Some(Err(error));
        self.stage = Stage::Cleanup;
        self.cursor = 2;
    }
    fn guard(&mut self) -> Result<(), String> {
        match &self.mode {
            Mode::Snapshot => super::staff_edits::capture_allowed()?,
            Mode::Target { permit, .. } => permit.check()?,
        }
        read_allowed()?;
        self.runtime.require_main()?;
        self.load_guard
            .check(&mut self.runtime, &self.anchor.load_stamp)?;
        let system = self.runtime.object(self.system)?;
        if current_anchor(&mut self.runtime.runtime, system)? != self.anchor {
            return Err("The loaded game, date or current staff owner changed".into());
        }
        Ok(())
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
        let node = self.runtime.object(
            root.node
                .ok_or("Staff root ownership metadata is incomplete")?,
        )?;
        let parent = self.runtime.field(node, "m_parent")?;
        let name = self.runtime.field(node, "m_name")?;
        let name = string(&mut self.runtime, name, 256)?;
        let data_key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        if current != node
            || parent != self.runtime.field(system, "m_root")?
            || node_key(&mut self.runtime.runtime, node, "m_key")? != root.key
            || root.name.as_ref().is_some_and(|expected| expected != &name)
            || root.data_key.is_some_and(|expected| expected != data_key)
            || data_key == 0
        {
            return Err(
                "Owned staff request root was replaced; unrelated roots will not be removed".into(),
            );
        }
        let source = self.runtime.object(root.source)?;
        let payload = typed(&mut self.runtime, source)?.ok_or("Retained staff source expired")?;
        if self.runtime.runtime.identity(payload).as_ref() != Some(&root.identity)
            || self.runtime.runtime.data_payload(system, data_key)? != payload
        {
            return Err("Owned staff source changed".into());
        }
        Ok(Some(node))
    }
    fn open_root(&mut self, owner: usize) -> Result<(), String> {
        let system = self.runtime.object(self.system)?;
        let source = self.runtime.object(self.roots[owner].source)?;
        // Publish uncertainty BEFORE the mutating factory. If it throws, or
        //retaining its returned builder fails, cleanup must not pretend that
        //the zero/unrecorded key proves no request was created.
        self.roots[owner].opening = true;
        let builder =
            self.runtime
                .invoke(self.methods.build, ptr::null_mut(), &mut [system, source])?;
        self.roots[owner].builder = Some(self.runtime.retain_pinned(builder)?);
        self.roots[owner].key =
            node_key(&mut self.runtime.runtime, builder, "<Root>k__BackingField")?;
        let key = self.roots[owner].key;
        if key == 0 {
            return Err("The game did not create an owned staff request root".into());
        }
        let node = root_child(&mut self.runtime.runtime, system, key)?
            .ok_or("Owned staff root is unavailable")?;
        self.roots[owner].node = Some(self.runtime.retain_pinned(node)?);
        self.roots[owner].opening = false;
        let name = self.runtime.field(node, "m_name")?;
        self.roots[owner].name = Some(string(&mut self.runtime, name, 256)?);
        let data_key = node_key(&mut self.runtime.runtime, node, "m_dataKey")?;
        if data_key == 0 {
            return Err("Owned staff root has no data identity".into());
        }
        self.roots[owner].data_key = Some(data_key);
        // Establish a non-temporary fixed child in this same callback before
        //yielding. An empty BuildRequest root can otherwise be pruned by FM.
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
                return Err("Invalid owned staff property leaf".into());
            }
            let actual = self.runtime.runtime.path_node(node, path)?;
            if node_key(&mut self.runtime.runtime, actual, "m_key")? != leaf {
                return Err("The fixed staff property leaf belongs to another request".into());
            }
            self.roots[owner].leaves.insert(path, leaf);
        }
        Ok(())
    }
    fn get(&mut self, owner: usize, path: &str) -> Result<P, String> {
        let node = self
            .checked_root(owner)?
            .ok_or("Owned staff interest no longer exists")?;
        let mut key = *self.roots[owner]
            .leaves
            .get(path)
            .ok_or("Fixed staff property interest is unavailable")?;
        let leaf = self.runtime.runtime.path_node(node, path)?;
        if node_key(&mut self.runtime.runtime, leaf, "m_key")? != key {
            return Err("The fixed staff property path/key changed during the read".into());
        }
        let system = self.runtime.object(self.system)?;
        self.runtime.invoke(
            self.methods.get,
            system,
            &mut [(&mut key as *mut u64).cast()],
        )
    }
    fn number(&mut self, owner: usize, path: &str) -> Result<Option<u32>, String> {
        let value = self.get(owner, path)?;
        let value = self.runtime.typed_value(value)?;
        if value.is_null() {
            return Ok(None);
        }
        positive(value).map(Some)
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
        let mut club_identity = None;
        for owner in 0..2 {
            let value = self.get(owner, "Club")?;
            let Some(payload) = typed(&mut self.runtime, value)? else {
                return Ok(None);
            };
            let identity = self
                .runtime
                .runtime
                .identity(payload)
                .ok_or("A staff owner's Club reference is unavailable")?;
            if identity.0 != "FM.UI.ClubReference"
                || !(0..0x7fffff).contains(&identity.1)
                || club_identity.as_ref().is_some_and(|old| old != &identity)
            {
                return Err(
                    "The current Team and manager do not share the same ordinary Club owner".into(),
                );
            }
            club_identity = Some(identity);
        }
        Ok(Some(Owners {
            manager_uid,
            team_uid,
            club_uid,
            club_identity: club_identity.ok_or("Missing ordinary Club owner")?,
        }))
    }
    fn observe_list(&mut self) -> Result<bool, String> {
        let Some(owners) = self.owners()? else {
            return Ok(false);
        };
        let wrapper = self.get(0, "StaffAllList")?;
        let Some(value) = typed(&mut self.runtime, wrapper)? else {
            return Ok(false);
        };
        let wrapper = self.runtime.retain_pinned(wrapper)?;
        let value_handle = self.runtime.retain_pinned(value)?;
        let (size, version, items) = list_shape(&mut self.runtime, value)?;
        // size was validated BEFORE allocating row/member storage.
        let items_handle = self.runtime.retain_pinned(items)?;
        let mut members = Vec::with_capacity(size);
        let mut seen = BTreeSet::new();
        for index in 0..size {
            let member = self.runtime.runtime.array_item(items, index)?;
            let wrapper = self.runtime.retain_pinned(member)?;
            let member = self.runtime.object(wrapper)?;
            let payload =
                typed(&mut self.runtime, member)?.ok_or("Staff List contains a null member")?;
            let payload_handle = self.runtime.retain_pinned(payload)?;
            let identity = self
                .runtime
                .runtime
                .identity(payload)
                .ok_or("Staff member has no actual Person reference")?;
            person(&identity)?;
            if !seen.insert(identity.clone()) {
                return Err(
                    "Staff List contains duplicate Person references; no partial list is returned"
                        .into(),
                );
            }
            self.roots
                .push(Root::new(wrapper, identity.clone(), PERSON_PATHS));
            members.push(Member {
                wrapper,
                person: payload_handle,
                identity,
            });
        }
        self.list = Some(List {
            wrapper,
            value: value_handle,
            items: items_handle,
            size,
            version,
            members,
        });
        self.owners = Some(owners);
        self.list_guard(true)?;
        self.guard()?;
        Ok(true)
    }
    fn list_guard(&mut self, fresh: bool) -> Result<(), String> {
        let list = self
            .list
            .as_ref()
            .ok_or("Staff membership has not been observed")?;
        let wrapper = self.runtime.object(list.wrapper)?;
        if fresh && self.get(0, "StaffAllList")? != wrapper {
            return Err("The ordinary StaffAllList value was replaced".into());
        }
        let list = self
            .list
            .as_ref()
            .ok_or("Staff membership has not been observed")?;
        let value = self.runtime.object(list.value)?;
        if typed(&mut self.runtime, wrapper)? != Some(value) {
            return Err("The retained staff list source changed".into());
        }
        let (size, version, items) = list_shape(&mut self.runtime, value)?;
        if size != list.size
            || version != list.version
            || items != self.runtime.object(list.items)?
        {
            return Err(
                "Staff List size, generation or storage changed during the complete read".into(),
            );
        }
        for (index, member) in list.members.iter().enumerate() {
            let actual = self.runtime.runtime.array_item(items, index)?;
            let expected = self.runtime.object(member.wrapper)?;
            let payload = self.runtime.object(member.person)?;
            if actual != expected
                || typed(&mut self.runtime, actual)? != Some(payload)
                || self.runtime.runtime.identity(payload).as_ref() != Some(&member.identity)
            {
                return Err(
                    "Staff membership order or Person reference changed during the read".into(),
                );
            }
        }
        Ok(())
    }
    fn row(&mut self, member: usize) -> Result<Option<Row>, String> {
        let owner = member + 2;
        let Some(uid) = self.number(owner, "UniqueId")? else {
            return Ok(None);
        };
        let value = self.get(owner, "Name")?;
        let Some(payload) = typed(&mut self.runtime, value)? else {
            return Ok(None);
        };
        let raw = string(&mut self.runtime, payload, 1024)?;
        let name = super::super::capture::display_text(&raw)?;
        if name.len() > 256 || name.chars().count() > 120 {
            return Err("Public staff name exceeds its complete bounds".into());
        }
        Ok(Some(Row { uid, name }))
    }
    fn check_target(&mut self) -> Result<(), String> {
        if !matches!(self.stage, Stage::Held) || Instant::now() >= self.deadline {
            return Err("The current staff target is no longer held within its lease".into());
        }
        self.guard()?;
        self.list_guard(true)?;
        if self.owners()? != self.owners {
            return Err("Current staff target employer identity changed".into());
        }
        let uid = self
            .target
            .as_ref()
            .ok_or("Missing actual current staff target")?
            .person_uid;
        let selected = self
            .rows
            .iter()
            .position(|row| row.uid == uid)
            .ok_or("Current staff membership changed")?;
        if self.row(selected)?.as_ref() != self.rows.get(selected) {
            return Err("The independent current staff UID/name changed before native use".into());
        }
        Ok(())
    }
    fn cleanup_one(&mut self, owner: usize) -> Result<(), String> {
        if self.roots[owner].removed {
            return Ok(());
        }
        if self.roots[owner].opening && self.roots[owner].builder.is_none() {
            return Err("Staff request creation did not return retained ownership; cleanup remains quarantined".into());
        }
        // A retained builder can recover its own key after setup failed while
        //reading metadata. Never adopt a current node merely by a reused key:
        //checked_root still requires the exact previously retained node.
        if self.roots[owner].key == 0 {
            if let Some(builder) = self.roots[owner].builder {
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
        if root_child(&mut self.runtime.runtime, system, key)?.is_none() {
            self.roots[owner].key = 0;
            self.roots[owner].removed = true;
            return Ok(());
        }
        self.checked_root(owner)?
            .ok_or("Staff root removal ownership cannot be proved")?;
        let mut key = key;
        self.runtime.invoke(
            self.methods.remove,
            system,
            &mut [(&mut key as *mut u64).cast()],
        )?;
        if root_child(&mut self.runtime.runtime, system, key)?.is_some() {
            return Err("An owned staff request root was not removed".into());
        }
        self.roots[owner].key = 0;
        self.roots[owner].removed = true;
        Ok(())
    }
    fn compose(&mut self) -> Result<(), String> {
        self.guard()?;
        self.list_guard(true)?;
        if self.owners()? != self.owners {
            return Err("Independent current staff owner UIDs changed".into());
        }
        validate_rows(
            &self.rows,
            self.list
                .as_ref()
                .ok_or("Missing observed staff list")?
                .size,
        )?;
        let owners = self
            .owners
            .as_ref()
            .ok_or("Missing independent staff owners")?;
        if let Mode::Target { uid, .. } = &self.mode {
            let uid = *uid;
            let selected =
                self.rows.iter().position(|row| row.uid == uid).ok_or(
                    "The requested Person UID is not in the complete current StaffAllList",
                )?;
            let member = self
                .list
                .as_ref()
                .and_then(|list| list.members.get(selected))
                .ok_or("The current staff member has no retained ordinary reference")?;
            self.target = Some(super::staff_edits::ObservedTarget {
                person_uid: uid,
                person_name: self.rows[selected].name.clone(),
                person_index: u32::try_from(member.identity.1)
                    .map_err(|_| "Invalid staff member index")?,
                manager_uid: owners.manager_uid,
                manager_index: u32::try_from(self.anchor.manager.1)
                    .map_err(|_| "Invalid manager index")?,
                team_uid: owners.team_uid,
                team_index: u32::try_from(self.anchor.team.1)
                    .map_err(|_| "Invalid current Team index")?,
                club_uid: owners.club_uid,
                club_index: u32::try_from(owners.club_identity.1)
                    .map_err(|_| "Invalid current Club index")?,
                context_fingerprint: self.anchor.fingerprint()?,
            });
            self.result = Some(Ok(json!({"targetHeld":true})));
            self.stage = Stage::Held;
            return Ok(());
        }
        let members: Vec<_> = self.rows.iter().enumerate().map(|(ordinal, row)|
            json!({"personUid":row.uid,"name":row.name,"membershipOrdinal":ordinal})).collect();
        self.result = Some(Ok(json!({"contextFingerprint":self.anchor.fingerprint()?,
            "managerUid":owners.manager_uid,"teamUid":owners.team_uid,"clubUid":owners.club_uid,
            "members":members,"source":"currentTeamStaffAllList","membershipScope":"ordinaryReturnedClubAggregate"})));
        self.stage = Stage::Cleanup;
        self.cursor = 2;
        Ok(())
    }
    fn advance(&mut self) -> Result<bool, String> {
        self.runtime.require_main()?;
        if matches!(self.stage, Stage::Cleanup) && self.target_lease.is_some() {
            if let Some(lease) = &self.target_lease {
                lease.retire();
            }
            if crate::engine_queue::busy() {
                match DEFERRED_TARGET_CLEANUP.compare_exchange(
                    0,
                    self.id,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => {}
                    Err(id) if id == self.id => {}
                    Err(_) => {
                        return Err("Another retained staff target cleanup is unresolved".into())
                    }
                }
                if !crate::engine_queue::busy() {
                    native_engine_became_idle();
                }
                return Ok(false);
            }
        }
        if !matches!(self.stage, Stage::Cleanup) {
            self.guard()?;
            if Instant::now() >= self.deadline {
                return Err("The complete staff read reached its fixed deadline".into());
            }
            if self.list.is_some() {
                self.list_guard(true)?;
            }
        }
        let started = Instant::now();
        for _ in 0..CALLS {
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
                        self.cursor = 2;
                    } else {
                        break;
                    }
                }
                Stage::Members => {
                    if self.cursor < self.roots.len() {
                        self.open_root(self.cursor)?;
                        self.cursor += 1;
                    } else {
                        self.stage = Stage::Read;
                        self.cursor = 0;
                    }
                }
                Stage::Read => {
                    let size = self
                        .list
                        .as_ref()
                        .ok_or("Missing complete staff membership")?
                        .size;
                    if self.cursor < size {
                        let Some(row) = self.row(self.cursor)? else {
                            break;
                        };
                        if self.round == 0 {
                            self.rows.push(row);
                        } else if self.rows.get(self.cursor) != Some(&row) {
                            return Err(
                                "Staff public UID/name changed between independent read rounds"
                                    .into(),
                            );
                        }
                        self.cursor += 1;
                    } else if self.round == 0 {
                        self.round = 1;
                        self.cursor = 0;
                        break;
                    } else {
                        self.compose()?;
                    }
                }
                Stage::Held => break,
                Stage::Cleanup => {
                    if self.cursor < self.roots.len() {
                        self.cleanup_one(self.cursor)?;
                        self.cursor += 1;
                    } else {
                        // Keep both fixed owner interests until every member
                        //root is gone. Last fresh source/owner checks, the two
                        //owner removals and postchecks share this main callback.
                        if self.result.as_ref().is_some_and(Result::is_ok) {
                            self.guard()?;
                            self.list_guard(true)?;
                            if self.owners()? != self.owners {
                                return Err("Current staff owners changed during cleanup".into());
                            }
                        }
                        self.cleanup_one(0)?;
                        self.cleanup_one(1)?;
                        if self.result.as_ref().is_some_and(Result::is_ok) {
                            self.guard()?;
                            self.list_guard(false)?;
                            let value = self
                                .result
                                .as_mut()
                                .and_then(|r| r.as_mut().ok())
                                .ok_or("Staff result disappeared")?;
                            value["rootRemoved"] = json!(true);
                        }
                        return Ok(true);
                    }
                }
            }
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
        .ok_or("Unknown or replaced staff read")?;
    match batch.advance() {
        Ok(true) => {
            let batch = state
                .active
                .take()
                .ok_or("Staff owner disappeared before cleanup completion")?;
            let result = batch
                .result
                .ok_or("Staff read completed without an observed result")?;
            // Deliver a completed observation only in this current callback.
            //Never cache successful rows after their pinned owner is gone:
            //a later Poll could otherwise replay old membership after a
            //same-world staff-list change, invisible to the roster fingerprint.
            let terminal = result.as_ref().err().cloned().unwrap_or_else(||
                "The staff snapshot was already delivered; start a fresh read instead of replaying it".into());
            state.last = Some((id, terminal));
            let _ = DEFERRED_TARGET_CLEANUP.compare_exchange(
                id,
                0,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            if matches!(batch.mode, Mode::Target { .. }) {
                return Ok(
                    json!({"targetReleased":true,"rootRemoved":true,"sourceVerified":result.is_ok(),"staffReadId":id}),
                );
            }
            result.map(|snapshot| json!({"complete":true,"snapshot":snapshot}))
        }
        Ok(false) => {
            if matches!(batch.stage, Stage::Cleanup)
                && batch.result.as_ref().is_some_and(Result::is_err)
            {
                queue::post(super::Command::Staff(Command::Cleanup(id)), GAP);
            }
            // Healthy provisional cleanup stays with the active Poll caller.
            //If it disappears, the fixed Expire command still releases every
            //root, but no later request can retrieve its ignored success.
            Ok(
                json!({"complete":false,"staffReadId":id,"targetReady":matches!(batch.stage,Stage::Held)}),
            )
        }
        Err(error) => {
            let cleaning = matches!(batch.stage, Stage::Cleanup);
            batch.fail(error.clone());
            if cleaning {
                batch.cleanup_attempts = batch.cleanup_attempts.saturating_add(1);
            }
            if batch.cleanup_attempts <= 3 {
                queue::post(
                    super::Command::Staff(Command::Cleanup(id)),
                    if cleaning {
                        Duration::from_secs(1)
                    } else {
                        Duration::ZERO
                    },
                );
            }
            // Keep exact roots/pins after uncertain cleanup; after three
            //retries this one bounded owner is quarantined, never replaced.
            Err(error)
        }
    }
}
pub(super) fn execute(command: Command) -> Result<Value, String> {
    STAFF.with(|cell| {
        let mut state = cell
            .try_borrow_mut()
            .map_err(|_| "A staff read step is already executing")?;
        if let Command::TargetTake(id, reply) = command {
            let batch = state.active.as_mut().filter(|batch| batch.id == id)
                .ok_or("The retained staff target was replaced")?;
            if !matches!(batch.stage, Stage::Held) || batch.target_lease.is_some() {
                return Err("The current staff target handoff is unavailable or already issued".into());
            }
            batch.check_target()?;
            let watch = batch.load_guard.native_watch(&mut batch.runtime, &batch.anchor.load_stamp)?;
            batch.deadline = Instant::now() + Duration::from_secs(60);
            let lease = batch.runtime.pinned_load_lease(watch, batch.deadline)?;
            batch.target_lease = Some(lease.clone());
            queue::post(super::Command::Staff(Command::Expire(id)), Duration::from_secs(60));
            let target = batch.target.clone().ok_or("The current staff target is unavailable")?;
            reply.send(Ok(PreparedTarget { target, lease })).map_err(|_| "The staff target worker disappeared")?;
            return Ok(json!({"staffReadId":id,"targetHandedOut":true}));
        }
        if let Command::TargetCheck(id) = command {
            let batch = state.active.as_mut().filter(|batch| batch.id == id)
                .ok_or("The retained staff target was replaced")?;
            batch.check_target()?;
            return Ok(json!({"staffReadId":id,"targetCurrent":true}));
        }
        if let Command::TargetRelease(id) = command {
            let Some(batch) = state.active.as_mut().filter(|batch| batch.id == id) else {
                // A repeated ack cannot mint fresh source verification after
                //the pinned owner was already dropped.
                return Ok(json!({"staffReadId":id,"rootRemoved":true,"sourceVerified":false,"stale":true}));
            };
            if let Some(lease) = &batch.target_lease { lease.retire(); }
            if !matches!(batch.stage, Stage::Cleanup) {
                batch.stage = Stage::Cleanup;
                batch.cursor = 2;
            }
            return step(&mut state, id);
        }
        if matches!(command, Command::Begin | Command::TargetBegin { .. }) {
            if state.active.is_some() {
                return Err("An ordinary staff read or cleanup is already active".into());
            }
            let mode = match command { Command::TargetBegin { uid,permit } if uid > 0 && uid <= i32::MAX as u32 => Mode::Target {uid,permit},
                Command::Begin => { super::staff_edits::capture_allowed()?; Mode::Snapshot },
                _ => return Err("A positive actual staff Person UID is required".into()) };
            let batch = Batch::begin(mode)?;
            let id = batch.id;
            state.last = None;
            state.active = Some(batch);
            queue::post(super::Command::Staff(Command::Expire(id)), READ_LIMIT);
            return Ok(json!({"staffReadId":id}));
        }
        let id = match command {
            Command::Poll(id)
            | Command::Cancel(id)
            | Command::Expire(id)
            | Command::Cleanup(id) => id,
            Command::Begin | Command::TargetBegin { .. } | Command::TargetTake(_, _) | Command::TargetCheck(_) | Command::TargetRelease(_) => unreachable!(),
        };
        if matches!(command, Command::Expire(_))
            && state.active.as_ref().is_some_and(|batch| batch.id == id && Instant::now() < batch.deadline)
        {
            return Ok(json!({"staffReadId":id,"retained":true}));
        }
        if matches!(command, Command::Cancel(_) | Command::Expire(_)) {
            let reason = if matches!(command, Command::Expire(_)) {
                "The ordinary staff read expired before delivery"
            } else {
                "The ordinary staff read was cancelled before delivery"
            };
            if let Some(batch) = state.active.as_mut().filter(|batch| batch.id == id) {
                // Expiry also discards a healthy provisional observation. Its
                //cleanup may span many frames; the Err continuation path must
                //keep releasing roots after this one-shot timer is consumed.
                batch.fail(reason.into());
            }
            if let Some((_, result)) = state.last.as_mut().filter(|(previous, _)| *previous == id) {
                *result = reason.into();
            }
        }
        if is_cleanup(&command) && !state.active.as_ref().is_some_and(|batch| batch.id == id) {
            return Ok(json!({"staffReadId":id,"rootRemoved":true,"stale":true}));
        }
        step(&mut state, id)
    })
}
pub(super) fn cancel() -> Result<(), String> {
    STAFF.with(|cell| {
        let mut state = cell
            .try_borrow_mut()
            .map_err(|_| "A staff read step is already executing")?;
        if let Some(batch) = state.active.as_mut() {
            let id = batch.id;
            if let Some(lease) = &batch.target_lease {
                lease.retire();
            }
            batch.fail("The native session was released during the staff read".into());
            queue::post(super::Command::Staff(Command::Cleanup(id)), Duration::ZERO);
        }
        state.last = None;
        Ok(())
    })
}
pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    if request.get("method").and_then(Value::as_str) != Some("staffSnapshot")
        || request.as_object().is_none_or(|object| {
            object
                .keys()
                .any(|key| !["method", "id", "token"].contains(&key.as_str()))
        })
    {
        return Err("Staff membership accepts only a fixed no-argument current-Team read".into());
    }
    if queue::on_main() {
        return Err("The staff coordinator must run outside the game main thread".into());
    }
    let begin = queue::call(super::Command::Staff(Command::Begin))?;
    let id = begin["staffReadId"]
        .as_u64()
        .filter(|id| *id > 0 && *id <= MAX_SAFE_ID)
        .ok_or("Staff read did not return its immutable identity")?;
    let started = Instant::now();
    loop {
        if started.elapsed() >= READ_LIMIT + Duration::from_secs(8) {
            queue::post(super::Command::Staff(Command::Cancel(id)), Duration::ZERO);
            return Err("Staff read timed out; owned cleanup remains scheduled".into());
        }
        match queue::call(super::Command::Staff(Command::Poll(id))) {
            Ok(value) if value["complete"] == true => {
                return value
                    .get("snapshot")
                    .cloned()
                    .ok_or("Complete staff read returned no observed snapshot".into())
            }
            Ok(_) => std::thread::sleep(GAP),
            Err(error) => {
                queue::post(super::Command::Staff(Command::Cancel(id)), Duration::ZERO);
                return Err(error);
            }
        }
    }
}

/// Worker-owned typed handoff, not an edit capability. Actual native subtype,
///employment, code, provider and current whole-state proofs stay callback-local.
pub(super) struct TargetLease {
    id: u64,
    pub(super) prepared: PreparedTarget,
    released: bool,
}
impl TargetLease {
    pub(super) fn roots_removed(&self) -> bool {
        self.released
    }
    pub(super) fn recheck(&self) -> Result<(), String> {
        let result = queue::call(super::Command::Staff(Command::TargetCheck(self.id)))?;
        if result["staffReadId"].as_u64() != Some(self.id) || result["targetCurrent"] != true {
            return Err("The fresh Main staff target proof was not acknowledged".into());
        }
        Ok(())
    }
    pub(super) fn release(&mut self) -> Result<(), String> {
        if self.released {
            return Ok(());
        }
        if queue::on_main() {
            return Err("Staff target cleanup cannot block game main".into());
        }
        let started = Instant::now();
        loop {
            let result = queue::call(super::Command::Staff(Command::TargetRelease(self.id)))?;
            if result["staffReadId"].as_u64() != Some(self.id) {
                return Err("The staff target cleanup ID changed".into());
            }
            if result["rootRemoved"] == true {
                self.released = true;
                return if result["sourceVerified"] == true {
                    Ok(())
                } else {
                    Err("Staff target roots were removed without a fresh verified source acknowledgement".into())
                };
            }
            if started.elapsed() >= Duration::from_secs(3) {
                return Err(
                    "Staff target cleanup remains retained while a native action is pending".into(),
                );
            }
            std::thread::sleep(GAP);
        }
    }
}
impl Drop for TargetLease {
    fn drop(&mut self) {
        if !self.released {
            queue::post(
                super::Command::Staff(Command::TargetRelease(self.id)),
                Duration::ZERO,
            );
        }
    }
}
pub(super) fn acquire_target(
    person_uid: u32,
    permit: super::staff_edits::TargetPermit,
) -> Result<TargetLease, String> {
    if queue::on_main() {
        return Err("The staff target coordinator must run outside game main".into());
    }
    let begin = queue::call(super::Command::Staff(Command::TargetBegin {
        uid: person_uid,
        permit,
    }))?;
    let id = begin["staffReadId"]
        .as_u64()
        .filter(|id| *id > 0 && *id <= MAX_SAFE_ID)
        .ok_or("The current staff target did not return its immutable ID")?;
    let result = (|| {
        let started = Instant::now();
        loop {
            let value = queue::call(super::Command::Staff(Command::Poll(id)))?;
            if value["targetReady"] == true {
                let (sender, receiver) = mpsc::sync_channel(1);
                let ack = queue::call(super::Command::Staff(Command::TargetTake(id, sender)))?;
                if ack["staffReadId"].as_u64() != Some(id) || ack["targetHandedOut"] != true {
                    return Err("The typed staff target handoff was not acknowledged".into());
                }
                let prepared = receiver
                    .recv_timeout(Duration::from_secs(1))
                    .map_err(|_| "The typed staff target handoff expired")??;
                return Ok(TargetLease {
                    id,
                    prepared,
                    released: false,
                });
            }
            if started.elapsed() >= READ_LIMIT {
                return Err("The complete current staff target read timed out".into());
            }
            std::thread::sleep(GAP);
        }
    })();
    if result.is_err() {
        queue::post(super::Command::Staff(Command::Cancel(id)), Duration::ZERO);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_staff_identity_never_coerces_an_index_or_unknown_value() {
        assert!(positive(json!(0)).is_err());
        assert!(positive(json!(true)).is_err());
        assert!(positive(json!("42")).is_err());
        assert_eq!(positive(json!(42)).unwrap(), 42);
        assert!(person(&("FM.UI.PersonReference".into(), 0x7fffff)).is_err());
        assert!(person(&("FM.UI.TeamReference".into(), 42)).is_err());
        assert!(person(&("FM.UI.PersonReference".into(), 0)).is_ok());
    }
    #[test]
    fn complete_staff_rows_reject_partial_duplicate_or_oversized_observations() {
        assert_eq!(bounded_size(0).unwrap(), 0);
        assert_eq!(bounded_size(256).unwrap(), 256);
        assert!(bounded_size(-1).is_err());
        assert!(bounded_size(257).is_err());
        assert!(bounded_size(i64::MAX).is_err());
        let row = Row {
            uid: 42,
            name: "Kurgusal kişi".into(),
        };
        assert!(validate_rows(&[], 0).is_ok());
        assert!(validate_rows(&[], 1).is_err());
        assert!(validate_rows(std::slice::from_ref(&row), 1).is_ok());
        assert!(validate_rows(&[row.clone(), row], 2).is_err());
        assert!(validate_rows(
            &[Row {
                uid: 7,
                name: "\u{1}private".into()
            }],
            1
        )
        .is_err());
    }

    #[test]
    fn a_completed_read_retains_only_a_terminal_error_and_cannot_replay_rows() {
        let mut state = State {
            active: None,
            last: Some((7, "Already delivered; read again".into())),
        };
        let result = step(&mut state, 7);
        assert_eq!(result.unwrap_err(), "Already delivered; read again");
        assert!(state.active.is_none());
        assert!(step(&mut state, 8).is_err());
    }

    #[test]
    fn fixed_read_paths_and_cleanup_commands_cannot_grant_a_staff_edit() {
        assert_eq!(
            TEAM_PATHS,
            &["Name", "UniqueId", "Club", "Club.UniqueId", "StaffAllList"]
        );
        assert_eq!(PERSON_PATHS, &["Name", "UniqueId"]);
        assert!(!is_cleanup(&Command::Begin));
        assert!(!is_cleanup(&Command::Poll(1)));
        assert!(is_cleanup(&Command::Expire(1)));
        assert!(is_cleanup(&Command::Cancel(1)));
        assert!(is_cleanup(&Command::Cleanup(1)));
    }
}
