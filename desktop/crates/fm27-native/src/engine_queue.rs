//! An additive, process-lifetime owned AUTO_REGISTER_UPDATABLE callback on the
//! pinned native APPLICATION_THREAD. The callback-list mutex protects only list
//! registration, never an external game-world write. Actual private actions run
//! after the game's normal tick and cannot call/wait for Unity/main.
//! Static authority: native-model/condition-edit-20261107/{README.md,result.json}.
use crate::{
    native_access::{add, on_pthread, NativeAccess},
    record_resolver::VerifiedNativeImage,
    runtime::{NativeLoadAdmission, NativeLoadLease},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        mpsc::{self, SyncSender},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

const APP_SLOT: u64 = 0x56a49a8;
const APP_VPTR: u64 = 0x54b1998;
const APP_TYPE: u64 = 0x54b19e8;
const APP_RTTI: u64 = 0x52dcf39;
const APP_NAME: &[u8] = b"N11game_plugin11APPLICATIONE\0";
const RUN_FLAG: u64 = 0x56c10e8;
const OWNER_THREAD: u64 = 0x56c10f0;
const REGISTER: u64 = 0x4300318;
const CALL_LIMIT: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_millis(20);
const MAX_CALLBACKS: u64 = 256;
const EBUSY: i32 = 16; // Darwin errno.h.
const PENDING: u8 = 0;
const STARTED: u8 = 1;
const FINISHED: u8 = 2;
const CANCELLED: u8 = 3;

#[link(name = "System")]
unsafe extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        queue: *mut c_void,
        context: *mut c_void,
        function: extern "C" fn(*mut c_void),
    );
    fn dispatch_after_f(
        when: u64,
        queue: *mut c_void,
        context: *mut c_void,
        function: extern "C" fn(*mut c_void),
    );
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn pthread_main_np() -> i32;
    fn pthread_mutex_trylock(mutex: *mut c_void) -> i32;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> i32;
}

struct Lifecycle {
    state: AtomicU8,
    deadline: Instant,
}

impl Lifecycle {
    fn new(deadline: Instant) -> Self {
        Self {
            state: AtomicU8::new(PENDING),
            deadline,
        }
    }

