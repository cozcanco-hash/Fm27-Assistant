//! Production windowless service. The launcher supplies the private data path
//! and verified game executable; diagnostics are an explicit optional argument.
#[cfg(target_os = "macos")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{path::PathBuf, time::Duration};
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 && !(args.len() == 4 && args[2] == "--diagnostics") {
        return Err("Use DATA_DIRECTORY GAME_EXECUTABLE [--diagnostics PRIVATE_DIRECTORY]".into());
    }
    let data = PathBuf::from(&args[0]);
    let executable = PathBuf::from(&args[1]);
    if !data.is_absolute() || !executable.is_absolute() {
        return Err("Service paths must be absolute".into());
    }
    let service = fm27_desktop::service::InGameService::start(&data, &executable).await?;
    let diagnostics = if args.len() == 4 {
        Some(fm27_desktop::native_diagnostics::serve_diagnostics(
            service.game.clone(),
            PathBuf::from(&args[3]),
        )?)
    } else {
        None
    };
    while !data.join("service.stop").is_file() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    drop(diagnostics);
    service.shutdown().await;
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The in-game service currently requires macOS ARM64.");
    std::process::exit(1);
}
