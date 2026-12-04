#[cfg(target_os = "macos")]
use crate::{batch_jobs, game_install, live_game, native_diagnostics};
#[cfg(target_os = "macos")]
use fm27_core::bridge::WorkspaceContext;
use fm27_core::{
    analysis::{player_detail_with_preferences, PlayerDetail},
    assistant::{Assistant, Conversation, SendRequest},
    bridge::{BridgeServer, EditAction, GameEdits, RosterCapture},
    codex::Status,
    conversation::Client,
    scouting::{PlayerHistory, Shortlist},
    store::{Dashboard, PlayerPage, PlayerQuery},
    Formation, Store,
};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
#[cfg(target_os = "macos")]
use tauri::Emitter;
use tauri::Manager;

struct AppState {
    assistant: Arc<Assistant>,
    bridge: tokio::sync::Mutex<Option<BridgeServer>>,
    bridge_available: AtomicBool,
    bridge_error: Mutex<Option<String>>,
    data_dir: PathBuf,
    started: Instant,
    smoke_report: Option<PathBuf>,
    #[cfg(target_os = "macos")]
    native_game: Arc<tokio::sync::Mutex<Option<Arc<live_game::LiveGame>>>>,
}

#[cfg(target_os = "macos")]
fn roster_capture(
    slot: Arc<tokio::sync::Mutex<Option<Arc<live_game::LiveGame>>>>,
    app: tauri::AppHandle,
) -> RosterCapture {
    Arc::new(move || {
        let slot = slot.clone();
        let app = app.clone();
        Box::pin(async move {
            let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                fm27_core::Error::Invalid("FM27 bağlantısını önce hazırla.".into())
            })?;
            let dashboard = game.capture().await.map_err(fm27_core::Error::Invalid)?;
            let _ = app.emit("live-roster-updated", ());
            Ok(dashboard)
        })
    })
}

#[cfg(target_os = "macos")]
fn workspace_context(
    slot: Arc<tokio::sync::Mutex<Option<Arc<live_game::LiveGame>>>>,
) -> WorkspaceContext {
    Arc::new(move || {
        let slot = slot.clone();
        Box::pin(async move {
            let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                fm27_core::Error::Invalid("FM27 bağlantısını önce hazırla.".into())
            })?;
            game.workspace_context()
                .await
                .map_err(fm27_core::Error::Invalid)
        })
    })
}

#[cfg(target_os = "macos")]
fn game_edit_adapter(
    slot: Arc<tokio::sync::Mutex<Option<Arc<live_game::LiveGame>>>>,
    assistant: Arc<Assistant>,
) -> GameEdits {
    Arc::new(move |action| {
        let slot = slot.clone();
        let assistant = assistant.clone();
        Box::pin(async move {
            if let EditAction::Journal { player_id } = action {
                return journal_for_player(assistant, player_id)
                    .await
                    .map_err(fm27_core::Error::Invalid);
            }
            let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                fm27_core::Error::Invalid("FM27 bağlantısını önce hazırla ve kadroyu al.".into())
            })?;
            let result = match action {
                EditAction::Inspect { player_id, field } => {
                    game.inspect_game_edit(player_id, field).await
                }
                EditAction::Apply { request } => {
                    game.apply_game_edit(request).await.and_then(|v| {
                        serde_json::to_value(v)
                            .map_err(|_| "Düzenleme sonucu hazırlanamadı.".into())
                    })
                }
                EditAction::Undo { operation_id } => {
                    game.undo_game_edit(operation_id).await.and_then(|v| {
                        serde_json::to_value(v)
                            .map_err(|_| "Geri alma sonucu hazırlanamadı.".into())
                    })
                }
                EditAction::Journal { .. } => unreachable!(),
            };
            result.map_err(fm27_core::Error::Invalid)
        })
    })
}

