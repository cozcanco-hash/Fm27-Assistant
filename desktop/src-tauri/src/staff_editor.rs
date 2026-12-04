//! The in-game Staff editor's fixed trusted host capability.
use crate::live_game::LiveGame;
use fm27_core::bridge::StaffEditor;
use std::sync::Arc;

pub fn adapter(game: Arc<LiveGame>) -> StaffEditor {
    Arc::new(move |request| {
        let game = game.clone();
        Box::pin(async move {
            game.staff_edit_action(request)
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}

pub fn dynamic_adapter(slot: Arc<tokio::sync::Mutex<Option<Arc<LiveGame>>>>) -> StaffEditor {
    Arc::new(move |request| {
        let slot = slot.clone();
        Box::pin(async move {
            let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                fm27_core::Error::Invalid("Önce Load Game ile güncel kariyeri oku.".into())
            })?;
            game.staff_edit_action(request)
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}