    fn try_start(&self, now: Instant) -> bool {
        if now >= self.deadline {
            self.cancel_before_start();
            return false;
        }
        self.state
            .compare_exchange(PENDING, STARTED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    fn cancel_before_start(&self) -> bool {
        self.state
            .compare_exchange(PENDING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    fn is_pending(&self) -> bool {
        self.state.load(Ordering::Acquire) == PENDING
    }

    fn finish(&self) {
        self.state.store(FINISHED, Ordering::Release);
    }
}

struct Permit;
static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
/// Includes a queued or still-running timed-out action: only dropping its
/// actual permit clears the slot. This observation grants no action permit.
pub(crate) fn busy() -> bool {
    IN_FLIGHT.load(Ordering::Acquire)
}
impl Permit {
    fn acquire() -> Result<Self, String> {
        IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "Another native engine action is still pending or running".into())
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        IN_FLIGHT.store(false, Ordering::Release);
        // Wake only immutable-ID main-queue cleanup after publishing idle.
        // No managed/native game call is allowed in this notification, and a
        // cleanup scheduling failure must never unwind from a permit's Drop.
        let _ = std::panic::catch_unwind(crate::runtime::native_engine_became_idle);
    }
}

type Task = Box<dyn FnOnce(&mut EngineScope) -> Result<Value, String> + Send>;
struct Job {
    life: Lifecycle,
    task: Mutex<Option<Task>>,
    reply: SyncSender<Result<Value, String>>,
    // A timed-out caller cannot release the single-action slot while the
    // callback is still executing an action with an unknown outcome.
    _permit: Permit,
}
static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct Installed {
    base: u64,
    app: u64,
    object: usize,
    admitted: bool,
}
static INSTALLED: OnceLock<Installed> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct World {
    game: u64,
    processing: Option<u8>,
    saving: Option<u8>,
    mode: u8,
}
impl World {
    fn observe(memory: &mut NativeAccess, base: u64) -> Result<Self, String> {
        let game = memory.u64(add(base, 0x56d48b8)?)?;
        if game != 0 && !game.is_multiple_of(8) {
            return Err("The current native game pointer is unaligned".into());
        }
        Ok(Self {
            game,
            processing: if game == 0 {
                None
            } else {
                Some(memory.u8(add(game, 0x64)?)?)
            },
            saving: if game == 0 {
                None
            } else {
                Some(memory.u8(add(game, 0x110)?)?)
            },
            mode: memory.u8(add(base, 0x56d34e0)?)?,
        })
    }

    fn idle(self) -> bool {
        self.game != 0 && self.processing == Some(0) && self.saving == Some(0)
    }
}

/// Can only be minted by our callback after verifying the live native owner
/// thread. NativeAccess is !Send/!Sync, so neither it nor this scope can escape
/// to a worker. This type has no serde/wire representation.
pub(crate) struct EngineScope {
    installed: Installed,
    memory: NativeAccess,
    world: World,
    frame: FrameIdentity,
    load_admission: Option<NativeLoadAdmission>,
}

/// Process-local callback lifetime admission only. Never a stable tactic,
/// journal, world or UI identity. No serialized input can construct this type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameIdentity(u64);
static NEXT_FRAME: AtomicU64 = AtomicU64::new(1);
impl FrameIdentity {
    fn next() -> Result<Self, String> {
        // Preserve the workspace1.90 MSRV; try_update is only stable in1.95.
        #[allow(deprecated)]
        NEXT_FRAME
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .map(Self)
            .map_err(|_| "Native callback lifetime identifier limit reached".into())
    }
}
impl EngineScope {
    fn new(installed: Installed) -> Result<Self, String> {
        let mut memory = NativeAccess::new()?;
        owner(&mut memory, installed)?;
        let world = World::observe(&mut memory, installed.base)?;
        let frame = FrameIdentity::next()?;
        memory.bind_tactic_code_frame(frame, installed.base)?;
        Ok(Self {
            installed,
            memory,
            world,
            frame,
            load_admission: None,
        })
    }

    pub(crate) fn base(&self) -> u64 {
        self.installed.base
    }

    pub(crate) fn frame_identity(&self) -> FrameIdentity {
        self.frame
    }

    pub(crate) fn memory(&mut self) -> &mut NativeAccess {
        &mut self.memory
    }

    /// Bind only an opaque watch minted from the main-owned pinned load
    /// baseline. Keep the same reader budget/deadline and forbid rebasing an
    /// existing callback onto a later stamp after a transition.
    pub(crate) fn bind_load_lease(&mut self, lease: NativeLoadLease) -> Result<(), String> {
        self.check_idle()?;
        if self.load_admission.is_some() {
            return Err("The callback already has a pinned load baseline".into());
        }
        let admission = lease.admit()?;
        admission.check(self)?;
        self.load_admission = Some(admission);
        Ok(())
    }

    /// Cheap authority check for a normal tactic's own complete load-watch
    ///rechecks. This does not recursively read a watch or change any budget.
    pub(crate) fn check_bound_load_lease(&self) -> Result<(), String> {
        self.load_admission
            .as_ref()
            .ok_or("The callback has no pinned main-thread load lease")?
            .check_live()
    }

    /// Required immediately before each closed scalar native setter/raw
    /// store. Ordinary idle reads do not invoke this watch recursively; the
    /// separately retained main owner must still keep its pinned handles live.
    pub(crate) fn check_before_scalar_write(&mut self) -> Result<(), String> {
        self.check_idle()?;
        let watch = self
            .load_admission
            .take()
            .ok_or("The scalar callback has no pinned main-thread load baseline")?;
        // check() needs this mutable scope for bounded Mach reads. Restore the
        // immutable baseline even on failure; no error can silently unbind or
        // replace it with a later stamp.
        let checked = watch.check(self);
        self.load_admission = Some(watch);
        checked?;
        self.check_idle()
    }

    /// Complete pinned normal Tempo profiles have a fixed larger read budget
    ///than scalars. This never resets consumed work or the125ms deadline, and
    ///has no serialized/caller-selected parameters.
    pub(crate) fn admit_tempo_profile_budget(&mut self) -> Result<(), String> {
        self.check_idle()?;
        self.memory.admit_tempo_profile_budget();
        Ok(())
    }

    pub(crate) fn check_idle(&mut self) -> Result<(), String> {
        self.check_scope()?;
        if !self.world.idle() {
            return Err("Native game is not in the verified idle state; wait until loading, processing and saving finish".into());
        }
        self.memory.authorize_world(
            self.installed.base,
            self.installed.app,
            self.world.game,
            self.world.mode,
        );
        Ok(())
    }

    fn check_scope(&mut self) -> Result<(), String> {
        if let Some(admission) = &self.load_admission {
            // Atomic authority only: invoking the full watch here would
            //recurse through check_idle and repeat its bounded reads.
            admission.check_live()?;
        }
        self.memory.check()?;
        owner(&mut self.memory, self.installed)?;
        if World::observe(&mut self.memory, self.installed.base)? != self.world {
            return Err(
                "Native loaded game or processing/save/mode stamp changed during the action".into(),
            );
        }
        Ok(())
    }
}

fn owner_matches(expected_app: u64, observed_app: u64, flag: u8, thread_matches: bool) -> bool {
    expected_app != 0 && observed_app == expected_app && flag == 1 && thread_matches
}

fn owner(memory: &mut NativeAccess, installed: Installed) -> Result<(), String> {
    let app = memory.u64(add(installed.base, APP_SLOT)?)?;
    let flag = memory.u8(add(installed.base, RUN_FLAG)?)?;
    let thread = memory.u64(add(installed.base, OWNER_THREAD)?)?;
    if !owner_matches(installed.app, app, flag, on_pthread(thread)) {
        return Err("Native action did not arrive on the current application owner thread".into());
    }
    verify_app(memory, installed.base, app)
}

fn verify_app(memory: &mut NativeAccess, base: u64, app: u64) -> Result<(), String> {
    if app == 0 || !app.is_multiple_of(8) {
        return Err("Native application singleton is unavailable".into());
    }
    let vptr = memory.u64(app)?;
    if vptr != add(base, APP_VPTR)?
        || memory.u64(vptr.checked_sub(16).ok_or("Invalid application vtable")?)? != 0
        || memory.u64(vptr.checked_sub(8).ok_or("Invalid application typeinfo")?)?
            != add(base, APP_TYPE)?
        || memory.u64(add(base, APP_TYPE + 8)?)? != add(base, APP_RTTI)?
        || memory.bytes(add(base, APP_RTTI)?, APP_NAME.len())? != APP_NAME
        || memory.u64(add(vptr, 0x20)?)? != add(base, 0x29b8c)?
    {
        return Err(
            "Native application class/header/typeinfo differs from the pinned profile".into(),
        );
    }
    Ok(())
}

#[repr(C)]
struct OwnedVTable {
    nondeleting: extern "C" fn(*mut OwnedUpdatable),
    deleting: extern "C" fn(*mut OwnedUpdatable),
    tick: extern "C" fn(*mut OwnedUpdatable),
}
#[repr(C)]
struct OwnedUpdatable {
    vptr: *const OwnedVTable,
}
extern "C" fn no_delete(_: *mut OwnedUpdatable) {
    // The application does not own/delete callback pointees. Keep this tiny
    // owned allocation and its code alive until process exit even on stop.
}
static VTABLE: OwnedVTable = OwnedVTable {
    nondeleting: no_delete,
    deleting: no_delete,
    tick,
};

extern "C" fn tick(object: *mut OwnedUpdatable) {
    let _ = std::panic::catch_unwind(|| tick_inner(object));
}

fn tick_inner(object: *mut OwnedUpdatable) {
    let Some(installed) = INSTALLED.get().copied() else {
        return;
    };
    if !installed.admitted || object as usize != installed.object {
        return;
    }
    let job = {
        let Ok(mut slot) = JOB.try_lock() else { return };
        slot.take()
    };
    let Some(job) = job else { return };
    if !job.life.is_pending() || Instant::now() >= job.life.deadline {
        job.life.cancel_before_start();
        let _ = job.reply.try_send(Err(
            "Native action expired before execution; no action ran".into()
        ));
        return;
    }
    let mut scope = match EngineScope::new(installed) {
        Ok(scope) => scope,
        Err(error) => {
            let _ = job.reply.try_send(Err(error));
            job.life.finish();
            return;
        }
    };
    let task = match job.task.try_lock() {
        Ok(mut task) => task.take(),
        Err(_) => None,
    };
    let Some(task) = task else {
        let _ = job
            .reply
            .try_send(Err("Native action task is unavailable".into()));
        job.life.finish();
        return;
    };
    if !job.life.try_start(Instant::now()) {
        let _ = job.reply.try_send(Err(
            "Native action was cancelled before execution; no action ran".into(),
        ));
        return;
    }
    // No queue lock, channel receive or Unity/main wait is held across task.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(&mut scope)))
        .unwrap_or_else(|_| {
            Err("Native action unwound after starting; outcome is unknown; do not retry".into())
        });
    let result = match scope.check_scope() {
        Ok(()) => result,
        Err(error) => Err(format!("Native scope could not be verified after execution; outcome is unknown; do not retry: {error}")),
    };
    let result = match result {
        Err(error) if scope.memory.has_written() => Err(format!(
            "Native data store was attempted; outcome is unknown; do not retry: {error}"
        )),
        result => result,
    };
    let _ = job.reply.try_send(result);
    job.life.finish();
}

struct InstallAttempt {
    life: Lifecycle,
    base: u64,
    image: VerifiedNativeImage,
    reply: SyncSender<Result<(), String>>,
}

fn main_queue() -> *mut c_void {
    ptr::addr_of!(_dispatch_main_q).cast_mut().cast()
}

fn post_install(attempt: Arc<InstallAttempt>, delayed: bool) {
    let context = Box::into_raw(Box::new(attempt)).cast();
    unsafe {
        if delayed {
            dispatch_after_f(
                dispatch_time(0, RETRY.as_nanos() as i64),
                main_queue(),
                context,
                install_trampoline,
            );
        } else {
            dispatch_async_f(main_queue(), context, install_trampoline);
        }
    }
}

extern "C" fn install_trampoline(context: *mut c_void) {
    let attempt = unsafe { *Box::from_raw(context.cast::<Arc<InstallAttempt>>()) };
    let result =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| install_on_main(&attempt)))
            .unwrap_or_else(|_| Err("Owned native callback installation unwound".into()));
    match result {
        Ok(false) => post_install(attempt, true),
        result => {
            let _ = attempt.reply.try_send(result.map(|_| ()));
            attempt.life.finish();
        }
    }
}

struct RecursiveLock {
    mutex: *mut c_void,
}
impl RecursiveLock {
    fn acquire(memory: &mut NativeAccess, app: u64) -> Result<Option<Self>, String> {
        let address = add(app, 0x30)?;
        memory.writable(address, 64)?; // Darwin arm64 pthread_mutex_t: 8+56.
        let mutex = address as usize as *mut c_void;
        let first = unsafe { pthread_mutex_trylock(mutex) };
        if first == EBUSY {
            return Ok(None);
        }
        if first != 0 {
            return Err("Native callback list mutex trylock failed".into());
        }
        let second = unsafe { pthread_mutex_trylock(mutex) };
        if second != 0 {
            let _ = unsafe { pthread_mutex_unlock(mutex) };
            return Err("Native callback list mutex did not prove recursive behavior".into());
        }
        if unsafe { pthread_mutex_unlock(mutex) } != 0 {
            let _ = unsafe { pthread_mutex_unlock(mutex) };
            return Err("Native callback recursive mutex balancing failed".into());
        }
        Ok(Some(Self { mutex }))
    }
}
impl Drop for RecursiveLock {
    fn drop(&mut self) {
        let _ = unsafe { pthread_mutex_unlock(self.mutex) };
    }
}

fn verify_code(memory: &mut NativeAccess, base: u64) -> Result<(), String> {
    for (rva, size, expected) in [
        (
            REGISTER,
            132usize,
            "23de650793e6740b28f1be3e64398b3ddfbe93c7c38242e169eac1563322158f",
        ),
        (
            0x430039c,
            340,
            "6963e6ddaae6012fffdb23ee31e1325b3d785283bfcde69334bbeb83764ff06a",
        ),
        (
            0x42fff18,
            460,
            "a1592e5697eebc4b8b9e62e7aa1295c8d82518d485aafbf36962e68e4c36f040",
        ),
        (
            0x4300768,
            1072,
            "c3543cde9ba21f4b5c3a22a6283b8f87459c7c15965787bab4a2ce2b2534f4d0",
        ),
    ] {
        let address = add(base, rva)?;
        memory.executable(address, size)?;
        if format!("{:x}", Sha256::digest(memory.bytes(address, size)?)) != expected {
            return Err(
                "Native callback lifecycle code differs from its original pinned bytes".into(),
            );
        }
    }
    Ok(())
}

fn install_on_main(attempt: &InstallAttempt) -> Result<bool, String> {
    if unsafe { pthread_main_np() } != 1 {
        return Err("Native callback registration did not run on AppKit main".into());
    }
    if !attempt.life.is_pending() || Instant::now() >= attempt.life.deadline {
        attempt.life.cancel_before_start();
        return Err("Native callback registration expired before execution".into());
    }
    if let Some(installed) = INSTALLED.get() {
        return checked_install(*installed, attempt.base).map(|_| true);
    }
    attempt.image.unchanged()?;
    let mut memory = NativeAccess::new()?;
    let base = attempt.base;
    let app = memory.u64(add(base, APP_SLOT)?)?;
    if app == 0 || memory.u8(add(base, RUN_FLAG)?)? != 1 {
        return Ok(false);
    }
    verify_app(&mut memory, base, app)?;
    verify_code(&mut memory, base)?;
    let Some(_lock) = RecursiveLock::acquire(&mut memory, app)? else {
        return Ok(false);
    };
    if memory.u64(add(base, APP_SLOT)?)? != app {
        return Err("Native application changed before callback registration".into());
    }
    verify_app(&mut memory, base, app)?;
    let begin = memory.u64(add(app, 0x18)?)?;
    let end = memory.u64(add(app, 0x20)?)?;
    let capacity = memory.u64(add(app, 0x28)?)?;
    let count = callback_capacity(begin, end, capacity)?;
    let prefix = if count == 0 {
        Vec::new()
    } else {
        memory.bytes(begin, count as usize * 8)?
    };
    if !attempt.life.try_start(Instant::now()) {
        return Err("Native callback registration was cancelled before execution".into());
    }
    // The proved spare-capacity push path cannot allocate. Base registration
    // briefly installs a pure-virtual vptr, so the outer recursive list lock
    // must remain held until ONLY our object's final vptr is installed.
    let object = Box::into_raw(Box::new(OwnedUpdatable { vptr: &VTABLE }));
    let constructor: unsafe extern "C" fn(*mut OwnedUpdatable) -> *mut OwnedUpdatable =
        unsafe { std::mem::transmute(add(base, REGISTER)? as usize) };
    let returned = unsafe { constructor(object) };
    unsafe { (*object).vptr = &VTABLE };
    let postcheck = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Ok::<_, String>(
            returned == object
                && memory.u64(add(base, APP_SLOT)?)? == app
                && memory.u64(add(app, 0x18)?)? == begin
                && memory.u64(add(app, 0x20)?)? == add(end, 8)?
                && memory.u64(add(app, 0x28)?)? == capacity
                && memory.u64(end)? == object as usize as u64
                && (prefix.is_empty() || memory.bytes(begin, prefix.len())? == prefix),
        )
    }))
    .unwrap_or_else(|_| Err("Owned callback postcheck unwound".into()));
    let admitted = matches!(postcheck, Ok(true));
    let installed = Installed {
        base,
        app,
        object: object as usize,
        admitted,
    };
    // Even a rejected postcheck retains a safe no-op callback/vptr/code for
    // process lifetime; never free a possibly registered pointee or retry it.
    let _ = INSTALLED.set(installed);
    postcheck?;
    checked_install(installed, base)?;
    Ok(true)
}