#[cfg(target_os = "macos")]
fn batch_adapter(
    slot: Arc<tokio::sync::Mutex<Option<Arc<live_game::LiveGame>>>>,
    assistant: Arc<Assistant>,
) -> fm27_core::bridge::EditBatches {
    use fm27_core::batch::BatchAction;
    let managers = Arc::new(tokio::sync::Mutex::new(None::<Arc<batch_jobs::BatchJobs>>));
    Arc::new(move |action| {
        let slot = slot.clone();
        let assistant = assistant.clone();
        let managers = managers.clone();
        Box::pin(async move {
            let manager = if matches!(action, BatchAction::Start { .. }) {
                let game = slot.lock().await.as_ref().cloned().ok_or_else(|| {
                    fm27_core::Error::Invalid("Önce oyun bağlantısını hazırla.".into())
                })?;
                let mut manager = managers.lock().await;
                if manager
                    .as_ref()
                    .is_none_or(|current| !current.matches(&game))
                {
                    *manager = Some(batch_jobs::BatchJobs::new(assistant.clone(), game));
                }
                manager.as_ref().cloned()
            } else {
                managers.lock().await.as_ref().cloned()
            };
            let job = if let Some(manager) = manager {
                manager
                    .dispatch(action)
                    .await
                    .map_err(fm27_core::Error::Invalid)?
            } else {
                assistant
                    .read(move |store| match action {
                        BatchAction::Status { batch_id } => store.edit_batch(&batch_id),
                        BatchAction::Cancel { batch_id } => store.cancel_edit_batch(&batch_id),
                        BatchAction::Start { .. } => unreachable!(),
                    })
                    .await?
            };
            serde_json::to_value(job).map_err(Into::into)
        })
    })
}

