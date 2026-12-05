//! Private, authenticated connection to the selected ARM64 FM27 process.
//! No API in this module accepts a frontend's JSON as live roster data.
#![cfg(target_os = "macos")]

use crate::native_diagnostics::{sanitize_native_error, DiagnosticsDirectory};
use chrono::Utc;
use fm27_core::{
    assistant::Assistant,
    bridge::WorkspaceContextStatus,
    live::{
        Architecture, GameIdentity, GameStore, LiveSession, ObservedPeer, MAX_FRAME_BYTES, PROTOCOL,
    },
    observation::{CaptureContinuation, ObservationState, VerifiedCaptureContinuation},
    store::Dashboard,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[path = "finance_read.rs"]
mod finance_read;
#[path = "game_edits.rs"]
mod game_edits;
#[path = "staff_edit_actions.rs"]
mod staff_edit_actions;
#[path = "staff_edit_protocol.rs"]
mod staff_edit_protocol;
#[path = "staff_read.rs"]
mod staff_read;
#[path = "tactic_actions.rs"]
mod tactic_actions;
#[path = "tactic_protocol.rs"]
mod tactic_protocol;

type Result<T> = std::result::Result<T, String>;
pub const PINNED_BUILD: &str = "27.1.1.2511875";
pub const PINNED_IMAGE_SHA256: &str =
    "2476b592cc340fbd10cdf32fb32d73bcdc8c120cecbb73aab097e6209233cead";
const MAX_REQUEST_BYTES: usize = 16 * 1024;
const MAX_METADATA_BYTES: u64 = 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

unsafe extern "C" {
    fn getuid() -> u32;
    fn getpeereid(fd: i32, uid: *mut u32, gid: *mut u32) -> i32;
    fn getsockopt(fd: i32, level: i32, name: i32, value: *mut c_void, length: *mut u32) -> i32;
    fn recv(fd: i32, buffer: *mut c_void, length: usize, flags: i32) -> isize;
}
#[link(name = "proc")]
unsafe extern "C" {
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

// Matches fm27-native::wire::Descriptor exactly. Never derive Debug: it holds
// a bearer token, and only its private path is needed by the launcher.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Descriptor {
    protocol: u32,
    session_id: String,
    token: String,
    socket: PathBuf,
    expected_executable: PathBuf,
    expected_build: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LiveState {
    Waiting,
    ConnectorLoaded,
    RuntimeReady,
    Disconnected,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureReceipt {
    pub game: GameIdentity,
    pub process_id: u32,
    pub user_id: u32,
    pub session_id: String,
    pub sequence: u64,
    pub captured_at: String,
    pub verified_at: String,
    pub career_id: Option<String>,
    pub game_date: String,
    pub player_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveGameStatus {
    pub state: LiveState,
    pub message: String,
    pub game: GameIdentity,
    pub session_id: String,
    pub process_id: Option<u32>,
    pub user_id: Option<u32>,
    pub last_seen_at: Option<String>,
    pub last_capture: Option<CaptureReceipt>,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    device: u64,
    inode: u64,
    length: u64,
    modified: i64,
    modified_ns: i64,
}

fn file_stamp(path: &Path, maximum: u64) -> Result<FileStamp> {
    let meta = fs::symlink_metadata(path).map_err(|_| "Oyun dosyası okunamadı.")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > maximum {
        return Err("Oyun dosyasının türü veya boyutu desteklenmiyor.".into());
    }
    Ok(FileStamp {
        device: meta.dev(),
        inode: meta.ino(),
        length: meta.len(),
        modified: meta.mtime(),
        modified_ns: meta.mtime_nsec(),
    })
}

struct Target {
    executable: PathBuf,
    files: Vec<(PathBuf, FileStamp, u64)>,
    game: GameIdentity,
}

impl Target {
    fn verify(executable: &Path) -> Result<Self> {
        let executable = fs::canonicalize(executable).map_err(|_| "FM27 uygulaması bulunamadı.")?;
        let macos = executable.parent().ok_or("Oyun yolu geçersiz.")?;
        let contents = macos.parent().ok_or("Oyun paketi bulunamadı.")?;
        if macos.file_name().and_then(|s| s.to_str()) != Some("MacOS")
            || contents.file_name().and_then(|s| s.to_str()) != Some("Contents")
        {
            return Err("Seçilen dosya bir macOS oyun paketine ait değil.".into());
        }
        let info = contents.join("Info.plist");
        let image = contents.join("Frameworks/GameAssembly.dylib");
        let info_stamp = file_stamp(&info, MAX_METADATA_BYTES)?;
        if bundle_value(&info, "CFBundleIdentifier")? != fm27_core::live::GAME_BUNDLE_ID
            || bundle_value(&info, "CFBundleShortVersionString")? != PINNED_BUILD
            || executable.file_name().and_then(|s| s.to_str())
                != Some(bundle_value(&info, "CFBundleExecutable")?.as_str())
        {
            return Err("Bu bağlayıcı seçilen FM27 oyun sürümünü desteklemiyor.".into());
        }
        let exe_stamp = file_stamp(&executable, MAX_IMAGE_BYTES)?;
        let image_stamp = file_stamp(&image, MAX_IMAGE_BYTES)?;
        require_arm64(&executable)?;
        require_arm64(&image)?;
        let actual_hash = image_sha256(&image)?;
        if actual_hash != PINNED_IMAGE_SHA256 || file_stamp(&image, MAX_IMAGE_BYTES)? != image_stamp
        {
            return Err("FM27 oyun dosyasının parmak izi desteklenen sürümle eşleşmiyor.".into());
        }
        let target = Self {
            executable: executable.clone(),
            files: vec![
                (executable, exe_stamp, MAX_IMAGE_BYTES),
                (image, image_stamp, MAX_IMAGE_BYTES),
                (info, info_stamp, MAX_METADATA_BYTES),
            ],
            game: GameIdentity {
                bundle_id: fm27_core::live::GAME_BUNDLE_ID.into(),
                build: PINNED_BUILD.into(),
                architecture: Architecture::Arm64,
                store: GameStore::Steam,
                image_sha256: actual_hash,
            },
        };
        target.unchanged()?;
        Ok(target)
    }

    fn unchanged(&self) -> Result<()> {
        for (path, expected, maximum) in &self.files {
            if &file_stamp(path, *maximum)? != expected {
                return Err("Oyun dosyaları değişti. Bağlantıyı yeniden hazırlayın.".into());
            }
        }
        Ok(())
    }
}

fn require_arm64(path: &Path) -> Result<()> {
    let mut file = File::open(path).map_err(|_| "Oyun mimarisi okunamadı.")?;
    let length = file
        .metadata()
        .map_err(|_| "Oyun mimarisi okunamadı.")?
        .len();
    if !(32..=MAX_IMAGE_BYTES).contains(&length) {
        return Err("Oyun mimarisi boyut sınırları geçersiz.".into());
    }
    let mut header = [0u8; 8];
    file.read_exact(&mut header)
        .map_err(|_| "Oyun mimarisi okunamadı.")?;
    let is_arm64 = |bytes: &[u8]| {
        bytes[..4] == [0xcf, 0xfa, 0xed, 0xfe]
            && u32::from_le_bytes(bytes[4..8].try_into().unwrap()) == 0x0100_000c
    };
    if is_arm64(&header) {
        return Ok(());
    }
    // A universal executable is valid, but its bounded architecture table and
    // actual ARM64 slice must agree. The authenticated ARM64-only native plugin
    // then verifies that the live process selected that architecture.
    let (big_endian, fat64) = match header[..4] {
        [0xca, 0xfe, 0xba, 0xbe] => (true, false),
        [0xbe, 0xba, 0xfe, 0xca] => (false, false),
        [0xca, 0xfe, 0xba, 0xbf] => (true, true),
        [0xbf, 0xba, 0xfe, 0xca] => (false, true),
        _ => return Err("Oyun dosyasında desteklenen ARM64 mimarisi bulunamadı.".into()),
    };
    let read32 = |bytes: &[u8]| {
        let value = bytes.try_into().unwrap();
        if big_endian {
            u32::from_be_bytes(value)
        } else {
            u32::from_le_bytes(value)
        }
    };
    let read64 = |bytes: &[u8]| {
        let value = bytes.try_into().unwrap();
        if big_endian {
            u64::from_be_bytes(value)
        } else {
            u64::from_le_bytes(value)
        }
    };
    let count = read32(&header[4..8]) as usize;
    if count == 0 || count > 16 {
        return Err("Oyun mimari tablosu geçersiz.".into());
    }
    let entry_size = if fat64 { 32 } else { 20 };
    let table_end = 8 + count * entry_size;
    if table_end as u64 > length {
        return Err("Oyun mimari tablosu eksik.".into());
    }
    let mut table = vec![0u8; count * entry_size];
    file.read_exact(&mut table)
        .map_err(|_| "Oyun mimari tablosu okunamadı.")?;
    let mut ranges = Vec::new();
    let mut arm64 = false;
    for entry in table.chunks_exact(entry_size) {
        let (offset, size, alignment) = if fat64 {
            (
                read64(&entry[8..16]),
                read64(&entry[16..24]),
                read32(&entry[24..28]),
            )
        } else {
            (
                u64::from(read32(&entry[8..12])),
                u64::from(read32(&entry[12..16])),
                read32(&entry[16..20]),
            )
        };
        let end = offset
            .checked_add(size)
            .ok_or("Oyun mimari aralığı geçersiz.")?;
        if size < 32
            || offset < table_end as u64
            || end > length
            || alignment > 63
            || offset % (1u64 << alignment) != 0
            || ranges
                .iter()
                .any(|(start, stop)| offset < *stop && end > *start)
        {
            return Err("Oyun mimari aralığı geçersiz.".into());
        }
        ranges.push((offset, end));
        if read32(&entry[..4]) == 0x0100_000c {
            file.seek(SeekFrom::Start(offset))
                .and_then(|_| file.read_exact(&mut header))
                .map_err(|_| "ARM64 oyun bölümü okunamadı.")?;
            if !is_arm64(&header) {
                return Err("ARM64 oyun bölümü başlığı eşleşmiyor.".into());
            }
            arm64 = true;
        }
    }
    if arm64 {
        Ok(())
    } else {
        Err("Oyun dosyasında ARM64 bölümü bulunamadı.".into())
    }
}

fn image_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(|_| "Oyun parmak izi okunamadı.")?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|_| "Oyun parmak izi okunamadı.")?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_IMAGE_BYTES {
            return Err("Oyun dosyası boyut sınırını aşıyor.".into());
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn bundle_value(info: &Path, key: &str) -> Result<String> {
    let mut child = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(info)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Oyun sürümü okunamadı.")?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("Oyun bilgisi okunamadı.")?
        .take(1025)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > 1024 {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Oyun bilgisi boyut sınırını aşıyor.".into());
    }
    if !child
        .wait()
        .map_err(|_| "Oyun sürümü okunamadı.")?
        .success()
    {
        return Err("Oyun paketi bilgisi doğrulanamadı.".into());
    }
    String::from_utf8(bytes)
        .map(|s| s.trim().to_owned())
        .map_err(|_| "Oyun bilgisi geçersiz.".into())
}

struct Admission {
    peer: ObservedPeer,
    session_id: String,
    session: LiveSession,
}

#[derive(Clone)]
struct CapturedContext {
    peer: ObservedPeer,
    session_id: String,
    fingerprint: String,
    captured_at: String,
    roster_revision: String,
}

#[derive(Clone)]
struct ContextProbe {
    peer: ObservedPeer,
    session_id: String,
    fingerprint: String,
    report_load: Option<String>,
}
impl CapturedContext {
    fn matches(&self, probe: &ContextProbe) -> bool {
        self.peer == probe.peer
            && self.session_id == probe.session_id
            && self.fingerprint == probe.fingerprint
    }
}
fn context_digests(value: &Value) -> Result<(String, Option<String>)> {
    let invalid = "Oyun bağlamı doğrulanamadı.";
    let object = value.as_object().ok_or(invalid)?;
    let digest = |value: &Value| {
        value
            .as_str()
            .filter(|value| {
                value.len() == 64
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            })
            .map(str::to_owned)
            .ok_or(invalid)
    };
    let fingerprint = digest(object.get("fingerprint").ok_or(invalid)?)?;
    let report_load = object.get("reportLoad").map(digest).transpose()?;
    if object.len() != 1 + usize::from(report_load.is_some()) {
        return Err(invalid.into());
    }
    Ok((fingerprint, report_load))
}

struct Shared {
    status: Mutex<LiveGameStatus>,
    admission: Arc<Mutex<Option<Admission>>>,
    captured_context: Mutex<Option<CapturedContext>>,
    busy: AtomicBool,
    stop: AtomicBool,
}

struct Work {
    session_id: String,
    request: Value,
    reply: tokio::sync::oneshot::Sender<Result<RawReply>>,
}

struct RawReply {
    bytes: Vec<u8>,
    request_id: u64,
    peer: ObservedPeer,
    session_id: String,
}

struct CaptureOutcome {
    dashboard: Dashboard,
    captured_at: String,
    roster_revision: String,
    same_workspace: bool,
}

fn session_digest(session: &str) -> String {
    format!("{:x}", Sha256::digest(session.as_bytes()))[..32].to_owned()
}

pub struct LiveGame {
    assistant: Arc<Assistant>,
    descriptor_path: PathBuf,
    directory: PathBuf,
    commands: SyncSender<Work>,
    shared: Arc<Shared>,
    operation: tokio::sync::Mutex<()>,
    worker: Option<JoinHandle<()>>,
    executable_path: PathBuf,
    _lease: File,
    diagnostics: Mutex<Option<Arc<DiagnosticsDirectory>>>,
    redaction_token: String,
    redaction_session: String,
    host_instance: String,
    staff_cache: Arc<Mutex<Option<staff_read::Cache>>>,
    finance_cache: Arc<Mutex<finance_read::Cache>>,
}

impl LiveGame {
    /// Hashes the selected game and creates a fresh private session. Run this
    /// blocking preparation on the host's blocking pool, never the UI thread.
    pub fn prepare(assistant: Arc<Assistant>, executable: PathBuf) -> Result<Self> {
        // The full app supplies its stable data directory with prepare_at.
        // Keep the convenience API restartable without a long Unix socket path.
        let uid = unsafe { getuid() };
        Self::prepare_at(
            assistant,
            executable,
            PathBuf::from("/private/tmp")
                .join(format!("fm27-assistant-live-{uid}"))
                .join("descriptor.json"),
        )
    }

    pub fn prepare_at(
        assistant: Arc<Assistant>,
        executable: PathBuf,
        descriptor_path: PathBuf,
    ) -> Result<Self> {
        if !descriptor_path.is_absolute()
            || descriptor_path.file_name().and_then(|s| s.to_str()) != Some("descriptor.json")
        {
            return Err("Oyun bağlantısı tanımının yolu geçersiz.".into());
        }
        let parent = descriptor_path
            .parent()
            .ok_or("Oyun bağlantısı klasörü geçersiz.")?;
        match DirBuilder::new().mode(0o700).create(parent) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("Özel oyun bağlantısı klasörü oluşturulamadı.".into()),
        }
        let meta =
            fs::symlink_metadata(parent).map_err(|_| "Oyun bağlantısı klasörü okunamadı.")?;
        if !meta.is_dir()
            || meta.uid() != unsafe { getuid() }
            || meta.permissions().mode() & 0o7777 != 0o700
        {
            return Err("Oyun bağlantısı klasörü yalnızca hesabına açık olmalı.".into());
        }
        let parent = fs::canonicalize(parent).map_err(|_| "Oyun bağlantısı klasörü bulunamadı.")?;
        let descriptor_path = parent.join("descriptor.json");
        let lease_path = parent.join("session.lock");
        require_private_file_if_present(&lease_path)?;
        let lease = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .open(&lease_path)
            .map_err(|_| "Oyun bağlantısı kilidi açılamadı.")?;
        lease.try_lock().map_err(|_| {
            "Bu oyun bağlantısı başka bir FM Assistant uygulamasında açık.".to_owned()
        })?;
        require_private_file_if_present(&descriptor_path)?;
        let target = Arc::new(Target::verify(&executable)?);
        let mut random = [0u8; 48];
        getrandom::fill(&mut random).map_err(|_| "Güvenli oyun oturumu oluşturulamadı.")?;
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let mut host_random = [0u8; 16];
        getrandom::fill(&mut host_random).map_err(|_| "Asistan oturum kimliği oluşturulamadı.")?;
        let host_instance = format!("host-{}", hex(&host_random));
        let session_id = hex(&random[..16]);
        let directory = PathBuf::from("/private/tmp").join(format!("fm27-live-{session_id}"));
        DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .map_err(|_| "Özel oyun bağlantısı klasörü oluşturulamadı.")?;
        let pending_descriptor = parent.join(format!(".descriptor-{session_id}.tmp"));
        let prepare = || -> Result<(Descriptor, UnixListener)> {
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
                .map_err(|_| "Bağlantı klasörü korunamadı.")?;
            let socket = directory.join("bridge.sock");
            if socket.as_os_str().as_bytes().len() >= 104 {
                return Err("Oyun bağlantısı yolu çok uzun.".into());
            }
            let listener =
                UnixListener::bind(&socket).map_err(|_| "Yerel oyun bağlantısı açılamadı.")?;
            fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))
                .map_err(|_| "Oyun bağlantısı korunamadı.")?;
            listener
                .set_nonblocking(true)
                .map_err(|_| "Oyun bağlantısı hazırlanamadı.")?;
            let descriptor = Descriptor {
                protocol: PROTOCOL,
                session_id: session_id.clone(),
                token: hex(&random[16..]),
                socket,
                expected_executable: target.executable.clone(),
                expected_build: PINNED_BUILD.into(),
            };
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&pending_descriptor)
                .map_err(|_| "Oyun bağlantısı tanımı oluşturulamadı.")?;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|_| "Oyun bağlantısı tanımı korunamadı.")?;
            file.write_all(
                &serde_json::to_vec(&descriptor).map_err(|_| "Oyun bağlantısı hazırlanamadı.")?,
            )
            .and_then(|_| file.sync_all())
            .map_err(|_| "Oyun bağlantısı tanımı kaydedilemedi.")?;
            fs::rename(&pending_descriptor, &descriptor_path)
                .map_err(|_| "Oyun bağlantısı tanımı güncellenemedi.")?;
            Ok((descriptor, listener))
        };
        let (descriptor, listener) = match prepare() {
            Ok(value) => value,
            Err(error) => {
                cleanup(&directory);
                let _ = fs::remove_file(&pending_descriptor);
                return Err(error);
            }
        };
        let shared = Arc::new(Shared {
            status: Mutex::new(LiveGameStatus {
                state: LiveState::Waiting,
                message: "Seçilen FM27 oyununun bağlantısı bekleniyor.".into(),
                game: target.game.clone(),
                session_id,
                process_id: None,
                user_id: None,
                last_seen_at: None,
                last_capture: None,
                busy: false,
                error: None,
            }),
            admission: Arc::new(Mutex::new(None)),
            captured_context: Mutex::new(None),
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let (commands, requests) = mpsc::sync_channel(1);
        let worker_shared = shared.clone();
        let executable_path = target.executable.clone();
        let redaction_token = descriptor.token.clone();
        let redaction_session = descriptor.session_id.clone();
        let worker_descriptor_path = descriptor_path.clone();
        let worker_assistant = assistant.clone();
        let finance_cache = Arc::new(Mutex::new(finance_read::Cache::default()));
        let worker_finance_cache = finance_cache.clone();
        let worker = match thread::Builder::new()
            .name("fm27-live-ingress".into())
            .spawn(move || {
                if let Err(error) = serve(
                    listener,
                    descriptor,
                    worker_descriptor_path,
                    target,
                    requests,
                    &worker_shared,
                    || {
                        worker_finance_cache
                            .lock()
                            .map_err(|_| "Mali tablo önbelleği kullanılamıyor.")?
                            .clear();
                        worker_assistant
                            .reset_workspace_policy_now()
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                ) {
                    if let Ok(mut cache) = worker_finance_cache.lock() {
                        cache.clear();
                    }
                    if let Ok(mut status) = worker_shared.status.lock() {
                        status.state = if worker_shared.stop.load(Ordering::Acquire) {
                            LiveState::Stopped
                        } else {
                            LiveState::Disconnected
                        };
                        status.message =
                            "Oyun bağlantısı kapandı. Son kayıtlı kadro korunuyor.".into();
                        status.error = Some(error);
                    }
                }
            }) {
            Ok(worker) => worker,
            Err(_) => {
                cleanup(&directory);
                let _ = fs::remove_file(&descriptor_path);
                return Err("Oyun bağlantısı başlatılamadı.".into());
            }
        };
        Ok(Self {
            assistant,
            descriptor_path,
            directory,
            commands,
            shared,
            operation: tokio::sync::Mutex::new(()),
            worker: Some(worker),
            executable_path,
            _lease: lease,
            diagnostics: Mutex::new(None),
            redaction_token,
            redaction_session,
            host_instance,
            staff_cache: Arc::new(Mutex::new(None)),
            finance_cache,
        })
    }

    pub fn descriptor_path(&self) -> &Path {
        &self.descriptor_path
    }

    pub fn executable_path(&self) -> &Path {
        &self.executable_path
    }

    pub fn status(&self) -> Result<LiveGameStatus> {
        let mut status = self
            .shared
            .status
            .lock()
            .map_err(|_| "Oyun bağlantısı durumu okunamadı.")?
            .clone();
        status.busy = self.shared.busy.load(Ordering::Acquire);
        Ok(status)
    }

    /// Trusted Rust adapters only. The frontend must never expose this as a
    /// generic invoke command, nor manufacture handles from user-supplied JSON.
    pub async fn command(&self, request: Value) -> Result<Value> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let response = self.request(request).await?;
        {
            let admission = self
                .shared
                .admission
                .lock()
                .map_err(|_| "Oyun kimliği kullanılamıyor.")?;
            if admission.as_ref().is_none_or(|admitted| {
                admitted.peer != response.peer || admitted.session_id != response.session_id
            }) {
                return Err("Okuma sırasında oyun bağlantısı değişti.".into());
            }
        }
        let bytes = self
            .unwrap_response(&response)?
            .ok_or("Oyun yanıtı beklenen biçimde değil.")?;
        // Read-only diagnostics can expose a raw capture envelope. Strip its
        // own connection secrets before the value escapes, including when a
        // reconnect rotates status before diagnostics finally writes its file.
        let safe = redact_connection_text(bytes, &self.redaction_token, &response.session_id)?;
        serde_json::from_str(&safe).map_err(|_| "Oyun yanıtı geçersiz.".into())
    }

    async fn probe_context(&self) -> Result<ContextProbe> {
        let reply = self.request(json!({"method":"contextProbe"})).await?;
        let bytes = self
            .unwrap_response(&reply)?
            .ok_or("Oyun bağlamı yanıtı bulunamadı.")?;
        let (fingerprint, report_load) = context_digests(
            &serde_json::from_slice::<Value>(bytes).map_err(|_| "Oyun bağlamı yanıtı geçersiz.")?,
        )?;
        let admission = self
            .shared
            .admission
            .lock()
            .map_err(|_| "Oyun oturumu kullanılamıyor.")?;
        if admission
            .as_ref()
            .is_none_or(|a| a.peer != reply.peer || a.session_id != reply.session_id)
        {
            return Err("Doğrulama sırasında oyun bağlantısı değişti.".into());
        }
        Ok(ContextProbe {
            peer: reply.peer,
            session_id: reply.session_id,
            fingerprint,
            report_load,
        })
    }

    /// One fixed view read tied to the exact admitted roster. This does not
    /// turn a candidate tactic or static option order into write authority.
    pub async fn read_game_view(&self, kind: fm27_core::tactics::GameViewKind) -> Result<Value> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let context = self
            .shared
            .captured_context
            .lock()
            .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
            .clone()
            .ok_or("Önce Load Game ile güncel kariyeri oku.")?;
        let revision = context.roster_revision.clone();
        let timestamp = context.captured_at.clone();
        self.assistant
            .read(move |store| {
                store.require_current_observation()?;
                if store.snapshot().source != fm27_core::Source::Live
                    || store.roster_revision() != revision
                    || store.snapshot().captured_at != timestamp
                {
                    return Err(fm27_core::Error::Invalid(
                        "Kadro değişti. Load Game ile güncel kariyeri oku.".into(),
                    ));
                }
                Ok(())
            })
            .await
            .map_err(|error| error.to_string())?;
        let before = self.probe_context().await?;
        if !context.matches(&before) {
            self.invalidate_capture_for(&context)?;
            return Err("Taktik okunmadan önce açık oyun bağlamı değişti.".into());
        }
        let reply = self.request(json!({"method":kind.method()})).await?;
        let after = self.probe_context().await?;
        if !context.matches(&after)
            || reply.peer != after.peer
            || reply.session_id != after.session_id
        {
            self.invalidate_capture_for(&context)?;
            return Err("Taktik okunurken oyun bağlantısı veya kariyer değişti.".into());
        }
        let bytes = self
            .unwrap_response(&reply)?
            .ok_or("Taktik yanıtı bulunamadı.")?;
        let safe = redact_connection_text(bytes, &self.redaction_token, &reply.session_id)?;
        let value: Value = serde_json::from_str(&safe).map_err(|_| "Taktik yanıtı geçersiz.")?;
        fm27_core::tactics::validate_game_view(kind, &value).map_err(|error| error.to_string())?;
        let revision = context.roster_revision;
        let timestamp = context.captured_at;
        self.assistant
            .read(move |store| {
                store.require_current_observation()?;
                if store.roster_revision() != revision || store.snapshot().captured_at != timestamp
                {
                    return Err(fm27_core::Error::Invalid(
                        "Taktik yanıtı eski bir kadroya ait.".into(),
                    ));
                }
                Ok(())
            })
            .await
            .map_err(|error| error.to_string())?;
        Ok(value)
    }

    fn invalidate_capture_for(&self, expected: &CapturedContext) -> Result<()> {
        let _ = self.clear_staff_for(expected);
        let _ = self.clear_finance_for(expected);
        {
            let mut status = self
                .shared
                .status
                .lock()
                .map_err(|_| "Oyun durumu güncellenemedi.")?;
            let mut current = self
                .shared
                .captured_context
                .lock()
                .map_err(|_| "Kadro bağlamı kullanılamıyor.")?;
            if current.as_ref().is_some_and(|context| {
                context.roster_revision == expected.roster_revision
                    && context.session_id == expected.session_id
                    && context.captured_at == expected.captured_at
            }) {
                status.last_capture = None;
                *current = None;
            }
        }
        self.assistant
            .invalidate_live_observation_now(&expected.roster_revision, &expected.captured_at)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn invalidate_capture(&self) -> Result<()> {
        self.clear_finance_cache()?;
        if let Ok(mut cache) = self.staff_cache.lock() {
            *cache = None;
        }
        // Keep the authenticated process admission so explicit Load Game can
        // capture the new world; remove every old world's editing authority.
        {
            let mut status = self
                .shared
                .status
                .lock()
                .map_err(|_| "Oyun durumu güncellenemedi.")?;
            status.last_capture = None;
            *self
                .shared
                .captured_context
                .lock()
                .map_err(|_| "Kadro bağlamı kullanılamıyor.")? = None;
        }
        self.assistant
            .reset_workspace_policy_now()
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// A fixed bounded context read, never a roster refresh or mutation.
    pub async fn workspace_context(&self) -> Result<WorkspaceContextStatus> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let unavailable = |ready| WorkspaceContextStatus {
            connection_ready: ready,
            unchanged: false,
            captured_at: None,
            roster_revision: None,
        };
        if self.status()?.state != LiveState::RuntimeReady {
            return Ok(unavailable(false));
        }
        let observation_ready = self
            .assistant
            .read(|store| Ok(store.observation_status().state == ObservationState::Ready))
            .await
            .map_err(|e| e.to_string())?;
        if !observation_ready {
            return Ok(unavailable(true));
        }
        let context = self
            .shared
            .captured_context
            .lock()
            .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
            .clone();
        let Some(context) = context else {
            self.invalidate_capture()?;
            return Ok(unavailable(true));
        };
        let probe = self.probe_context().await?;
        if !context.matches(&probe) {
            self.invalidate_capture()?;
            return Ok(unavailable(true));
        }
        let status = self.status()?;
        if status.state != LiveState::RuntimeReady
            || status.session_id != context.session_id
            || status.last_capture.as_ref().is_none_or(|r| {
                r.captured_at != context.captured_at || r.process_id != context.peer.process_id
            })
        {
            return Err("Doğrulama sırasında oyun bağlantısı değişti.".into());
        }
        Ok(WorkspaceContextStatus {
            connection_ready: true,
            unchanged: true,
            captured_at: Some(context.captured_at),
            roster_revision: Some(context.roster_revision),
        })
    }

    pub async fn capture(&self) -> Result<Dashboard> {
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        // Own the Assistant gate before native work, rather than re-entering
        // mutate() while an edit already owns this same gate.
        let _roster_permit = self
            .assistant
            .game_edit_permit()
            .map_err(|e| e.to_string())?;
        let previous = self
            .shared
            .captured_context
            .lock()
            .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
            .clone();
        Ok(self.capture_locked(previous, false).await?.dashboard)
    }

    /// Caller owns both operation and Assistant game-edit permits. No Store
    /// mutex or authenticated admission guard crosses a native await.
    async fn capture_locked(
        &self,
        previous: Option<CapturedContext>,
        require_continuation: bool,
    ) -> Result<CaptureOutcome> {
        let before = self.probe_context().await?;
        let continued = previous.filter(|context| context.matches(&before));
        if continued.is_some() {
            // A read-only refresh must not clear the dirty revision while a
            // previously admitted native edit could still mutate this world.
            // Native capture has its own gate for a rotated/restarted helper.
            self.assistant.read(|store| {
                let observation=store.observation_status();
                if let Some(id)=observation.operation_id {
                    if store.staff_edit(&id)?.is_some_and(|entry| {
                        matches!(entry.state,fm27_core::edits::EditState::Pending|fm27_core::edits::EditState::Indeterminate)
                            && entry.request.context.capture_revision==store.roster_revision()
                    }) {
                        return Err(fm27_core::Error::Invalid("Önce bekleyen personel isteğinin durumunu doğrula. Load Game belirsiz işlemi kapatmaz veya tekrar uygulamaz.".into()));
                    }
                    if store.tactic_action(&id)?.is_some_and(|entry| {
                        matches!(entry.state,fm27_core::edits::EditState::Pending|fm27_core::edits::EditState::Indeterminate)
                            && entry.proposal.context.capture_revision==store.roster_revision()
                    }) {
                        return Err(fm27_core::Error::Invalid("Önce bekleyen normal taktik isteğinin durumunu doğrula. Load Game belirsiz işlemi kapatmaz veya tekrar uygulamaz.".into()));
                    }
                }
                Ok(())
            }).await.map_err(|error|error.to_string())?;
        }
        if continued.is_none() {
            if require_continuation {
                self.invalidate_capture()?;
                return Err("Değişiklik doğrulandı ancak kariyer veya takım değişti. Load Game ile yeniden oku.".into());
            }
            let had_capture = self
                .shared
                .captured_context
                .lock()
                .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
                .is_some();
            if had_capture {
                self.invalidate_capture()?;
            }
        }
        let response = self
            .request(json!({"method":"capture"}))
            .await
            .inspect_err(|error| self.record_error(error))?;
        // Preserve the authenticated envelope bytes for the core's only roster
        // parser. Never manufacture refreshed values from an edit receipt.
        let payload = self
            .unwrap_response(&response)
            .inspect_err(|error| self.record_error(error))?
            .unwrap_or(&response.bytes)
            .to_vec();
        let after = self.probe_context().await?;
        if before.peer != after.peer
            || before.session_id != after.session_id
            || before.fingerprint != after.fingerprint
            || before.report_load != after.report_load
            || response.peer != after.peer
            || response.session_id != after.session_id
        {
            self.invalidate_capture()?;
            return Err(
                "Kadro okunurken kariyer veya takım değişti. Load Game ile yeniden oku.".into(),
            );
        }
        let same_workspace = continued.is_some();
        let report_load_id = after.report_load.as_ref().map(|load| {
            let key = format!("{}:{load}", session_digest(&after.session_id));
            format!("{:x}", Sha256::digest(key.as_bytes()))
        });
        let admission = self.shared.admission.clone();
        let result = self
            .assistant
            .read(move |store| {
                let mut guard = admission.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Oyun oturumu kullanılamıyor.".into())
                })?;
                let admitted = guard.as_mut().ok_or_else(|| {
                    fm27_core::Error::Invalid("Oyun bağlantısı henüz doğrulanmadı.".into())
                })?;
                if admitted.peer != response.peer || admitted.session_id != response.session_id {
                    return Err(fm27_core::Error::Invalid("Oyun bağlantısı değişti.".into()));
                }
                admitted
                    .session
                    .ingest(&payload, response.peer, Utc::now(), |capture| {
                        let roster = capture.roster();
                        let receipt = CaptureReceipt {
                            game: capture.game().clone(),
                            process_id: capture.process_id(),
                            user_id: response.peer.user_id,
                            session_id: capture.session_id().into(),
                            sequence: capture.sequence(),
                            captured_at: roster.captured_at.clone(),
                            verified_at: Utc::now().to_rfc3339(),
                            career_id: roster.career_id.clone(),
                            game_date: roster.game_date.clone(),
                            player_count: roster.players.len(),
                        };
                        let continuation = continued
                            .map(|old| {
                                let value = CaptureContinuation {
                                    previous_revision: old.roster_revision.clone(),
                                    next_captured_at: receipt.captured_at.clone(),
                                    session_id: session_digest(&old.session_id),
                                    context_id: old.fingerprint.clone(),
                                };
                                VerifiedCaptureContinuation::from_adapter(value, |proof| {
                                    if !old.matches(&before)
                                        || old.peer != response.peer
                                        || old.session_id != response.session_id
                                        || proof.previous_revision != store.roster_revision()
                                        || proof.next_captured_at != receipt.captured_at
                                    {
                                        return Err(fm27_core::Error::Invalid(
                                            "Yenileme önceki doğrulanmış kadroya ait değil.".into(),
                                        ));
                                    }
                                    Ok(())
                                })
                            })
                            .transpose()?;
                        store.replace_captured(
                            capture.into_snapshot(),
                            continuation.as_ref(),
                            report_load_id.as_deref(),
                        )?;
                        Ok((store.dashboard(), receipt, store.roster_revision()))
                    })
            })
            .await
            .map_err(|error| error.to_string());
        match result {
            Ok((dashboard, receipt, roster_revision)) => {
                let mut status = self
                    .shared
                    .status
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let captured_at = receipt.captured_at.clone();
                let context = CapturedContext {
                    peer: after.peer,
                    session_id: after.session_id,
                    fingerprint: after.fingerprint,
                    captured_at: captured_at.clone(),
                    roster_revision: roster_revision.clone(),
                };
                publish_capture_receipt(&mut status, receipt)?;
                if let Ok(mut cache) = self.staff_cache.lock() {
                    *cache = None;
                }
                self.clear_finance_cache()?;
                *self
                    .shared
                    .captured_context
                    .lock()
                    .map_err(|_| "Kadro bağlamı kullanılamıyor.")? = Some(context);
                Ok(CaptureOutcome {
                    dashboard,
                    captured_at,
                    roster_revision,
                    same_workspace,
                })
            }
            Err(error) => {
                self.record_error(&error);
                Err(error)
            }
        }
    }

    fn record_error(&self, error: &str) {
        if let Ok(mut status) = self.shared.status.lock() {
            status.error = Some(error.into());
        }
    }

    pub(crate) fn attach_diagnostics(&self, directory: Arc<DiagnosticsDirectory>) -> Result<()> {
        let mut slot = self
            .diagnostics
            .lock()
            .map_err(|_| "Tanılama durumu kullanılamıyor.")?;
        if slot.is_some() {
            return Err("Bu oyun bağlantısında tanılama zaten açık.".into());
        }
        *slot = Some(directory);
        Ok(())
    }

    pub(crate) fn redact_diagnostic_bytes(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let current = self.status()?.session_id;
        let text = redact_connection_text(&bytes, &self.redaction_token, &current)?;
        let text = text.replace(&self.redaction_session, "[redacted]");
        Ok(text.into_bytes())
    }

    fn unwrap_response<'a>(&self, response: &'a RawReply) -> Result<Option<&'a [u8]>> {
        unwrap_reply(&response.bytes, response.request_id, |request_id, error| {
            let sink = self.diagnostics.lock().ok().and_then(|slot| slot.clone());
            if let Some(sink) = sink {
                let error =
                    sanitize_native_error(error, &self.redaction_token, &response.session_id);
                // Optional diagnostics must never replace the original capture
                // result or expose a native error through public UI/status.
                let _ = sink.record_native_error(request_id, &error);
            }
        })
    }

    async fn request(&self, request: Value) -> Result<RawReply> {
        validate_request(&request)?;
        self.enqueue_request(request).await
    }

    // Called only after the read validator or the closed typed game-edit
    // adapter below. Never register this as a frontend/diagnostic command.
    /// Publish a closed mutation request only in the exact captured admission.
    /// The synchronous enqueue is its publication point: a later connection
    /// rotation cannot retag the old request with a new session's authority.
    /// No admission/capture guard is held while waiting for Native work.
    async fn enqueue_captured_request(
        &self,
        request: Value,
        captured: &CapturedContext,
    ) -> Result<RawReply> {
        let receive = {
            let admission = self
                .shared
                .admission
                .lock()
                .map_err(|_| "Oyun oturumu kullanılamıyor.")?;
            if admission.as_ref().is_none_or(|active| {
                active.peer != captured.peer || active.session_id != captured.session_id
            }) {
                return Err("İstek gönderilmeden önce oyun bağlantısı değişti.".into());
            }
            let current = self
                .shared
                .captured_context
                .lock()
                .map_err(|_| "Kadro bağlamı kullanılamıyor.")?;
            if current.as_ref().is_none_or(|value| {
                value.peer != captured.peer
                    || value.session_id != captured.session_id
                    || value.fingerprint != captured.fingerprint
                    || value.roster_revision != captured.roster_revision
                    || value.captured_at != captured.captured_at
            }) {
                return Err("İstek gönderilmeden önce kadro bağlamı değişti.".into());
            }
            let (reply, receive) = tokio::sync::oneshot::channel();
            self.commands
                .try_send(Work {
                    session_id: captured.session_id.clone(),
                    request,
                    reply,
                })
                .map_err(|_| "Oyun bağlantısı kullanılamıyor.")?;
            receive
        };
        receive
            .await
            .map_err(|_| "Oyun bağlantısı kapandı.".to_owned())?
    }

    async fn enqueue_request(&self, request: Value) -> Result<RawReply> {
        let status = self.status()?;
        if status.state != LiveState::RuntimeReady {
            return Err("Oyun bağlantısı henüz hazır değil.".into());
        }
        let (reply, receive) = tokio::sync::oneshot::channel();
        self.commands
            .try_send(Work {
                session_id: status.session_id,
                request,
                reply,
            })
            .map_err(|_| "Oyun bağlantısı kullanılamıyor.")?;
        receive
            .await
            .map_err(|_| "Oyun bağlantısı kapandı.".to_owned())?
    }
}

