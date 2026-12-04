fn main() {
    #[cfg(feature = "desktop-debug")]
    tauri_build::build()
}
