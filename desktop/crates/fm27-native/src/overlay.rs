//! Owned macOS assistant panel. No hooks, game calls, or process-memory access.
//!
//! Call `start` only after the loader has verified the selected game identity.
//! The argument is the assistant's private `in-game/bridge.json` discovery file,
//! not the live adapter descriptor. AppKit/WebKit objects never leave the main
//! queue. The transport worker only sends the existing authenticated JSON-line
//! protocol to IPv4 loopback; credentials never enter the web view.
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const MAX_REQUEST: usize = 16 * 1024;
const MAX_RESPONSE: usize = 3 * 1024 * 1024;
const MAX_EVENT: usize = 512 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    protocol: u32,
    address: String,
    port: u16,
    token: String,
}

fn bounded_text(value: &str, maximum: usize) -> String {
    let mut end = value.len().min(maximum);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_owned()
}

fn read_descriptor(path: &Path) -> Result<Descriptor, String> {
    #[cfg(unix)]
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    if !path.is_absolute() {
        return Err("Asistan bağlantı yolu geçerli değil.".into());
    }
    let parent = path
        .parent()
        .ok_or("Asistan bağlantı klasörü bulunamadı.")?;
    let directory = std::fs::symlink_metadata(parent)
        .map_err(|_| "Asistan bağlantısı hazır değil. Oyunu Asistan başlatıcısından aç.")?;
    #[cfg(unix)]
    if !directory.is_dir()
        || directory.file_type().is_symlink()
        || directory.uid() != unsafe { geteuid() }
        || directory.permissions().mode() & 0o777 != 0o700
    {
        return Err("Asistan bağlantı klasörünün erişimi doğrulanamadı.".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    // O_NOFOLLOW: protect the open itself, not a racy pre-open path check.
    #[cfg(target_os = "macos")]
    options.custom_flags(0x100);
    #[cfg(target_os = "linux")]
    options.custom_flags(0x20000);
    let file = options
        .open(path)
        .map_err(|_| "Asistan bağlantısı hazır değil. Oyunu Asistan başlatıcısından aç.")?;
    let metadata = file
        .metadata()
        .map_err(|_| "Asistan bağlantısı okunamadı.")?;
    #[cfg(unix)]
    if !metadata.is_file()
        || metadata.uid() != unsafe { geteuid() }
        || metadata.permissions().mode() & 0o777 != 0o600
        || metadata.len() > 4096
    {
        return Err("Asistan bağlantı dosyasının erişimi doğrulanamadı.".into());
    }
    let mut bytes = Vec::new();
    file.take(4097)
        .read_to_end(&mut bytes)
        .map_err(|_| "Asistan bağlantısı okunamadı.")?;
    if bytes.len() > 4096 {
        return Err("Asistan bağlantı dosyası sınırı aşıldı.".into());
    }
    let descriptor: Descriptor =
        serde_json::from_slice(&bytes).map_err(|_| "Asistan bağlantı bilgisi geçerli değil.")?;
    if descriptor.protocol != 1
        || descriptor.address != "127.0.0.1"
        || descriptor.port == 0
        || descriptor.token.len() != 64
        || !descriptor.token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Asistan ve oyun içi panel sürümleri uyumlu değil.".into());
    }
    Ok(descriptor)
}

#[derive(Deserialize)]
struct Reply {
    protocol: u32,
    ok: bool,
    #[serde(default)]
    result: Value,
    error: Option<String>,
}

pub(crate) fn bridge(path: &Path, method: &'static str, params: Value) -> Result<Value, String> {
    bridge_bound(path, method, params).map(|(value, _)| value)
}

/// The non-authenticating digest identifies the one private descriptor used
/// for this successful reply. Never infer a new host from an unverified file
/// change or hand a bearer credential to the UI.
pub(crate) fn bridge_bound(
    path: &Path,
    method: &'static str,
    params: Value,
) -> Result<(Value, String), String> {
    let descriptor = read_descriptor(path)?;
    let mut bytes = serde_json::to_vec(&json!({
        "protocol":1,"token":descriptor.token,"method":method,"params":params
    }))
    .map_err(|_| "İstek hazırlanamadı.")?;
    if bytes.len() + 1 > MAX_REQUEST {
        return Err("Mesaj bağlantı sınırını aşıyor.".into());
    }
    bytes.push(b'\n');
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, descriptor.port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))
        .map_err(|_| "Asistan bağlantısına ulaşılamadı. Oyunu Asistan başlatıcısından aç.")?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .and_then(|_| stream.set_write_timeout(Some(Duration::from_secs(2))))
        .map_err(|_| "Yerel bağlantı hazırlanamadı.")?;
    stream
        .write_all(&bytes)
        .map_err(|_| "İstek iletilemedi. Bağlantı durumunu yenile.")?;
    // A timeout after write has an uncertain outcome. Never retry a mutation.
    let deadline = Instant::now()
        + if method == "tacticSnapshot" {
            Duration::from_secs(45)
        } else if matches!(
            method,
            "tacticCatalog"
                | "tacticWriteReadiness"
                | "tacticReview"
                | "reviewTacticTurn"
                | "sendTacticOnce"
                | "tacticFileCatalog"
                | "sendTacticFileOnce"
                | "reviewTacticFileTurn"
                | "exportTacticFileTurn"
                | "sendEditOnce"
                | "reviewEditTurn"
        ) {
            Duration::from_secs(30)
        } else if method == "aiStatus" {
            Duration::from_secs(15)
        } else if matches!(
            method,
            "gameEdits" | "normalTacticAction" | "staffEditAction"
        ) {
            // A confirmed write now includes one authoritative full capture.
            // Await the one receipt; an uncertain write is never resubmitted.
            // Staff returns durable Pending before its model entry, but its
            // two independently owned preflight reads also need this budget.
            Duration::from_secs(90)
        } else if matches!(method, "captureRoster" | "staffPage" | "financeTables") {
            // Native capture allows 15s of read work and 10s of owned-root
            // cleanup. Keep its receipt/persistence within this client budget.
            Duration::from_secs(45)
        } else {
            Duration::from_secs(5)
        };
    let mut response = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        if Instant::now() >= deadline {
            return Err("İsteğin sonucu doğrulanamadı. Durumun yenilenmesini bekle.".into());
        }
        let count = match stream.read(&mut buffer) {
            Ok(count) => count,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                continue;
            }
            Err(_) => return Err("Asistan yanıtı alınamadı. Durumun yenilenmesini bekle.".into()),
        };
        if count == 0 {
            return Err("Asistan bağlantısı yanıt tamamlanmadan kapandı.".into());
        }
        let newline = buffer[..count].iter().position(|b| *b == b'\n');
        let end = newline.unwrap_or(count);
        if response.len() + end > MAX_RESPONSE {
            return Err("Asistan yanıtı izin verilen boyutu aşıyor.".into());
        }
        response.extend_from_slice(&buffer[..end]);
        if newline.is_some() {
            break;
        }
    }
    let reply: Reply =
        serde_json::from_slice(&response).map_err(|_| "Asistan yanıtı okunamadı.")?;
    if reply.protocol != 1 {
        return Err("Asistan ve panel sürümleri uyumlu değil.".into());
    }
    if !reply.ok {
        return Err(bounded_text(
            reply.error.as_deref().unwrap_or("İstek tamamlanamadı."),
            1000,
        ));
    }
    Ok((reply.result, descriptor_instance(&descriptor)))
}

