//! Production entry point: one invisible service for the lifetime of FM.
//! It never initializes a desktop window or captures/edits a career on launch.
use crate::{game_install, service::InGameService};
use serde_json::json;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

type Result<T> = std::result::Result<T, String>;

fn data_directory() -> Result<PathBuf> {
    let path = if let Some(path) = std::env::var_os("FM27_DATA_DIR") {
        PathBuf::from(path)
    } else {
        PathBuf::from(std::env::var_os("HOME").ok_or("Kullanıcı klasörü bulunamadı.")?)
            .join("Library/Application Support/studio.kutra.fm27assistant")
    };
    if !path.is_absolute() {
        return Err("Asistan veri klasörü mutlak bir yol olmalı.".into());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&path)
        .map_err(|_| "Asistan veri klasörü oluşturulamadı.")?;
    let metadata = fs::symlink_metadata(&path).map_err(|_| "Asistan veri klasörü okunamadı.")?;
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    if !metadata.is_dir()
        || metadata.file_type().is_symlink()
        || metadata.uid() != unsafe { getuid() }
    {
        return Err("Asistan veri klasörü bu kullanıcıya ait güvenli bir klasör olmalı.".into());
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))
        .map_err(|_| "Asistan veri klasörü korunamadı.")?;
    fs::canonicalize(path).map_err(|_| "Asistan veri klasörü bulunamadı.".into())
}

fn acquire(data: &Path) -> Result<Option<File>> {
    const O_NOFOLLOW: i32 = 0x0000_0100;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(data.join("launcher.lock"))
        .map_err(|_| "Asistan başlatma kilidi açılamadı.")?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(_) => Err("Asistan başlatma kilidi doğrulanamadı.".into()),
    }
}

fn report(data: &Path, stage: &str, message: &str, game_pid: Option<u32>) -> Result<()> {
    let message: String = message
        .chars()
        .filter(|c| !c.is_control())
        .take(1000)
        .collect();
    let bytes = serde_json::to_vec_pretty(&json!({
        "stage":stage,"message":message,"gamePid":game_pid,
        "updatedAt":chrono::Utc::now().to_rfc3339(),
        "separateWindow":false,
    }))
    .map_err(|_| "Asistan durumu hazırlanamadı.")?;
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|_| "Asistan durum kimliği oluşturulamadı.")?;
    let nonce: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let pending = data.join(format!(".launcher-status-{nonce}.tmp"));
    let mut created = false;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&pending)?;
        created = true;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&pending, data.join("launcher-status.json"))
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(&pending);
    }
    result.map_err(|_| "Asistan durumu kaydedilemedi.".into())
}

fn bundled_library() -> Result<PathBuf> {
    let executable = std::env::current_exe().map_err(|_| "Asistan uygulaması bulunamadı.")?;
    let contents = executable
        .parent()
        .and_then(Path::parent)
        .ok_or("Asistan paketi geçersiz.")?;
    let library = fs::canonicalize(contents.join("Resources/native/libfm27_native.dylib"))
        .map_err(|_| "Paket içindeki oyun bileşeni bulunamadı.")?;
    let status = Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(&library)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "Oyun bileşeninin imzası kontrol edilemedi.")?;
    if !status.success() {
        return Err("Oyun bileşeninin imzası geçerli değil. Asistan paketini yeniden kur.".into());
    }
    Ok(library)
}

async fn launch(data: &Path) -> Result<()> {
    let executable = fs::canonicalize(game_install::resolve()?)
        .map_err(|_| "FM27’nin Steam uygulaması bulunamadı.")?;
    if game_install::is_running(&executable)? {
        return Err(
            "FM27 zaten açık. İlerlemeni kaydedip oyunu tamamen kapat; sonra FM27 Assistant’ı aç."
                .into(),
        );
    }
    let library = bundled_library()?;
    let folder = executable
        .ancestors()
        .nth(4)
        .ok_or("FM27 klasörü bulunamadı.")?;
    let service = InGameService::start(data, &executable).await?;
    let descriptor = service.game.descriptor_path().to_owned();
    let child = Command::new(&executable)
        .current_dir(folder)
        .env("FM27_LIVE_DESCRIPTOR", descriptor)
        .env("FM27_NATIVE_PAGE", "1")
        .env("DYLD_INSERT_LIBRARIES", library)
        // Steam otherwise replaces this process and drops the launch component.
        .env("SteamAppId", "4530370")
        .env("SteamGameId", "4530370")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(_) => {
            service.shutdown().await;
            return Err("FM27 başlatılamadı. Steam’in açık olduğunu kontrol et.".into());
        }
    };
    let pid = child.id();
    let mut previous = None;
    let mut ever_ready = false;
    let result = loop {
        match child.try_wait() {
            Ok(Some(exit)) => {
                if !exit.success() {
                    break Err("FM27 başlatma sırasında hata ile kapandı.".to_owned());
                }
                if !ever_ready {
                    break Err("FM27, Asistan bağlantısı hazır olmadan kapandı.".to_owned());
                }
                if game_install::is_running(&executable).unwrap_or(true) {
                    break Err("FM27 farklı bir süreçte yeniden açıldı. Oyunu kapattıktan sonra FM27 Assistant üzerinden aç.".to_owned());
                }
                break Ok(());
            }
            Ok(None) => {}
            Err(_) => break Err("FM27 çalışma durumu okunamadı.".to_owned()),
        }
        let state = match service.game.status() {
            Ok(state) => state,
            Err(error) => break Err(error),
        };
        ever_ready |= state.state == crate::live_game::LiveState::RuntimeReady;
        if previous.as_ref() != Some(&state.state) {
            // No token, native handle or private player value enters this report.
            let _ = report(data, "running", &state.message, Some(pid));
            previous = Some(state.state);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    service.shutdown().await;
    if result.is_ok() {
        let _ = report(
            data,
            "stopped",
            "FM27 kapandı; Asistan hizmeti kapatıldı.",
            None,
        );
    }
    result
}

pub fn run() -> Result<()> {
    let data = data_directory()?;
    let Some(_lease) = acquire(&data)? else {
        // A second Finder click leaves the existing invisible host in charge.
        return Ok(());
    };
    let runtime = tokio::runtime::Runtime::new().map_err(|_| "Asistan başlatılamadı.")?;
    let result = runtime.block_on(launch(&data));
    if let Err(error) = &result {
        let _ = report(&data, "attentionRequired", error, None);
    }
    result
}
