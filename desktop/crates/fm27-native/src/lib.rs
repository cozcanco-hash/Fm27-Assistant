mod club_profile;
mod contract_edits;
#[cfg(target_os = "macos")]
mod engine_queue;
#[cfg(target_os = "macos")]
mod finance_edits;
#[cfg(target_os = "macos")]
mod match_sharpness;
#[cfg(target_os = "macos")]
mod morale_edits;
#[cfg(target_os = "macos")]
mod native_access;
#[cfg(target_os = "macos")]
mod native_page;
#[cfg(target_os = "macos")]
mod overlay;
#[cfg(target_os = "macos")]
mod panel_edits;
#[cfg(target_os = "macos")]
mod panel_roster;
#[cfg(target_os = "macos")]
mod player_attribute_fields;
#[cfg(target_os = "macos")]
mod player_edits;
#[cfg(target_os = "macos")]
mod player_model_prefix;
#[cfg(target_os = "macos")]
mod preferred_moves;
#[cfg(target_os = "macos")]
mod record_resolver;
#[cfg(target_os = "macos")]
mod ribbon;
#[cfg(target_os = "macos")]
mod runtime;
#[cfg(target_os = "macos")]
mod scalar_guard_footprint;
#[cfg(target_os = "macos")]
mod tactic_code;
mod wire;
#[cfg(target_os = "macos")]
mod workspace;

#[cfg(target_os = "macos")]
mod plugin {
    use super::{runtime::Runtime, wire};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::{
        fs::File,
        io::Read,
        os::unix::{fs::PermissionsExt, net::UnixStream},
        path::Path,
        time::Duration,
    };

    const BUILD: &str = "27.1.1.2511875";
    const IMAGE: &str = "2476b592cc340fbd10cdf32fb32d73bcdc8c120cecbb73aab097e6209233cead";

    fn descriptor(
        path: &Path,
        actual: &Path,
    ) -> Result<wire::Descriptor, Box<dyn std::error::Error>> {
        let metadata = std::fs::symlink_metadata(path)?;
        if metadata.file_type().is_symlink() || metadata.permissions().mode() & 0o077 != 0 {
            return Err("Unsafe descriptor permissions".into());
        }
        let bytes = wire::read_bounded(path, 8192)?;
        let descriptor: wire::Descriptor = serde_json::from_slice(&bytes)?;
        if descriptor.protocol != 1
            || descriptor.expected_executable != actual
            || descriptor.expected_build != BUILD
            || !hex(&descriptor.token, 64)
            || !hex(&descriptor.session_id, 32)
        {
            return Err("Target identity mismatch".into());
        }
        Ok(descriptor)
    }

    fn hex(value: &str, size: usize) -> bool {
        value.len() == size
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    fn image_hash(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size == 0 || size > 256 * 1024 * 1024 {
            return Err("Unsupported game image size".into());
        }
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            total += count as u64;
            if total > size {
                return Err("Game image changed while reading".into());
            }
            hash.update(&buffer[..count]);
        }
        if total != size {
            return Err("Game image changed while reading".into());
        }
        Ok(format!("{:x}", hash.finalize()))
    }

    fn serve(
        runtime: &mut Runtime,
        descriptor: &wire::Descriptor,
        actual: &Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut stream = UnixStream::connect(&descriptor.socket)?;
        wire::send(
            &mut stream,
            &json!({"type":"loaded","protocol":1,"token":descriptor.token,"sessionId":descriptor.session_id,"processId":std::process::id(),"architecture":if cfg!(target_arch="aarch64"){"arm64"}else{std::env::consts::ARCH},"executable":actual}),
        )?;
        wire::send(
            &mut stream,
            &json!({"type":"runtimeReady","protocol":1,"processId":std::process::id(),"assemblies":runtime.assemblies()?}),
        )?;
        // Install after connecting through the verified private descriptor.
        // The action opens our panel; it never advances the game.
        let game_assembly = actual
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid game path")?
            .join("Frameworks/GameAssembly.dylib");
        let _ = super::ribbon::start(&game_assembly);
        let mut sequence = 0u64;
        loop {
            // No game/runtime attachment is held while waiting. A paused or
            // overnight game must not disconnect after an arbitrary idle hour.
            let request = wire::receive_idle(&mut stream)?;
            if !wire::authorized(
                request.get("token").and_then(|v| v.as_str()).unwrap_or(""),
                &descriptor.token,
            ) {
                break;
            }
            let id = request.get("id").cloned().unwrap_or(json!(null));
            let result = runtime.request(&request);
            let response = match result {
                Ok(roster) if request.get("method").and_then(|v| v.as_str()) == Some("capture") => {
                    sequence = sequence
                        .checked_add(1)
                        .ok_or("Capture sequence exhausted")?;
                    let envelope = json!({"protocol":1,"sessionId":descriptor.session_id,"token":descriptor.token,"sequence":sequence,"processId":std::process::id(),"game":{"bundleId":"com.SportsInteractive.FootballManager27","build":BUILD,"architecture":"arm64","store":"steam","imageSha256":IMAGE},"roster":roster});
                    json!({"id":id,"ok":true,"result":envelope})
                }
                Ok(result) => json!({"id":id,"ok":true,"result":result}),
                Err(error) => json!({"id":id,"ok":false,"error":error}),
            };
            wire::send(&mut stream, &response)?;
        }
        Ok(())
    }

    fn worker() -> Result<(), Box<dyn std::error::Error>> {
        if !cfg!(target_arch = "aarch64") {
            return Err("This game adapter supports ARM64 only".into());
        }
        let descriptor_path = std::env::var("FM27_LIVE_DESCRIPTOR")?;
        let descriptor_path = Path::new(&descriptor_path);
        let actual = std::fs::canonicalize(std::env::current_exe()?)?;
        // Validate both the selected target and this exact supported image
        // before touching any version-specific runtime data.
        descriptor(descriptor_path, &actual)?;
        let game_assembly = actual
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid game path")?
            .join("Frameworks/GameAssembly.dylib");
        if image_hash(&game_assembly)? != IMAGE {
            return Err("Game update requires a verified adapter update".into());
        }
        let mut runtime = None;
        for _ in 0..600 {
            if let Some(value) = Runtime::open(&game_assembly) {
                runtime = Some(value);
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let mut runtime = runtime.ok_or("IL2CPP did not initialize")?;
        let data_dir = descriptor_path
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid assistant discovery path")?;
        if super::native_page::enabled() {
            super::native_page::start(&game_assembly, &data_dir.join("in-game/bridge.json"));
        } else {
            let _ = super::overlay::start(&data_dir.join("in-game/bridge.json"));
        }
        loop {
            if let Ok(descriptor) = descriptor(descriptor_path, &actual) {
                let _ = serve(&mut runtime, &descriptor, &actual);
                super::ribbon::stop();
                // Only this adapter's owned handles are released on reconnect.
                let _ = runtime.request(&json!({"method":"release"}));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    extern "C" fn initialize() {
        if std::env::var_os("FM27_LIVE_DESCRIPTOR").is_none() {
            return;
        }
        let _ = std::panic::catch_unwind(|| {
            let _ = std::thread::Builder::new()
                .name("fm27-read-only-connector".into())
                .spawn(|| {
                    let _ = std::panic::catch_unwind(|| {
                        let _ = worker();
                    });
                });
        });
    }

    #[used]
    #[unsafe(link_section = "__DATA,__mod_init_func")]
    static INITIALIZER: extern "C" fn() = initialize;
}