fn callback_capacity(begin: u64, end: u64, capacity: u64) -> Result<u64, String> {
    if begin == 0
        || !begin.is_multiple_of(8)
        || !end.is_multiple_of(8)
        || !capacity.is_multiple_of(8)
        || end < begin
        || capacity < end
        || (end - begin) / 8 > MAX_CALLBACKS
        || (capacity - begin) / 8 > MAX_CALLBACKS
        || add(end, 8)? > capacity
    {
        return Err(
            "Native callback vector lacks a bounded verified spare slot; registration denied"
                .into(),
        );
    }
    Ok((end - begin) / 8)
}

fn checked_install(installed: Installed, base: u64) -> Result<(), String> {
    if !installed.admitted || installed.base != base {
        return Err("The native callback registration was rejected or belongs to another loaded image; no retry".into());
    }
    Ok(())
}

fn ensure_installed(image: VerifiedNativeImage, base: u64) -> Result<(), String> {
    if let Some(installed) = INSTALLED.get().copied() {
        return checked_install(installed, base);
    }
    let (reply, receiver) = mpsc::sync_channel(1);
    let attempt = Arc::new(InstallAttempt {
        life: Lifecycle::new(Instant::now() + CALL_LIMIT),
        base,
        image,
        reply,
    });
    post_install(attempt.clone(), false);
    match receiver.recv_timeout(CALL_LIMIT) {
        Ok(result) => result,
        Err(_) => {
            if let Ok(result) = receiver.try_recv() {
                return result;
            }
            let before_start = attempt.life.cancel_before_start();
            Err(if before_start {
                "Native callback installation timed out before execution"
            } else {
                "Native callback installation did not finish in time; its owned process-lifetime state must be inspected before reuse"
            }.into())
        }
    }
}