#[cfg(target_os = "macos")]
async fn ensure_panel_bridge(app: &tauri::AppHandle, state: &AppState) -> Result<(), String> {
    let mut slot = state.bridge.lock().await;
    if slot.as_ref().is_some_and(BridgeServer::is_running) {
        return Ok(());
    }
    if let Some(old) = slot.take() {
        old.stop().await;
    }
    let bridge = BridgeServer::start_with_capabilities(
        state.assistant.clone(),
        &state.data_dir,
        fm27_core::bridge::BridgeCapabilities {
            capture: Some(roster_capture(state.native_game.clone(), app.clone())),
            game_edits: Some(game_edit_adapter(
                state.native_game.clone(),
                state.assistant.clone(),
            )),
            workspace_context: Some(workspace_context(state.native_game.clone())),
            batches: Some(batch_adapter(
                state.native_game.clone(),
                state.assistant.clone(),
            )),
            game_views: Some(crate::game_views::dynamic_adapter(
                state.native_game.clone(),
            )),
            normal_tactics: Some(crate::normal_tactics::dynamic_adapter(
                state.native_game.clone(),
            )),
            staff: Some(crate::staff_views::dynamic_adapter(
                state.native_game.clone(),
            )),
            staff_editor: Some(crate::staff_editor::dynamic_adapter(
                state.native_game.clone(),
            )),
            finance_tables: Some(crate::finance_views::dynamic_adapter(
                state.native_game.clone(),
            )),
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    state
        .assistant
        .read(|store| store.set_game_bridge_enabled(true))
        .await
        .map_err(|e| e.to_string())?;
    *slot = Some(bridge);
    state.bridge_available.store(true, Ordering::Release);
    *state.bridge_error.lock().unwrap() = None;
    Ok(())
}

#[cfg(target_os = "macos")]
async fn prepared_game(state: &AppState) -> Result<Arc<live_game::LiveGame>, String> {
    let mut slot = state.native_game.lock().await;
    if let Some(game) = slot.as_ref() {
        if !matches!(
            game.status()?.state,
            live_game::LiveState::Disconnected | live_game::LiveState::Stopped
        ) {
            return Ok(game.clone());
        }
    }
    drop(slot.take());
    let assistant = state.assistant.clone();
    let descriptor = state.data_dir.join("live-game/descriptor.json");
    let game = tokio::task::spawn_blocking(move || {
        live_game::LiveGame::prepare_at(assistant, game_install::resolve()?, descriptor)
    })
    .await
    .map_err(|_| "Oyun bağlantısı hazırlanamadı.".to_string())??;
    let game = Arc::new(game);
    if let Some(directory) = std::env::var_os("FM27_LIVE_DIAGNOSTICS_DIR") {
        native_diagnostics::serve_diagnostics(game.clone(), PathBuf::from(directory))?;
    }
    *slot = Some(game.clone());
    Ok(game)
}

#[tauri::command]
async fn live_game_status(state: tauri::State<'_, AppState>) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        let slot = state.native_game.lock().await;
        match slot.as_ref() {
            Some(game) => {
                serde_json::to_value(game.status()?).map_err(|_| "Oyun durumu okunamadı.".into())
            }
            None => Ok(serde_json::Value::Null),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        Ok(serde_json::Value::Null)
    }
}

#[tauri::command]
async fn prepare_live_game(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        ensure_panel_bridge(&app, &state).await?;
        serde_json::to_value(prepared_game(&state).await?.status()?)
            .map_err(|_| "Oyun durumu okunamadı.".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        Err("Canlı FM27 bağlantısı macOS üzerinde kullanılabilir.".into())
    }
}

#[tauri::command]
async fn capture_live_roster(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Dashboard, String> {
    #[cfg(target_os = "macos")]
    {
        ensure_panel_bridge(&app, &state).await?;
        prepared_game(&state).await?.capture().await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        Err("Canlı FM27 bağlantısı macOS üzerinde kullanılabilir.".into())
    }
}

#[tauri::command]
async fn inspect_game_edit(
    player_id: u32,
    field: Option<fm27_core::edits::EditField>,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        prepared_game(&state)
            .await?
            .inspect_game_edit(player_id, field.unwrap_or_default())
            .await
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (player_id, field, state);
        Err("Oyun düzenlemesi bu platformda kullanılamıyor.".into())
    }
}

#[tauri::command]
async fn apply_game_edit(
    request: fm27_core::edits::EditRequest,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        let receipt = prepared_game(&state)
            .await?
            .apply_game_edit(request)
            .await?;
        state
            .assistant
            .read(move |store| store.project_edit_completion(&receipt))
            .await
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (request, state);
        Err("Oyun düzenlemesi bu platformda kullanılamıyor.".into())
    }
}

#[tauri::command]
async fn undo_game_edit(
    operation_id: fm27_core::edits::OperationId,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        let receipt = prepared_game(&state)
            .await?
            .undo_game_edit(operation_id)
            .await?;
        state
            .assistant
            .read(move |store| store.project_edit_completion(&receipt))
            .await
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (operation_id, state);
        Err("Oyun düzenlemesi bu platformda kullanılamıyor.".into())
    }
}

async fn journal_for_player(
    assistant: Arc<Assistant>,
    player_id: u32,
) -> Result<serde_json::Value, String> {
    let entries = assistant
        .read(move |store| {
            Ok(store
                .game_edits(100)?
                .into_iter()
                .filter(|entry| {
                    entry.request.context.player_uid == player_id
                        && store.edit_revision_is_current_or_continued(&entry.request.context)
                        && (store.hidden_information_enabled()
                            || !fm27_core::policy::hidden_field(entry.request.field))
                })
                .collect::<Vec<_>>())
        })
        .await
        .map_err(|e| e.to_string())?;
    serde_json::to_value(entries).map_err(|_| "Değişiklik geçmişi hazırlanamadı.".into())
}

#[tauri::command]
async fn game_edit_history(
    player_id: u32,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    journal_for_player(state.assistant.clone(), player_id).await
}

#[cfg(target_os = "macos")]
fn connector_library(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .resolve(
            "native/libfm27_native.dylib",
            tauri::path::BaseDirectory::Resource,
        )
        .map_err(|_| "Oyun bağlantı bileşeni bulunamadı.".into())
}

