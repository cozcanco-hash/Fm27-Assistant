//! Locate the installed Steam app using its manifest; never select a stale
//! common/ folder over the library whose manifest owns the installation.
use std::{
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};

fn read_small(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| "Steam kurulum bilgisi okunamadı.")?
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Steam kurulum bilgisi okunamadı.")?;
    if bytes.len() > 256 * 1024 {
        return Err("Steam kurulum bilgisi boyut sınırını aşıyor.".into());
    }
    String::from_utf8(bytes).map_err(|_| "Steam kurulum bilgisi geçersiz.".into())
}

fn values(text: &str, wanted: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => {
                    if let Some(next) = chars.next() {
                        token.push(next);
                    }
                }
                c => token.push(c),
            }
            if token.len() > 4096 {
                return Vec::new();
            }
        }
        tokens.push(token);
        if tokens.len() > 16_384 {
            return Vec::new();
        }
    }
    tokens
        .windows(2)
        .filter(|pair| pair[0] == wanted)
        .map(|pair| pair[1].clone())
        .collect()
}

pub fn resolve() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("FM27_GAME_PATH") {
        let path = PathBuf::from(path);
        return if path.extension().is_some_and(|e| e == "app") {
            Ok(path.join("Contents/MacOS/Football Manager 27"))
        } else {
            Ok(path)
        };
    }
    let home = std::env::var_os("HOME").ok_or("Kullanıcı klasörü bulunamadı.")?;
    let steam = PathBuf::from(home).join("Library/Application Support/Steam");
    let mut libraries = vec![steam.clone()];
    if let Ok(config) = read_small(&steam.join("steamapps/libraryfolders.vdf")) {
        for path in values(&config, "path") {
            let path = PathBuf::from(path);
            if path.is_absolute() && !libraries.contains(&path) {
                libraries.push(path);
            }
        }
    }
    for library in libraries {
        let apps = library.join("steamapps");
        let Ok(manifest) = read_small(&apps.join("appmanifest_4530370.acf")) else {
            continue;
        };
        if values(&manifest, "appid").first().map(String::as_str) != Some("4530370") {
            continue;
        }
        let Some(directory) = values(&manifest, "installdir").first().cloned() else {
            continue;
        };
        let directory = Path::new(&directory);
        if directory.as_os_str().is_empty()
            || directory
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            continue;
        }
        let executable = apps
            .join("common")
            .join(directory)
            .join("fm.app/Contents/MacOS/Football Manager 27");
        if executable.is_file() {
            return Ok(executable);
        }
    }
    Err("FM27’nin Steam kurulumu bulunamadı. Oyun Steam kitaplığında kurulu olmalı.".into())
}

#[cfg(target_os = "macos")]
pub fn is_running(executable: &Path) -> Result<bool, String> {
    #[link(name = "proc")]
    unsafe extern "C" {
        fn proc_listallpids(buffer: *mut std::ffi::c_void, size: i32) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut std::ffi::c_void, size: u32) -> i32;
    }
    let executable = std::fs::canonicalize(executable).map_err(|_| "Oyun yolu doğrulanamadı.")?;
    let count = unsafe { proc_listallpids(std::ptr::null_mut(), 0) };
    if !(1..=65_536).contains(&count) {
        return Err("Açık oyunlar kontrol edilemedi.".into());
    }
    let mut pids = vec![0i32; (count as usize + 128).min(65_536)];
    let read = unsafe { proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * 4) as i32) };
    if read < 0 || read as usize > pids.len() {
        return Err("Açık oyunlar kontrol edilemedi.".into());
    }
    for pid in &pids[..read as usize] {
        let mut bytes = [0u8; 4096];
        if unsafe { proc_pidpath(*pid, bytes.as_mut_ptr().cast(), bytes.len() as u32) } <= 0 {
            continue;
        }
        let Some(end) = bytes.iter().position(|b| *b == 0) else {
            continue;
        };
        let Ok(path) = std::str::from_utf8(&bytes[..end]) else {
            continue;
        };
        if std::fs::canonicalize(path).ok().as_ref() == Some(&executable) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_manifest_and_library_values_without_shell_interpolation() {
        assert_eq!(
            values(
                "\"AppState\" { \"appid\" \"4530370\" \"installdir\" \"Football Manager 27\" }",
                "installdir"
            ),
            vec!["Football Manager 27"]
        );
        assert_eq!(
            values("\"0\" { \"path\" \"/Volumes/Games/Steam\" }", "path"),
            vec!["/Volumes/Games/Steam"]
        );
    }
}