fn descriptor_instance(descriptor: &Descriptor) -> String {
    let mut digest = Sha256::new();
    digest.update(b"fm27-assistant-host-incarnation-v1\0");
    digest.update(descriptor.token.as_bytes());
    digest.update(descriptor.port.to_le_bytes());
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: i64,
    role: String,
    text: String,
    state: String,
    client: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Model {
    id: String,
    name: String,
    is_default: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Conversation {
    scope: String,
    club: String,
    source: String,
    captured_at: String,
    model: Option<String>,
    messages: Vec<Message>,
    busy: bool,
    live: String,
    active_turn_id: Option<i64>,
    models: Vec<Model>,
    error: Option<String>,
}

fn conversation(path: &Path) -> Result<Conversation, String> {
    let state: Conversation = serde_json::from_value(bridge(path, "state", Value::Null)?)
        .map_err(|_| "Asistanın konuşma durumu okunamadı.")?;
    if state.scope.is_empty()
        || state.scope.len() > 1024
        || !matches!(state.source.as_str(), "demo" | "manual" | "live")
        || state.models.len() > 256
    {
        return Err("Asistan durumu bu panelle uyumlu değil.".into());
    }
    Ok(state)
}

pub(crate) fn public_summary(value: &Value) -> Option<Value> {
    let source = value.get("source")?.as_str()?;
    if !matches!(source, "demo" | "manual" | "live") {
        return None;
    }
    let count = value.get("playerCount")?.as_u64()?;
    if count > 5000 {
        return None;
    }
    Some(json!({
        "club":bounded_text(value.get("club")?.as_str()?,256),
        "source":source,"playerCount":count,
        "capturedAt":bounded_text(value.get("capturedAt")?.as_str()?,64),
        "gameDate":value.get("gameDate").and_then(Value::as_str).map(|s|bounded_text(s,32)),
        "rosterRevision":value.get("rosterRevision").and_then(Value::as_str).filter(|s|!s.is_empty() && s.len()<=128 && !s.chars().any(char::is_control)),
    }))
}

fn public_state(state: &Conversation) -> Value {
    let mut budget = 128 * 1024;
    let mut messages = Vec::new();
    let mut shortened = state.messages.len() > 40;
    for message in state.messages.iter().rev().take(40) {
        if budget == 0 {
            shortened = true;
            break;
        }
        let text = bounded_text(&message.text, budget.min(16 * 1024));
        shortened |= text.len() < message.text.len();
        budget -= text.len();
        messages.push(json!({"id":message.id,"role":bounded_text(&message.role,16),
            "text":text,"state":bounded_text(&message.state,24),"client":bounded_text(&message.client,16)}));
    }
    messages.reverse();
    let live = bounded_text(&state.live, 64 * 1024);
    shortened |= live.len() < state.live.len();
    // Deliberately project known fields. Discovery credentials and arbitrary
    // future host fields cannot be forwarded accidentally to JavaScript.
    json!({"club":bounded_text(&state.club,256),"source":state.source,
        "capturedAt":bounded_text(&state.captured_at,64),"model":state.model.as_deref().map(|s|bounded_text(s,256)),
        "messages":messages,"busy":state.busy,"live":live,"activeTurnId":state.active_turn_id,
        "models":state.models.iter().take(80).filter(|m|m.id.len()<=256).map(|m|json!({"id":m.id,"name":bounded_text(&m.name,160),"isDefault":m.is_default})).collect::<Vec<_>>(),
        "error":state.error.as_deref().map(|s|bounded_text(s,1000)),"shortened":shortened})
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
enum Method {
    #[serde(rename = "state")]
    State,
    #[serde(rename = "send")]
    Send,
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(rename = "setModel")]
    SetModel,
    #[serde(rename = "captureRoster")]
    CaptureRoster,
    #[serde(rename = "rosterPage")]
    RosterPage,
    #[serde(rename = "rosterPlayer")]
    RosterPlayer,
    #[serde(rename = "gameEdits")]
    GameEdits,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "hide")]
    Hide,
}

