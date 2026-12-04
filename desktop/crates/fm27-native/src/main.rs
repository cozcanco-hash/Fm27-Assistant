mod wire;
#[cfg(target_os = "macos")]
mod host {
    use super::wire;
    use serde_json::{json, Value};
    use std::{
        fs::{self, OpenOptions},
        io::Write,
        os::{
            fd::AsRawFd,
            unix::{
                fs::OpenOptionsExt,
                fs::PermissionsExt,
                net::{UnixListener, UnixStream},
            },
        },
        path::{Path, PathBuf},
        process::Command,
        time::Duration,
    };
    unsafe extern "C" {
        fn getuid() -> u32;
        fn getpeereid(fd: i32, uid: *mut u32, gid: *mut u32) -> i32;
        fn getsockopt(
            fd: i32,
            level: i32,
            name: i32,
            value: *mut std::ffi::c_void,
            length: *mut u32,
        ) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut std::ffi::c_void, size: u32) -> i32;
    }
    fn peer(stream: &UnixStream) -> Result<(u32, u32, PathBuf), Box<dyn std::error::Error>> {
        let mut uid = 0;
        let mut gid = 0;
        let mut pid = 0i32;
        let mut length = 4u32;
        // Darwin sys/un.h: SOL_LOCAL=0, LOCAL_PEERPID=2. Query kernel peer identity.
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
                return Err("Unverified local peer".into());
            }
            let mut buffer = [0u8; 4096];
            if proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) <= 0 {
                return Err("Peer executable unavailable".into());
            }
            let n = buffer
                .iter()
                .position(|v| *v == 0)
                .ok_or("Invalid executable path")?;
            Ok((
                pid as u32,
                uid,
                PathBuf::from(std::str::from_utf8(&buffer[..n])?),
            ))
        }
    }
    fn write_json(path: &Path, value: &Value) -> Result<(), Box<dyn std::error::Error>> {
        let mut f = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(&serde_json::to_vec_pretty(value)?)?;
        f.sync_all()?;
        Ok(())
    }
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let args: Vec<_> = std::env::args().skip(1).collect();
        match args.first().map(String::as_str) {
            Some("listen") => {
                if args.len() != 4 {
                    return Err("listen SESSION_DIR EXPECTED_GAME_EXECUTABLE BUILD".into());
                }
                let directory = PathBuf::from(&args[1]);
                fs::create_dir(&directory)?;
                fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
                let executable = fs::canonicalize(&args[2])?;
                let socket = directory.join("bridge.sock");
                if socket.as_os_str().len() >= 104 {
                    return Err("Socket path exceeds macOS limit".into());
                }
                let listener = UnixListener::bind(&socket)?;
                fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
                let mut random = [0u8; 48];
                getrandom::fill(&mut random).map_err(|_| "Secure randomness unavailable")?;
                let hex =
                    |bytes: &[u8]| bytes.iter().map(|v| format!("{v:02x}")).collect::<String>();
                let descriptor = wire::Descriptor {
                    protocol: 1,
                    session_id: hex(&random[..16]),
                    token: hex(&random[16..]),
                    socket,
                    expected_executable: executable,
                    expected_build: args[3].clone(),
                };
                write_json(
                    &directory.join("descriptor.json"),
                    &serde_json::to_value(&descriptor)?,
                )?;
                println!("Listening for the selected FM27 process.");
                let (mut stream, _) = listener.accept()?;
                let (pid, uid, path) = peer(&stream)?;
                if fs::canonicalize(path)? != descriptor.expected_executable {
                    return Err("Connected process is not selected FM27".into());
                }
                let mut hello = wire::receive(&mut stream, Duration::from_secs(15))?;
                if hello.get("processId").and_then(Value::as_u64) != Some(pid as u64)
                    || hello.get("sessionId").and_then(Value::as_str)
                        != Some(&descriptor.session_id)
                    || !wire::authorized(
                        hello.get("token").and_then(Value::as_str).unwrap_or(""),
                        &descriptor.token,
                    )
                {
                    return Err("Native plugin handshake rejected".into());
                }
                hello
                    .as_object_mut()
                    .ok_or("Invalid hello")?
                    .remove("token");
                hello["observedPeerUid"] = json!(uid);
                hello["observedPeerPid"] = json!(pid);
                write_json(&directory.join("loaded.json"), &hello)?;
                println!("Selected FM27 process loaded our native connector.");
                let ready = wire::receive(&mut stream, Duration::from_secs(320))?;
                write_json(&directory.join("ready.json"), &ready)?;
                println!("IL2CPP runtime is ready.");
                let command_file = directory.join("command.json");
                let mut last = Value::Null;
                loop {
                    if let Ok(bytes) = wire::read_bounded(&command_file, 16384) {
                        if bytes.len() <= 16384 {
                            if let Ok(mut command) = serde_json::from_slice::<Value>(&bytes) {
                                if command != last {
                                    last = command.clone();
                                    command["token"] = json!(descriptor.token);
                                    wire::send(&mut stream, &command)?;
                                    let timeout =
                                        match command.get("method").and_then(Value::as_str) {
                                            Some("capture") => 40,
                                            Some("recordProbe") => 60,
                                            _ => 30,
                                        };
                                    let response =
                                        wire::receive(&mut stream, Duration::from_secs(timeout))?;
                                    write_json(&directory.join("response.json"), &response)?;
                                    if let Some(id) = response.get("id").and_then(Value::as_u64) {
                                        write_json(
                                            &directory.join(format!("response-{id}.json")),
                                            &response,
                                        )?;
                                    }
                                    println!("Read-only runtime request completed.");
                                }
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            Some("launch") => {
                if args.len() < 4 {
                    return Err("launch DESCRIPTOR LIBRARY GAME_EXECUTABLE [GAME_ARGS...]".into());
                }
                let descriptor: wire::Descriptor =
                    serde_json::from_slice(&wire::read_bounded(Path::new(&args[1]), 8192)?)?;
                let executable = fs::canonicalize(&args[3])?;
                if executable != descriptor.expected_executable {
                    return Err("Launch target does not match descriptor".into());
                }
                let info = executable
                    .parent()
                    .and_then(Path::parent)
                    .ok_or("Invalid bundle path")?
                    .join("Info.plist");
                let version = Command::new("/usr/bin/plutil")
                    .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
                    .arg(info)
                    .output()?;
                if !version.status.success()
                    || String::from_utf8_lossy(&version.stdout).trim() != descriptor.expected_build
                {
                    return Err("Selected game build changed".into());
                }
                let library = fs::canonicalize(&args[2])?;
                let previous = std::env::var("DYLD_INSERT_LIBRARIES").unwrap_or_default();
                let libraries = if previous.is_empty() {
                    library.to_string_lossy().into_owned()
                } else {
                    format!("{}:{previous}", library.display())
                };
                let status = Command::new(executable)
                    .args(&args[4..])
                    .env("FM27_LIVE_DESCRIPTOR", fs::canonicalize(&args[1])?)
                    .env("DYLD_INSERT_LIBRARIES", libraries)
                    .env("SteamAppId", "4530370")
                    .env("SteamGameId", "4530370")
                    .status()?;
                if !status.success() {
                    return Err(format!("FM27 ended with {status}").into());
                }
                Ok(())
            }
            _ => Err("Use listen or launch".into()),
        }
    }
}
fn main() {
    #[cfg(target_os = "macos")]
    if let Err(error) = host::run() {
        eprintln!("FM27 connector: {error}");
        std::process::exit(1);
    }
    #[cfg(not(target_os = "macos"))]
    {
        eprintln!("The native FM27 connector requires macOS.");
        std::process::exit(1);
    }
}