/// Internal Rust actions only. No method/address/closure can be supplied over
/// the protocol. Main/native callbacks must never block waiting on themselves.
pub(crate) fn call(
    image: VerifiedNativeImage,
    task: impl FnOnce(&mut EngineScope) -> Result<Value, String> + Send + 'static,
) -> Result<Value, String> {
    if !cfg!(target_arch = "aarch64") || unsafe { pthread_main_np() } == 1 {
        return Err("Native engine actions require an off-main ARM64 coordinator".into());
    }
    let permit = Permit::acquire()?;
    image.unchanged()?;
    let base = image.loaded_base()?;
    let mut coordinator_check = NativeAccess::new()?;
    if coordinator_check.u8(add(base, RUN_FLAG)?)? == 1
        && on_pthread(coordinator_check.u64(add(base, OWNER_THREAD)?)?)
    {
        return Err("A native engine owner callback cannot block waiting on its own queue".into());
    }
    ensure_installed(image.clone(), base)?;
    let (reply, receiver) = mpsc::sync_channel(1);
    let job = Arc::new(Job {
        life: Lifecycle::new(Instant::now() + CALL_LIMIT),
        task: Mutex::new(Some(Box::new(task))),
        reply,
        _permit: permit,
    });
    {
        let mut slot = JOB.lock().map_err(|_| "Native engine queue is poisoned")?;
        if slot.is_some() {
            return Err("Native engine queue still contains an earlier action".into());
        }
        *slot = Some(job.clone());
    }
    let result = match receiver.recv_timeout(CALL_LIMIT) {
        Ok(result) => result,
        Err(_) => {
            if let Ok(result) = receiver.try_recv() {
                result
            } else if job.life.cancel_before_start() {
                if let Ok(mut slot) = JOB.lock() {
                    if slot
                        .as_ref()
                        .is_some_and(|pending| Arc::ptr_eq(pending, &job))
                    {
                        slot.take();
                    }
                }
                Err("Native engine action expired before execution; no action ran".into())
            } else {
                Err("Native engine action timed out after starting; outcome is unknown; do not retry".into())
            }
        }
    };
    image.unchanged().map_err(|error| {
        format!("Native image could not be verified after the action; outcome is unknown: {error}")
    })?;
    result
}

