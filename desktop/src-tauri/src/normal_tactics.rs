//! Trusted in-game normal tactic capability. The public command carries
//! intent; LiveGame owns every actual native preflight and once-only event.
use crate::live_game::LiveGame;
use fm27_core::bridge::NormalTactics;
use std::sync::Arc;

pub fn adapter(game: Arc<LiveGame>) -> NormalTactics {
    Arc::new(move |command| {
        let game = game.clone();
        Box::pin(async move {
            game.normal_tactic_action(command)
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}

pub fn dynamic_adapter(slot: Arc<tokio::sync::Mutex<Option<Arc<LiveGame>>>>) -> NormalTactics {
    Arc::new(move |command| {
        let slot = slot.clone();
        Box::pin(async move {
            let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                fm27_core::Error::Invalid("Önce Load Game ile güncel kariyeri oku.".into())
            })?;
            game.normal_tactic_action(command)
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}