struct Busy<'a>(&'a AtomicBool);
impl<'a> Busy<'a> {
    fn new(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::Release);
        Self(flag)
    }
}
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Drop for LiveGame {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        cleanup(&self.directory);
        let _ = fs::remove_file(&self.descriptor_path);
    }
}

fn cleanup(directory: &Path) {
    // Only the exact socket created by this session; never recursive cleanup.
    let _ = fs::remove_file(directory.join("bridge.sock"));
    let _ = fs::remove_dir(directory);
}

fn require_private_file_if_present(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta)
            if meta.is_file()
                && meta.uid() == unsafe { getuid() }
                && meta.permissions().mode() & 0o7777 == 0o600 =>
        {
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("Oyun bağlantısı dosyasının sahipliği veya izinleri doğrulanamadı.".into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Loaded {
    r#type: String,
    protocol: u32,
    token: String,
    session_id: String,
    process_id: u32,
    architecture: String,
    executable: PathBuf,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Ready {
    r#type: String,
    protocol: u32,
    process_id: u32,
    assemblies: Vec<RuntimeAssembly>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeAssembly {
    name: String,
    classes: u64,
}

fn redact_connection_text(bytes: &[u8], token: &str, session_id: &str) -> Result<String> {
    let mut text = std::str::from_utf8(bytes)
        .map_err(|_| "Tanılama sonucu geçersiz.")?
        .to_owned();
    for secret in [token, session_id] {
        if !secret.is_empty() {
            text = text.replace(secret, "[redacted]");
        }
    }
    Ok(text)
}

fn invalidate_connection(shared: &Shared, error: &str) -> Result<()> {
    // Admission is revoked before readiness. Snapshot storage is deliberately
    // untouched: an earlier roster can remain visible as historical data.
    *shared
        .admission
        .lock()
        .map_err(|_| "Oyun oturumu kapatılamadı.")? = None;
    let mut status = shared
        .status
        .lock()
        .map_err(|_| "Oyun durumu güncellenemedi.")?;
    status.state = if shared.stop.load(Ordering::Acquire) {
        LiveState::Stopped
    } else {
        LiveState::Disconnected
    };
    status.process_id = None;
    status.user_id = None;
    status.last_capture = None;
    *shared
        .captured_context
        .lock()
        .map_err(|_| "Kadro bağlamı kapatılamadı.")? = None;
    status.last_seen_at = None;
    status.message =
        "Oyun bağlantısı kapandı. Yeniden açılacak FM27 bekleniyor; son kadro korunuyor.".into();
    status.error = Some(error.into());
    Ok(())
}

fn publish_capture_receipt(status: &mut LiveGameStatus, receipt: CaptureReceipt) -> Result<()> {
    // A committed snapshot remains historical data if the game disconnects
    // after commit, never an eligible receipt in the new connection.
    if status.state != LiveState::RuntimeReady
        || status.session_id != receipt.session_id
        || status.process_id != Some(receipt.process_id)
    {
        return Err(
            "Kadro kaydedildi ancak oyun bağlantısı değişti. Load Game ile yeniden oku.".into(),
        );
    }
    status.last_capture = Some(receipt);
    status.error = None;
    Ok(())
}

fn reject_pending(requests: &Receiver<Work>) -> Result<()> {
    loop {
        match requests.try_recv() {
            Ok(work) => {
                let _ = work.reply.send(Err(
                    "Oyun bağlantısı değişti; isteği yeniden hazırla.".into()
                ));
            }
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err("Oyun bağlantısı durduruldu.".into())
            }
        }
    }
}

fn rotate_descriptor(path: &Path, descriptor: &mut Descriptor) -> Result<()> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| "Yeni oyun oturumu oluşturulamadı.")?;
    let session_id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let next = Descriptor {
        protocol: descriptor.protocol,
        session_id,
        // This token authenticates the private listener's lifetime. The fresh
        // session ID scopes captures, queue entries and edits per connection.
        token: descriptor.token.clone(),
        socket: descriptor.socket.clone(),
        expected_executable: descriptor.expected_executable.clone(),
        expected_build: descriptor.expected_build.clone(),
    };
    require_private_file_if_present(path)?;
    let temporary = path.with_file_name(format!(".descriptor-{}.tmp", next.session_id));
    let result: Result<()> = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|_| "Yeni oyun bağlantısı tanımı oluşturulamadı.")?;
        file.write_all(&serde_json::to_vec(&next).map_err(|_| "Oturum kodlanamadı.")?)
            .and_then(|_| file.sync_all())
            .map_err(|_| "Yeni oyun bağlantısı tanımı kaydedilemedi.")?;
        fs::rename(&temporary, path).map_err(|_| "Oyun oturumu yenilenemedi.")?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result?;
    *descriptor = next;
    Ok(())
}

