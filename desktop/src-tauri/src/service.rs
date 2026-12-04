//! Windowless in-game service shared by the production executable and opt-in
//! diagnostics. Starting it does not initialize Tauri, open a window, launch
//! an AI turn or make a game edit.
use crate::live_game::LiveGame;
use fm27_core::{
    assistant::Assistant,
    bridge::{BridgeServer, EditAction, GameEdits, RosterCapture, WorkspaceContext},
};
use std::{path::Path, sync::Arc};

pub struct InGameService {
    pub assistant: Arc<Assistant>,
    pub game: Arc<LiveGame>,
    bridge: BridgeServer,
}
impl InGameService {
    pub async fn start(data: &Path, executable: &Path) -> Result<Self, String> {
        let assistant = Assistant::open(data).map_err(|e| e.to_string())?;
        let game = Arc::new(LiveGame::prepare_at(
            assistant.clone(),
            executable.into(),
            data.join("live-game/descriptor.json"),
        )?);
        let current = game.clone();
        let capture: RosterCapture = Arc::new(move || {
            let game = current.clone();
            Box::pin(async move { game.capture().await.map_err(fm27_core::Error::Invalid) })
        });
        let current = game.clone();
        let store = assistant.clone();
        let edits: GameEdits = Arc::new(move |action| {
            let game = current.clone();
            let store = store.clone();
            Box::pin(async move {
                match action {
                    EditAction::Inspect { player_id, field } => game
                        .inspect_game_edit(player_id, field)
                        .await
                        .map_err(fm27_core::Error::Invalid),
                    EditAction::Apply { request } => serde_json::to_value(
                        game.apply_game_edit(request)
                            .await
                            .map_err(fm27_core::Error::Invalid)?,
                    )
                    .map_err(Into::into),
                    EditAction::Undo { operation_id } => serde_json::to_value(
                        game.undo_game_edit(operation_id)
                            .await
                            .map_err(fm27_core::Error::Invalid)?,
                    )
                    .map_err(Into::into),
                    EditAction::Journal { player_id } => {
                        store
                            .read(move |store| {
                                let rows: Vec<_> = store
                                    .game_edits(100)?
                                    .into_iter()
                                    .filter(|row| {
                                        row.request.context.player_uid == player_id
                                            && store.edit_revision_is_current_or_continued(
                                                &row.request.context,
                                            )
                                            && (store.hidden_information_enabled()
                                                || !fm27_core::policy::hidden_field(
                                                    row.request.field,
                                                ))
                                    })
                                    .collect();
                                Ok(serde_json::to_value(rows)?)
                            })
                            .await
                    }
                }
            })
        });
        let current = game.clone();
        let context: WorkspaceContext = Arc::new(move || {
            let game = current.clone();
            Box::pin(async move {
                game.workspace_context()
                    .await
                    .map_err(fm27_core::Error::Invalid)
            })
        });
        let batches = crate::batch_jobs::adapter(crate::batch_jobs::BatchJobs::new(
            assistant.clone(),
            game.clone(),
        ));
        let bridge = BridgeServer::start_with_capabilities(
            assistant.clone(),
            data,
            fm27_core::bridge::BridgeCapabilities {
                capture: Some(capture),
                game_edits: Some(edits),
                workspace_context: Some(context),
                batches: Some(batches),
                game_views: Some(crate::game_views::adapter(game.clone())),
                normal_tactics: Some(crate::normal_tactics::adapter(game.clone())),
                staff: Some(crate::staff_views::adapter(game.clone())),
                staff_editor: Some(crate::staff_editor::adapter(game.clone())),
                finance_tables: Some(crate::finance_views::adapter(game.clone())),
            },
        )
        .await
        .map_err(|e| e.to_string())?;
        Ok(Self {
            assistant,
            game,
            bridge,
        })
    }
    pub async fn shutdown(self) {
        self.bridge.stop().await;
        drop(self.game);
        self.assistant.shutdown().await;
    }
}
