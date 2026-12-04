//! Backend-selected Tactics directory. The wire/AI can select a template
//! digest, never a path. Existing tactics and career files are never replaced.
use crate::{
    tactic_archive::MAX_FILE,
    tactic_files::{self, FileDraft, TemplateSummary},
    Error, Result,
};
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}
pub struct Templates {
    entries: Vec<Template>,
}
struct Template {
    bytes: Vec<u8>,
    summary: TemplateSummary,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCatalogue {
    pub templates: Vec<TemplateSummary>,
    pub location: String,
    pub ignored_files: usize,
    pub truncated: bool,
    pub manual_load_required: bool,
    pub game_import_verified: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTactic {
    pub state: &'static str,
    pub file_name: String,
    pub location: String,
    pub sha256: String,
    pub payload_sha256: String,
    pub manual_load_required: bool,
    pub game_changed: bool,
    pub game_import_verified: bool,
}
fn directory() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("FM_ASSISTANT_TACTICS_DIRECTORY") {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(invalid("Ayarlanan Tactics klasörü tam bir konum olmalı."));
        }
        return Ok(path);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| invalid("Kullanıcının Tactics klasörü bulunamadı."))?;
    let base = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        home.join("Documents")
    };
    Ok(base.join("Sports Interactive/Football Manager 27/tactics"))
}
fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
    }
    options
}
fn read_template(path: &std::path::Path) -> Result<Vec<u8>> {
    let file = options()
        .open(path)
        .map_err(|_| invalid("Taktik şablonu okunamadı."))?;
    let before = file
        .metadata()
        .map_err(|_| invalid("Taktik şablonu doğrulanamadı."))?;
    if !before.is_file() || before.len() > MAX_FILE as u64 {
        return Err(invalid(
            "Taktik şablonu normal bir dosya olmalı ve 4 MB sınırını aşmamalı.",
        ));
    }
    let mut bytes = Vec::new();
    (&file)
        .take(MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid("Taktik şablonu okunamadı."))?;
    let after = file
        .metadata()
        .map_err(|_| invalid("Taktik şablonu doğrulanamadı."))?;
    if bytes.len() > MAX_FILE
        || before.len() != bytes.len() as u64
        || before.len() != after.len()
        || before.modified().ok() != after.modified().ok()
    {
        return Err(invalid("Taktik şablonu okuma sırasında değişti."));
    }
    Ok(bytes)
}
impl Templates {
    pub fn load() -> Result<(Self, FileCatalogue)> {
        let path = directory()?;
        let bytes = tactic_files::BUILTIN.to_vec();
        let summary = tactic_files::summarize(&bytes, "Asistan · 4-2-4 / 4-4-2".into(), true)?;
        let mut entries = vec![Template { bytes, summary }];
        let mut ignored = 0;
        let mut truncated = false;
        let mut total = 0;
        // Directory listing and reads are bounded separately; enormous folders
        // cannot turn a prompt request into an unbounded filesystem scan.
        match std::fs::read_dir(&path) {
            Ok(files) => {
                for (index, file) in files.enumerate() {
                    if index >= 256 || entries.len() >= 32 || total >= 16 * 1024 * 1024 {
                        truncated = true;
                        break;
                    }
                    let Ok(file) = file else {
                        ignored += 1;
                        continue;
                    };
                    let name = file.file_name();
                    let Some(name) = name.to_str().filter(|n| {
                        n.len() <= 240
                            && n.to_ascii_lowercase().ends_with(".fmf")
                            && !n.starts_with("FM27-Asistan-")
                    }) else {
                        continue;
                    };
                    if file.file_type().is_ok_and(|t| t.is_file()) {
                        match read_template(&file.path()).and_then(|bytes| {
                            total += bytes.len();
                            let summary = tactic_files::summarize(&bytes, name.into(), false)?;
                            Ok(Template { bytes, summary })
                        }) {
                            Ok(template)
                                if !entries
                                    .iter()
                                    .any(|t| t.summary.sha256 == template.summary.sha256) =>
                            {
                                entries.push(template)
                            }
                            Ok(_) => {}
                            Err(_) => ignored += 1,
                        }
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err(invalid(
                    "Tactics klasörü okunamadı. Klasör konumunu ve erişimini kontrol et.",
                ))
            }
        }
        entries[1..].sort_by(|a, b| a.summary.file_name.cmp(&b.summary.file_name));
        let catalogue = FileCatalogue {
            templates: entries.iter().map(|t| t.summary.clone()).collect(),
            location: path.to_string_lossy().into_owned(),
            ignored_files: ignored,
            truncated,
            manual_load_required: true,
            game_import_verified: false,
        };
        Ok((Self { entries }, catalogue))
    }
    fn compile(
        &self,
        draft: FileDraft,
        revision: String,
        policy: u64,
    ) -> Result<tactic_files::Compiled> {
        let template = self
            .entries
            .iter()
            .find(|t| t.summary.sha256 == draft.template_sha256)
            .ok_or_else(|| {
                invalid(
                    "Seçilen taktik şablonu bulunamadı veya dosya değişti. Yeni bir taslak iste.",
                )
            })?;
        tactic_files::compile(
            &template.bytes,
            draft,
            revision,
            policy,
            template.summary.file_name.clone(),
            template.summary.bundled,
        )
    }
    pub fn prompt(
        &self,
        revision: String,
        policy: u64,
    ) -> Result<crate::tactics::TacticPromptContext> {
        tactic_files::prompt(
            &self
                .entries
                .iter()
                .map(|t| t.summary.clone())
                .collect::<Vec<_>>(),
            revision,
            policy,
        )
    }
    pub fn review(
        &self,
        draft: FileDraft,
        revision: String,
        policy: u64,
    ) -> Result<tactic_files::FileReview> {
        Ok(self.compile(draft, revision, policy)?.review)
    }
    pub fn save(
        &self,
        draft: FileDraft,
        revision: String,
        policy: u64,
        expected_payload: &str,
    ) -> Result<SavedTactic> {
        if !crate::tactics::hex(expected_payload, 64) {
            return Err(invalid("Önce taktik dosyası taslağını incele."));
        }
        let compiled = self.compile(draft, revision, policy)?;
        if compiled.payload_sha256 != expected_payload {
            return Err(invalid(
                "Taktik dosyası incelenen taslakla eşleşmiyor. Yeniden incele.",
            ));
        }
        let mut random = [0u8; 8];
        getrandom::fill(&mut random)
            .map_err(|_| invalid("Taktik dosyası kimliği oluşturulamadı."))?;
        let suffix: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let file_name = format!(
            "FM27-Asistan-{}-{suffix}.fmf",
            chrono::Utc::now().format("%Y%m%d-%H%M%S")
        );
        let directory = directory()?;
        save_new(&directory, &file_name, &compiled.bytes)?;
        Ok(SavedTactic {
            state: "fileSaved",
            file_name,
            location: directory.to_string_lossy().into_owned(),
            sha256: tactic_files::digest(&compiled.bytes),
            payload_sha256: compiled.payload_sha256,
            manual_load_required: true,
            game_changed: false,
            game_import_verified: false,
        })
    }
}

#[cfg(unix)]
fn save_new(directory: &std::path::Path, name: &str, bytes: &[u8]) -> Result<()> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::fs::OpenOptionsExt,
        },
    };
    std::fs::create_dir_all(directory).map_err(|_| invalid("Tactics klasörü oluşturulamadı."))?;
    let parent = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(directory)
        .map_err(|_| invalid("Tactics klasörü açılamadı."))?;
    let temporary =
        CString::new(format!(".{name}.part")).map_err(|_| invalid("Taktik dosya adı geçersiz."))?;
    let final_name = CString::new(name).map_err(|_| invalid("Taktik dosya adı geçersiz."))?;
    let fd = unsafe {
        libc::openat(
            parent.as_raw_fd(),
            temporary.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return Err(invalid("Yeni taktik dosyası oluşturulamadı."));
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    let result = (|| {
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| invalid("Taktik dosyası tamamen kaydedilemedi."))?;
        // linkat publishes a complete file atomically and fails if the final
        // name already exists. A reader never sees a partly written FMF.
        if unsafe {
            libc::linkat(
                parent.as_raw_fd(),
                temporary.as_ptr(),
                parent.as_raw_fd(),
                final_name.as_ptr(),
                0,
            )
        } != 0
        {
            return Err(invalid(
                "Taktik dosyası yayımlanamadı; mevcut dosyalar korunuyor.",
            ));
        }
        parent.sync_all().map_err(|_|invalid("Dosya oluşturuldu, fakat klasörün kalıcılığı doğrulanamadı. Tactics klasörünü kontrol et."))
    })();
    drop(file);
    unsafe { libc::unlinkat(parent.as_raw_fd(), temporary.as_ptr(), 0) };
    result
}
#[cfg(not(unix))]
fn save_new(directory: &std::path::Path, name: &str, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(directory).map_err(|_| invalid("Tactics klasörü oluşturulamadı."))?;
    let path = directory.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| invalid("Yeni taktik dosyası oluşturulamadı."))?;
    if file.write_all(bytes).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(invalid("Taktik dosyası tamamen kaydedilemedi."));
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn complete_files_are_exclusive_and_existing_files_and_links_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        save_new(dir.path(), "tactic.fmf", b"first").unwrap();
        assert!(save_new(dir.path(), "tactic.fmf", b"second").is_err());
        assert_eq!(
            std::fs::read(dir.path().join("tactic.fmf")).unwrap(),
            b"first"
        );
        std::os::unix::fs::symlink(dir.path().join("tactic.fmf"), dir.path().join("link.fmf"))
            .unwrap();
        assert!(save_new(dir.path(), "link.fmf", b"second").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