fn serve(
    listener: UnixListener,
    mut descriptor: Descriptor,
    descriptor_path: PathBuf,
    target: Arc<Target>,
    requests: Receiver<Work>,
    shared: &Shared,
    reset_policy: impl Fn() -> Result<()>,
) -> Result<()> {
    loop {
        target.unchanged()?;
        let error = serve_connection(
            &listener,
            &descriptor,
            &target,
            &requests,
            shared,
            &reset_policy,
        )
        .err()
        .unwrap_or_else(|| "Oyun bağlantısı kapandı.".into());
        invalidate_connection(shared, &error)?;
        reset_policy()?;
        reject_pending(&requests)?;
        if shared.stop.load(Ordering::Acquire) {
            return Err(error);
        }
        // A failed exchange is not replayed. The old stream is gone before
        // this fresh session is published and the listener accepts again.
        rotate_descriptor(&descriptor_path, &mut descriptor)?;
        shared
            .status
            .lock()
            .map_err(|_| "Oyun durumu güncellenemedi.")?
            .session_id = descriptor.session_id.clone();
    }
}

fn serve_connection(
    listener: &UnixListener,
    descriptor: &Descriptor,
    target: &Target,
    requests: &Receiver<Work>,
    shared: &Shared,
    reset_policy: &impl Fn() -> Result<()>,
) -> Result<()> {
    let (mut stream, peer) = loop {
        if shared.stop.load(Ordering::Acquire) {
            return Err("Oyun bağlantısı durduruldu.".into());
        }
        reject_pending(requests)?;
        match listener.accept() {
            Ok((mut stream, _)) => {
                let mut handshake = || -> Result<ObservedPeer> {
                    let peer = observe_peer(&stream, &target.executable)?;
                    stream
                        .set_nonblocking(true)
                        .map_err(|_| "Oyun bağlantısı hazırlanamadı.")?;
                    let bytes = receive_frame(&mut stream, shared, Duration::from_secs(15))?;
                    let loaded: Loaded = serde_json::from_slice(&bytes)
                        .map_err(|_| "Oyun bağlayıcısı tanınmadı.")?;
                    if loaded.r#type != "loaded"
                        || loaded.protocol != PROTOCOL
                        || loaded.process_id != peer.process_id
                        || loaded.architecture != "arm64"
                        || loaded.executable != target.executable
                        || !equal_secret(&loaded.token, &descriptor.token)
                        || !equal_secret(&loaded.session_id, &descriptor.session_id)
                    {
                        return Err("Oyun bağlayıcısının kimliği doğrulanamadı.".into());
                    }
                    target.unchanged()?;
                    Ok(peer)
                };
                match handshake() {
                    Ok(peer) => break (stream, peer),
                    Err(error) => {
                        if let Ok(mut status) = shared.status.lock() {
                            status.error = Some(error);
                        }
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25))
            }
            Err(_) => return Err("Oyun bağlantısı kabul edilemedi.".into()),
        }
    };
    // Reset even if a user enabled Editor while waiting for a new game.
    // A mode from an older game/session must never grant a new connection.
    reset_policy()?;
    {
        let mut status = shared
            .status
            .lock()
            .map_err(|_| "Oyun durumu güncellenemedi.")?;
        status.state = LiveState::ConnectorLoaded;
        status.process_id = Some(peer.process_id);
        status.user_id = Some(peer.user_id);
        status.message = "FM27 bağlayıcısı yüklendi. Oyunun hazırlanması bekleniyor.".into();
        status.last_seen_at = Some(Utc::now().to_rfc3339());
        status.error = None;
    }
    let bytes = receive_frame(&mut stream, shared, Duration::from_secs(320))?;
    let ready: Ready =
        serde_json::from_slice(&bytes).map_err(|_| "Oyun hazırlık yanıtı geçersiz.")?;
    if ready.r#type != "runtimeReady"
        || ready.protocol != PROTOCOL
        || ready.process_id != peer.process_id
        || ready.assemblies.is_empty()
        || ready.assemblies.len() > 4096
        || ready.assemblies.iter().any(|assembly| {
            assembly.name.len() > 512
                || assembly.name.chars().any(char::is_control)
                || assembly.classes > 100_000
        })
        || !ready
            .assemblies
            .iter()
            .any(|assembly| assembly.name == "Assembly-CSharp.dll")
    {
        return Err("Oyun çalışma ortamı doğrulanamadı.".into());
    }
    if observe_peer(&stream, &target.executable)? != peer {
        return Err("Oyun süreci değişti.".into());
    }
    target.unchanged()?;
    *shared
        .admission
        .lock()
        .map_err(|_| "Oyun oturumu açılamadı.")? = Some(Admission {
        peer,
        session_id: descriptor.session_id.clone(),
        session: LiveSession::new(
            target.game.clone(),
            peer,
            descriptor.session_id.clone(),
            descriptor.token.clone(),
        )
        .map_err(|e| e.to_string())?,
    });
    {
        let mut status = shared
            .status
            .lock()
            .map_err(|_| "Oyun durumu güncellenemedi.")?;
        status.state = LiveState::RuntimeReady;
        status.message = "FM27 bağlantısı hazır. Son kadro alımı ayrıca gösterilir.".into();
        status.last_seen_at = Some(Utc::now().to_rfc3339());
        status.error = None;
    }
    let mut next_id = 1u64;
    loop {
        if shared.stop.load(Ordering::Acquire) {
            return Err("Oyun bağlantısı durduruldu.".into());
        }
        let mut work = match requests.recv_timeout(Duration::from_millis(100)) {
            Ok(work) => work,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                require_idle_connection(&stream)?;
                continue;
            }
            Err(_) => return Err("Oyun bağlantısı durduruldu.".into()),
        };
        if work.session_id != descriptor.session_id {
            let _ = work.reply.send(Err(
                "Oyun bağlantısı değişti; isteği yeniden hazırla.".into()
            ));
            continue;
        }
        let mut exchange = || -> Result<RawReply> {
            if observe_peer(&stream, &target.executable)? != peer {
                return Err("Oyun süreci değişti.".into());
            }
            target.unchanged()?;
            let request_id = next_id;
            next_id = next_id
                .checked_add(1)
                .ok_or("Oyun istek sınırına ulaşıldı.")?;
            let record_probe =
                work.request.get("method").and_then(Value::as_str) == Some("recordProbe");
            let capture = work.request.get("method").and_then(Value::as_str) == Some("capture");
            let request = work
                .request
                .as_object_mut()
                .ok_or("Oyun isteği geçersiz.")?;
            request.insert("id".into(), json!(request_id));
            request.insert("token".into(), json!(descriptor.token));
            send_frame(&mut stream, &work.request, shared)?;
            // A normal capture also includes a bounded private-field join
            // while its owned roots remain alive, followed by cleanup. Await
            // that single receipt; never retry a request after writing it.
            let bytes = receive_frame(
                &mut stream,
                shared,
                Duration::from_secs(if record_probe {
                    60
                } else if capture {
                    40
                } else {
                    30
                }),
            )?;
            if observe_peer(&stream, &target.executable)? != peer {
                return Err("Oyun süreci değişti.".into());
            }
            target.unchanged()?;
            if let Ok(mut status) = shared.status.lock() {
                status.last_seen_at = Some(Utc::now().to_rfc3339());
            }
            Ok(RawReply {
                bytes,
                request_id,
                peer,
                session_id: descriptor.session_id.clone(),
            })
        };
        match exchange() {
            Ok(reply) => {
                let _ = work.reply.send(Ok(reply));
            }
            Err(error) => {
                let _ = work.reply.send(Err(error.clone()));
                return Err(error);
            }
        }
    }
}