fn action_throttled(method: Method, elapsed: Duration) -> bool {
    // The bounded worker queue serializes reads. A page refresh triggered by
    // a just-delivered snapshot must not be rejected as a repeated mutation.
    !matches!(
        method,
        Method::RosterPage | Method::RosterPlayer | Method::State | Method::GameEdits
    ) && elapsed < Duration::from_millis(150)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UiRequest {
    id: u32,
    method: Method,
    #[serde(default)]
    params: Value,
}

fn parse_request(bytes: &[u8]) -> Result<UiRequest, String> {
    if bytes.len() > MAX_REQUEST {
        return Err("Panel isteği sınırı aşıldı.".into());
    }
    let request: UiRequest =
        serde_json::from_slice(bytes).map_err(|_| "Panel isteği geçerli değil.")?;
    if request.id == 0 {
        return Err("Panel istek kimliği geçerli değil.".into());
    }
    Ok(request)
}

fn execute(path: &Path, request: &UiRequest) -> Result<Value, String> {
    // Use fresh host-owned scope/turn/model data for every explicit action.
    // The web view cannot supply an arbitrary conversation or history.
    if request.method == Method::CaptureRoster {
        bridge(path, "captureRoster", Value::Null)?;
        return Ok(Value::Null);
    }
    if request.method == Method::RosterPage {
        let params = crate::panel_roster::page_request(request.params.clone())?;
        return crate::panel_roster::project(bridge(path, "rosterPage", params)?, false);
    }
    if request.method == Method::RosterPlayer {
        let params = crate::panel_roster::player_request(request.params.clone())?;
        return crate::panel_roster::project(bridge(path, "rosterPlayer", params)?, true);
    }
    if request.method == Method::GameEdits {
        let params = crate::panel_edits::request(request.params.clone())?;
        return crate::panel_edits::project(&params, bridge(path, "gameEdits", params.clone())?);
    }
    let state = conversation(path)?;
    match request.method {
        Method::State => Ok(Value::Null),
        Method::Send => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Send {
                prompt: String,
            }
            let send: Send = serde_json::from_value(request.params.clone())
                .map_err(|_| "Mesaj geçerli değil.")?;
            if send.prompt.trim().is_empty() || send.prompt.len() > 8000 || state.busy {
                return Err(
                    "Mesaj boş olamaz; devam eden yanıt tamamlanmalı. Sınır 8.000 bayt.".into(),
                );
            }
            bridge(
                path,
                "send",
                json!({"scope":state.scope,"prompt":send.prompt}),
            )?;
            Ok(Value::Null)
        }
        Method::Cancel => {
            let id = state
                .active_turn_id
                .filter(|_| state.busy)
                .ok_or("Durdurulacak etkin yanıt bulunmuyor.")?;
            bridge(path, "cancel", json!({"turnId":id}))?;
            Ok(Value::Null)
        }
        Method::SetModel => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Selection {
                model: Option<String>,
            }
            let selection: Selection = serde_json::from_value(request.params.clone())
                .map_err(|_| "Model seçimi geçerli değil.")?;
            if state.busy
                || selection
                    .model
                    .as_ref()
                    .is_some_and(|id| id.len() > 256 || !state.models.iter().any(|m| &m.id == id))
            {
                return Err("Model bu oturumda seçilemiyor.".into());
            }
            bridge(
                path,
                "setModel",
                json!({"scope":state.scope,"model":selection.model}),
            )?;
            Ok(Value::Null)
        }
        _ => Err("Bu işlem panelden iletilemez.".into()),
    }
}

struct Shared {
    visible: AtomicBool,
    stopped: AtomicBool,
    delivery_scheduled: AtomicBool,
    delivery: Mutex<Vec<Value>>,
}

