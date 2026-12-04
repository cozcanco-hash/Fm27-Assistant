//! Explicitly enabled, local-file diagnostics for the native read-only adapter.
//! This module registers no frontend command or network service.
#![cfg(target_os = "macos")]

use crate::live_game::{self, LiveGame};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Arc,
    thread::{self, JoinHandle},
    time::Duration,
};

type Result<T> = std::result::Result<T, String>;
const MAX_COMMAND_BYTES: usize = 16 * 1024;
const MAX_RESULT_BYTES: usize = fm27_core::live::MAX_FRAME_BYTES + 1024;
const MAX_ERROR_BYTES: usize = 512;
// Darwin SDK fcntl.h: never follow a command/output-file symlink.
const O_NOFOLLOW: i32 = 0x0000_0100;
unsafe extern "C" {
    fn getuid() -> u32;
}

pub(crate) struct DiagnosticsDirectory {
    directory: PathBuf,
}

impl DiagnosticsDirectory {
    fn open(directory: PathBuf) -> Result<Self> {
        if !directory.is_absolute() {
            return Err("Tanılama klasörü mutlak bir yol olmalı.".into());
        }
        match DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err("Özel tanılama klasörü oluşturulamadı.".into()),
        }
        require_private_directory(&directory)?;
        let directory = fs::canonicalize(directory).map_err(|_| "Tanılama klasörü bulunamadı.")?;
        Ok(Self { directory })
    }

    fn read(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        require_private_directory(&self.directory)?;
        let path = self.directory.join(name);
        let before = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("Tanılama dosyası okunamadı.".into()),
        };
        require_private_file(&before)?;
        if before.len() > limit as u64 {
            return Err("Tanılama dosyası boyut sınırını aşıyor.".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW)
            .open(path)
            .map_err(|_| "Tanılama dosyası güvenli biçimde açılamadı.")?;
        let opened = file
            .metadata()
            .map_err(|_| "Tanılama dosyası doğrulanamadı.")?;
        require_private_file(&opened)?;
        if opened.dev() != before.dev() || opened.ino() != before.ino() {
            return Err("Tanılama dosyası okuma sırasında değişti.".into());
        }
        let mut bytes = Vec::new();
        file.take((limit + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| "Tanılama dosyası okunamadı.")?;
        if bytes.len() > limit {
            return Err("Tanılama dosyası boyut sınırını aşıyor.".into());
        }
        Ok(Some(bytes))
    }

    fn write(&self, name: &str, bytes: &[u8], limit: usize) -> Result<()> {
        if bytes.len() > limit {
            return Err("Tanılama sonucu boyut sınırını aşıyor.".into());
        }
        require_private_directory(&self.directory)?;
        let destination = self.directory.join(name);
        match fs::symlink_metadata(&destination) {
            Ok(meta) => require_private_file(&meta)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Tanılama sonuç dosyası doğrulanamadı.".into()),
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| "Tanılama sonucu hazırlanamadı.")?;
        let nonce: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let pending = self.directory.join(format!(".{name}-{nonce}.tmp"));
        let result = || -> Result<()> {
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .custom_flags(O_NOFOLLOW)
                .open(&pending)
                .map_err(|_| "Özel tanılama sonucu oluşturulamadı.")?;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|_| "Tanılama sonucu korunamadı.")?;
            file.write_all(bytes)
                .and_then(|_| file.sync_all())
                .map_err(|_| "Tanılama sonucu kaydedilemedi.")?;
            fs::rename(&pending, destination).map_err(|_| "Tanılama sonucu güncellenemedi.")?;
            Ok(())
        };
        let outcome = result();
        if outcome.is_err() {
            let _ = fs::remove_file(pending);
        }
        outcome
    }

    pub(crate) fn record_native_error(&self, request_id: u64, error: &str) -> Result<()> {
        let error = sanitize_native_error(error, "", "");
        let value =
            json!({"requestId":request_id,"observedAt":Utc::now().to_rfc3339(),"error":error});
        let bytes = serde_json::to_vec(&value).map_err(|_| "Tanılama hatası hazırlanamadı.")?;
        self.write("last-native-error.json", &bytes, 2048)
    }
}

fn require_private_directory(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).map_err(|_| "Tanılama klasörü doğrulanamadı.")?;
    if !meta.is_dir() || meta.uid() != unsafe { getuid() } || meta.mode() & 0o7777 != 0o700 {
        return Err(
            "Tanılama klasörü bu hesaba ait ve yalnızca bu hesaba açık olmalı (0700).".into(),
        );
    }
    Ok(())
}

fn require_private_file(meta: &fs::Metadata) -> Result<()> {
    if !meta.is_file() || meta.uid() != unsafe { getuid() } || meta.mode() & 0o7777 != 0o600 {
        return Err("Tanılama dosyası bu hesaba ait özel bir dosya olmalı (0600).".into());
    }
    Ok(())
}