fn observe_peer(stream: &UnixStream, expected: &Path) -> Result<ObservedPeer> {
    let mut uid = 0;
    let mut gid = 0;
    let mut pid = 0i32;
    let mut length = 4u32;
    // Darwin SDK sys/un.h: SOL_LOCAL=0, LOCAL_PEERPID=2. JSON cannot supply this.
    unsafe {
        if getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) != 0
            || getsockopt(
                stream.as_raw_fd(),
                0,
                2,
                (&mut pid as *mut i32).cast(),
                &mut length,
            ) != 0
            || uid != getuid()
            || pid <= 0
            || length != 4
        {
            return Err("Yerel oyun süreci doğrulanamadı.".into());
        }
        let mut buffer = [0u8; 4096];
        let size = proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32);
        if size <= 0 {
            return Err("Oyun sürecinin dosyası doğrulanamadı.".into());
        }
        let end = buffer
            .iter()
            .position(|b| *b == 0)
            .ok_or("Oyun süreci yolu geçersiz.")?;
        let actual = PathBuf::from(std::ffi::OsStr::from_bytes(&buffer[..end]));
        if fs::canonicalize(actual).map_err(|_| "Oyun süreci yolu bulunamadı.")? != expected {
            return Err("Bağlanan süreç seçilen FM27 oyunu değil.".into());
        }
    }
    Ok(ObservedPeer {
        process_id: pid as u32,
        user_id: uid,
    })
}