/// The first fixed diagnostic is read-only even when idle eligibility fails.
/// It attests callback delivery/thread identity, not a verified gameplay edit.
pub(crate) fn proof(image: VerifiedNativeImage) -> Result<Value, String> {
    call(image, |scope| {
        let eligible = scope.check_idle().is_ok();
        Ok(json!({"nativeOwnerThreadVerified":true,"readOnly":true,
            "gameLoaded":scope.world.game!=0,"gameProcessingState":scope.world.processing,
            "nativeSaveState":scope.world.saving,"databaseMode":scope.world.mode,
            "eligibleForDataEdits":eligible,"gameplayWriteVerified":false}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_lifetime_seals_never_alias_a_later_callback() {
        let first = FrameIdentity::next().unwrap();
        let second = FrameIdentity::next().unwrap();
        assert_eq!(first, first);
        assert_ne!(first, second);
        let later = (0..64)
            .map(|_| FrameIdentity::next().unwrap())
            .collect::<Vec<_>>();
        assert!(later
            .iter()
            .all(|value| *value != first && *value != second));
        assert!(later.windows(2).all(|pair| pair[0] != pair[1]));
    }
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn expired_and_cancelled_actions_cannot_start_later() {
        let now = Instant::now();
        let expired = Lifecycle::new(now);
        assert!(!expired.try_start(now));
        assert!(!expired.try_start(now + Duration::from_secs(1)));
        let cancelled = Lifecycle::new(now + Duration::from_secs(5));
        assert!(cancelled.cancel_before_start());
        assert!(!cancelled.try_start(now));
        assert_eq!(cancelled.state.load(Ordering::Acquire), CANCELLED);
    }

    #[test]
    fn started_action_is_never_cancelled_or_executed_twice() {
        let now = Instant::now();
        let life = Lifecycle::new(now + Duration::from_secs(5));
        let executions = AtomicUsize::new(0);
        if life.try_start(now) {
            executions.fetch_add(1, Ordering::Relaxed);
        }
        assert!(!life.cancel_before_start());
        if life.try_start(now) {
            executions.fetch_add(1, Ordering::Relaxed);
        }
        life.finish();
        assert!(!life.try_start(now));
        assert_eq!(executions.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_racing_timeout_either_cancels_before_start_or_leaves_the_running_action_owned() {
        for _ in 0..32 {
            let life = Arc::new(Lifecycle::new(Instant::now() + Duration::from_secs(5)));
            let barrier = Arc::new(std::sync::Barrier::new(2));
            let worker_life = life.clone();
            let worker_barrier = barrier.clone();
            let worker = std::thread::spawn(move || {
                worker_barrier.wait();
                worker_life.try_start(Instant::now())
            });
            barrier.wait();
            let cancelled = life.cancel_before_start();
            let started = worker.join().unwrap();
            assert_ne!(cancelled, started);
            assert_eq!(
                life.state.load(Ordering::Acquire),
                if started { STARTED } else { CANCELLED }
            );
            assert!(!life.try_start(Instant::now()));
        }
    }

    #[test]
    fn the_single_action_permit_remains_owned_until_the_running_worker_drops_it() {
        let permit = Permit::acquire().unwrap();
        assert!(busy());
        assert!(Permit::acquire().is_err());
        let (release, receiver) = mpsc::sync_channel(1);
        let running = std::thread::spawn(move || {
            receiver.recv().unwrap();
            drop(permit);
        });
        assert!(Permit::acquire().is_err());
        assert!(busy());
        release.send(()).unwrap();
        running.join().unwrap();
        assert!(!busy());
        let renewed = Permit::acquire().unwrap();
        assert!(busy());
        drop(renewed);
        assert!(!busy());
    }

    #[test]
    fn callback_admission_requires_the_exact_current_app_and_owner_thread() {
        assert!(owner_matches(0x1000, 0x1000, 1, true));
        for (expected, observed, flag, thread) in [
            (0, 0, 1, true),
            (0x1000, 0x2000, 1, true),
            (0x1000, 0x1000, 0, true),
            (0x1000, 0x1000, 1, false),
            (0x1000, 0x1000, 2, true),
        ] {
            assert!(!owner_matches(expected, observed, flag, thread));
        }
    }

    #[test]
    fn registration_requires_spare_capacity_without_reallocation() {
        assert_eq!(callback_capacity(0x1000, 0x1010, 0x1020).unwrap(), 2);
        for (begin, end, capacity) in [
            (0, 0, 0),
            (0x1001, 0x1010, 0x1020),
            (0x1000, 0x1010, 0x1010),
            (0x1000, 0xff8, 0x1020),
            (0x1000, 0x1010, 0x2000),
        ] {
            assert!(callback_capacity(begin, end, capacity).is_err());
        }
    }

    #[test]
    fn native_idle_is_a_strict_known_state_not_merely_not_saving() {
        let idle = World {
            game: 0x1000,
            processing: Some(0),
            saving: Some(0),
            mode: 0,
        };
        assert!(idle.idle());
        for world in [
            World { game: 0, ..idle },
            World {
                processing: Some(1),
                ..idle
            },
            World {
                saving: Some(2),
                ..idle
            },
            World {
                saving: Some(1),
                ..idle
            },
            World {
                saving: None,
                ..idle
            },
        ] {
            assert!(!world.idle());
        }
    }
}
