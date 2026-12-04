//! Fixed, authenticated game observations. No caller can supply a property,
//! target pointer, native method or event through these capabilities.
use crate::live_game::LiveGame;
use fm27_core::bridge::GameViews;
use std::sync::Arc;

pub fn adapter(game: Arc<LiveGame>) -> GameViews {
    Arc::new(move |kind| {
        let game = game.clone();
        Box::pin(async move {
            game.read_game_view(kind)
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}

pub fn dynamic_adapter(slot: Arc<tokio::sync::Mutex<Option<Arc<LiveGame>>>>) -> GameViews {
    Arc::new(move |kind| {
        let slot = slot.clone();
        Box::pin(async move {
            let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                fm27_core::Error::Invalid("Önce Load Game ile güncel kariyeri oku.".into())
            })?;
            game.read_game_view(kind)
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}
