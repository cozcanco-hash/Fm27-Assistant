//! Explicit local diagnostic host using the production peer/admission code.
//! It never promotes exported diagnostic files to live data.
#[path = "../src/batch_jobs.rs"]
pub mod batch_jobs;
#[path = "../src/game_views.rs"]
pub mod game_views;
#[path = "../src/live_game.rs"]
pub mod live_game;
#[path = "../src/native_diagnostics.rs"]
pub mod native_diagnostics;
use fm27_core::assistant::Assistant;
use fm27_core::bridge::{BridgeServer, EditAction, GameEdits, RosterCapture, WorkspaceContext};
use std::{path::PathBuf, sync::Arc, time::Duration};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(args.len() == 3 || (args.len() == 4 && args[3] == "--native-page")) {
        return Err("Use DATA_DIR GAME_EXECUTABLE PRIVATE_DIAGNOSTICS_DIR [--native-page]".into());
    }
    let directory = PathBuf::from(&args[0]);
    let diagnostics = PathBuf::from(&args[2]);
    let assistant = Assistant::open(&directory)?;
    let game = Arc::new(live_game::LiveGame::prepare_at(
        assistant.clone(),
        PathBuf::from(&args[1]),
        directory.join("live-game/descriptor.json"),
    )?);
    let _worker = native_diagnostics::serve_diagnostics(game.clone(), diagnostics.clone())?;
    // The native-page proof uses this windowless host and the same production
    // capture/admission/store path. Fixed production edits remain behind the
    // core default-off Editor policy and native readback/journal validation.
    let bridge = if args.len() == 4 {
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
        let batches =
            batch_jobs::adapter(batch_jobs::BatchJobs::new(assistant.clone(), game.clone()));
        Some(
            BridgeServer::start_with_capabilities(
                assistant.clone(),
                &directory,
                fm27_core::bridge::BridgeCapabilities {
                    normal_tactics: None,
                    staff: None,
                    staff_editor: None,
                    finance_tables: None,
                    capture: Some(capture),
                    game_edits: Some(edits),
                    workspace_context: Some(context),
                    batches: Some(batches),
                    game_views: Some(game_views::adapter(game.clone())),
                },
            )
            .await?,
        )
    } else {
        None
    };
    let mut previous = String::new();
    loop {
        let status = game.status()?;
        let state = format!("{:?}", status.state);
        if state != previous {
            println!("Game connection: {state}");
            previous = state;
        }
        if diagnostics.join("stop").is_file() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if let Some(bridge) = bridge {
        bridge.stop().await;
    }
    drop(game);
    assistant.shutdown().await;
    Ok(())
}