fn require_idle_connection(stream: &UnixStream) -> Result<()> {
    let mut byte = 0u8;
    // Darwin SDK sys/socket.h: MSG_PEEK=0x2, MSG_DONTWAIT=0x80.
    let result = unsafe {
        recv(
            stream.as_raw_fd(),
            (&mut byte as *mut u8).cast(),
            1,
            0x2 | 0x80,
        )
    };
    if result < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock {
        return Ok(());
    }
    Err(if result == 0 {
        "Oyun bağlantısı kapandı."
    } else {
        "Beklenmeyen oyun mesajı alındı."
    }
    .into())
}

fn transfer(
    stream: &mut UnixStream,
    buffer: &mut [u8],
    writing: bool,
    shared: &Shared,
    deadline: Instant,
) -> Result<()> {
    let mut offset = 0;
    while offset < buffer.len() {
        if shared.stop.load(Ordering::Acquire) {
            return Err("Oyun bağlantısı durduruldu.".into());
        }
        if Instant::now() >= deadline {
            return Err("Oyun bağlantısında yanıt süresi doldu.".into());
        }
        let result = if writing {
            stream.write(&buffer[offset..])
        } else {
            stream.read(&mut buffer[offset..])
        };
        match result {
            Ok(0) => return Err("Oyun bağlantısı kapandı.".into()),
            Ok(count) => offset += count,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err("Oyun mesajı aktarılamadı.".into()),
        }
    }
    Ok(())
}

