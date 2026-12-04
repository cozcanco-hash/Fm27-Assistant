//! Fixed Downloads-only access for the application's own shortlist JSON names.
//! A filename never grants game identity or any native/editor capability.
use crate::{shortlist_files::MAX_FILE_BYTES, Error, Result};
use serde::Serialize;
#[cfg(unix)]
use sha2::{Digest, Sha256};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskFile {
    pub file_name: String,
    pub byte_count: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskFiles {
    pub files: Vec<DiskFile>,
    pub truncated: bool,
    pub location: &'static str,
    pub max_bytes: usize,
}
pub(crate) struct LoadedFile {
    pub json: String,
    pub sha256: String,
    pub byte_count: u64,
}
fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
pub(crate) fn own_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 48
        && name.starts_with("FM27-Liste-")
        && name.ends_with(".json")
        && b[11..19].iter().all(u8::is_ascii_digit)
        && b[19] == b'-'
        && b[20..26].iter().all(u8::is_ascii_digit)
        && b[26] == b'-'
        && b[27..43]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}
pub(crate) fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        ffi::CString,
        fs::{File, Metadata, OpenOptions},
        io::Read,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::fs::{MetadataExt, OpenOptionsExt},
        },
        path::PathBuf,
    };
    #[derive(PartialEq, Eq)]
    struct Identity {
        dev: u64,
        ino: u64,
        len: u64,
        mode: u32,
        uid: u32,
        gid: u32,
        mtime: i64,
        mtime_nsec: i64,
        ctime: i64,
        ctime_nsec: i64,
    }
    impl Identity {
        fn of(m: &Metadata) -> Self {
            Self {
                dev: m.dev(),
                ino: m.ino(),
                len: m.len(),
                mode: m.mode(),
                uid: m.uid(),
                gid: m.gid(),
                mtime: m.mtime(),
                mtime_nsec: m.mtime_nsec(),
                ctime: m.ctime(),
                ctime_nsec: m.ctime_nsec(),
            }
        }
    }
    struct Directory {
        path: PathBuf,
        file: File,
        dev: u64,
        ino: u64,
    }
    impl Directory {
        fn open(path: PathBuf) -> Result<Self> {
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(&path)
                .map_err(|_| invalid("İndirilenler klasörü güvenli biçimde açılamadı."))?;
            let metadata = file
                .metadata()
                .map_err(|_| invalid("İndirilenler klasörü doğrulanamadı."))?;
            if !metadata.is_dir() {
                return Err(invalid("İndirilenler konumu klasör değil."));
            }
            let directory = Self {
                path,
                file,
                dev: metadata.dev(),
                ino: metadata.ino(),
            };
            directory.verify()?;
            Ok(directory)
        }
        fn downloads() -> Result<Self> {
            let home = std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| invalid("İndirilenler klasörü bulunamadı."))?;
            Self::open(home.join("Downloads"))
        }
        fn verify(&self) -> Result<()> {
            let metadata = std::fs::symlink_metadata(&self.path).map_err(|_| {
                invalid("İndirilenler klasörü değişti. Dosya listesini yeniden oku.")
            })?;
            if metadata.file_type().is_symlink()
                || !metadata.is_dir()
                || metadata.dev() != self.dev
                || metadata.ino() != self.ino
            {
                return Err(invalid(
                    "İndirilenler klasörü değişti. Dosya listesini yeniden oku.",
                ));
            }
            Ok(())
        }
        fn open_file(&self, name: &str) -> Result<(File, Identity)> {
            if !own_name(name) {
                return Err(invalid(
                    "Yalnız Asistanın sabit liste JSON dosya adları seçilebilir.",
                ));
            }
            self.verify()?;
            let encoded = CString::new(name).map_err(|_| invalid("Liste dosya adı geçersiz."))?;
            // The only selected component is a slash-free fixed basename. Pin
            // its parent fd and never follow a link or block on a named pipe.
            let fd = unsafe {
                libc::openat(
                    self.file.as_raw_fd(),
                    encoded.as_ptr(),
                    libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                return Err(invalid(
                    "Liste dosyası normal bir dosya olarak açılamadı; bağlantılar kabul edilmez.",
                ));
            }
            let file = unsafe { File::from_raw_fd(fd) };
            let metadata = file
                .metadata()
                .map_err(|_| invalid("Liste dosyası doğrulanamadı."))?;
            if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES as u64 {
                return Err(invalid(
                    "Liste dosyası normal bir JSON dosyası ve en fazla 3 MiB olmalı.",
                ));
            }
            let identity = Identity::of(&metadata);
            self.verify_file(name, &identity)?;
            Ok((file, identity))
        }
        fn verify_file(&self, name: &str, identity: &Identity) -> Result<()> {
            self.verify()?;
            let metadata = std::fs::symlink_metadata(self.path.join(name))
                .map_err(|_| invalid("Liste dosyası okuma sırasında değişti."))?;
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || Identity::of(&metadata) != *identity
            {
                return Err(invalid(
                    "Liste dosyası okuma sırasında değişti. Yeniden önizle.",
                ));
            }
            self.verify()
        }
        fn read(&self, name: &str) -> Result<LoadedFile> {
            let (mut file, identity) = self.open_file(name)?;
            let mut bytes = Vec::with_capacity(identity.len as usize);
            (&mut file)
                .take(MAX_FILE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| invalid("Liste dosyası tamamen okunamadı."))?;
            let after = file
                .metadata()
                .map_err(|_| invalid("Liste dosyası yeniden doğrulanamadı."))?;
            if bytes.len() > MAX_FILE_BYTES
                || bytes.len() as u64 != identity.len
                || Identity::of(&after) != identity
            {
                return Err(invalid(
                    "Liste dosyası okuma sırasında değişti. Yeniden önizle.",
                ));
            }
            self.verify_file(name, &identity)?;
            let sha256 = format!("{:x}", Sha256::digest(&bytes));
            let json = String::from_utf8(bytes)
                .map_err(|_| invalid("Liste JSON’u UTF-8 metni olmalı."))?;
            Ok(LoadedFile {
                json,
                sha256,
                byte_count: identity.len,
            })
        }
    }
    pub(crate) fn read(name: &str) -> Result<LoadedFile> {
        Directory::downloads()?.read(name)
    }
    pub(crate) fn enumerate() -> Result<DiskFiles> {
        let directory = Directory::downloads()?;
        let entries = std::fs::read_dir(&directory.path)
            .map_err(|_| invalid("İndirilenler dosya listesi okunamadı."))?;
        let mut files = Vec::new();
        for (index, entry) in entries.enumerate() {
            if index >= 10_000 {
                return Err(invalid(
                    "İndirilenler klasöründeki dosya sayısı tarama sınırını aşıyor.",
                ));
            }
            let entry = entry.map_err(|_| invalid("İndirilenler dosya listesi tamamlanamadı."))?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !own_name(&name) {
                continue;
            }
            // Unsafe/nonregular/oversized candidates are never offered. The
            // explicit preview still independently refuses such a basename.
            if let Ok((_file, identity)) = directory.open_file(&name) {
                files.push(DiskFile {
                    file_name: name,
                    byte_count: identity.len,
                });
            }
        }
        directory.verify()?;
        files.sort_by(|a, b| b.file_name.cmp(&a.file_name));
        let truncated = files.len() > 100;
        files.truncate(100);
        Ok(DiskFiles {
            files,
            truncated,
            location: "İndirilenler",
            max_bytes: MAX_FILE_BYTES,
        })
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn pinned_directory_refuses_links_nonregular_and_oversized_files() {
            use std::os::unix::fs::symlink;
            let temp = tempfile::tempdir().unwrap();
            let dir = Directory::open(temp.path().to_path_buf()).unwrap();
            let name = "FM27-Liste-20261108-123000-0123456789abcdef.json";
            let external = tempfile::NamedTempFile::new().unwrap();
            symlink(external.path(), temp.path().join(name)).unwrap();
            assert!(dir.read(name).is_err());
            std::fs::remove_file(temp.path().join(name)).unwrap();
            std::fs::create_dir(temp.path().join(name)).unwrap();
            assert!(dir.read(name).is_err());
            std::fs::remove_dir(temp.path().join(name)).unwrap();
            let file = File::create(temp.path().join(name)).unwrap();
            file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
            assert!(dir.read(name).is_err());
            assert!(dir.read("../outside.json").is_err());
        }
        #[test]
        fn file_identity_replacement_and_digest_changes_are_observable() {
            let temp = tempfile::tempdir().unwrap();
            let dir = Directory::open(temp.path().to_path_buf()).unwrap();
            let name = "FM27-Liste-20261108-123000-0123456789abcdef.json";
            std::fs::write(temp.path().join(name), b"{\"value\":1}").unwrap();
            let before = dir.read(name).unwrap();
            let (_, identity) = dir.open_file(name).unwrap();
            let replacement = temp.path().join("replacement");
            std::fs::write(&replacement, b"{\"value\":2}").unwrap();
            std::fs::rename(replacement, temp.path().join(name)).unwrap();
            assert!(dir.verify_file(name, &identity).is_err());
            let after = dir.read(name).unwrap();
            assert_ne!(before.sha256, after.sha256);
            assert!(valid_digest(&before.sha256));
            assert!(valid_digest(&after.sha256));
        }
    }
}
#[cfg(unix)]
pub(crate) use unix::{enumerate, read};
#[cfg(not(unix))]
pub(crate) fn read(_name: &str) -> Result<LoadedFile> {
    Err(invalid(
        "Güvenli liste dosyası okuma bu sistemde kullanılamıyor.",
    ))
}
#[cfg(not(unix))]
pub(crate) fn enumerate() -> Result<DiskFiles> {
    Err(invalid(
        "Güvenli liste dosyası seçimi bu sistemde kullanılamıyor.",
    ))
}