#[tauri::command]
async fn launch_live_game(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    #[cfg(target_os = "macos")]
    {
        ensure_panel_bridge(&app, &state).await?;
        let game = prepared_game(&state).await?;
        let executable = game.executable_path().to_owned();
        let descriptor = game.descriptor_path().to_owned();
        let library = std::fs::canonicalize(connector_library(&app)?)
            .map_err(|_| "Oyun bağlantı bileşeni bulunamadı.".to_string())?;
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            if game_install::is_running(&executable)? {
                return Err("FM27 zaten açık. İlerlemeni oyun menüsünden kaydedip oyunu kapat; ardından buradan aç.".into());
            }
            let folder = executable.ancestors().nth(4).ok_or("Oyun klasörü bulunamadı.")?;
            let previous = std::env::var("DYLD_INSERT_LIBRARIES").unwrap_or_default();
            let libraries = if previous.is_empty() { library.to_string_lossy().into_owned() } else { format!("{}:{previous}",library.display()) };
            std::process::Command::new(&executable).current_dir(folder)
                .env("FM27_LIVE_DESCRIPTOR",descriptor)
                .env("FM27_NATIVE_PAGE","1")
                .env("DYLD_INSERT_LIBRARIES",libraries)
                .env("SteamAppId","4530370").env("SteamGameId","4530370")
                .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
                .spawn().map_err(|_| "FM27 başlatılamadı. Steam’in açık olduğunu kontrol et.".to_string())?;
            Ok(())
        }).await.map_err(|_| "FM27 başlatılamadı.".to_string())??;
        serde_json::to_value(game.status()?).map_err(|_| "Oyun durumu okunamadı.".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, state);
        Err("Canlı FM27 bağlantısı macOS üzerinde kullanılabilir.".into())
    }
}