fn receive_frame(stream: &mut UnixStream, shared: &Shared, timeout: Duration) -> Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let mut header = [0u8; 4];
    transfer(stream, &mut header, false, shared, deadline)?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return Err("Oyun mesajının boyutu geçersiz.".into());
    }
    let mut bytes = vec![0u8; length];
    transfer(stream, &mut bytes, false, shared, deadline)?;
    Ok(bytes)
}

fn send_frame(stream: &mut UnixStream, request: &Value, shared: &Shared) -> Result<()> {
    let mut bytes = serde_json::to_vec(request).map_err(|_| "Oyun isteği hazırlanamadı.")?;
    if bytes.is_empty() || bytes.len() > MAX_REQUEST_BYTES {
        return Err("Oyun isteğinin boyutu geçersiz.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    transfer(
        stream,
        &mut (bytes.len() as u32).to_le_bytes(),
        true,
        shared,
        deadline,
    )?;
    transfer(stream, &mut bytes, true, shared, deadline)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply<'a> {
    id: u64,
    ok: bool,
    #[serde(default, borrow, deserialize_with = "present_raw_value")]
    result: Option<&'a RawValue>,
    error: Option<String>,
}

fn present_raw_value<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<&'de RawValue>, D::Error> {
    <&RawValue>::deserialize(deserializer).map(Some)
}

fn unwrap_reply(
    bytes: &[u8],
    expected_id: u64,
    report_error: impl FnOnce(u64, &str),
) -> Result<Option<&[u8]>> {
    let Ok(reply) = serde_json::from_slice::<Reply<'_>>(bytes) else {
        return Ok(None);
    };
    if reply.id != expected_id {
        return Err("Oyun yanıtının istek kimliği eşleşmiyor.".into());
    }
    if !reply.ok {
        let error = reply.error.as_deref().unwrap_or("");
        report_error(reply.id, error);
        return Err(native_error_message(error).into());
    }
    if reply.error.is_some() {
        return Err("Oyun yanıtı tutarsız.".into());
    }
    reply
        .result
        .map(|raw| Some(raw.get().as_bytes()))
        .ok_or_else(|| "Oyun yanıtı veri içermiyor.".into())
}

fn native_error_message(error: &str) -> &'static str {
    match error {
        "normalTacticUnresolved" => "Önce bekleyen taktik işleminin durumunu Asistan’dan oku. Sonuç belirsizken Load Game ve yeni değişiklikler bekler; eski komut tekrar gönderilmez. Bağlantı değiştiği için durum okunamıyorsa FM27’yi tamamen kapatıp aç veya farklı bir kariyer yükle; belirsiz kayıt korunur.",
        "nativeEngineActionUnresolved" => "Oyun içindeki okuma veya değişiklik hâlâ sürüyor. Bitene kadar Load Game bekler; önceki değişikliği tekrar gönderme.",
        "Native plugin size differs from the pinned image"
        | "Native image hash or identity changed during verification" => "Bu işlem için yüklü FM sürümünün uyumluluğu doğrulanamadı.",
        "This normal Tempo subset requires no applicable set-piece history; existing-history callbacks are not admitted" => "Bu kariyerde duran top geçmişi varken normal taktik uygulaması bu sürümde henüz desteklenmiyor. Taktik taslağını ve varsa bekleyen işlemin durumunu Asistan’dan kontrol et.",
        "Game subsystems have not initialized" | "Binding subsystem is not running" => "FM27 henüz hazırlanıyor. Kariyerin yüklenmesini bekleyip Kadro ekranını aç, sonra yeniden dene. Kayıtlı kadro korunuyor.",
        "Wait until the game is paused and saving has finished" => "Oyunu duraklatıp kayıt işleminin bitmesini bekle, ardından kadroyu yeniden al. Kayıtlı kadro korunuyor.",
        "Current manager is unavailable" | "Current club team is unavailable" => "Önce FM27’de bir kariyer yükle ve kendi takımının Kadro ekranını aç. Kayıtlı kadro korunuyor.",
        "Open the squad screen so the current club name is cached"
        | "Player data is not yet cached; open the complete squad list"
        | "A stable player UID is missing from the game cache"
        | "A player name is not cached; open the complete squad list"
        | "A player position is not cached; open the complete squad list"
        | "A valid morale value is not cached"
        | "Exactly one current first-team player source is required" => "FM27’de Kadro ekranını aç. Oyuncu listesini en alta kadar kaydırıp yüklenmesini bekle, sonra yeniden dene. Kayıtlı kadro korunuyor.",
        "Binding data changed during capture" | "Game bindings changed during capture; retry"
        | "Game roster changed during capture; retry" | "Game state changed during capture; retry" => "Oyun durumu alım sırasında değişti. Oyunu duraklatıp yeniden dene. Kayıtlı kadro korunuyor.",
        value if value.starts_with("Game binding ") && value.ends_with(" is not cached") => "Oyunun verileri henüz hazır değil. FM27’de Kadro ekranını açıp yüklenmesini bekle, sonra yeniden dene. Kayıtlı kadro korunuyor.",
        _ => "Oyun bu okuma isteğini tamamlayamadı. Kayıtlı kadro korunuyor.",
    }
}

fn equal_secret(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |d, (a, b)| d | (a ^ b))
            == 0
}