fn transport(path: PathBuf, receiver: Receiver<UiRequest>, shared: Arc<Shared>) {
    let mut last_poll = Instant::now() - POLL_INTERVAL;
    while !shared.stopped.load(Ordering::Acquire) {
        match receiver.recv_timeout(Duration::from_millis(150)) {
            Ok(request) => {
                let result = execute(&path, &request);
                match result {
                    Ok(result) => publish(
                        &shared,
                        json!({"type":"reply","id":request.id,"ok":true,"result":result}),
                    ),
                    Err(error) => publish(
                        &shared,
                        json!({"type":"reply","id":request.id,"ok":false,"error":bounded_text(&error,1000)}),
                    ),
                }
                // No mutation is retried, even when its reply was uncertain.
                last_poll = Instant::now() - POLL_INTERVAL;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if shared.visible.load(Ordering::Acquire) && last_poll.elapsed() >= POLL_INTERVAL {
            last_poll = Instant::now();
            match conversation(&path) {
                Ok(state) => {
                    let summary = bridge(&path, "summary", Value::Null)
                        .ok()
                        .as_ref()
                        .and_then(public_summary);
                    publish(
                        &shared,
                        json!({"type":"snapshot","connected":true,"state":public_state(&state),"summary":summary}),
                    );
                }
                Err(error) => publish(
                    &shared,
                    json!({"type":"snapshot","connected":false,"error":bounded_text(&error,1000)}),
                ),
            }
        }
    }
}

fn publish(shared: &Arc<Shared>, value: Value) {
    let Ok(bytes) = serde_json::to_vec(&value) else {
        return;
    };
    let value = if bytes.len() > MAX_EVENT {
        json!({"type":"snapshot","connected":false,"error":"Panel yanıt sınırı aşıldı. Konuşmayı masaüstü uygulamasından aç."})
    } else {
        value
    };
    if let Ok(mut queue) = shared.delivery.lock() {
        if value.get("type").and_then(Value::as_str) == Some("snapshot") {
            queue.retain(|v| v.get("type").and_then(Value::as_str) != Some("snapshot"));
        }
        if queue.len() >= 8 {
            queue.remove(0);
        }
        queue.push(value);
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    gui::schedule_delivery(shared.clone());
}

/// Install a hidden, process-owned panel and native menu after game verification.
/// The panel is opened only by an explicit navigation/menu/keyboard action.
pub fn start(chat_discovery_path: &Path) -> Result<(), String> {
    if !chat_discovery_path.is_absolute() {
        return Err("Asistan bağlantı yolu mutlak olmalı.".into());
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        gui::schedule(chat_discovery_path.to_path_buf());
        Ok(())
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    Err("Oyun içi panel macOS Apple Silicon gerektirir.".into())
}

/// Open the owned panel after an explicit click in the game's navigation bar.
/// Always enqueue this action: a Unity event must finish before AppKit takes
/// keyboard focus, and managed objects never cross into this callback.
pub(crate) fn open_from_navigation() {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    gui::schedule_open();
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod gui {
    use super::*;
    use std::{
        cell::RefCell,
        ffi::{c_char, c_void, CStr, CString},
        mem,
        panic::{catch_unwind, AssertUnwindSafe},
        ptr,
    };

    type Id = *mut c_void;
    type Sel = *mut c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        origin: Point,
        size: Size,
    }

    #[cfg(feature = "legacy-overlay")]
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[cfg(feature = "legacy-overlay")]
    #[link(name = "WebKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn objc_getProtocol(name: *const c_char) -> Id;
        fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
        fn objc_registerClassPair(class: Id);
        fn class_addMethod(
            class: Id,
            selector: Sel,
            implementation: *const c_void,
            types: *const c_char,
        ) -> bool;
        fn class_addProtocol(class: Id, protocol: Id) -> bool;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }
    unsafe extern "C" {
        static _dispatch_main_q: u8;
        fn dispatch_async_f(queue: Id, context: Id, function: extern "C" fn(Id));
        fn dispatch_after_f(when: u64, queue: Id, context: Id, function: extern "C" fn(Id));
        fn dispatch_time(when: u64, delta: i64) -> u64;
    }
    // Every objc_msgSend call is cast to its exact C signature. In particular,
    // CGRect/CGSize use the ARM64 aggregate ABI, never integer register guesses.
    macro_rules! msg {
        ($object:expr, $name:literal => $result:ty $(, $argument:expr => $kind:ty)*) => {{
            let call: unsafe extern "C" fn(Id, Sel $(, $kind)*) -> $result =
                mem::transmute(objc_msgSend as *const ());
            call($object, sel_registerName(concat!($name, "\0").as_ptr().cast()) $(, $argument)*)
        }};
    }
    unsafe fn class(name: &'static [u8]) -> Id {
        objc_getClass(name.as_ptr().cast())
    }
    unsafe fn main_queue() -> Id {
        ptr::addr_of!(_dispatch_main_q).cast_mut().cast()
    }
    unsafe fn text(value: &str) -> Id {
        let value = CString::new(value.replace('\0', "")).expect("NUL was removed");
        msg!(class(b"NSString\0"), "stringWithUTF8String:" => Id, value.as_ptr() => *const c_char)
    }
    unsafe fn string(object: Id, maximum: usize) -> Option<String> {
        if object.is_null() || !msg!(object, "isKindOfClass:" => bool, class(b"NSString\0") => Id) {
            return None;
        }
        if msg!(object, "length" => usize) > maximum {
            return None;
        }
        let bytes = msg!(object, "UTF8String" => *const c_char);
        if bytes.is_null() {
            return None;
        }
        let bytes = CStr::from_ptr(bytes).to_bytes();
        (bytes.len() <= maximum).then(|| String::from_utf8_lossy(bytes).into_owned())
    }
    unsafe fn pool() -> Id {
        msg!(class(b"NSAutoreleasePool\0"), "new" => Id)
    }
    unsafe fn release(object: Id) {
        if !object.is_null() {
            msg!(object, "release" => ());
        }
    }
    fn protect(action: impl FnOnce()) {
        let _ = catch_unwind(AssertUnwindSafe(action));
    }

    struct MainState {
        panel: Id,
        parent: Id,
        web: Id,
        _controller: Id,
        sender: SyncSender<UiRequest>,
        shared: Arc<Shared>,
        requested_visible: bool,
        page_ready: bool,
        latest: Option<Value>,
        last_action: Instant,
    }
    thread_local! { static MAIN: RefCell<Option<MainState>> = const { RefCell::new(None) }; }
    static STARTED: AtomicBool = AtomicBool::new(false);

    pub(super) fn schedule(path: PathBuf) {
        if STARTED.swap(true, Ordering::AcqRel) {
            return;
        }
        let init = Box::new(Init { path, attempts: 0 });
        unsafe {
            dispatch_async_f(main_queue(), Box::into_raw(init).cast(), initialize);
        }
    }
    pub(super) fn schedule_open() {
        unsafe {
            dispatch_async_f(main_queue(), ptr::null_mut(), open_requested);
        }
    }
    extern "C" fn open_requested(_: Id) {
        protect(|| {
            let should_open = MAIN.with(|cell| {
                cell.try_borrow()
                    .ok()
                    .is_some_and(|state| state.as_ref().is_some_and(|s| !s.requested_visible))
            });
            if should_open {
                toggle(ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            }
        });
    }
    struct Init {
        path: PathBuf,
        attempts: u32,
    }
    extern "C" fn initialize(context: Id) {
        protect(|| unsafe {
            let mut init = Box::from_raw(context.cast::<Init>());
            let pool = pool();
            let app = msg!(class(b"NSApplication\0"), "sharedApplication" => Id);
            let parent = find_parent(app);
            let menu = msg!(app, "mainMenu" => Id);
            if parent.is_null() || menu.is_null() {
                release(pool);
                init.attempts += 1;
                if init.attempts < 120 {
                    dispatch_after_f(
                        dispatch_time(0, 500_000_000),
                        main_queue(),
                        Box::into_raw(init).cast(),
                        initialize,
                    );
                } else {
                    STARTED.store(false, Ordering::Release);
                }
                return;
            }
            let _ = install(app, parent, menu, &init.path);
            release(pool);
        });
    }

    unsafe fn find_parent(app: Id) -> Id {
        let windows = msg!(app, "windows" => Id);
        let count = msg!(windows, "count" => usize).min(128);
        let mut best = ptr::null_mut();
        let mut area = 0.0;
        for i in 0..count {
            let window = msg!(windows, "objectAtIndex:" => Id, i => usize);
            if msg!(window, "isKindOfClass:" => bool, class(b"NSPanel\0") => Id)
                || !msg!(window, "isVisible" => bool)
                || msg!(window, "level" => isize) != 0
            {
                continue;
            }
            let frame = msg!(window, "frame" => Rect);
            let candidate = frame.size.width * frame.size.height;
            if frame.size.width >= 640.0 && frame.size.height >= 360.0 && candidate > area {
                best = window;
                area = candidate;
            }
        }
        best
    }

    unsafe fn controller_class() -> Option<Id> {
        let name = b"FM27AssistantOwnedPanelDelegateV1\0";
        if !objc_getClass(name.as_ptr().cast()).is_null() {
            return None;
        }
        let cls = objc_allocateClassPair(class(b"NSObject\0"), name.as_ptr().cast(), 0);
        if cls.is_null() {
            return None;
        }
        let methods: &[(&[u8], *const c_void, &[u8])] = &[
            (b"toggleAssistant:\0", toggle as *const c_void, b"v@:@\0"),
            (b"windowShouldClose:\0", close as *const c_void, b"B@:@\0"),
            (
                b"userContentController:didReceiveScriptMessage:\0",
                script_message as *const c_void,
                b"v@:@@\0",
            ),
            (
                b"webView:decidePolicyForNavigationAction:decisionHandler:\0",
                navigation as *const c_void,
                b"v@:@@@?\0",
            ),
            (
                b"webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:\0",
                new_window as *const c_void,
                b"@@:@@@@\0",
            ),
            (b"appResigned:\0", app_resigned as *const c_void, b"v@:@\0"),
            (
                b"appActivated:\0",
                app_activated as *const c_void,
                b"v@:@\0",
            ),
            (
                b"appTerminates:\0",
                app_terminates as *const c_void,
                b"v@:@\0",
            ),
        ];
        for (name, implementation, types) in methods {
            if !class_addMethod(
                cls,
                sel_registerName(name.as_ptr().cast()),
                *implementation,
                types.as_ptr().cast(),
            ) {
                return None;
            }
        }
        for name in [
            b"WKScriptMessageHandler\0".as_slice(),
            b"WKNavigationDelegate\0",
            b"WKUIDelegate\0",
            b"NSWindowDelegate\0",
        ] {
            let protocol = objc_getProtocol(name.as_ptr().cast());
            if protocol.is_null() || !class_addProtocol(cls, protocol) {
                return None;
            }
        }
        objc_registerClassPair(cls);
        Some(cls)
    }

    unsafe fn install(app: Id, parent: Id, menu: Id, path: &Path) -> Result<(), String> {
        let cls = controller_class().ok_or("Panel denetleyicisi hazırlanamadı.")?;
        let controller = msg!(cls, "new" => Id);
        let config = msg!(class(b"WKWebViewConfiguration\0"), "new" => Id);
        let content = msg!(class(b"WKUserContentController\0"), "new" => Id);
        msg!(content, "addScriptMessageHandler:name:" => (), controller => Id, text("fmAssistant") => Id);
        msg!(config, "setUserContentController:" => (), content => Id);
        let data_store = msg!(class(b"WKWebsiteDataStore\0"), "nonPersistentDataStore" => Id);
        msg!(config, "setWebsiteDataStore:" => (), data_store => Id);
        let preferences = msg!(config, "preferences" => Id);
        msg!(preferences, "setJavaScriptCanOpenWindowsAutomatically:" => (), false => bool);
        let frame = panel_frame(parent);
        let panel = msg!(msg!(class(b"NSPanel\0"), "alloc" => Id), "initWithContentRect:styleMask:backing:defer:" => Id,
            frame => Rect, 1usize | 2 | 8 | 16 => usize, 2usize => usize, false => bool);
        if panel.is_null() {
            release(content);
            release(config);
            release(controller);
            return Err("Panel açılamadı.".into());
        }
        msg!(panel, "setTitle:" => (), text("FM Assistant · FM27") => Id);
        msg!(panel, "setReleasedWhenClosed:" => (), false => bool);
        msg!(panel, "setFloatingPanel:" => (), false => bool);
        msg!(panel, "setHidesOnDeactivate:" => (), true => bool);
        msg!(panel, "setBecomesKeyOnlyIfNeeded:" => (), false => bool);
        msg!(panel, "setLevel:" => (), 0isize => isize);
        msg!(panel, "setCollectionBehavior:" => (), (1usize << 8) | (1usize << 1) => usize);
        msg!(panel, "setContentMinSize:" => (), Size { width: 340.0, height: 420.0 } => Size);
        msg!(panel, "setDelegate:" => (), controller => Id);
        let bounds = Rect {
            origin: Point { x: 0.0, y: 0.0 },
            size: frame.size,
        };
        let web = msg!(msg!(class(b"WKWebView\0"), "alloc" => Id), "initWithFrame:configuration:" => Id, bounds => Rect, config => Id);
        if web.is_null() {
            release(panel);
            release(content);
            release(config);
            release(controller);
            return Err("Panel görünümü hazırlanamadı.".into());
        }
        msg!(web, "setNavigationDelegate:" => (), controller => Id);
        msg!(web, "setUIDelegate:" => (), controller => Id);
        msg!(web, "setAllowsBackForwardNavigationGestures:" => (), false => bool);
        msg!(web, "setAllowsLinkPreview:" => (), false => bool);
        msg!(web, "setAutoresizingMask:" => (), 2usize | 16usize => usize);
        msg!(panel, "setContentView:" => (), web => Id);
        release(content);
        release(config);
        let shared = Arc::new(Shared {
            visible: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            delivery_scheduled: AtomicBool::new(false),
            delivery: Mutex::new(Vec::new()),
        });
        let (sender, receiver) = mpsc::sync_channel(4);
        let worker_shared = shared.clone();
        let worker_path = path.to_path_buf();
        std::thread::Builder::new()
            .name("fm27-owned-panel-transport".into())
            .spawn(move || transport(worker_path, receiver, worker_shared))
            .map_err(|_| "Panel bağlantısı hazırlanamadı.")?;
        let retained_parent = msg!(parent, "retain" => Id);
        MAIN.with(|cell| {
            *cell.borrow_mut() = Some(MainState {
                panel,
                parent: retained_parent,
                web,
                _controller: controller,
                sender,
                shared,
                requested_visible: false,
                page_ready: false,
                latest: None,
                last_action: Instant::now() - Duration::from_secs(1),
            })
        });
        let root_item = msg!(msg!(class(b"NSMenuItem\0"), "alloc" => Id), "initWithTitle:action:keyEquivalent:" => Id,
            text("FM Assistant") => Id, ptr::null_mut() => Sel, text("") => Id);
        let submenu = msg!(msg!(class(b"NSMenu\0"), "alloc" => Id), "initWithTitle:" => Id, text("FM Assistant") => Id);
        let item = msg!(msg!(class(b"NSMenuItem\0"), "alloc" => Id), "initWithTitle:action:keyEquivalent:" => Id,
            text("Asistanı aç / gizle") => Id, sel_registerName(c"toggleAssistant:".as_ptr()) => Sel, text("a") => Id);
        msg!(item, "setTarget:" => (), controller => Id);
        msg!(item, "setKeyEquivalentModifierMask:" => (), (1usize << 20) | (1usize << 19) => usize);
        msg!(submenu, "addItem:" => (), item => Id);
        msg!(root_item, "setSubmenu:" => (), submenu => Id);
        msg!(menu, "addItem:" => (), root_item => Id);
        release(item);
        release(submenu);
        release(root_item);
        let center = msg!(class(b"NSNotificationCenter\0"), "defaultCenter" => Id);
        for (selector, notification) in [
            (
                b"appResigned:\0".as_slice(),
                "NSApplicationDidResignActiveNotification",
            ),
            (
                b"appActivated:\0".as_slice(),
                "NSApplicationDidBecomeActiveNotification",
            ),
            (
                b"appTerminates:\0".as_slice(),
                "NSApplicationWillTerminateNotification",
            ),
        ] {
            msg!(center, "addObserver:selector:name:object:" => (), controller => Id, sel_registerName(selector.as_ptr().cast()) => Sel, text(notification) => Id, app => Id);
        }
        // Kept hidden: neither orderFront nor makeKey is called at startup.
        msg!(web, "loadHTMLString:baseURL:" => Id, text(include_str!("overlay.html")) => Id, ptr::null_mut() => Id);
        Ok(())
    }

    unsafe fn panel_frame(parent: Id) -> Rect {
        let frame = msg!(parent, "frame" => Rect);
        let screen = msg!(parent, "screen" => Id);
        let visible = if screen.is_null() {
            frame
        } else {
            msg!(screen, "visibleFrame" => Rect)
        };
        let width = 420.0f64.min((visible.size.width - 32.0).max(340.0));
        let height = 640.0f64.min((visible.size.height - 80.0).max(420.0));
        let x = (frame.origin.x + frame.size.width - width - 20.0).clamp(
            visible.origin.x + 8.0,
            visible.origin.x + visible.size.width - width - 8.0,
        );
        let y = (frame.origin.y + frame.size.height - height - 50.0).clamp(
            visible.origin.y + 8.0,
            visible.origin.y + visible.size.height - height - 8.0,
        );
        Rect {
            origin: Point { x, y },
            size: Size { width, height },
        }
    }
    unsafe fn hide(state: &mut MainState) {
        state.requested_visible = false;
        state.shared.visible.store(false, Ordering::Release);
        msg!(state.panel, "orderOut:" => (), ptr::null_mut() => Id);
        msg!(state.parent, "removeChildWindow:" => (), state.panel => Id);
        msg!(state.parent, "makeKeyWindow" => ());
    }
    extern "C" fn toggle(_: Id, _: Sel, _: Id) {
        protect(|| unsafe {
            MAIN.with(|cell| {
            let mut borrow = cell.borrow_mut(); let Some(state) = borrow.as_mut() else { return; };
            if state.requested_visible { hide(state); return; }
            let app = msg!(class(b"NSApplication\0"), "sharedApplication" => Id);
            if !msg!(app, "isActive" => bool) { return; }
            let parent = find_parent(app); if parent.is_null() { return; }
            if parent != state.parent {
                msg!(state.parent, "removeChildWindow:" => (), state.panel => Id);
                release(state.parent); state.parent = msg!(parent, "retain" => Id);
                msg!(state.panel, "setFrame:display:" => (), panel_frame(parent) => Rect, false => bool);
            }
            msg!(state.parent, "addChildWindow:ordered:" => (), state.panel => Id, 1isize => isize);
            state.requested_visible = true; state.shared.visible.store(true, Ordering::Release);
            msg!(state.panel, "makeKeyAndOrderFront:" => (), ptr::null_mut() => Id);
        });
        });
    }
    extern "C" fn close(_: Id, _: Sel, _: Id) -> bool {
        protect(|| unsafe {
            MAIN.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    hide(state);
                }
            });
        });
        false
    }
    extern "C" fn app_resigned(_: Id, _: Sel, _: Id) {
        protect(|| {
            MAIN.with(|cell| {
                if let Ok(borrow) = cell.try_borrow() {
                    if let Some(state) = borrow.as_ref() {
                        state.shared.visible.store(false, Ordering::Release);
                    }
                }
            })
        });
    }
    extern "C" fn app_activated(_: Id, _: Sel, _: Id) {
        protect(|| {
            MAIN.with(|cell| {
                if let Ok(borrow) = cell.try_borrow() {
                    if let Some(state) = borrow.as_ref() {
                        state
                            .shared
                            .visible
                            .store(state.requested_visible, Ordering::Release);
                    }
                }
            })
        });
    }
    extern "C" fn app_terminates(_: Id, _: Sel, _: Id) {
        protect(|| {
            MAIN.with(|cell| {
                if let Ok(borrow) = cell.try_borrow() {
                    if let Some(state) = borrow.as_ref() {
                        state.shared.stopped.store(true, Ordering::Release);
                    }
                }
            })
        });
    }

    #[repr(C)]
    struct Block {
        isa: Id,
        flags: i32,
        reserved: i32,
        invoke: *const c_void,
    }
    extern "C" fn navigation(_: Id, _: Sel, _: Id, action: Id, decision: Id) {
        protect(|| unsafe {
            let request = msg!(action, "request" => Id);
            let url = msg!(request, "URL" => Id);
            let absolute = string(msg!(url, "absoluteString" => Id), 128);
            let frame = msg!(action, "targetFrame" => Id);
            let allow = absolute.as_deref() == Some("about:blank")
                && !frame.is_null()
                && msg!(frame, "isMainFrame" => bool);
            if !decision.is_null() {
                let call: unsafe extern "C" fn(Id, isize) =
                    mem::transmute((*decision.cast::<Block>()).invoke);
                call(decision, if allow { 1 } else { 0 });
            }
        });
    }
    extern "C" fn new_window(_: Id, _: Sel, _: Id, _: Id, _: Id, _: Id) -> Id {
        ptr::null_mut()
    }

    extern "C" fn script_message(_: Id, _: Sel, _: Id, message: Id) {
        protect(|| unsafe {
            MAIN.with(|cell| {
            let mut borrow = cell.borrow_mut(); let Some(state) = borrow.as_mut() else { return; };
            let frame = msg!(message, "frameInfo" => Id);
            if !msg!(frame, "isMainFrame" => bool) || msg!(message, "webView" => Id) != state.web { return; }
            let Some(body) = string(msg!(message, "body" => Id), MAX_REQUEST) else { return; };
            let Ok(request) = parse_request(body.as_bytes()) else { return; };
            match request.method {
                Method::Ready => {
                    state.page_ready = true;
                    if let Some(latest) = state.latest.as_ref() { evaluate(state.web, latest); }
                }
                Method::Hide => hide(state),
                _ => {
                    if !state.requested_visible || !state.shared.visible.load(Ordering::Acquire) { return; }
                    if action_throttled(request.method, state.last_action.elapsed()) {
                        evaluate(state.web, &json!({"type":"reply","id":request.id,"ok":false,"error":"Önceki işlemin tamamlanmasını bekle."}));
                        return;
                    }
                    if !matches!(request.method, Method::RosterPage | Method::RosterPlayer | Method::State | Method::GameEdits) {
                        state.last_action = Instant::now();
                    }
                    let id = request.id;
                    match state.sender.try_send(request) {
                        Ok(()) => {},
                        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => evaluate(state.web, &json!({"type":"reply","id":id,"ok":false,"error":"Panel bağlantısı meşgul. Biraz sonra yeniden dene."})),
                    }
                }
            }
        });
        });
    }

    pub(super) fn schedule_delivery(shared: Arc<Shared>) {
        if !shared.delivery_scheduled.swap(true, Ordering::AcqRel) {
            unsafe {
                dispatch_async_f(
                    main_queue(),
                    Box::into_raw(Box::new(shared)).cast(),
                    deliver,
                );
            }
        }
    }
    extern "C" fn deliver(context: Id) {
        protect(|| unsafe {
            let shared = Box::from_raw(context.cast::<Arc<Shared>>());
            let events = if let Ok(mut queue) = shared.delivery.lock() {
                let events = mem::take(&mut *queue);
                shared.delivery_scheduled.store(false, Ordering::Release);
                events
            } else {
                shared.delivery_scheduled.store(false, Ordering::Release);
                Vec::new()
            };
            let pool = pool();
            MAIN.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    for event in events {
                        if event.get("type").and_then(Value::as_str) == Some("snapshot") {
                            state.latest = Some(event.clone());
                        }
                        if state.page_ready {
                            evaluate(state.web, &event);
                        }
                    }
                }
            });
            release(pool);
        });
    }
    unsafe fn evaluate(web: Id, value: &Value) {
        let Ok(value) = serde_json::to_string(value) else {
            return;
        };
        if value.len() > MAX_EVENT {
            return;
        }
        let javascript = format!("window.fmAssistant&&window.fmAssistant.receive({value});");
        msg!(web, "evaluateJavaScript:completionHandler:" => (), text(&javascript) => Id, ptr::null_mut() => Id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_incarnation_is_opaque_stable_and_changes_with_the_private_descriptor() {
        let mut descriptor = Descriptor {
            protocol: 1,
            address: "127.0.0.1".into(),
            port: 43111,
            token: "a".repeat(64),
        };
        let first = descriptor_instance(&descriptor);
        assert_eq!(first.len(), 64);
        assert_ne!(first, descriptor.token);
        assert_eq!(first, descriptor_instance(&descriptor));
        descriptor.token = "b".repeat(64);
        assert_ne!(first, descriptor_instance(&descriptor));
        descriptor.token = "a".repeat(64);
        descriptor.port += 1;
        assert_ne!(first, descriptor_instance(&descriptor));
    }
    #[test]
    fn snapshot_driven_reads_do_not_inherit_the_game_action_cooldown() {
        for method in [Method::RosterPage, Method::RosterPlayer, Method::State] {
            assert!(!action_throttled(method, Duration::ZERO));
        }
        for method in [Method::CaptureRoster, Method::Send, Method::SetModel] {
            assert!(action_throttled(method, Duration::from_millis(149)));
            assert!(!action_throttled(method, Duration::from_millis(150)));
        }
    }

    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            use std::os::unix::fs::PermissionsExt;
            static NEXT_DIRECTORY: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(1);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let sequence = NEXT_DIRECTORY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fm27-panel-test-{}-{stamp}-{sequence}",
                std::process::id()
            ));
            std::fs::create_dir(&path).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            Self(path)
        }
        fn descriptor(&self, address: &str, port: u16) -> PathBuf {
            use std::os::unix::fs::OpenOptionsExt;
            let path = self.0.join("bridge.json");
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .unwrap();
            serde_json::to_writer(
                &mut file,
                &json!({"protocol":1,"address":address,"port":port,"token":"b".repeat(64)}),
            )
            .unwrap();
            path
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn discovery_requires_private_file_and_directory_and_rejects_symlinks() {
        use std::os::unix::fs::PermissionsExt;
        let directory = Directory::new();
        let path = directory.descriptor("127.0.0.1", 12345);
        assert!(read_descriptor(&path).is_ok());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_descriptor(&path).is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let alias = directory.0.join("alias.json");
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        assert!(read_descriptor(&alias).is_err());
        std::fs::set_permissions(&directory.0, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(read_descriptor(&path).is_err());
    }

    #[test]
    fn discovery_cannot_redirect_transport_to_a_remote_host() {
        let directory = Directory::new();
        let path = directory.descriptor("192.0.2.1", 12345);
        assert!(read_descriptor(&path).is_err());
    }

    #[test]
    fn transport_authenticates_a_bounded_json_line_without_exposing_credentials() {
        use std::io::BufRead;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let directory = Directory::new();
        let path = directory.descriptor("127.0.0.1", listener.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut bytes = Vec::new();
            std::io::BufReader::new((&stream).take((MAX_REQUEST + 1) as u64))
                .read_until(b'\n', &mut bytes)
                .unwrap();
            assert!(bytes.len() <= MAX_REQUEST);
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(request["method"], "state");
            assert_eq!(request["token"], "b".repeat(64));
            assert_eq!(request["protocol"], 1);
            stream
                .write_all(br#"{"protocol":1,"ok":true,"result":{"club":"Galatasaray"}}"#)
                .unwrap();
            stream.write_all(b"\n").unwrap();
        });
        let (result, instance) = bridge_bound(&path, "state", Value::Null).unwrap();
        assert_eq!(
            instance,
            descriptor_instance(&read_descriptor(&path).unwrap())
        );
        assert_ne!(instance, "b".repeat(64));
        assert_eq!(result["club"], "Galatasaray");
        assert!(result.get("token").is_none());
        server.join().unwrap();
    }

    #[test]
    fn scripts_cannot_supply_transport_credentials_or_arbitrary_methods() {
        assert!(parse_request(
            br#"{"id":1,"method":"send","params":{"prompt":"Merhaba"},"token":"secret"}"#
        )
        .is_err());
        assert!(parse_request(
            br#"{"id":1,"method":"openURL","params":{"url":"https://example.com"}}"#
        )
        .is_err());
        assert!(parse_request(br#"{"id":0,"method":"state"}"#).is_err());
        assert!(parse_request(br#"{"id":1,"method":"captureRoster"}"#).is_ok());
        assert!(parse_request(br#"{"id":1,"method":"recordProbe"}"#).is_err());
        assert!(parse_request(&vec![b' '; MAX_REQUEST + 1]).is_err());
    }

    #[test]
    fn slow_capture_receipt_is_awaited_without_resending_the_request() {
        use std::io::BufRead;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let directory = Directory::new();
        let path = directory.descriptor("127.0.0.1", listener.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = Vec::new();
            std::io::BufReader::new((&stream).take((MAX_REQUEST + 1) as u64))
                .read_until(b'\n', &mut request)
                .unwrap();
            let request: Value = serde_json::from_slice(&request).unwrap();
            assert_eq!(request["method"], "captureRoster");
            assert_eq!(request["token"], "b".repeat(64));
            // A receipt at the host's 40s bound still needs persistence and
            // transport time. The panel's 45s budget must await one response
            // without reporting an unknown outcome or retrying the capture.
            std::thread::sleep(Duration::from_secs(41));
            stream
                .write_all(b"{\"protocol\":1,\"ok\":true,\"result\":{\"source\":\"demo\"}}\n")
                .unwrap();
            listener.set_nonblocking(true).unwrap();
            assert!(listener.accept().is_err());
        });
        assert_eq!(
            bridge(&path, "captureRoster", Value::Null).unwrap()["source"],
            "demo"
        );
        server.join().unwrap();
    }

    #[test]
    fn projection_is_bounded_and_does_not_forward_unrecognized_host_fields() {
        let input = json!({"scope":"private-scope","club":"Galatasaray","source":"live","capturedAt":"2026-11-07T00:00:00Z",
            "model":null,"messages":[{"id":1,"role":"assistant","text":"ğ".repeat(100000),"state":"complete","client":"game"}],
            "busy":false,"live":"","activeTurnId":null,"models":[],"error":null,"token":"must-never-reach-javascript"});
        let state: Conversation = serde_json::from_value(input).unwrap();
        let public = public_state(&state);
        assert_eq!(public["shortened"], true);
        let output = serde_json::to_string(&public).unwrap();
        assert!(output.len() < MAX_EVENT);
        assert!(!output.contains("must-never-reach-javascript"));
        assert!(!output.contains("private-scope"));
    }

    #[test]
    fn summary_preserves_real_source_count_and_unknown_date() {
        let summary = public_summary(&json!({"club":"Galatasaray","source":"live","capturedAt":"now","playerCount":30,"gameDate":null,"token":"secret"})).unwrap();
        assert_eq!(summary["playerCount"], 30);
        assert_eq!(summary["source"], "live");
        assert_eq!(summary["gameDate"], Value::Null);
        assert!(summary.get("token").is_none());
        assert!(public_summary(
            &json!({"club":"X","source":"unknown","capturedAt":"now","playerCount":30})
        )
        .is_none());
    }
}
