//! Production modules are windowless. The old desktop interface is an
//! explicit development-only Cargo feature, absent from default builds.
#[cfg(target_os = "macos")]
pub mod batch_jobs;
#[cfg(target_os = "macos")]
pub mod finance_views;
#[cfg(target_os = "macos")]
mod game_install;
#[cfg(target_os = "macos")]
pub mod game_views;
#[cfg(target_os = "macos")]
pub mod launcher;
#[cfg(target_os = "macos")]
pub mod live_game;
#[cfg(target_os = "macos")]
pub mod native_diagnostics;
#[cfg(target_os = "macos")]
pub mod normal_tactics;
#[cfg(target_os = "macos")]
pub mod service;
#[cfg(target_os = "macos")]
pub mod staff_editor;
#[cfg(target_os = "macos")]
pub mod staff_views;

#[cfg(feature = "desktop-debug")]
mod desktop_ui;
#[cfg(feature = "desktop-debug")]
pub use desktop_ui::run;
