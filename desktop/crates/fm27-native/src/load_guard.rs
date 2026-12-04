//! Passive stamps for the five evidenced FM.UI loading/new-game/quit pools.
//! Reads already initialized fields only: no cctor, event, or pool Get/Return.
//! Absent holders are explicit, and becoming initialized changes the stamp.
//! Counters are bounded transition evidence, not an everlasting global epoch.
//! Static field token040000fe is offline proof, not read by the current API.

use super::{normalized_type, text, MainRuntime, Runtime, P};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    ptr,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const EVENT_IMAGE: &str = "FM.UI.dll";
const LIST: &str = "System.Collections.Generic.List<System.Object>";
const COUNTER_LIMIT: i32 = i32::MAX - 1_000_000;
#[derive(Clone, Copy)]
struct EventSpec {
    class: &'static str,
    holder: &'static str,
    pool: &'static str,
}
const EVENTS: [EventSpec; 5] = [
    EventSpec {
        class: "FM.UI.StartLoadingSaveEvent",
        holder: "SI.Core.EventBase<FM.UI.StartLoadingSaveEvent>",
        pool: "SI.Core.Pool<FM.UI.StartLoadingSaveEvent>",
    },
    EventSpec {
        class: "FM.UI.NewGameStartFlowEvent",
        holder: "SI.Core.EventBase<FM.UI.NewGameStartFlowEvent>",
        pool: "SI.Core.Pool<FM.UI.NewGameStartFlowEvent>",
    },
    EventSpec {
        class: "FM.UI.NewGameLoadDatabaseEvent",
        holder: "SI.Core.EventBase<FM.UI.NewGameLoadDatabaseEvent>",
        pool: "SI.Core.Pool<FM.UI.NewGameLoadDatabaseEvent>",
    },
    EventSpec {
        class: "FM.UI.NewGameConfirmCreateGameEvent",
        holder: "SI.Core.EventBase<FM.UI.NewGameConfirmCreateGameEvent>",
        pool: "SI.Core.Pool<FM.UI.NewGameConfirmCreateGameEvent>",
    },
    EventSpec {
        class: "FM.UI.QuitGameEvent",
        holder: "SI.Core.EventBase<FM.UI.QuitGameEvent>",
        pool: "SI.Core.Pool<FM.UI.QuitGameEvent>",
    },
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PoolStamp {
    pool_identity: usize,
    list_identity: usize,
    free_list_version: i32,
    free_list_size: i32,
    num_alive: i32,
    num_destroyed: i32,
    max_size: i32,
}
impl PoolStamp {
    fn validate(&self) -> Result<(), String> {
        if self.pool_identity == 0
            || self.list_identity == 0
            || self.num_alive != 0
            || !(0..COUNTER_LIMIT).contains(&self.free_list_version)
            || !(0..COUNTER_LIMIT).contains(&self.num_destroyed)
            || !(0..=1_000_000).contains(&self.free_list_size)
            || self.max_size < self.free_list_size
        {
            return Err("Load event pool is active or has unsupported counters".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct EventStamp {
    event: &'static str,
    pool: Option<PoolStamp>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LoadStamp {
    pools: Vec<EventStamp>,
}
impl LoadStamp {
    fn validate(&self) -> Result<(), String> {
        if self.pools.len() != EVENTS.len()
            || self
                .pools
                .iter()
                .zip(EVENTS)
                .any(|(stamp, spec)| stamp.event != spec.class)
            || self.pools[..2].iter().all(|stamp| stamp.pool.is_none())
        {
            return Err("A load-save or new-game-start pool is required for readiness".into());
        }
        for stamp in &self.pools {
            if let Some(pool) = &stamp.pool {
                pool.validate()?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct FieldSpec {
    name: &'static str,
    kind: &'static str,
    offset: usize,
    exact_flags: Option<i32>,
}
const FREE_LIST: FieldSpec = FieldSpec {
    name: "m_freeList",
    kind: LIST,
    offset: 0x10,
    exact_flags: Some(0x21),
};
const MAX_SIZE: FieldSpec = FieldSpec {
    name: "m_maxSize",
    kind: "System.Int32",
    offset: 0x28,
    exact_flags: None,
};
const ALIVE: FieldSpec = FieldSpec {
    name: "<NumAlive>k__BackingField",
    kind: "System.Int32",
    offset: 0x2c,
    exact_flags: None,
};
const DESTROYED: FieldSpec = FieldSpec {
    name: "<NumDestroyed>k__BackingField",
    kind: "System.Int32",
    offset: 0x30,
    exact_flags: None,
};
const SIZE: FieldSpec = FieldSpec {
    name: "_size",
    kind: "System.Int32",
    offset: 0x18,
    exact_flags: None,
};
const VERSION: FieldSpec = FieldSpec {
    name: "_version",
    kind: "System.Int32",
    offset: 0x1c,
    exact_flags: None,
};
fn pool_field(spec: EventSpec) -> FieldSpec {
    FieldSpec {
        name: "s_pool",
        kind: spec.pool,
        offset: 0,
        exact_flags: Some(0x31),
    }
}
fn field_shape(spec: FieldSpec, kind: &str, flags: i32, offset: usize) -> Result<(), String> {
    if normalized_type(kind) != spec.kind
        || offset != spec.offset
        || spec.exact_flags.is_some_and(|expected| flags != expected)
        || spec.exact_flags.is_none() && flags & 0x10 != 0
    {
        return Err(format!(
            "Load guard field {} has an unsupported layout",
            spec.name
        ));
    }
    Ok(())
}
fn declared_field(runtime: &Runtime, class: P, spec: FieldSpec) -> Result<P, String> {
    let mut iterator = ptr::null_mut();
    let mut found = None;
    let mut finished = false;
    for _ in 0..512 {
        let field = unsafe { (runtime.api.class_fields)(class, &mut iterator) };
        if field.is_null() {
            finished = true;
            break;
        }
        if unsafe { text((runtime.api.field_name)(field)) } == spec.name {
            if found.is_some() {
                return Err("Ambiguous load guard field".into());
            }
            field_shape(
                spec,
                &runtime.type_name(unsafe { (runtime.api.field_type)(field) }),
                unsafe { (runtime.api.field_flags)(field) },
                unsafe { (runtime.api.field_offset)(field) },
            )?;
            found = Some(field);
        }
    }
    if !finished {
        return Err("Load guard field discovery exceeded its bound".into());
    }
    found.ok_or_else(|| format!("Load guard field {} is unavailable", spec.name))
}
fn class_kind(runtime: &Runtime, class: P) -> String {
    normalized_type(&runtime.type_name(unsafe { (runtime.api.class_type)(class) }))
}
fn exact_class(runtime: &Runtime, class: P, expected: &str) -> Result<(), String> {
    if class.is_null() || class_kind(runtime, class) != expected {
        return Err(format!("Load guard class does not match {expected}"));
    }
    Ok(())
}
fn require_main(runtime: &Runtime) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pthread_main_np() -> i32;
        }
        let current = unsafe { (runtime.api.current_thread)() };
        if unsafe { pthread_main_np() } != 1
            || current.is_null()
            || current != unsafe { (runtime.api.main_thread)() }
        {
            return Err("Load guards require the verified Unity main thread".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = runtime;
        Err("Load guards require the admitted macOS runtime".into())
    }
}

#[derive(Clone, Copy)]
struct PoolMetadata {
    class: P,
    free_list: P,
    max_size: P,
    alive: P,
    destroyed: P,
    list_class: P,
    size: P,
    version: P,
}
#[derive(Clone, Copy)]
struct EventMetadata {
    class: P,
    holder: P,
    pool_field: P,
    shape: Option<PoolMetadata>,
}
#[derive(Clone, Copy)]
struct Metadata {
    runtime_handle: usize,
    domain: usize,
    image: P,
    events: [EventMetadata; 5],
}
thread_local! {
    // Never store an unretained pool/list pointer or a prior stamp here.
    static CACHE: RefCell<Option<Metadata>> = const { RefCell::new(None) };
}
fn resolve_metadata(runtime: &Runtime) -> Result<Metadata, String> {
    let images: Vec<_> = runtime
        .images()
        .into_iter()
        .filter(|&image| (unsafe { text((runtime.api.image_name)(image)) }) == EVENT_IMAGE)
        .collect();
    if images.len() != 1 {
        return Err("Exactly one FM.UI.dll load-guard image is required".into());
    }
    let image = images[0];
    let count = unsafe { (runtime.api.image_count)(image) };
    if count == 0 || count > 100_000 {
        return Err("Unsupported FM.UI class count".into());
    }
    let mut classes: [P; 5] = [ptr::null_mut(); 5];
    for index in 0..count {
        let class = unsafe { (runtime.api.image_class)(image, index) };
        if class.is_null() {
            continue;
        }
        let name = runtime.class_name(class);
        if let Some(which) = EVENTS.iter().position(|spec| spec.class == name) {
            if !classes[which].is_null() {
                return Err("Ambiguous load-guard event class".into());
            }
            classes[which] = class;
        }
    }
    let mut events = Vec::with_capacity(EVENTS.len());
    for (class, spec) in classes.into_iter().zip(EVENTS) {
        exact_class(runtime, class, spec.class)?;
        let holder = unsafe { (runtime.api.class_parent)(class) };
        exact_class(runtime, holder, spec.holder)?;
        events.push(EventMetadata {
            class,
            holder,
            pool_field: declared_field(runtime, holder, pool_field(spec))?,
            shape: None,
        });
    }
    Ok(Metadata {
        runtime_handle: runtime.handle as usize,
        domain: unsafe { (runtime.api.domain)() } as usize,
        image,
        events: events
            .try_into()
            .map_err(|_| "Invalid load-guard metadata count")?,
    })
}
fn metadata(runtime: &Runtime) -> Result<Metadata, String> {
    let domain = unsafe { (runtime.api.domain)() } as usize;
    if domain == 0 {
        return Err("Managed load-guard domain is unavailable".into());
    }
    let cached = CACHE.with(|cache| *cache.borrow());
    if let Some(value) = cached
        .filter(|value| value.runtime_handle == runtime.handle as usize && value.domain == domain)
    {
        return Ok(value);
    }
    let value = resolve_metadata(runtime)?;
    CACHE.with(|cache| *cache.borrow_mut() = Some(value));
    Ok(value)
}
fn pool_metadata(runtime: &Runtime, pool: P, spec: EventSpec) -> Result<PoolMetadata, String> {
    let class = unsafe { (runtime.api.object_class)(pool) };
    exact_class(runtime, class, spec.pool)?;
    let free_list = declared_field(runtime, class, FREE_LIST)?;
    let list = unsafe { (runtime.api.field_object)(free_list, pool) };
    if list.is_null() {
        return Err("Load-guard free list is unavailable".into());
    }
    let list_class = unsafe { (runtime.api.object_class)(list) };
    exact_class(runtime, list_class, LIST)?;
    Ok(PoolMetadata {
        class,
        free_list,
        max_size: declared_field(runtime, class, MAX_SIZE)?,
        alive: declared_field(runtime, class, ALIVE)?,
        destroyed: declared_field(runtime, class, DESTROYED)?,
        list_class,
        size: declared_field(runtime, list_class, SIZE)?,
        version: declared_field(runtime, list_class, VERSION)?,
    })
}
fn int_field(runtime: &mut Runtime, field: P, object: P) -> Result<i32, String> {
    let value = unsafe { (runtime.api.field_object)(field, object) };
    if value.is_null()
        || runtime.class_name(unsafe { (runtime.api.object_class)(value) }) != "System.Int32"
    {
        return Err("Load-guard counter is not an Int32".into());
    }
    runtime
        .value(value)
        .as_i64()
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| "Load-guard counter is malformed".into())
}
struct LivePool {
    pool: P,
    list: P,
}
struct Live {
    stamp: LoadStamp,
    objects: Vec<Option<LivePool>>,
}
fn sample(runtime: &mut Runtime, metadata: &mut Metadata) -> Result<Live, String> {
    if unsafe { text((runtime.api.image_name)(metadata.image)) } != EVENT_IMAGE {
        return Err("Load-guard metadata image changed".into());
    }
    let mut pools = Vec::with_capacity(EVENTS.len());
    let mut objects = Vec::with_capacity(EVENTS.len());
    for (meta, spec) in metadata.events.iter_mut().zip(EVENTS) {
        exact_class(runtime, meta.class, spec.class)?;
        exact_class(runtime, meta.holder, spec.holder)?;
        if unsafe { (runtime.api.class_parent)(meta.class) } != meta.holder {
            return Err("Load-guard declaring parent changed".into());
        }
        if !unsafe { (runtime.api.class_inited)(meta.holder) } {
            // No static field read: that could initialize a previously absent
            // generic pool. Metadata lookup above never invokes a cctor.
            pools.push(EventStamp {
                event: spec.class,
                pool: None,
            });
            objects.push(None);
            continue;
        }
        let pool = unsafe { (runtime.api.field_object)(meta.pool_field, ptr::null_mut()) };
        if pool.is_null() {
            return Err("An initialized load pool is null".into());
        }
        let shape = match meta.shape {
            Some(shape) => shape,
            None => {
                let shape = pool_metadata(runtime, pool, spec)?;
                meta.shape = Some(shape);
                shape
            }
        };
        if unsafe { (runtime.api.object_class)(pool) } != shape.class {
            return Err("Load-guard pool class changed".into());
        }
        let list = unsafe { (runtime.api.field_object)(shape.free_list, pool) };
        if list.is_null() || unsafe { (runtime.api.object_class)(list) } != shape.list_class {
            return Err("Load-guard free-list class changed".into());
        }
        let stamp = PoolStamp {
            pool_identity: pool as usize,
            list_identity: list as usize,
            free_list_version: int_field(runtime, shape.version, list)?,
            free_list_size: int_field(runtime, shape.size, list)?,
            num_alive: int_field(runtime, shape.alive, pool)?,
            num_destroyed: int_field(runtime, shape.destroyed, pool)?,
            max_size: int_field(runtime, shape.max_size, pool)?,
        };
        stamp.validate()?;
        pools.push(EventStamp {
            event: spec.class,
            pool: Some(stamp),
        });
        objects.push(Some(LivePool { pool, list }));
    }
    let stamp = LoadStamp { pools };
    stamp.validate()?;
    Ok(Live { stamp, objects })
}
fn live(runtime: &mut Runtime) -> Result<Live, String> {
    require_main(runtime)?;
    let mut metadata = metadata(runtime)?;
    let first = sample(runtime, &mut metadata)?;
    let second = sample(runtime, &mut metadata)?;
    if first.stamp != second.stamp {
        return Err("Load guard changed during its passive read".into());
    }
    CACHE.with(|cache| *cache.borrow_mut() = Some(metadata));
    Ok(second)
}
pub(super) fn read(runtime: &mut Runtime) -> Result<LoadStamp, String> {
    Ok(live(runtime)?.stamp)
}

#[derive(Debug)]
struct Handles {
    pool: usize,
    list: usize,
}
/// Pinned strong handles belong to MainRuntime and are released by its Drop
/// while attached. No callback or separate-thread destructor is introduced.
#[derive(Debug)]
pub(super) struct PinnedLoadGuard {
    baseline: LoadStamp,
    handles: Vec<Option<Handles>>,
}

/// Non-serialized passive bridge between a retained main-thread load stamp
///and the native owner callback. Metadata/counters are copied, never queried
///through an IL2CPP/UI function from the native thread. Each holder's init
///state is watched, including the previously absent pools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NativeLoadWatch {
    assembly_base: u64,
    holders: Vec<NativeHolder>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct NativeHolder {
    class: u64,
    field: u64,
    pool: Option<NativePool>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct NativePool {
    stamp: PoolStamp,
    pool_class: u64,
    list_class: u64,
}

const LOAD_ADMITTED: u8 = 1;
const LOAD_RETIRED: u8 = 2;
const LOAD_LEASE_LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug)]
struct LoadLeaseState {
    flags: AtomicU8,
    expires: Instant,
}
impl LoadLeaseState {
    fn retire(&self) {
        // Shares the admission CAS's atomic modification order. If main sees
        // ADMITTED here, its Acquire also observes the earlier engine Permit
        // acquisition before main checks IN_FLIGHT and considers unpinning.
        self.flags.fetch_or(LOAD_RETIRED, Ordering::AcqRel);
    }
    fn check_deadline(&self, now: Instant) -> Result<(), String> {
        if now >= self.expires {
            self.retire();
            return Err("The pinned main-thread handoff lease expired".into());
        }
        Ok(())
    }
    fn admit(self: &Arc<Self>, now: Instant) -> Result<LoadAdmissionToken, String> {
        self.check_deadline(now)?;
        self.flags
            .compare_exchange(0, LOAD_ADMITTED, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "The pinned handoff lease is retired or already admitted")?;
        Ok(LoadAdmissionToken {
            state: Arc::clone(self),
        })
    }
}

#[derive(Debug)]
struct LoadAdmissionToken {
    state: Arc<LoadLeaseState>,
}
impl LoadAdmissionToken {
    fn check(&self, now: Instant) -> Result<(), String> {
        self.state.check_deadline(now)?;
        if self.state.flags.load(Ordering::Acquire) != LOAD_ADMITTED {
            return Err("The pinned main-thread handoff was retired before native use".into());
        }
        Ok(())
    }
}
impl Drop for LoadAdmissionToken {
    fn drop(&mut self) {
        // Clear only this callback's admission. Retirement is permanent, so
        // late/cancelled callbacks cannot resurrect a cleaned main owner.
        self.state
            .flags
            .fetch_and(!LOAD_ADMITTED, Ordering::Release);
    }
}

/// Main-owned handoff lifetime. Clones share one retirement and
/// absolute deadline; a copied watch cannot revive a cancelled request. The
/// main owner retires it BEFORE deciding whether engine pins can be released.
/// The copied watch's equality remains independent of this local authority.
#[derive(Clone, Debug)]
pub(crate) struct NativeLoadLease {
    watch: NativeLoadWatch,
    state: Arc<LoadLeaseState>,
}
impl NativeLoadLease {
    pub(super) fn new(watch: NativeLoadWatch, expires: Instant) -> Result<Self, String> {
        let now = Instant::now();
        if expires
            .checked_duration_since(now)
            .is_none_or(|remaining| remaining.is_zero() || remaining > LOAD_LEASE_LIMIT)
        {
            return Err(
                "The pinned handoff deadline is missing, expired or outside its bound".into(),
            );
        }
        Ok(Self {
            watch,
            state: Arc::new(LoadLeaseState {
                flags: AtomicU8::new(0),
                expires,
            }),
        })
    }
    pub(crate) fn retire(&self) {
        self.state.retire();
    }
    pub(crate) fn admit(&self) -> Result<NativeLoadAdmission, String> {
        let token = self.state.admit(Instant::now())?;
        // No pool/class read is allowed until this same atomic admission won.
        // A retirement racing afterwards keeps pins via the busy permit and
        // is detected again before/after bounded watch reads and each write.
        Ok(NativeLoadAdmission {
            watch: self.watch.clone(),
            token,
        })
    }
}

/// Owned by one EngineScope, never serialized or borrowed as a new main lease.
pub(crate) struct NativeLoadAdmission {
    watch: NativeLoadWatch,
    token: LoadAdmissionToken,
}
impl NativeLoadAdmission {
    pub(crate) fn check_live(&self) -> Result<(), String> {
        self.token.check(Instant::now())
    }
    pub(crate) fn check(&self, scope: &mut crate::engine_queue::EngineScope) -> Result<(), String> {
        self.check_live()?;
        self.watch.check(scope)?;
        self.check_live()
    }
}
impl NativeLoadWatch {
    #[cfg(test)]
    pub(super) fn unverified_fixture() -> Self {
        // Shape-only DTO regression fixtures never invoke a native callback.
        //This intentionally fails check() and grants no engine authority.
        Self {
            assembly_base: 0,
            holders: Vec::new(),
        }
    }
    pub(crate) fn check(&self, scope: &mut crate::engine_queue::EngineScope) -> Result<(), String> {
        use crate::native_access::add;
        scope.check_idle()?;
        let memory = scope.memory();
        // Whole exact GameAssembly bodies prove the read-only layouts:
        //class_is_inited +135 halfword.bit8; FieldInfo.parent10/offset18;
        //field_get_value_object's ordinary static path class.staticFieldsb8.
        for (relative, size, expected) in [
            (
                0x6e2664,
                16,
                "644f4804f9304defe84163b8e6a1f6aefe839e8bea0678be64786a882c070f14",
            ),
            (
                0x72a8f4,
                8,
                "dfb556a413c8bda5332942d0202e8d5f1e52f45158aec3676294cf11ad5909cb",
            ),
            (
                0x74d660,
                8,
                "72cf6eb022c5e5f145940cf2149f14f2ad5fdd48345001e310a847928bf84635",
            ),
            (
                0x74d94c,
                424,
                "934ac4a2b5347639018ffcabce8ae211b424ab7e5aacc8e981a246bee4892860",
            ),
        ] {
            let address = add(self.assembly_base, relative)?;
            memory.executable(address, size)?;
            if format!("{:x}", Sha256::digest(memory.bytes(address, size)?)) != expected {
                return Err("Pinned passive managed load-counter layout changed".into());
            }
        }
        if self.holders.len() != EVENTS.len() {
            return Err("Incomplete native load transition watch".into());
        }
        // Sample the whole transition baseline twice. A Get/Return between
        //individual fields must not masquerade as the old settled tuple.
        for _ in 0..2 {
            for holder in &self.holders {
                if holder.class == 0
                    || !holder.class.is_multiple_of(8)
                    || holder.field == 0
                    || !holder.field.is_multiple_of(8)
                    || memory.u64(add(holder.field, 0x10)?)? != holder.class
                    || memory.i32(add(holder.field, 0x18)?)? != 0
                    || (memory.u8(add(holder.class, 0x136)?)? & 1 != 0) != holder.pool.is_some()
                {
                    return Err(
                        "A loading/new-game/quit event holder changed before native use".into(),
                    );
                }
                if let Some(pool) = &holder.pool {
                    let fields = memory.u64(add(holder.class, 0xb8)?)?;
                    if fields == 0
                        || !fields.is_multiple_of(8)
                        || memory.u64(fields)? != pool.stamp.pool_identity as u64
                        || memory.u64(pool.stamp.pool_identity as u64)? != pool.pool_class
                        || memory.u64(pool.stamp.list_identity as u64)? != pool.list_class
                        || memory.u64(add(pool.stamp.pool_identity as u64, 0x10)?)?
                            != pool.stamp.list_identity as u64
                    {
                        return Err("A retained loading pool/list changed before native use".into());
                    }
                    let actual = PoolStamp {
                        pool_identity: pool.stamp.pool_identity,
                        list_identity: pool.stamp.list_identity,
                        free_list_version: memory
                            .i32(add(pool.stamp.list_identity as u64, 0x1c)?)?,
                        free_list_size: memory.i32(add(pool.stamp.list_identity as u64, 0x18)?)?,
                        num_alive: memory.i32(add(pool.stamp.pool_identity as u64, 0x2c)?)?,
                        num_destroyed: memory.i32(add(pool.stamp.pool_identity as u64, 0x30)?)?,
                        max_size: memory.i32(add(pool.stamp.pool_identity as u64, 0x28)?)?,
                    };
                    actual.validate()?;
                    if actual != pool.stamp {
                        return Err(
                            "A loading/new-game/quit transition occurred before native use".into(),
                        );
                    }
                }
            }
        }
        scope.check_idle()
    }
}
fn check_targets(
    baseline: &LoadStamp,
    expected: &LoadStamp,
    current: &LoadStamp,
    targets: &[Option<(usize, usize)>],
) -> Result<(), String> {
    baseline.validate()?;
    current.validate()?;
    if baseline != expected || baseline != current || targets.len() != EVENTS.len() {
        return Err("The load-event transition stamp changed".into());
    }
    for (stamp, target) in current.pools.iter().zip(targets) {
        match (&stamp.pool, target) {
            (None, None) => {}
            (Some(pool), Some((p, l))) if pool.pool_identity == *p && pool.list_identity == *l => {}
            _ => return Err("A retained load pool/list target changed".into()),
        }
    }
    Ok(())
}
impl PinnedLoadGuard {
    pub(super) fn native_watch(
        &self,
        runtime: &mut MainRuntime,
        expected: &LoadStamp,
    ) -> Result<NativeLoadWatch, String> {
        self.check(runtime, expected)?;
        let metadata = metadata(&runtime.runtime)?;
        let mut holders = Vec::with_capacity(EVENTS.len());
        for (event, stamp) in metadata.events.iter().zip(&self.baseline.pools) {
            let pool = if let Some(stamp) = &stamp.pool {
                let shape = event
                    .shape
                    .ok_or("Missing retained loading pool/list shape")?;
                Some(NativePool {
                    stamp: stamp.clone(),
                    pool_class: shape.class as usize as u64,
                    list_class: shape.list_class as usize as u64,
                })
            } else {
                None
            };
            holders.push(NativeHolder {
                class: event.holder as usize as u64,
                field: event.pool_field as usize as u64,
                pool,
            });
        }
        self.check(runtime, expected)?;
        Ok(NativeLoadWatch {
            assembly_base: (runtime.runtime.api.class_inited as usize as u64)
                .checked_sub(0x6e2664)
                .ok_or("Invalid passive load-guard image base")?,
            holders,
        })
    }
    pub(super) fn check(
        &self,
        runtime: &mut MainRuntime,
        expected: &LoadStamp,
    ) -> Result<(), String> {
        runtime.require_main()?;
        let current = read(&mut runtime.runtime)?;
        let targets = self
            .handles
            .iter()
            .map(|handles| {
                handles
                    .as_ref()
                    .map(|handles| {
                        Ok((
                            runtime.object(handles.pool)? as usize,
                            runtime.object(handles.list)? as usize,
                        ))
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>, String>>()?;
        check_targets(&self.baseline, expected, &current, &targets)
    }
}
fn release(runtime: &mut MainRuntime, handles: &[Option<Handles>]) -> Result<(), String> {
    let mut failure = None;
    for handles in handles.iter().flatten() {
        for handle in [handles.pool, handles.list] {
            if let Err(error) = runtime.release(handle) {
                failure.get_or_insert(error);
            }
        }
    }
    failure.map_or(Ok(()), Err)
}
pub(super) fn pin(
    runtime: &mut MainRuntime,
    expected: &LoadStamp,
) -> Result<PinnedLoadGuard, String> {
    runtime.require_main()?;
    expected.validate()?;
    let current = live(&mut runtime.runtime)?;
    if current.stamp != *expected {
        return Err("Load pools changed before retention".into());
    }
    let mut handles = Vec::with_capacity(EVENTS.len());
    let setup: Result<(), String> = (|| {
        for object in current.objects {
            if let Some(object) = object {
                let pool = runtime.retain_pinned(object.pool)?;
                let list = match runtime.retain_pinned(object.list) {
                    Ok(handle) => handle,
                    Err(error) => {
                        runtime.release(pool)?;
                        return Err(error);
                    }
                };
                handles.push(Some(Handles { pool, list }));
            } else {
                handles.push(None);
            }
        }
        Ok(())
    })();
    if let Err(error) = setup {
        release(runtime, &handles)?;
        return Err(error);
    }
    let guard = PinnedLoadGuard {
        baseline: expected.clone(),
        handles,
    };
    if let Err(error) = guard.check(runtime, expected) {
        release(runtime, &guard.handles)?;
        return Err(error);
    }
    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pool() -> PoolStamp {
        PoolStamp {
            pool_identity: 0x1000,
            list_identity: 0x2000,
            free_list_version: 12,
            free_list_size: 4,
            num_alive: 0,
            num_destroyed: 0,
            max_size: 64,
        }
    }
    fn ready() -> LoadStamp {
        LoadStamp {
            pools: EVENTS
                .into_iter()
                .enumerate()
                .map(|(index, spec)| EventStamp {
                    event: spec.class,
                    pool: (index == 0).then(pool),
                })
                .collect(),
        }
    }
    fn targets(stamp: &LoadStamp) -> Vec<Option<(usize, usize)>> {
        stamp
            .pools
            .iter()
            .map(|stamp| {
                stamp
                    .pool
                    .as_ref()
                    .map(|pool| (pool.pool_identity, pool.list_identity))
            })
            .collect()
    }
    #[test]
    fn a_stable_load_or_new_game_pool_with_optional_absence_is_ready() {
        let mut stamp = ready();
        assert!(check_targets(&stamp, &stamp, &stamp, &targets(&stamp)).is_ok());
        stamp.pools[0].pool = None;
        stamp.pools[1].pool = Some(pool());
        assert!(check_targets(&stamp, &stamp, &stamp, &targets(&stamp)).is_ok());
        stamp.pools[1].pool = None;
        stamp.pools[4].pool = Some(pool());
        assert!(stamp.validate().is_err());
    }
    #[test]
    fn changes_or_absent_to_present_in_each_of_five_pools_invalidate_capture() {
        let stamp = ready();
        for index in 0..EVENTS.len() {
            let mut changed = stamp.clone();
            changed.pools[index].pool = Some(PoolStamp {
                free_list_version: 14,
                ..pool()
            });
            assert!(check_targets(&stamp, &stamp, &changed, &targets(&changed)).is_err());
            let mut present = stamp.clone();
            present.pools[index].pool = Some(pool());
            let mut active = present.clone();
            active.pools[index].pool.as_mut().unwrap().num_alive = 1;
            assert!(check_targets(&present, &present, &active, &targets(&active)).is_err());
            let mut changed = present.clone();
            changed.pools[index].pool.as_mut().unwrap().num_destroyed += 1;
            assert!(check_targets(&present, &present, &changed, &targets(&changed)).is_err());
        }
    }
    #[test]
    fn retained_handle_targets_prevent_pointer_aba_and_baseline_replacement() {
        let stamp = ready();
        let mut wrong = targets(&stamp);
        wrong[0] = Some((0x3000, 0x2000));
        assert!(check_targets(&stamp, &stamp, &stamp, &wrong).is_err());
        wrong[0] = Some((0x1000, 0x4000));
        assert!(check_targets(&stamp, &stamp, &stamp, &wrong).is_err());
        wrong = targets(&stamp);
        wrong[1] = Some((0x1000, 0x2000));
        assert!(check_targets(&stamp, &stamp, &stamp, &wrong).is_err());
        let mut changed = stamp.clone();
        changed.pools[0].pool.as_mut().unwrap().free_list_version += 1;
        assert!(check_targets(&stamp, &changed, &changed, &targets(&changed)).is_err());
    }
    #[test]
    fn negative_near_wrap_null_or_inconsistent_counters_fail_closed() {
        let stamp = pool();
        for changed in [
            PoolStamp {
                free_list_version: -1,
                ..stamp.clone()
            },
            PoolStamp {
                free_list_version: COUNTER_LIMIT,
                ..stamp.clone()
            },
            PoolStamp {
                free_list_size: -1,
                ..stamp.clone()
            },
            PoolStamp {
                num_alive: -1,
                ..stamp.clone()
            },
            PoolStamp {
                num_destroyed: -1,
                ..stamp.clone()
            },
            PoolStamp {
                num_destroyed: i32::MAX,
                ..stamp.clone()
            },
            PoolStamp {
                max_size: 3,
                ..stamp.clone()
            },
            PoolStamp {
                pool_identity: 0,
                ..stamp.clone()
            },
        ] {
            assert!(changed.validate().is_err());
        }
    }
    #[test]
    fn shifted_wrong_static_generic_and_counter_layouts_are_rejected() {
        for event in EVENTS {
            let spec = pool_field(event);
            assert!(field_shape(spec, event.pool, 0x31, 0).is_ok());
            assert!(field_shape(spec, event.pool, 0x21, 0).is_err());
            assert!(field_shape(spec, "SI.Core.Pool<FM.UI.OtherEvent>", 0x31, 0).is_err());
        }
        for spec in [FREE_LIST, MAX_SIZE, ALIVE, DESTROYED, SIZE, VERSION] {
            let flags = spec.exact_flags.unwrap_or(1);
            assert!(field_shape(spec, spec.kind, flags, spec.offset).is_ok());
            assert!(field_shape(spec, spec.kind, flags, spec.offset + 4).is_err());
            assert!(field_shape(spec, spec.kind, flags | 0x10, spec.offset).is_err());
            assert!(field_shape(spec, "System.Int64", flags, spec.offset).is_err());
        }
    }

    fn scalar_state(expires: Instant) -> Arc<LoadLeaseState> {
        Arc::new(LoadLeaseState {
            flags: AtomicU8::new(0),
            expires,
        })
    }

    #[test]
    fn scalar_retirement_closes_the_handoff_gap_and_never_revives_after_admission_drop() {
        let now = Instant::now();
        let queued = scalar_state(now + Duration::from_secs(60));
        queued.retire(); // Main cleanup wins before the queued worker binds.
        assert!(queued.admit(now).is_err());
        assert_eq!(queued.flags.load(Ordering::Acquire), LOAD_RETIRED);

        let live = scalar_state(now + Duration::from_secs(60));
        let inspection = live.admit(now).unwrap();
        assert!(inspection.check(now).is_ok());
        assert!(live.admit(now).is_err()); // No concurrent/replaced callback.
        drop(inspection);
        let apply = live.admit(now).unwrap(); // Same immutable live two-step lease.
        live.retire();
        assert!(apply.check(now).is_err());
        assert!(live.admit(now).is_err());
        drop(apply);
        assert_eq!(live.flags.load(Ordering::Acquire), LOAD_RETIRED);
        assert!(live.admit(now).is_err());
    }

    #[test]
    fn scalar_absolute_expiry_is_shared_by_all_callback_copies() {
        let now = Instant::now();
        let state = scalar_state(now + Duration::from_secs(1));
        let copy = Arc::clone(&state);
        let admitted = copy.admit(now).unwrap();
        assert!(admitted.check(now + Duration::from_secs(1)).is_err());
        drop(admitted);
        assert!(state.admit(now).is_err()); // Earlier supplied time cannot revive.
        assert!(copy.admit(now + Duration::from_secs(2)).is_err());
    }

    #[test]
    fn scalar_retire_admission_order_exposes_the_prior_busy_permit_or_rejects_entry() {
        for _ in 0..32 {
            let now = Instant::now();
            let state = scalar_state(now + Duration::from_secs(60));
            let busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let start = Arc::new(std::sync::Barrier::new(2));
            let release = Arc::new(std::sync::Barrier::new(2));
            let worker_state = Arc::clone(&state);
            let worker_busy = Arc::clone(&busy);
            let worker_start = Arc::clone(&start);
            let worker_release = Arc::clone(&release);
            let worker = std::thread::spawn(move || {
                worker_start.wait();
                worker_busy.store(true, Ordering::Release);
                let admitted = worker_state.admit(now);
                worker_release.wait();
                drop(admitted);
                worker_busy.store(false, Ordering::Release);
            });
            start.wait();
            state.retire();
            if state.flags.load(Ordering::Acquire) & LOAD_ADMITTED != 0 {
                // Main's retirement RMW acquired the winning admission, which
                // is sequenced after the actual engine permit was published.
                assert!(busy.load(Ordering::Acquire));
            }
            release.wait();
            worker.join().unwrap();
            assert!(!busy.load(Ordering::Acquire));
            assert_eq!(state.flags.load(Ordering::Acquire), LOAD_RETIRED);
            assert!(state.admit(now).is_err());
        }
    }
}