pub(crate) fn sanitize_native_error(error: &str, token: &str, session: &str) -> String {
    let mut clean: String = error
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    for secret in [token, session] {
        if !secret.is_empty() {
            clean = clean.replace(secret, "[redacted]");
        }
    }
    let mut end = clean.len().min(MAX_ERROR_BYTES);
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    clean.truncate(end);
    clean
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiagnosticCommand {
    id: u64,
    request: Value,
}

enum Action {
    ReadOnly(Value),
    AdmittedCapture,
}

fn parse_command(bytes: &[u8]) -> Result<(u64, Action)> {
    if bytes.len() > MAX_COMMAND_BYTES {
        return Err("Tanılama komutu boyut sınırını aşıyor.".into());
    }
    let command: DiagnosticCommand = serde_json::from_slice(bytes)
        .map_err(|_| "Tanılama komutu {id,request} biçiminde olmalı.")?;
    if command.id == 0 {
        return Err("Tanılama komut kimliği pozitif olmalı.".into());
    }
    match command.request.get("method").and_then(Value::as_str) {
        Some("capture") => {
            Err("Ham kadro zarfı dışarı verilemez; admittedCapture kullanın.".into())
        }
        Some("admittedCapture") => {
            if command
                .request
                .as_object()
                .is_none_or(|object| object.len() != 1)
            {
                return Err("admittedCapture komutu veri veya ek alan kabul etmez.".into());
            }
            Ok((command.id, Action::AdmittedCapture))
        }
        _ => {
            live_game::validate_request(&command.request)?;
            Ok((command.id, Action::ReadOnly(command.request)))
        }
    }
}

fn ensure_no_envelope(value: &Value) -> Result<()> {
    let mut pending = vec![value];
    let mut seen = 0;
    while let Some(value) = pending.pop() {
        seen += 1;
        if seen > 100_000 {
            return Err("Tanılama sonucu öğe sınırını aşıyor.".into());
        }
        match value {
            Value::Object(object) => {
                if object.contains_key("token") && object.contains_key("sessionId") {
                    return Err("Kimlik bilgisi içeren ham oyun zarfı dışarı verilemez.".into());
                }
                if seen + pending.len() + object.len() > 100_000 {
                    return Err("Tanılama sonucu öğe sınırını aşıyor.".into());
                }
                pending.extend(object.values());
            }
            Value::Array(array) => {
                if seen + pending.len() + array.len() > 100_000 {
                    return Err("Tanılama sonucu öğe sınırını aşıyor.".into());
                }
                pending.extend(array);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Call only for the path explicitly provided by FM27_LIVE_DIAGNOSTICS_DIR.
/// The worker owns no game reference while idle, so app replacement can release
/// the native session lease. Dropping the returned thread handle detaches it.
pub fn serve_diagnostics(game: Arc<LiveGame>, directory: PathBuf) -> Result<JoinHandle<()>> {
    if std::env::var_os("FM27_LIVE_DIAGNOSTICS_DIR")
        .map(PathBuf::from)
        .as_ref()
        != Some(&directory)
    {
        return Err("Bu çalıştırmada bu klasör için yerel tanılama açık değil.".into());
    }
    let sink = Arc::new(DiagnosticsDirectory::open(directory)?);
    let previous = sink.read("result.json", MAX_RESULT_BYTES)?;
    let last_id = previous
        .as_ref()
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .and_then(|value| value.get("id").and_then(Value::as_u64))
        .unwrap_or(0);
    let runtime =
        tokio::runtime::Handle::try_current().map_err(|_| "Tanılama çalışma ortamı bulunamadı.")?;
    game.attach_diagnostics(sink.clone())?;
    let game = Arc::downgrade(&game);
    thread::Builder::new()
        .name("fm27-private-diagnostics".into())
        .spawn(move || {
            let mut last_id = last_id;
            let mut last_bytes = None;
            let mut read_error = None;
            loop {
                let Some(game) = game.upgrade() else {
                    break;
                };
                match sink.read("command.json", MAX_COMMAND_BYTES) {
                    Ok(Some(bytes)) if last_bytes.as_ref() != Some(&bytes) => {
                        read_error = None;
                        let parsed = parse_command(&bytes);
                        last_bytes = Some(bytes);
                        let (id, result) = match parsed {
                            Ok((id, _)) if id <= last_id => {
                                drop(game);
                                thread::sleep(Duration::from_millis(100));
                                continue;
                            }
                            Ok((id, action)) => {
                                last_id = id;
                                let result = runtime.block_on(async {
                                    let value = match action {
                                        Action::ReadOnly(request) => game.command(request).await?,
                                        Action::AdmittedCapture => serde_json::to_value(
                                            game.capture().await?,
                                        )
                                        .map_err(|_| "Doğrulanmış kadro sonucu hazırlanamadı.")?,
                                    };
                                    ensure_no_envelope(&value)?;
                                    Ok(value)
                                });
                                (Some(id), result)
                            }
                            Err(error) => (None, Err(error)),
                        };
                        let _ = write_result(&sink, &game, id, result);
                    }
                    Err(error) if read_error.as_ref() != Some(&error) => {
                        let _ = write_result(&sink, &game, None, Err(error.clone()));
                        read_error = Some(error);
                    }
                    _ => {}
                }
                drop(game);
                thread::sleep(Duration::from_millis(100));
            }
        })
        .map_err(|_| "Yerel tanılama başlatılamadı.".into())
}

fn write_result(
    sink: &DiagnosticsDirectory,
    game: &LiveGame,
    id: Option<u64>,
    result: Result<Value>,
) -> Result<()> {
    let value = match result {
        Ok(value) => json!({"id":id,"observedAt":Utc::now().to_rfc3339(),"ok":true,"result":value}),
        Err(error) => {
            json!({"id":id,"observedAt":Utc::now().to_rfc3339(),"ok":false,"error":sanitize_native_error(&error,"","")})
        }
    };
    let bytes = serde_json::to_vec(&value).map_err(|_| "Tanılama sonucu hazırlanamadı.")?;
    let bytes = game.redact_diagnostic_bytes(bytes)?;
    sink.write("result.json", &bytes, MAX_RESULT_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_capture_and_credentials_are_never_diagnostic_commands() {
        for request in [
            json!({"method":"capture"}),
            json!({"method":"write","address":1}),
            json!({"method":"object","handle":1,"token":"secret"}),
            json!({"method":"admittedCapture","roster":{}}),
        ] {
            assert!(parse_command(
                &serde_json::to_vec(&json!({"id":1,"request":request})).unwrap()
            )
            .is_err());
        }
        assert!(matches!(
            parse_command(br#"{"id":1,"request":{"method":"admittedCapture"}}"#)
                .unwrap()
                .1,
            Action::AdmittedCapture
        ));
        assert!(matches!(
            parse_command(br#"{"id":2,"request":{"method":"object","handle":4400000001}}"#)
                .unwrap()
                .1,
            Action::ReadOnly(_)
        ));
        assert!(parse_command(&vec![b' '; MAX_COMMAND_BYTES + 1]).is_err());
        assert!(ensure_no_envelope(
            &json!({"nested":[{"token":"secret","sessionId":"session","roster":{}}]})
        )
        .is_err());
        assert!(ensure_no_envelope(
            &json!({"source":"live","playerCount":30,"capturedAt":"2026-11-07T00:00:00Z"})
        )
        .is_ok());
    }

    #[test]
    fn private_native_errors_redact_credentials_controls_and_utf8_boundaries() {
        let error = format!(
            "error\n{}\t{}{}",
            "ab".repeat(32),
            "cd".repeat(16),
            "ğ".repeat(600)
        );
        let clean = sanitize_native_error(&error, &"ab".repeat(32), &"cd".repeat(16));
        assert!(!clean.contains(&"ab".repeat(32)));
        assert!(!clean.contains(&"cd".repeat(16)));
        assert!(clean.contains("[redacted]"));
        assert!(clean.len() <= 512);
        assert!(!clean.chars().any(char::is_control));
    }

    #[test]
    fn files_are_private_bounded_and_never_follow_symlinks() {
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                for name in ["command.json", "result.json", "target.json"] {
                    let _ = fs::remove_file(self.0.join(name));
                }
                let _ = fs::remove_dir(&self.0);
            }
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).unwrap();
        let path = std::env::temp_dir().join(format!(
            "fm27-diag-test-{}",
            random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ));
        let fixture = Fixture(path.clone());
        let sink = DiagnosticsDirectory::open(path).unwrap();
        sink.write("result.json", b"{}", 10).unwrap();
        assert_eq!(
            fs::symlink_metadata(fixture.0.join("result.json"))
                .unwrap()
                .mode()
                & 0o777,
            0o600
        );
        assert!(sink.write("result.json", b"too large", 1).is_err());
        sink.write("target.json", b"secret", 10).unwrap();
        std::os::unix::fs::symlink(
            fixture.0.join("target.json"),
            fixture.0.join("command.json"),
        )
        .unwrap();
        assert!(sink.read("command.json", MAX_COMMAND_BYTES).is_err());
        fs::remove_file(fixture.0.join("command.json")).unwrap();
        fs::write(fixture.0.join("command.json"), b"{}").unwrap();
        fs::set_permissions(
            fixture.0.join("command.json"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        assert!(sink.read("command.json", MAX_COMMAND_BYTES).is_err());
        fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(sink.write("result.json", b"{}", 10).is_err());
    }
}