pub(crate) fn validate_request(request: &Value) -> Result<()> {
    let object = request.as_object().ok_or("Oyun isteği bir nesne olmalı.")?;
    let method = object
        .get("method")
        .and_then(Value::as_str)
        .ok_or("Oyun isteği türü gerekli.")?;
    if method == "prefetchProbe" {
        // This diagnostic creates only its own read interests for one current
        // first-team player. It never accepts a path, pointer or method name.
        let (field, maximum) = match object.get("phase").and_then(Value::as_str) {
            Some("begin") => ("playerId", u32::MAX as u64),
            Some("poll" | "cancel") => ("probeId", (1u64 << 53) - 1),
            _ => return Err("Özellik okuma aşaması geçersiz.".into()),
        };
        if object.len() != 3
            || object
                .keys()
                .any(|key| !["method", "phase", field].contains(&key.as_str()))
            || object
                .get(field)
                .and_then(Value::as_u64)
                .is_none_or(|id| id == 0 || id > maximum)
        {
            return Err("Özellik okuma kimliği veya alanları geçersiz.".into());
        }
        return Ok(());
    }
    if method == "financeSnapshot" {
        if object.len() != 2
            || !object.contains_key("kind")
            || serde_json::from_value::<fm27_core::finance_tables::FinanceTableKind>(
                object["kind"].clone(),
            )
            .is_err()
        {
            return Err("Yalnız desteklenen iki mali tablo okunabilir.".into());
        }
        return Ok(());
    }
    let fields: &[&str] = match method {
        "capture"
        | "release"
        | "ribbonStatus"
        | "recordProbe"
        | "engineProof"
        | "tacticProbe"
        | "contextProbe"
        | "tacticCatalog"
        | "tacticSnapshot"
        | "staffSnapshot"
        | "tacticWriteReadiness" => &[],
        "object" | "typed" => &["handle"],
        "list" | "array" => &["handle", "start", "limit"],
        "contexts" => &["handle", "property", "limit"],
        "bindings" => &["prefix", "limit", "depth"],
        "classes" => &["image", "filter"],
        "class" => &["image", "class"],
        "static" => &["image", "class", "field"],
        _ => return Err("Yalnızca desteklenen oyun okuma isteklerine izin verilir.".into()),
    };
    if object
        .keys()
        .any(|key| key != "method" && !fields.contains(&key.as_str()))
    {
        return Err("Oyun isteği desteklenmeyen bir alan içeriyor.".into());
    }
    for key in ["handle", "start", "limit", "depth"] {
        if let Some(value) = object.get(key) {
            let number = value
                .as_u64()
                .ok_or("Oyun isteği sayısal alanı geçersiz.")?;
            let maximum = match key {
                "handle" => usize::MAX as u64,
                "start" => 1_000_000,
                "depth" => 16,
                _ => match method {
                    "bindings" => 3000,
                    "contexts" => 2000,
                    _ => 500,
                },
            };
            if number > maximum || (key == "handle" || key == "limit") && number == 0 {
                return Err("Oyun isteği okuma sınırlarını aşıyor.".into());
            }
        }
    }
    for key in ["prefix", "property", "image", "filter", "class", "field"] {
        if let Some(value) = object.get(key) {
            let string = value.as_str().ok_or("Oyun isteği metin alanı geçersiz.")?;
            if string.len() > 1024 || string.chars().any(char::is_control) {
                return Err("Oyun isteği metin sınırlarını aşıyor.".into());
            }
        }
    }
    if ["object", "typed", "list", "array"].contains(&method) && !object.contains_key("handle") {
        return Err("Oyun isteği nesne kimliği içermeli.".into());
    }
    if serde_json::to_vec(request)
        .map_err(|_| "Oyun isteği geçersiz.")?
        .len()
        > MAX_REQUEST_BYTES - 256
    {
        return Err("Oyun isteğinin boyutu geçersiz.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ProtocolHost {
        directory: PathBuf,
        descriptor: PathBuf,
        shared: Arc<Shared>,
        commands: Option<SyncSender<Work>>,
        worker: Option<JoinHandle<Result<()>>>,
        policy_resets: Arc<std::sync::atomic::AtomicUsize>,
    }
    impl ProtocolHost {
        fn start() -> Self {
            let mut random = [0u8; 16];
            getrandom::fill(&mut random).unwrap();
            let nonce: String = random.iter().map(|b| format!("{b:02x}")).collect();
            let directory = PathBuf::from("/private/tmp").join(format!("fm27-reconnect-{nonce}"));
            DirBuilder::new().mode(0o700).create(&directory).unwrap();
            let socket = directory.join("bridge.sock");
            let listener = UnixListener::bind(&socket).unwrap();
            listener.set_nonblocking(true).unwrap();
            let executable = fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
            let game = GameIdentity {
                bundle_id: fm27_core::live::GAME_BUNDLE_ID.into(),
                build: PINNED_BUILD.into(),
                architecture: Architecture::Arm64,
                store: GameStore::Steam,
                image_sha256: PINNED_IMAGE_SHA256.into(),
            };
            // Protocol fixture only: the real current test process supplies
            // genuine OS credentials, not a claimed FM executable/hash test.
            let target = Arc::new(Target {
                executable: executable.clone(),
                files: Vec::new(),
                game: game.clone(),
            });
            let mut descriptor = Descriptor {
                protocol: PROTOCOL,
                session_id: nonce,
                token: "a".repeat(64),
                socket,
                expected_executable: executable,
                expected_build: PINNED_BUILD.into(),
            };
            let path = directory.join("descriptor.json");
            rotate_descriptor(&path, &mut descriptor).unwrap();
            let shared = Arc::new(Shared {
                status: Mutex::new(LiveGameStatus {
                    state: LiveState::Waiting,
                    message: String::new(),
                    game,
                    session_id: descriptor.session_id.clone(),
                    process_id: None,
                    user_id: None,
                    last_seen_at: None,
                    last_capture: None,
                    busy: false,
                    error: None,
                }),
                admission: Arc::new(Mutex::new(None)),
                captured_context: Mutex::new(None),
                busy: AtomicBool::new(false),
                stop: AtomicBool::new(false),
            });
            let (commands, requests) = mpsc::sync_channel(1);
            let worker_shared = shared.clone();
            let worker_path = path.clone();
            let policy_resets = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let worker_resets = policy_resets.clone();
            let worker = thread::spawn(move || {
                serve(
                    listener,
                    descriptor,
                    worker_path,
                    target,
                    requests,
                    &worker_shared,
                    || {
                        worker_resets.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    },
                )
            });
            Self {
                directory,
                descriptor: path,
                shared,
                commands: Some(commands),
                worker: Some(worker),
                policy_resets,
            }
        }
        fn wait(&self, mut ready: impl FnMut(&LiveGameStatus) -> bool) {
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                if ready(&self.shared.status.lock().unwrap()) {
                    return;
                }
                assert!(Instant::now() < until, "Protocol fixture deadline exceeded");
                thread::sleep(Duration::from_millis(5));
            }
        }
        fn client(&self, disconnect_without_reply: bool) -> (mpsc::Sender<()>, JoinHandle<Value>) {
            let path = self.descriptor.clone();
            let shared = self.shared.clone();
            let (close, closing) = mpsc::channel();
            let worker = thread::spawn(move || {
                let file = File::open(path).unwrap();
                let mut bytes = Vec::new();
                file.take(8193).read_to_end(&mut bytes).unwrap();
                assert!(bytes.len() <= 8192);
                let descriptor: Value = serde_json::from_slice(&bytes).unwrap();
                let mut stream =
                    UnixStream::connect(descriptor["socket"].as_str().unwrap()).unwrap();
                stream.set_nonblocking(true).unwrap();
                send_frame(
                    &mut stream,
                    &json!({"type":"loaded","protocol":PROTOCOL,
                    "token":descriptor["token"],"sessionId":descriptor["sessionId"],
                    "processId":std::process::id(),"architecture":"arm64",
                    "executable":descriptor["expectedExecutable"]}),
                    &shared,
                )
                .unwrap();
                send_frame(&mut stream, &json!({"type":"runtimeReady","protocol":PROTOCOL,
                    "processId":std::process::id(),"assemblies":[{"name":"Assembly-CSharp.dll","classes":1}]}), &shared).unwrap();
                let bytes = receive_frame(&mut stream, &shared, Duration::from_secs(5)).unwrap();
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                if !disconnect_without_reply {
                    send_frame(
                        &mut stream,
                        &json!({"id":request["id"],"ok":true,
                        "result":if request["method"]=="contextProbe" {json!({"fingerprint":"a".repeat(64)})} else {json!({"receivedMethod":request["method"]})}}),
                        &shared,
                    )
                    .unwrap();
                    let _ = closing.recv_timeout(Duration::from_secs(5));
                }
                request
            });
            (close, worker)
        }
        fn request(&self, session: &str, method: &str) -> Result<RawReply> {
            let (reply, response) = tokio::sync::oneshot::channel();
            self.commands
                .as_ref()
                .unwrap()
                .send(Work {
                    session_id: session.into(),
                    request: json!({"method":method}),
                    reply,
                })
                .unwrap();
            response.blocking_recv().unwrap()
        }
        fn session(&self) -> String {
            self.shared.status.lock().unwrap().session_id.clone()
        }
    }
    impl Drop for ProtocolHost {
        fn drop(&mut self) {
            self.shared.stop.store(true, Ordering::Release);
            self.commands.take();
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            let _ = fs::remove_file(&self.descriptor);
            let _ = fs::remove_file(self.directory.join("bridge.sock"));
            let _ = fs::remove_dir(&self.directory);
        }
    }

    #[test]
    fn context_proof_is_fixed_and_bound_to_peer_session_and_world() {
        assert!(validate_request(&json!({"method":"contextProbe"})).is_ok());
        assert!(validate_request(&json!({"method":"contextProbe","path":"game"})).is_err());
        for value in [
            Value::Null,
            json!({"fingerprint":"a".repeat(63)}),
            json!({"fingerprint":"A".repeat(64)}),
            json!({"fingerprint":"a".repeat(64),"loadStamp":1}),
            json!({"fingerprint":"a".repeat(64),"reportLoad":null}),
            json!({"fingerprint":"a".repeat(64),"reportLoad":"b".repeat(65)}),
            json!({"fingerprint":"a".repeat(64),"reportLoad":"b".repeat(64),"extra":true}),
        ] {
            assert!(context_digests(&value).is_err());
        }
        let (fingerprint, old_report_load) =
            context_digests(&json!({"fingerprint":"a".repeat(64)})).unwrap();
        assert_eq!(old_report_load, None);
        let (_, report_load) =
            context_digests(&json!({"fingerprint":fingerprint,"reportLoad":"b".repeat(64)}))
                .unwrap();
        assert_eq!(report_load.as_deref(), Some("b".repeat(64).as_str()));
        let peer = ObservedPeer {
            process_id: 41,
            user_id: 501,
        };
        let context = CapturedContext {
            peer,
            session_id: "one".into(),
            fingerprint: fingerprint.clone(),
            captured_at: "date".into(),
            roster_revision: "revision".into(),
        };
        let mut probe = ContextProbe {
            peer,
            session_id: "one".into(),
            fingerprint,
            report_load,
        };
        assert!(context.matches(&probe));
        probe.peer.process_id += 1;
        assert!(!context.matches(&probe));
        probe.peer = peer;
        probe.session_id = "two".into();
        assert!(!context.matches(&probe));
        probe.session_id = "one".into();
        probe.fingerprint = "b".repeat(64);
        assert!(!context.matches(&probe));
    }

    #[test]
    fn native_context_proof_cannot_resume_after_reconnect_even_with_equal_fingerprint() {
        let host = ProtocolHost::start();
        let (close, first) = host.client(false);
        host.wait(|s| s.state == LiveState::RuntimeReady);
        let session = host.session();
        let reply = host.request(&session, "contextProbe").unwrap();
        let data = unwrap_reply(&reply.bytes, reply.request_id)
            .unwrap()
            .unwrap();
        let (fingerprint, _) = context_digests(&serde_json::from_slice(data).unwrap()).unwrap();
        let context = CapturedContext {
            peer: reply.peer,
            session_id: reply.session_id,
            fingerprint,
            captured_at: "date".into(),
            roster_revision: "revision".into(),
        };
        *host.shared.captured_context.lock().unwrap() = Some(context.clone());
        close.send(()).unwrap();
        assert_eq!(first.join().unwrap()["method"], "contextProbe");
        host.wait(|s| s.state == LiveState::Disconnected && s.session_id != session);
        assert!(host.shared.captured_context.lock().unwrap().is_none());
        let (close, second) = host.client(false);
        host.wait(|s| s.state == LiveState::RuntimeReady);
        let reply = host.request(&host.session(), "contextProbe").unwrap();
        let data = unwrap_reply(&reply.bytes, reply.request_id)
            .unwrap()
            .unwrap();
        let probe = ContextProbe {
            peer: reply.peer,
            session_id: reply.session_id,
            fingerprint: context_digests(&serde_json::from_slice(data).unwrap())
                .unwrap()
                .0,
            report_load: None,
        };
        assert_eq!(context.fingerprint, probe.fingerprint);
        assert!(!context.matches(&probe));
        close.send(()).unwrap();
        assert_eq!(second.join().unwrap()["method"], "contextProbe");
    }

    #[test]
    fn reconnect_rotates_scope_revokes_receipts_and_never_replays_a_sent_request() {
        let host = ProtocolHost::start();
        let (close_first, first) = host.client(false);
        host.wait(|s| s.state == LiveState::RuntimeReady);
        let first_session = host.session();
        let first_reply = host.request(&first_session, "ribbonStatus").unwrap();
        assert_eq!(first_reply.session_id, first_session);
        let first_receipt = {
            let mut status = host.shared.status.lock().unwrap();
            let receipt = CaptureReceipt {
                game: status.game.clone(),
                process_id: std::process::id(),
                user_id: unsafe { getuid() },
                session_id: first_session.clone(),
                sequence: 1,
                captured_at: Utc::now().to_rfc3339(),
                verified_at: Utc::now().to_rfc3339(),
                career_id: None,
                game_date: "2026-06-29".into(),
                player_count: 1,
            };
            publish_capture_receipt(&mut status, receipt.clone()).unwrap();
            receipt
        };
        close_first.send(()).unwrap();
        assert_eq!(first.join().unwrap()["method"], "ribbonStatus");
        host.wait(|s| s.state == LiveState::Disconnected && s.session_id != first_session);
        assert_eq!(host.policy_resets.load(Ordering::SeqCst), 2);
        assert!(host.shared.admission.lock().unwrap().is_none());
        {
            let status = host.shared.status.lock().unwrap();
            assert!(status.last_capture.is_none());
            assert!(status.process_id.is_none());
            assert!(status.user_id.is_none());
        }
        let (_close_second, second) = host.client(true);
        host.wait(|s| s.state == LiveState::RuntimeReady);
        let second_session = host.session();
        assert_ne!(first_session, second_session);
        assert_eq!(host.policy_resets.load(Ordering::SeqCst), 3);
        {
            let mut status = host.shared.status.lock().unwrap();
            assert!(publish_capture_receipt(&mut status, first_receipt).is_err());
            assert!(status.last_capture.is_none());
        }
        // An old queued request is rejected even for the same real OS peer.
        assert!(host.request(&first_session, "ribbonStatus").is_err());
        // The peer consumes this request but closes before acknowledging it.
        // The following connection must not receive it again.
        assert!(host.request(&second_session, "gameEdit").is_err());
        assert_eq!(second.join().unwrap()["method"], "gameEdit");
        host.wait(|s| s.state == LiveState::Disconnected && s.session_id != second_session);
        let (close_third, third) = host.client(false);
        host.wait(|s| s.state == LiveState::RuntimeReady);
        let third_session = host.session();
        assert_ne!(second_session, third_session);
        let third_reply = host.request(&third_session, "ribbonStatus").unwrap();
        assert_eq!(third_reply.session_id, third_session);
        assert!(host.shared.status.lock().unwrap().last_capture.is_none());
        close_third.send(()).unwrap();
        assert_eq!(third.join().unwrap()["method"], "ribbonStatus");
    }

    #[test]
    fn per_reply_redaction_keeps_old_session_secrets_out_after_rotation() {
        let old = "a".repeat(32);
        let token = "b".repeat(64);
        let text = format!("{{\"sessionId\":\"{old}\",\"token\":\"{token}\",\"players\":30}}");
        let safe = redact_connection_text(text.as_bytes(), &token, &old).unwrap();
        assert!(!safe.contains(&old));
        assert!(!safe.contains(&token));
        assert_eq!(serde_json::from_str::<Value>(&safe).unwrap()["players"], 30);
    }

    fn unwrap_reply(bytes: &[u8], expected_id: u64) -> Result<Option<&[u8]>> {
        super::unwrap_reply(bytes, expected_id, |_, _| {})
    }

    #[test]
    fn native_failure_is_reported_privately_before_safe_public_guidance() {
        let mut observed = None;
        let result = super::unwrap_reply(
            br#"{"id":8,"ok":false,"error":"Game binding GameProcessing is not cached"}"#,
            8,
            |id, error| {
                observed = Some((id, error.to_owned()));
            },
        );
        assert_eq!(
            observed,
            Some((8, "Game binding GameProcessing is not cached".into()))
        );
        let message = result.unwrap_err();
        assert!(message.contains("Kadro ekranını açıp"));
        assert!(!message.contains("GameProcessing"));
        assert!(native_error_message("Binding subsystem is not running")
            .contains("FM27 henüz hazırlanıyor"));
        for reason in [
            "Native plugin size differs from the pinned image",
            "Native image hash or identity changed during verification",
        ] {
            assert_eq!(
                native_error_message(reason),
                "Bu işlem için yüklü FM sürümünün uyumluluğu doğrulanamadı."
            );
        }
        assert_eq!(
            native_error_message("unrecognized secret"),
            "Oyun bu okuma isteğini tamamlayamadı. Kayıtlı kadro korunuyor."
        );
        assert!(
            native_error_message("Wait until the game is paused and saving has finished")
                .contains("kayıt işleminin bitmesini bekle")
        );
    }

    #[test]
    fn only_bounded_passive_requests_and_64_bit_handles_are_accepted() {
        for request in [
            json!({"method":"object","handle": 4_400_000_001u64}),
            json!({"method":"bindings","limit":3000,"depth":16}),
            json!({"method":"contexts","property":"humanMainTeamplayers","limit":100}),
            json!({"method":"capture"}),
            json!({"method":"ribbonStatus"}),
            json!({"method":"recordProbe"}),
            json!({"method":"engineProof"}),
            json!({"method":"tacticProbe"}),
        ] {
            assert!(validate_request(&request).is_ok(), "{request}");
        }
        for request in [
            json!({"method":"write","address":1}),
            json!({"method":"object","handle":1,"token":"fake"}),
            json!({"method":"array","handle":1,"limit":501}),
            json!({"method":"list","handle":1,"start":1_000_001}),
            json!({"method":"object","handle":0}),
            json!({"method":"bindings","depth":17}),
            json!({"method":"capture","roster":{}}),
            json!({"method":"ribbonStatus","address":1}),
            json!({"method":"recordProbe","pid":123}),
            json!({"method":"recordProbe","address":1}),
            json!({"method":"recordProbe","players":[13158205]}),
            json!({"method":"engineProof","address":1}),
            json!({"method":"engineProof","field":"currentAbility","requestedNative":200}),
            json!({"method":"tacticProbe","path":"Arbitrary.Property"}),
            json!({"method":"tacticProbe","address":1}),
        ] {
            assert!(validate_request(&request).is_err(), "{request}");
        }
    }

    #[test]
    fn property_probe_cannot_become_an_arbitrary_invoke_or_cross_phase_request() {
        for request in [
            json!({"method":"prefetchProbe","phase":"begin","playerId":13158205}),
            json!({"method":"prefetchProbe","phase":"poll","probeId":1}),
            json!({"method":"prefetchProbe","phase":"cancel","probeId":2}),
        ] {
            assert!(validate_request(&request).is_ok(), "{request}");
        }
        for request in [
            json!({"method":"prefetchProbe","phase":"begin","playerId":0}),
            json!({"method":"prefetchProbe","phase":"begin","playerId":4_294_967_296u64}),
            json!({"method":"prefetchProbe","phase":"begin","playerId":1,"properties":["Name"]}),
            json!({"method":"prefetchProbe","phase":"begin","probeId":1}),
            json!({"method":"prefetchProbe","phase":"poll","playerId":1}),
            json!({"method":"prefetchProbe","phase":"poll","probeId":1,"playerId":1}),
            json!({"method":"prefetchProbe","phase":"invoke","probeId":1}),
            json!({"method":"prefetchProbe","phase":"cancel","probeId":9_007_199_254_740_992u64}),
            json!({"method":"prefetchProbe","phase":"cancel","probeId":1.5}),
            json!({"method":"prefetchProbe","phase":"cancel","probeId":1,"address":1}),
        ] {
            assert!(validate_request(&request).is_err(), "{request}");
        }
    }

    #[test]
    fn response_preserves_raw_capture_bytes_and_checks_request_identity() {
        let raw = br#"{"id":7,"ok":true,"result":{ "protocol":1, "sequence":2 }}"#;
        assert_eq!(
            unwrap_reply(raw, 7).unwrap().unwrap(),
            br#"{ "protocol":1, "sequence":2 }"#
        );
        assert!(unwrap_reply(raw, 8).is_err());
        assert!(unwrap_reply(br#"{"id":7,"ok":false,"error":"secret"}"#, 7)
            .unwrap_err()
            .contains("Kayıtlı kadro korunuyor"));
        assert!(!unwrap_reply(br#"{"id":7,"ok":false,"error":"secret"}"#, 7)
            .unwrap_err()
            .contains("secret"));
        assert!(unwrap_reply(br#"{"protocol":1}"#, 7).unwrap().is_none());
        assert_eq!(
            unwrap_reply(br#"{"id":7,"ok":true,"result":null}"#, 7)
                .unwrap()
                .unwrap(),
            b"null"
        );
    }

    #[test]
    fn universal_arm64_tables_require_real_bounded_matching_slices() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_file(self.0.join("image.bin"));
                let _ = fs::remove_dir(&self.0);
            }
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).unwrap();
        let directory = std::env::temp_dir().join(format!(
            "fm27-macho-test-{}",
            random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ));
        DirBuilder::new().mode(0o700).create(&directory).unwrap();
        let fixture = Fixture(directory);
        let path = fixture.0.join("image.bin");
        let mut fat = vec![0u8; 320];
        fat[..4].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbe]);
        fat[4..8].copy_from_slice(&2u32.to_be_bytes());
        for (entry, cpu, offset) in [(8, 0x0100_0007u32, 128u32), (28, 0x0100_000cu32, 256u32)] {
            fat[entry..entry + 4].copy_from_slice(&cpu.to_be_bytes());
            fat[entry + 8..entry + 12].copy_from_slice(&offset.to_be_bytes());
            fat[entry + 12..entry + 16].copy_from_slice(&64u32.to_be_bytes());
            fat[offset as usize..offset as usize + 4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
            fat[offset as usize + 4..offset as usize + 8].copy_from_slice(&cpu.to_le_bytes());
        }
        fs::write(&path, &fat).unwrap();
        assert!(require_arm64(&path).is_ok());
        for (range, bytes) in [
            (4..8, 17u32.to_be_bytes()),
            (36..40, 1000u32.to_be_bytes()),
            (260..264, 0x0100_0007u32.to_le_bytes()),
        ] {
            let mut bad = fat.clone();
            bad[range].copy_from_slice(&bytes);
            fs::write(&path, bad).unwrap();
            assert!(require_arm64(&path).is_err());
        }
        let mut fat64 = vec![0u8; 128];
        fat64[..4].copy_from_slice(&[0xca, 0xfe, 0xba, 0xbf]);
        fat64[4..8].copy_from_slice(&1u32.to_be_bytes());
        fat64[8..12].copy_from_slice(&0x0100_000cu32.to_be_bytes());
        fat64[16..24].copy_from_slice(&64u64.to_be_bytes());
        fat64[24..32].copy_from_slice(&64u64.to_be_bytes());
        fat64[64..68].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
        fat64[68..72].copy_from_slice(&0x0100_000cu32.to_le_bytes());
        fs::write(&path, fat64).unwrap();
        assert!(require_arm64(&path).is_ok());
    }
}
