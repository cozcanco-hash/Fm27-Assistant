//! Explicit real-account acceptance check. Ordinary tests never run this.
use fm27_core::codex::CodexBridge;
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || args[0] != "--send" {
        return Err(
            "Use --send ABSOLUTE_PRIVATE_TEST_DIR to send one actual ChatGPT request".into(),
        );
    }
    let directory = PathBuf::from(&args[1]);
    if !directory.is_absolute() {
        return Err("Test directory must be absolute".into());
    }
    let bridge = CodexBridge::new(directory);
    let status = bridge.status().await;
    if status.state != "ready" {
        return Err(status.message.into());
    }
    let result = bridge
        .chat(
            "Bağlantı testi: Yalnızca 'Bağlantı doğrulandı.' yaz.".into(),
            vec![],
            "Connection acceptance test; no squad data supplied.".into(),
            None,
            |_| {},
        )
        .await;
    bridge.shutdown().await;
    println!("{}", result?);
    Ok(())
}