async fn with_store<T: Send + 'static>(
    assistant: Arc<Assistant>,
    op: impl FnOnce(&mut Store) -> fm27_core::Result<T> + Send + 'static,
) -> Result<T, String> {
    assistant.read(op).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn dashboard(state: tauri::State<'_, AppState>) -> Result<Dashboard, String> {
    with_store(state.assistant.clone(), |store| store.current_dashboard()).await
}

#[tauri::command]
async fn list_players(
    query: PlayerQuery,
    state: tauri::State<'_, AppState>,
) -> Result<PlayerPage, String> {
    with_store(state.assistant.clone(), move |store| store.players(query)).await
}

#[tauri::command]
async fn list_shortlists(state: tauri::State<'_, AppState>) -> Result<Vec<Shortlist>, String> {
    with_store(state.assistant.clone(), |store| store.shortlists()).await
}

#[tauri::command]
async fn create_shortlist(
    name: String,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Shortlist>, String> {
    with_store(state.assistant.clone(), move |store| {
        store.create_shortlist(&name)
    })
    .await
}

#[tauri::command]
async fn delete_empty_shortlist(
    id: i64,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Shortlist>, String> {
    with_store(state.assistant.clone(), move |store| {
        store.delete_empty_shortlist(id)
    })
    .await
}

#[tauri::command]
async fn set_shortlisted(
    list_id: i64,
    player_id: u32,
    selected: bool,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Shortlist>, String> {
    with_store(state.assistant.clone(), move |store| {
        store.set_shortlisted(list_id, player_id, selected)
    })
    .await
}

#[tauri::command]
async fn player_history(
    id: u32,
    state: tauri::State<'_, AppState>,
) -> Result<PlayerHistory, String> {
    with_store(state.assistant.clone(), move |store| {
        store.player_history(id)
    })
    .await
}

#[tauri::command]
async fn get_player(id: u32, state: tauri::State<'_, AppState>) -> Result<PlayerDetail, String> {
    with_store(state.assistant.clone(), move |store| {
        store.require_current_observation()?;
        store
            .visible_snapshot()
            .players
            .iter()
            .find(|p| p.id == id)
            .map(|player| player_detail_with_preferences(player, store.rating_preferences()))
            .ok_or(fm27_core::Error::Invalid("Oyuncu bulunamadı.".into()))
    })
    .await
}

#[tauri::command]
async fn set_formation(
    formation: Formation,
    state: tauri::State<'_, AppState>,
) -> Result<Dashboard, String> {
    state
        .assistant
        .mutate(move |store| store.set_formation(formation))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_roster(
    content: String,
    state: tauri::State<'_, AppState>,
) -> Result<Dashboard, String> {
    state
        .assistant
        .mutate(move |store| store.import(content.as_bytes()))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn export_roster_csv(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let bytes = with_store(state.assistant.clone(), |store| {
        store.require_current_observation()?;
        fm27_core::export::roster_csv(&store.visible_snapshot())
    })
    .await?;
    let directory = app
        .path()
        .download_dir()
        .map_err(|_| "İndirilenler klasörü bulunamadı.")?;
    let name = format!(
        "FM27-Kadro-{}.csv",
        chrono::Utc::now().format("%Y%m%d-%H%M%S-%f")
    );
    let file_name = name.clone();
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Write;
        #[cfg(unix)]
        use std::os::unix::fs::OpenOptionsExt;
        let path = directory.join(file_name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options
            .open(&path)
            .map_err(|_| "CSV dosyası İndirilenler’e kaydedilemedi.")?;
        if file
            .write_all(&bytes)
            .and_then(|_| file.sync_all())
            .is_err()
        {
            drop(file);
            // Only the unique file created by this export attempt is removed.
            let _ = std::fs::remove_file(path);
            return Err("CSV dosyası tamamen kaydedilemedi.".to_string());
        }
        Ok(())
    })
    .await
    .map_err(|_| "CSV dosyası kaydedilemedi.".to_string())??;
    Ok(name)
}

#[tauri::command]
async fn load_demo(state: tauri::State<'_, AppState>) -> Result<Dashboard, String> {
    state
        .assistant
        .mutate(|store| store.reset_demo())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn codex_status(state: tauri::State<'_, AppState>) -> Result<Status, String> {
    Ok(state.assistant.status().await)
}

#[tauri::command]
async fn codex_login(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let url = state.assistant.codex.login_url().await?;
    // URL comes from the CLI and is validated against exact official HTTPS hosts.
    #[cfg(target_os = "macos")]
    {
        let status = tokio::process::Command::new("/usr/bin/open")
            .arg(url)
            .kill_on_drop(true)
            .status()
            .await
            .map_err(|_| "Giriş tarayıcısı açılamadı.".to_string())?;
        if !status.success() {
            return Err("Giriş tarayıcısı açılamadı.".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        Err("Uygulama içi tarayıcı girişi şu aşamada macOS'ta destekleniyor. Codex CLI üzerinden giriş yapabilirsin.".into())
    }
}

#[tauri::command]
async fn conversation(state: tauri::State<'_, AppState>) -> Result<Conversation, String> {
    state
        .assistant
        .conversation()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_chat(
    request: SendRequest,
    state: tauri::State<'_, AppState>,
) -> Result<Conversation, String> {
    state
        .assistant
        .send(request, Client::Desktop)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_chat_model(
    scope: String,
    model: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<Conversation, String> {
    state
        .assistant
        .set_model(scope, model)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn stop_chat(turn_id: i64, state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.assistant.cancel(turn_id).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GameLinkStatus {
    enabled: bool,
    available: bool,
    message: String,
}

#[tauri::command]
async fn game_link_status(state: tauri::State<'_, AppState>) -> Result<GameLinkStatus, String> {
    let enabled = state
        .assistant
        .read(|s| s.game_bridge_enabled())
        .await
        .map_err(|e| e.to_string())?;
    let available = state
        .bridge
        .lock()
        .await
        .as_ref()
        .is_some_and(|b| b.is_running());
    state.bridge_available.store(available, Ordering::Release);
    let error = state.bridge_error.lock().unwrap().clone();
    Ok(GameLinkStatus {
        enabled,
        available,
        message: error.unwrap_or_else(|| {
            if available {
                "Yerel sohbet paneli bağlantısı açık. FM27 kadro bağlantısı ayrıca gösterilir."
                    .into()
            } else {
                "İsteğe bağlı oyun içi sohbet paneli bağlantısı kapalı.".into()
            }
        }),
    })
}

#[tauri::command]
async fn set_game_link(
    app: tauri::AppHandle,
    enabled: bool,
    state: tauri::State<'_, AppState>,
) -> Result<GameLinkStatus, String> {
    let mut slot = state.bridge.lock().await;
    if enabled {
        if slot.as_ref().is_some_and(|b| !b.is_running()) {
            if let Some(old) = slot.take() {
                old.stop().await;
            }
        }
        if slot.is_none() {
            #[cfg(target_os = "macos")]
            let capture = Some(roster_capture(state.native_game.clone(), app.clone()));
            #[cfg(not(target_os = "macos"))]
            let capture = None;
            #[cfg(target_os = "macos")]
            let edits = Some(game_edit_adapter(
                state.native_game.clone(),
                state.assistant.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let edits = None;
            #[cfg(target_os = "macos")]
            let context = Some(workspace_context(state.native_game.clone()));
            #[cfg(not(target_os = "macos"))]
            let context = None;
            #[cfg(target_os = "macos")]
            let batches = Some(batch_adapter(
                state.native_game.clone(),
                state.assistant.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let batches = None;
            #[cfg(target_os = "macos")]
            let game_views = Some(crate::game_views::dynamic_adapter(
                state.native_game.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let game_views = None;
            #[cfg(target_os = "macos")]
            let normal_tactics = Some(crate::normal_tactics::dynamic_adapter(
                state.native_game.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let normal_tactics = None;
            #[cfg(target_os = "macos")]
            let staff = Some(crate::staff_views::dynamic_adapter(
                state.native_game.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let staff = None;
            #[cfg(target_os = "macos")]
            let staff_editor = Some(crate::staff_editor::dynamic_adapter(
                state.native_game.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let staff_editor = None;
            #[cfg(target_os = "macos")]
            let finance_tables = Some(crate::finance_views::dynamic_adapter(
                state.native_game.clone(),
            ));
            #[cfg(not(target_os = "macos"))]
            let finance_tables = None;
            let bridge = BridgeServer::start_with_capabilities(
                state.assistant.clone(),
                &state.data_dir,
                fm27_core::bridge::BridgeCapabilities {
                    capture,
                    game_edits: edits,
                    workspace_context: context,
                    batches,
                    game_views,
                    normal_tactics,
                    staff,
                    staff_editor,
                    finance_tables,
                },
            )
            .await
            .map_err(|e| e.to_string())?;
            if let Err(e) = state
                .assistant
                .read(|s| s.set_game_bridge_enabled(true))
                .await
            {
                bridge.stop().await;
                return Err(e.to_string());
            }
            *slot = Some(bridge);
        }
    } else {
        state
            .assistant
            .read(|s| s.set_game_bridge_enabled(false))
            .await
            .map_err(|e| e.to_string())?;
        if let Some(bridge) = slot.take() {
            bridge.stop().await;
        }
    }
    state
        .bridge_available
        .store(slot.is_some(), Ordering::Release);
    *state.bridge_error.lock().unwrap() = None;
    drop(slot);
    game_link_status(state).await
}

#[tauri::command]
fn frontend_ready(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    if let Some(path) = &state.smoke_report {
        let store = state
            .assistant
            .store
            .lock()
            .map_err(|_| "Smoke store unavailable".to_string())?;
        if std::env::var_os("FM27_LIVE_VERIFY_REPORT").is_some()
            && store.snapshot().source != fm27_core::Source::Live
        {
            return Ok(());
        }
        let report = serde_json::json!({"ready":true,"version":env!("CARGO_PKG_VERSION"),"startupMs":state.started.elapsed().as_millis(),"players":store.snapshot().players.len(),"filled":store.dashboard().analysis.filled,"architecture":std::env::consts::ARCH,"source":store.snapshot().source,"club":store.snapshot().club,"gameDate":store.snapshot().game_date});
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap())
            .map_err(|e| e.to_string())?;
        drop(store);
        if std::env::var_os("FM27_SMOKE_EXIT").is_some() {
            app.exit(0);
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn verification_report(path: &std::path::Path, value: &serde_json::Value) -> Result<(), String> {
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(&serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
async fn verify_native_capture(app: tauri::AppHandle, report: PathBuf) -> Result<(), String> {
    ensure_panel_bridge(&app, app.state::<AppState>().inner()).await?;
    let game = prepared_game(app.state::<AppState>().inner()).await?;
    verification_report(
        &report,
        &serde_json::json!({"stage":"waitingForGame","descriptorPath":game.descriptor_path(),"libraryPath":connector_library(&app)?,"status":game.status()?}),
    )?;
    let mut last_error = String::new();
    for _ in 0..600 {
        let status = game.status()?;
        match status.state {
            live_game::LiveState::RuntimeReady => match game.capture().await {
                Ok(dashboard) => {
                    app.emit("live-roster-updated", ())
                        .map_err(|e| e.to_string())?;
                    verification_report(
                        &report,
                        &serde_json::json!({"stage":"verified","source":dashboard.source,"club":dashboard.club,"players":dashboard.player_count,"gameDate":dashboard.game_date,"status":game.status()?}),
                    )?;
                    return Ok(());
                }
                Err(error) => last_error = error,
            },
            live_game::LiveState::Disconnected | live_game::LiveState::Stopped => {
                return Err(status.error.unwrap_or(status.message))
            }
            _ => {}
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    Err(format!(
        "Gerçek kadro doğrulaması tamamlanamadı: {last_error}"
    ))
}

pub fn run() {
    let started = Instant::now();
    let app = tauri::Builder::default()
        .setup(move |app| {
            let data_dir = std::env::var_os("FM27_DATA_DIR")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_data_dir()?);
            std::fs::create_dir_all(&data_dir)?;
            let assistant = Assistant::open(&data_dir)?;
            #[cfg(target_os = "macos")]
            let native_game = Arc::new(tokio::sync::Mutex::new(None));
            #[cfg(target_os = "macos")]
            let restore_live =
                assistant.store.lock().unwrap().snapshot().source == fm27_core::Source::Live;
            let (bridge, bridge_error) = if assistant.store.lock().unwrap().game_bridge_enabled()? {
                #[cfg(target_os = "macos")]
                let capture = Some(roster_capture(native_game.clone(), app.handle().clone()));
                #[cfg(not(target_os = "macos"))]
                let capture = None;
                #[cfg(target_os = "macos")]
                let edits = Some(game_edit_adapter(native_game.clone(), assistant.clone()));
                #[cfg(not(target_os = "macos"))]
                let edits = None;
                #[cfg(target_os = "macos")]
                let context = Some(workspace_context(native_game.clone()));
                #[cfg(not(target_os = "macos"))]
                let context = None;
                #[cfg(target_os = "macos")]
                let batches = Some(batch_adapter(native_game.clone(), assistant.clone()));
                #[cfg(not(target_os = "macos"))]
                let batches = None;
                #[cfg(target_os = "macos")]
                let game_views = Some(crate::game_views::dynamic_adapter(native_game.clone()));
                #[cfg(not(target_os = "macos"))]
                let game_views = None;
                #[cfg(target_os = "macos")]
                let normal_tactics =
                    Some(crate::normal_tactics::dynamic_adapter(native_game.clone()));
                #[cfg(not(target_os = "macos"))]
                let normal_tactics = None;
                #[cfg(target_os = "macos")]
                let staff = Some(crate::staff_views::dynamic_adapter(native_game.clone()));
                #[cfg(not(target_os = "macos"))]
                let staff = None;
                #[cfg(target_os = "macos")]
                let staff_editor = Some(crate::staff_editor::dynamic_adapter(native_game.clone()));
                #[cfg(not(target_os = "macos"))]
                let staff_editor = None;
                #[cfg(target_os = "macos")]
                let finance_tables =
                    Some(crate::finance_views::dynamic_adapter(native_game.clone()));
                #[cfg(not(target_os = "macos"))]
                let finance_tables = None;
                match tauri::async_runtime::block_on(BridgeServer::start_with_capabilities(
                    assistant.clone(),
                    &data_dir,
                    fm27_core::bridge::BridgeCapabilities {
                        capture,
                        game_edits: edits,
                        workspace_context: context,
                        batches,
                        game_views,
                        normal_tactics,
                        staff,
                        staff_editor,
                        finance_tables,
                    },
                )) {
                    Ok(bridge) => (Some(bridge), None),
                    Err(error) => (None, Some(error.to_string())),
                }
            } else {
                (None, None)
            };
            app.manage(AppState {
                assistant,
                bridge_available: AtomicBool::new(bridge.is_some()),
                bridge: tokio::sync::Mutex::new(bridge),
                bridge_error: Mutex::new(bridge_error),
                data_dir,
                started,
                smoke_report: std::env::var_os("FM27_SMOKE_REPORT").map(PathBuf::from),
                #[cfg(target_os = "macos")]
                native_game,
            });
            // Explicit test mode uses the production ingress and persistence.
            #[cfg(target_os = "macos")]
            if let Some(report) = std::env::var_os("FM27_LIVE_VERIFY_REPORT").map(PathBuf::from) {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = verify_native_capture(handle, report.clone()).await {
                        let _ = verification_report(
                            &report,
                            &serde_json::json!({"stage":"failed","error":error}),
                        );
                    }
                });
            } else if restore_live {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    // Reconnect without launching the game or replacing data.
                    let _ = ensure_panel_bridge(&handle, handle.state::<AppState>().inner()).await;
                    let _ = prepared_game(handle.state::<AppState>().inner()).await;
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            dashboard,
            list_players,
            list_shortlists,
            create_shortlist,
            delete_empty_shortlist,
            set_shortlisted,
            player_history,
            get_player,
            set_formation,
            import_roster,
            export_roster_csv,
            load_demo,
            codex_status,
            codex_login,
            conversation,
            send_chat,
            set_chat_model,
            stop_chat,
            game_link_status,
            set_game_link,
            live_game_status,
            prepare_live_game,
            launch_live_game,
            capture_live_roster,
            frontend_ready,
            inspect_game_edit,
            apply_game_edit,
            undo_game_edit,
            game_edit_history
        ])
        .build(tauri::generate_context!())
        .expect("FM27 Assistant could not start");
    app.run(|handle, event| match event {
        #[cfg(target_os = "macos")]
        tauri::RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::CloseRequested { api, .. },
            ..
        } => {
            let state = handle.state::<AppState>();
            let native_open = state
                .native_game
                .try_lock()
                .map(|game| game.is_some())
                .unwrap_or(true);
            if state.bridge_available.load(Ordering::Acquire) || native_open {
                api.prevent_close();
                if let Some(window) = handle.get_webview_window(&label) {
                    let _ = window.hide();
                }
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
        tauri::RunEvent::Exit => {
            let state = handle.state::<AppState>();
            tauri::async_runtime::block_on(async {
                if let Some(bridge) = state.bridge.lock().await.take() {
                    bridge.stop().await;
                }
                #[cfg(target_os = "macos")]
                drop(state.native_game.lock().await.take());
                state.assistant.shutdown().await;
            });
        }
        _ => {}
    });
}
