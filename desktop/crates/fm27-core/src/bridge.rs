//! Authenticated, loopback-only, bounded JSON-line transport for the game plugin.
use crate::{
    assistant::{Assistant, SendOnceRequest, SendRequest},
    conversation::Client,
    Error, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{File, OpenOptions},
    future::Future,
    io::{Read, Write},
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{oneshot, Semaphore},
    task::{JoinHandle, JoinSet},
};

pub const PROTOCOL: u32 = 1;
pub const MAX_REQUEST: usize = 16 * 1024;
pub const MAX_RESPONSE: usize = 3 * 1024 * 1024;

/// Supplied by the native host; the game panel cannot supply a roster or choose
/// a process. Admission and persistence still belong to the native connection.
pub type RosterCapture = Arc<
    dyn Fn() -> Pin<Box<dyn Future<Output = Result<crate::store::Dashboard>> + Send>> + Send + Sync,
>;

pub type GameEdits =
    Arc<dyn Fn(EditAction) -> Pin<Box<dyn Future<Output = Result<Value>> + Send>> + Send + Sync>;

/// A native-host proof about the currently admitted capture. This capability is
/// separate from capture: returning to the game page must not replace a roster,
/// reset capabilities or change the conversation when its world is unchanged.
pub type WorkspaceContext = Arc<
    dyn Fn() -> Pin<Box<dyn Future<Output = Result<WorkspaceContextStatus>> + Send>> + Send + Sync,
>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceContextStatus {
    pub connection_ready: bool,
    pub unchanged: bool,
    pub captured_at: Option<String>,
    pub roster_revision: Option<String>,
}

pub type EditBatches = Arc<
    dyn Fn(crate::batch::BatchAction) -> Pin<Box<dyn Future<Output = Result<Value>> + Send>>
        + Send
        + Sync,
>;

pub type GameViews = Arc<
    dyn Fn(crate::tactics::GameViewKind) -> Pin<Box<dyn Future<Output = Result<Value>> + Send>>
        + Send
        + Sync,
>;

pub type NormalTactics = Arc<
    dyn Fn(
            crate::tactic_bridge::NormalTacticCommand,
        ) -> Pin<Box<dyn Future<Output = Result<Value>> + Send>>
        + Send
        + Sync,
>;

pub type StaffReader = Arc<
    dyn Fn(
            crate::staff::StaffRequest,
        ) -> Pin<Box<dyn Future<Output = Result<crate::staff::StaffView>> + Send>>
        + Send
        + Sync,
>;

pub type StaffEditor = Arc<
    dyn Fn(
            crate::staff_bridge::StaffEditorCommand,
        ) -> Pin<Box<dyn Future<Output = Result<Value>> + Send>>
        + Send
        + Sync,
>;

pub type FinanceReader = Arc<
    dyn Fn(
            crate::finance_tables::FinanceRequest,
        )
            -> Pin<Box<dyn Future<Output = Result<crate::finance_tables::FinanceView>> + Send>>
        + Send
        + Sync,
>;
/// Clearing is synchronous cache invalidation only: no game request, Store
/// mutation or asynchronous resource lifetime is hidden behind this callback.
#[derive(Clone)]
pub struct FinanceTables {
    pub read: FinanceReader,
    pub clear: Arc<dyn Fn() -> Result<()> + Send + Sync>,
}

#[derive(Clone, Default)]
pub struct BridgeCapabilities {
    pub capture: Option<RosterCapture>,
    pub game_edits: Option<GameEdits>,
    pub workspace_context: Option<WorkspaceContext>,
    pub batches: Option<EditBatches>,
    pub game_views: Option<GameViews>,
    pub normal_tactics: Option<NormalTactics>,
    pub staff: Option<StaffReader>,
    pub staff_editor: Option<StaffEditor>,
    pub finance_tables: Option<FinanceTables>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum EditAction {
    Inspect {
        player_id: u32,
        #[serde(default)]
        field: crate::edits::EditField,
    },
    Apply {
        request: crate::edits::EditRequest,
    },
    Undo {
        operation_id: crate::edits::OperationId,
    },
    Journal {
        player_id: u32,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EditInspection {
    field: crate::edits::EditField,
    player_id: u32,
    player_name: String,
    value: Value,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    minimum_calendar_date: Option<crate::calendar_date::CalendarDate>,
    can_edit: bool,
    context: crate::edits::EditContext,
    message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RosterAccess {
    roster_revision: String,
}

fn require_roster_revision(store: &crate::Store, revision: &str) -> Result<()> {
    store.require_current_observation()?;
    if revision != store.roster_revision() {
        return Err(Error::Invalid(
            "Kadro yenilendi. Güncel Asistan ekranını yeniden aç.".into(),
        ));
    }
    Ok(())
}

fn edit_result(action: &EditAction, value: Value) -> Result<Value> {
    use crate::edits::{EditCompletion, EditDirection, EditState, JournalEntry};
    let invalid = || Error::Invalid("Düzenleme yanıtı bu istekle eşleşmiyor.".into());
    match action {
        EditAction::Inspect { player_id, field } => {
            let result: EditInspection = serde_json::from_value(value)?;
            if result.player_id != *player_id
                || result.context.player_uid != *player_id
                || result.field != *field
                || result.field.is_club() != result.context.club_id.is_some()
                || result.field.parse_display(&result.value).is_err()
                || result
                    .unit
                    .as_ref()
                    .is_some_and(|unit| unit != result.field.unit())
                || result.player_name.trim().is_empty()
                || result.player_name.chars().count() > 100
                || result.player_name.chars().any(char::is_control)
                || result.message.len() > 1000
                || (*field == crate::edits::EditField::ContractEndDate)
                    != result.minimum_calendar_date.is_some()
                || result.minimum_calendar_date.is_some_and(|minimum| {
                    result.can_edit
                        && result
                            .value
                            .as_str()
                            .and_then(|value| crate::calendar_date::CalendarDate::parse(value).ok())
                            .is_none_or(|value| value < minimum)
                })
            {
                return Err(invalid());
            }
            Ok(serde_json::to_value(result)?)
        }
        EditAction::Journal { player_id } => {
            let entries: Vec<JournalEntry> = serde_json::from_value(value)?;
            if entries.len() > 100 {
                return Err(invalid());
            }
            Ok(serde_json::to_value(
                entries
                    .into_iter()
                    .filter(|entry| entry.request.context.player_uid == *player_id)
                    .collect::<Vec<_>>(),
            )?)
        }
        EditAction::Apply { request } => {
            let completion: EditCompletion = serde_json::from_value(value)?;
            validate_completion(&completion)?;
            let entry = &completion.entry;
            if entry.state != EditState::Confirmed
                || entry.direction != EditDirection::Apply
                || entry.request != *request
            {
                return Err(invalid());
            }
            Ok(serde_json::to_value(completion)?)
        }
        EditAction::Undo { operation_id } => {
            let completion: EditCompletion = serde_json::from_value(value)?;
            validate_completion(&completion)?;
            let entry = &completion.entry;
            if entry.state != EditState::Confirmed
                || entry.direction != EditDirection::Undo
                || entry.undo_of.as_ref() != Some(operation_id)
            {
                return Err(invalid());
            }
            Ok(serde_json::to_value(completion)?)
        }
    }
}

fn validate_completion(completion: &crate::edits::EditCompletion) -> Result<()> {
    use crate::edits::{EditDirection, EditRefreshState};
    let invalid = || Error::Invalid("Düzenlemenin yenileme sonucu geçerli değil.".into());
    if completion.refresh.message.len() > 1000
        || completion.refresh.message.chars().any(char::is_control)
    {
        return Err(invalid());
    }
    match completion.refresh.state {
        EditRefreshState::Refreshed => {
            let timestamp = completion
                .refresh
                .captured_at
                .as_deref()
                .ok_or_else(invalid)?;
            let revision = completion
                .refresh
                .roster_revision
                .as_deref()
                .ok_or_else(invalid)?;
            if timestamp.len() > 128
                || chrono::DateTime::parse_from_rfc3339(timestamp).is_err()
                || revision.is_empty()
                || revision.len() > 128
                || revision.chars().any(char::is_control)
            {
                return Err(invalid());
            }
        }
        EditRefreshState::Required => {
            if completion.refresh.captured_at.is_some()
                || completion.refresh.roster_revision.is_some()
                || completion.undo.is_some()
            {
                return Err(invalid());
            }
        }
    }
    if let Some(undo) = &completion.undo {
        if completion.entry.direction != EditDirection::Apply
            || undo.operation_id != completion.entry.operation_id
            || undo.player_id != completion.entry.request.context.player_uid
            || Some(&undo.capture_revision) != completion.refresh.roster_revision.as_ref()
            || !completion.refresh.same_workspace
        {
            return Err(invalid());
        }
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    pub protocol: u32,
    pub address: String,
    pub port: u16,
    pub token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    protocol: u32,
    token: String,
    method: String,
    #[serde(default)]
    params: Value,
}

pub struct BridgeServer {
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
    _lease: File,
    descriptor_path: PathBuf,
    token: String,
    enabled: Arc<AtomicBool>,
}

impl BridgeServer {
    pub async fn start(host: Arc<Assistant>, data_dir: &Path) -> Result<Self> {
        Self::start_with_capture(host, data_dir, None).await
    }

    pub async fn start_with_capture(
        host: Arc<Assistant>,
        data_dir: &Path,
        capture: Option<RosterCapture>,
    ) -> Result<Self> {
        Self::start_with_game_edits(host, data_dir, capture, None).await
    }

    pub async fn start_with_game_edits(
        host: Arc<Assistant>,
        data_dir: &Path,
        capture: Option<RosterCapture>,
        game_edits: Option<GameEdits>,
    ) -> Result<Self> {
        Self::start_with_workspace_context(host, data_dir, capture, game_edits, None).await
    }

    pub async fn start_with_workspace_context(
        host: Arc<Assistant>,
        data_dir: &Path,
        capture: Option<RosterCapture>,
        game_edits: Option<GameEdits>,
        workspace_context: Option<WorkspaceContext>,
    ) -> Result<Self> {
        Self::start_with_capabilities(
            host,
            data_dir,
            BridgeCapabilities {
                capture,
                game_edits,
                workspace_context,
                ..Default::default()
            },
        )
        .await
    }

    pub async fn start_with_capabilities(
        host: Arc<Assistant>,
        data_dir: &Path,
        capabilities: BridgeCapabilities,
    ) -> Result<Self> {
        let directory = data_dir.join("in-game");
        std::fs::create_dir_all(&directory)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if std::fs::symlink_metadata(&directory)?
                .file_type()
                .is_symlink()
            {
                return Err(Error::Invalid(
                    "Eklenti bağlantı klasörü bir bağlantı olamaz.".into(),
                ));
            }
            std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lease = options.open(directory.join("host.lock"))?;
        lease.try_lock().map_err(|_| {
            Error::Invalid("Oyun içi bağlantı başka bir FM Assistant penceresinde açık.".into())
        })?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let mut random = [0u8; 32];
        getrandom::fill(&mut random)
            .map_err(|_| Error::Invalid("Güvenli yerel bağlantı oluşturulamadı.".into()))?;
        let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let descriptor = Descriptor {
            protocol: PROTOCOL,
            address: "127.0.0.1".into(),
            port: listener.local_addr()?.port(),
            token: token.clone(),
        };
        let temporary = directory.join(format!("bridge-{}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let write = (|| -> Result<()> {
            let mut file = options.open(&temporary)?;
            file.write_all(&serde_json::to_vec(&descriptor)?)?;
            file.sync_all()?;
            std::fs::rename(&temporary, directory.join("bridge.json"))?;
            Ok(())
        })();
        if write.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        write?;
        let enabled = Arc::new(AtomicBool::new(true));
        let (stop, mut stopped) = oneshot::channel();
        let task_token = token.clone();
        let task_enabled = enabled.clone();
        let task = tokio::spawn(async move {
            let slots = Arc::new(Semaphore::new(8));
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    _ = &mut stopped => break,
                    Some(_) = connections.join_next(), if !connections.is_empty() => {},
                    accepted = listener.accept() => {
                        let Ok((stream,address)) = accepted else { break; };
                        if !address.ip().is_loopback() { continue; }
                        let Ok(slot) = slots.clone().try_acquire_owned() else { continue; };
                        let host = host.clone(); let token = task_token.clone(); let enabled = task_enabled.clone(); let capabilities = capabilities.clone();
                        connections.spawn(async move {
                            let _slot = slot;
                            // One admitted edit can include inspection,
                            // readback, capture, cleanup and durable publication.
                            // Input retains its independent five-second bound.
                            let _ = tokio::time::timeout(Duration::from_secs(100),serve(stream,host,&token,enabled,capabilities)).await;
                        });
                    }
                }
            }
            connections.abort_all();
            while connections.join_next().await.is_some() {}
        });
        Ok(Self {
            stop: Some(stop),
            task,
            _lease: lease,
            descriptor_path: directory.join("bridge.json"),
            token,
            enabled,
        })
    }

    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    pub async fn stop(mut self) {
        self.enabled.store(false, Ordering::Release);
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let _ = (&mut self.task).await;
    }
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        self.enabled.store(false, Ordering::Release);
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.task.abort();
        // Never remove another instance's discovery file.
        if let Ok(file) = File::open(&self.descriptor_path) {
            let mut bytes = Vec::new();
            if file.take(4097).read_to_end(&mut bytes).is_err() {
                return;
            }
            if bytes.len() <= 4096
                && serde_json::from_slice::<Descriptor>(&bytes).is_ok_and(|d| d.token == self.token)
            {
                let _ = std::fs::remove_file(&self.descriptor_path);
            }
        }
    }
}

async fn serve(
    stream: TcpStream,
    host: Arc<Assistant>,
    token: &str,
    enabled: Arc<AtomicBool>,
    capabilities: BridgeCapabilities,
) -> Result<()> {
    let (read, mut write) = stream.into_split();
    // A longer authenticated capture must not extend an idle client's input
    // allowance. Bound the entire request line, including trickled input.
    let bytes = tokio::time::timeout(Duration::from_secs(5), async {
        let mut reader = BufReader::new(read);
        let mut bytes = Vec::new();
        loop {
            let buffer = reader.fill_buf().await?;
            if buffer.is_empty() {
                return Ok::<_, Error>(None);
            }
            let end = buffer.iter().position(|b| *b == b'\n');
            let take = end.map(|i| i + 1).unwrap_or(buffer.len());
            if bytes.len() + take > MAX_REQUEST {
                return Ok(None);
            }
            bytes.extend_from_slice(&buffer[..take]);
            reader.consume(take);
            if end.is_some() {
                return Ok(Some(bytes));
            }
        }
    })
    .await;
    let Ok(Ok(Some(bytes))) = bytes else {
        return Ok(());
    };
    let response = match serde_json::from_slice::<Request>(&bytes) {
        Ok(request)
            if request.protocol == PROTOCOL
                && authorized(&request.token, token)
                && enabled.load(Ordering::Acquire) =>
        {
            match dispatch(host, request, capabilities).await {
                Ok(value) => json!({"protocol":PROTOCOL,"ok":true,"result":value}),
                Err(message) => json!({"protocol":PROTOCOL,"ok":false,"error":message}),
            }
        }
        _ => {
            json!({"protocol":PROTOCOL,"ok":false,"error":"Bağlantı doğrulanamadı. Masaüstü uygulamasındaki bağlantıyı kontrol et."})
        }
    };
    let mut bytes = serde_json::to_vec(&response)?;
    if bytes.len() > MAX_RESPONSE {
        return Err(Error::Invalid("Yanıt boyutu aşıldı.".into()));
    }
    bytes.push(b'\n');
    write.write_all(&bytes).await?;
    Ok(())
}

fn authorized(given: &str, expected: &str) -> bool {
    if given.len() != expected.len() {
        return false;
    }
    given
        .bytes()
        .zip(expected.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

async fn dispatch(
    host: Arc<Assistant>,
    request: Request,
    capabilities: BridgeCapabilities,
) -> std::result::Result<Value, String> {
    let BridgeCapabilities {
        capture,
        game_edits,
        workspace_context,
        batches,
        game_views,
        normal_tactics,
        staff,
        staff_editor,
        finance_tables,
    } = capabilities;
    match request.method.as_str() {
        "financeTables"=> {
            let query:crate::finance_tables::FinanceRequest=serde_json::from_value(request.params)
                .map_err(|_|"Mali tablo isteği geçerli değil.")?;
            query.validate().map_err(|error|error.to_string())?;
            let view=if let Some(adapter)=finance_tables {
                (adapter.read)(query.clone()).await.map_err(|error|error.to_string())?
            } else { crate::finance_tables::FinanceView::unavailable() };
            view.validate_for(&query).map_err(|error|error.to_string())?;
            serde_json::to_value(view).map_err(|error|error.to_string())
        }
        "staffEditAction"=>{
            let action:crate::staff_bridge::StaffEditorCommand=serde_json::from_value(request.params)
                .map_err(|_|"Personel düzenleme isteği geçerli değil.")?;
            action.validate().map_err(|error|error.to_string())?;
            let adapter=staff_editor.ok_or("Personel düzenleme bağlantısı henüz hazır değil.")?;
            adapter(action).await.map_err(|error|error.to_string())
        }
        "staffPage" => {
            let query:crate::staff::StaffRequest=serde_json::from_value(request.params)
                .map_err(|_|"Personel isteği geçerli değil.")?;
            query.validate().map_err(|error|error.to_string())?;
            let Some(adapter)=staff else {
                return serde_json::to_value(crate::staff::StaffView::unavailable())
                    .map_err(|error|error.to_string());
            };
            serde_json::to_value(adapter(query).await.map_err(|error|error.to_string())?)
                .map_err(|error|error.to_string())
        }
        "aiStatus" => {
            empty_params(&request.params)?;
            serde_json::to_value(host.status().await).map_err(|error|error.to_string())
        }
        "normalTacticAction"=>{
            let action:crate::tactic_bridge::NormalTacticCommand=serde_json::from_value(request.params).map_err(|_|"Normal taktik isteği geçerli değil.")?;
            action.validate().map_err(|error|error.to_string())?;
            let adapter=normal_tactics.ok_or("Normal taktik uygulaması bu bağlantıda henüz hazır değil.")?;
            adapter(action).await.map_err(|error|error.to_string())
        }
        "reportTask"=>{
            let action:crate::report_tasks::ReportCommand=serde_json::from_value(request.params).map_err(|_|"Rapor isteği geçerli değil.")?;
            host.read(move|store|action.execute(store)).await.map_err(|error|error.to_string())
        }
        "appearanceSettings"=>{
            empty_params(&request.params)?;
            host.read(|store|serde_json::to_value(store.appearance_settings()?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "setAppearanceSettings"=>{
            let update:crate::appearance::Update=serde_json::from_value(request.params).map_err(|_|"Görünüm tercihleri geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.set_appearance_settings(update)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "resetAppearanceSettings"=>{
            let reset:crate::appearance::Reset=serde_json::from_value(request.params).map_err(|_|"Görünüm sıfırlama isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.reset_appearance_settings(reset)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "quickSearchHelp"=>{
            empty_params(&request.params)?;
            Ok(crate::quick_search::help())
        }
        "quickSearchPlayers"=>{
            let search:crate::quick_search::QuickSearchRequest=serde_json::from_value(request.params).map_err(|_|"Hızlı arama isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.quick_search_players(search)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "quickSearchHistory"|"clearQuickSearchHistory"=>{
            let access:RosterAccess=serde_json::from_value(request.params).map_err(|_|"Arama geçmişi isteği geçerli değil.")?;
            let clear=request.method=="clearQuickSearchHistory";
            host.read(move|store|serde_json::to_value(if clear {store.clear_quick_search_history(&access.roster_revision)?}else{store.quick_search_history(&access.roster_revision)?}).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "ratingSettings"=>{
            empty_params(&request.params)?;
            host.read(|store|Ok(store.rating_settings())).await.map_err(|error|error.to_string())
        }
        "ratingRevision"=>{
            empty_params(&request.params)?;
            host.read(|store|Ok(json!({"revision":store.rating_preferences().revision}))).await.map_err(|error|error.to_string())
        }
        "setRatingWeights"|"resetRatingRole"|"setSelectionCriteria"|"resetRatingSettings"=>{
            let action=match request.method.as_str(){"setRatingWeights"=>"role","resetRatingRole"=>"resetRole","setSelectionCriteria"=>"criteria",_=>"reset"};
            let mut params=request.params.as_object().cloned().ok_or("Analiz tercihleri isteği geçerli değil.")?;
            if params.contains_key("action") {return Err("Analiz tercihleri ek işlem alanı kabul etmez.".into());}
            params.insert("action".into(),json!(action));
            let command:crate::ratings::RatingCommand=serde_json::from_value(Value::Object(params)).map_err(|_|"Analiz tercihleri alanları geçerli değil.")?;
            host.mutate(move|store|store.change_rating_settings(command)).await.map_err(|error|error.to_string())
        }
        "tacticStatus"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Status {operation_id:crate::edits::OperationId}
            let status:Status=serde_json::from_value(request.params).map_err(|_|"Taktik işlem kimliği geçerli değil.")?;
            host.read(move|store|store.tactic_request_status(&status.operation_id)).await.map_err(|error|error.to_string())
        }
        "tacticJournal"=>{
            let access:RosterAccess=serde_json::from_value(request.params).map_err(|_|"Taktik geçmişi isteği geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&access.roster_revision)?;
                let entries=store.current_tactic_actions(100)?;
                let projected=entries.iter().map(|entry|store.project_tactic_action(entry)).collect::<Result<Vec<_>>>()?;
                serde_json::to_value(projected).map_err(Error::from)
            }).await.map_err(|error|error.to_string())
        }
        "favouritePlayers"|"setFavouritePlayer"|"savedPlayerFilters"|"savePlayerFilter"|"deletePlayerFilter"|"runSavedPlayerFilter"=>{
            let action=match request.method.as_str() {"favouritePlayers"=>"favourites","setFavouritePlayer"=>"favourite","savedPlayerFilters"=>"filters","savePlayerFilter"=>"saveFilter","deletePlayerFilter"=>"deleteFilter",_=>"runFilter"};
            let mut params=request.params.as_object().cloned().ok_or("Çalışma alanı isteği geçerli değil.")?;
            if params.contains_key("action") {return Err("Çalışma alanı isteği ek işlem alanı kabul etmez.".into());}
            params.insert("action".into(),json!(action));
            let command:crate::workspace_tools::WorkspaceToolCommand=serde_json::from_value(Value::Object(params)).map_err(|_|"Çalışma alanı alanları geçerli değil.")?;
            host.read(move|store|command.execute(store)).await.map_err(|error|error.to_string())
        }
        "editTemplates"|"saveEditTemplate"|"deleteEditTemplate"|"previewEditTemplate"|"previewTemplateValues"|"previewPlayerClone"|"previewBuiltinPlan"|"previewEditCsv"=>{
            let action=match request.method.as_str() {
                "editTemplates"=>"list","saveEditTemplate"=>"save","deleteEditTemplate"=>"delete","previewEditTemplate"=>"preview","previewTemplateValues"=>"values","previewPlayerClone"=>"clone","previewBuiltinPlan"=>"builtin",_=>"csv",
            };
            let mut params=request.params.as_object().cloned().ok_or("Şablon isteği geçerli değil.")?;
            if params.contains_key("action") {return Err("Şablon isteği ek işlem alanı kabul etmez.".into());}
            params.insert("action".into(),json!(action));
            let command:crate::edit_templates::TemplateCommand=serde_json::from_value(Value::Object(params)).map_err(|_|"Şablon alanları geçerli değil.")?;
            host.read(move|store|command.execute(store)).await.map_err(|error|error.to_string())
        }
        "sendEditOnce"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct EditSend {roster_revision:String,request_id:String,scope:String,prompt:String}
            let send:EditSend=serde_json::from_value(request.params).map_err(|_|"AI düzenleme isteği geçerli değil.")?;
            crate::conversation::validate_submission_id(&send.request_id).map_err(|error|error.to_string())?;
            crate::conversation::validate_prompt(&send.prompt).map_err(|error|error.to_string())?;
            let context=host.read(move|store|crate::ai_edits::EditPromptContext::from_store(store,&send.roster_revision)).await.map_err(|error|error.to_string())?;
            serde_json::to_value(host.send_edit_once(SendOnceRequest{request_id:send.request_id,scope:send.scope,prompt:send.prompt},Client::Game,context).await.map_err(|error|error.to_string())?).map_err(|error|error.to_string())
        }
        "reviewEditTurn"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct EditReview {roster_revision:String,turn_id:i64}
            let review:EditReview=serde_json::from_value(request.params).map_err(|_|"AI düzenleme yanıtı seçimi geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&review.roster_revision)?;
                let draft=store.completed_edit_answer(review.turn_id)?;
                serde_json::to_value(store.review_ai_edit_draft(draft)?).map_err(Error::from)
            }).await.map_err(|error|error.to_string())
        }
        "tacticFileCatalog"=>{
            empty_params(&request.params)?;
            host.read(|store|{
                store.require_current_observation()?;
                let (_,catalogue)=crate::tactic_file_disk::Templates::load()?;
                serde_json::to_value(catalogue).map_err(Error::from)
            }).await.map_err(|error|error.to_string())
        }
        "sendTacticFileOnce"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct FileSend {roster_revision:String,request_id:String,scope:String,prompt:String}
            let send:FileSend=serde_json::from_value(request.params).map_err(|_|"Taktik dosyası isteği geçerli değil.")?;
            crate::conversation::validate_submission_id(&send.request_id).map_err(|error|error.to_string())?;
            crate::conversation::validate_prompt(&send.prompt).map_err(|error|error.to_string())?;
            let context=host.read(move|store|{
                require_roster_revision(store,&send.roster_revision)?;
                let (templates,_)=crate::tactic_file_disk::Templates::load()?;
                templates.prompt(send.roster_revision,store.workspace_policy().revision)
            }).await.map_err(|error|error.to_string())?;
            serde_json::to_value(host.send_tactic_once(SendOnceRequest{request_id:send.request_id,scope:send.scope,prompt:send.prompt},Client::Game,context).await.map_err(|error|error.to_string())?).map_err(|error|error.to_string())
        }
        "reviewTacticFileTurn"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct FileReview {roster_revision:String,turn_id:i64}
            let review:FileReview=serde_json::from_value(request.params).map_err(|_|"Taktik dosyası yanıtı seçimi geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&review.roster_revision)?;
                let draft=store.completed_tactic_file_answer(review.turn_id)?;
                let (templates,_)=crate::tactic_file_disk::Templates::load()?;
                serde_json::to_value(templates.review(draft,review.roster_revision,store.workspace_policy().revision)?).map_err(Error::from)
            }).await.map_err(|error|error.to_string())
        }
        "exportTacticFileTurn"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct FileSave {roster_revision:String,policy_revision:u64,turn_id:i64,payload_sha256:String}
            let save:FileSave=serde_json::from_value(request.params).map_err(|_|"Taktik dosyası kaydetme isteği geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&save.roster_revision)?;
                if save.policy_revision!=store.workspace_policy().revision {return Err(Error::Invalid("Bilgi tercihleri değişti; taktik dosyasını yeniden incele.".into()));}
                let draft=store.completed_tactic_file_answer(save.turn_id)?;
                let (templates,_)=crate::tactic_file_disk::Templates::load()?;
                serde_json::to_value(templates.save(draft,save.roster_revision,save.policy_revision,&save.payload_sha256)?).map_err(Error::from)
            }).await.map_err(|error|error.to_string())
        }
        "sendTacticOnce"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct TacticalSend {roster_revision:String,request_id:String,scope:String,prompt:String}
            let send:TacticalSend=serde_json::from_value(request.params).map_err(|_|"AI taktik isteği geçerli değil.")?;
            crate::conversation::validate_submission_id(&send.request_id).map_err(|error|error.to_string())?;
            crate::conversation::validate_prompt(&send.prompt).map_err(|error|error.to_string())?;
            let revision=send.roster_revision.clone();
            host.read(move|store|require_roster_revision(store,&revision)).await.map_err(|error|error.to_string())?;
            let read=game_views.ok_or("Oyun taktik bağlantısı bu oturumda hazır değil.")?;
            let value=read(crate::tactics::GameViewKind::TacticCatalog).await.map_err(|error|error.to_string())?;
            crate::tactics::validate_game_view(crate::tactics::GameViewKind::TacticCatalog,&value).map_err(|error|error.to_string())?;
            let catalog:crate::tactics::TacticCatalogView=serde_json::from_value(value).map_err(|_|"Taktik kataloğu geçerli değil.")?;
            let context=crate::tactics::TacticPromptContext::from_catalog(&catalog,send.roster_revision).map_err(|error|error.to_string())?;
            serde_json::to_value(host.send_tactic_once(SendOnceRequest{request_id:send.request_id,scope:send.scope,prompt:send.prompt},Client::Game,context).await.map_err(|error|error.to_string())?).map_err(|error|error.to_string())
        }
        "tacticReview"|"reviewTacticTurn"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Review {roster_revision:String,proposal:crate::tactics::TacticDraft}
            let (review,answer_scope)=if request.method=="reviewTacticTurn" {
                #[derive(Deserialize)]
                #[serde(rename_all="camelCase",deny_unknown_fields)]
                struct TurnReview {roster_revision:String,turn_id:i64}
                let selected:TurnReview=serde_json::from_value(request.params).map_err(|_|"AI taktik yanıt seçimi geçerli değil.")?;
                let revision=selected.roster_revision.clone();
                let (scope,proposal)=host.read(move|store|{
                    require_roster_revision(store,&revision)?;
                    store.completed_tactic_answer(selected.turn_id)
                }).await.map_err(|error|error.to_string())?;
                (Review{roster_revision:selected.roster_revision,proposal},Some(scope))
            } else {(serde_json::from_value::<Review>(request.params).map_err(|_|"Taktik taslağı geçerli değil.")?,None)};
            let revision=review.roster_revision.clone();
            host.read(move|store|require_roster_revision(store,&revision)).await.map_err(|error|error.to_string())?;
            let read=game_views.ok_or("Oyun taktik bağlantısı bu oturumda hazır değil.")?;
            let value=read(crate::tactics::GameViewKind::TacticCatalog).await.map_err(|error|error.to_string())?;
            crate::tactics::validate_game_view(crate::tactics::GameViewKind::TacticCatalog,&value).map_err(|error|error.to_string())?;
            let catalog:crate::tactics::TacticCatalogView=serde_json::from_value(value).map_err(|_|"Taktik kataloğu geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&review.roster_revision)?;
                if answer_scope.is_some_and(|scope|scope!=store.conversation_scope()) {return Err(Error::Invalid("AI taktik yanıtının bilgi tercihleri değişti. Güncel sohbeti aç.".into()));}
                serde_json::to_value(review.proposal.review(&catalog,review.roster_revision,store.workspace_policy().revision)?).map_err(Error::from)
            }).await.map_err(|error|error.to_string())
        }
        "tacticCatalog" | "tacticSnapshot" | "tacticWriteReadiness" => {
            empty_params(&request.params)?;
            let kind=match request.method.as_str() {
                "tacticCatalog"=>crate::tactics::GameViewKind::TacticCatalog,
                "tacticSnapshot"=>crate::tactics::GameViewKind::TacticSnapshot,
                _=>crate::tactics::GameViewKind::TacticWriteReadiness,
            };
            host.read(|store|store.require_current_observation()).await.map_err(|error|error.to_string())?;
            let read=game_views.ok_or("Oyun taktik bağlantısı bu oturumda hazır değil.")?;
            let view=read(kind).await.map_err(|error|error.to_string())?;
            crate::tactics::validate_game_view(kind,&view).map_err(|error|error.to_string())?;
            Ok(view)
        }
        "editBatchStart" | "editBatchStatus" | "editBatchCancel" => {
            let mut params=request.params.as_object().cloned().ok_or("Kaydet işi isteği geçerli değil.")?;
            if params.contains_key("action") { return Err("Kaydet işi ek işlem alanı kabul etmiyor.".into()); }
            let action=match request.method.as_str() {
                "editBatchStart"=>"start", "editBatchStatus"=>"status", _=>"cancel"
            };
            params.insert("action".into(),json!(action));
            let action:crate::batch::BatchAction=serde_json::from_value(Value::Object(params))
                .map_err(|_|"Kaydet işi alanları geçerli değil.")?;
            let jobs=batches.ok_or("Kaydet sepeti bu bağlantıda hazır değil.")?;
            if matches!(action,crate::batch::BatchAction::Status{..}|crate::batch::BatchAction::Cancel{..}) {
                let status_only=matches!(action,crate::batch::BatchAction::Status{..});
                let id=action.id().to_owned();
                let projected=host.read(move|store|{
                    // A missing ID must be durably sealed before the panel can
                    // release its drafts: an older Start may still be queued.
                    let job=store.lookup_edit_batch(&id)?;
                    match job {
                        Some(job) if status_only=>store.project_edit_batch(&job).map(Some),
                        Some(_)=>Ok(None),
                        None=>Ok(Some(json!({"batchId":id,"state":"absent","sealed":true,
                            "items":[],"total":0,"confirmed":0,"finished":0,
                            "requiresRefresh":store.require_current_observation().is_err(),
                            "observation":store.observation_status()}))),
                    }
                }).await.map_err(|e|e.to_string())?;
                if let Some(projected)=projected {return Ok(projected);}
            }
            let value=jobs(action.clone()).await.map_err(|e|e.to_string())?;
            let job:crate::batch::BatchJob=serde_json::from_value(value).map_err(|e|e.to_string())?;
            crate::batch::validate_job_for_action(&action,&job).map_err(|e|e.to_string())?;
            host.read(move|store|store.project_edit_batch(&job)).await.map_err(|e|e.to_string())
        }
        "scoutPlayers" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Query { roster_revision:String, query:crate::scouting::PlayerQuery }
            let query:Query=serde_json::from_value(request.params).map_err(|_|"Oyuncu araması geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&query.roster_revision)?;
                if query.query.offset.is_some_and(|offset|offset>crate::model::MAX_PLAYERS) {
                    return Err(Error::Invalid("Arama sayfası geçerli değil.".into()));
                }
                serde_json::to_value(store.players(query.query)?).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "shortlistWorkspace"=>{
            let access:crate::shortlist_workspace::WorkspaceRequest=serde_json::from_value(request.params).map_err(|_|"Liste çalışma alanı isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.shortlist_workspace(access)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "shortlistMutation"=>{
            let mutation:crate::shortlist_workspace::Mutation=serde_json::from_value(request.params).map_err(|_|"Liste işlemi geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.mutate_shortlist(mutation)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "shortlistFiles"=>{
            let access:RosterAccess=serde_json::from_value(request.params).map_err(|_|"Liste dosya isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.shortlist_files(&access.roster_revision)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "previewShortlistFile"=>{
            let preview:crate::shortlist_workspace::FilePreviewRequest=serde_json::from_value(request.params).map_err(|_|"Liste dosyası önizleme isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.preview_shortlist_file(preview)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "renameShortlist"|"duplicateShortlist"=>{
            let rename:crate::shortlist_files::RenameRequest=serde_json::from_value(request.params).map_err(|_|"Liste adı veya seçimi geçerli değil.")?;
            let duplicate=request.method=="duplicateShortlist";
            host.read(move|store|serde_json::to_value(if duplicate{store.duplicate_shortlist(rename)?}else{store.rename_shortlist(rename)?}).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "previewShortlistImport"=>{
            let preview:crate::shortlist_files::PreviewRequest=serde_json::from_value(request.params).map_err(|_|"Liste JSON önizleme isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.preview_shortlist_import(preview)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "importShortlist"=>{
            let import:crate::shortlist_files::ImportRequest=serde_json::from_value(request.params).map_err(|_|"Liste JSON alma isteği geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.import_shortlist(import)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "exportShortlistJson"=>{
            let export:crate::shortlist_files::ListAccess=serde_json::from_value(request.params).map_err(|_|"Liste dışa aktarma seçimi geçerli değil.")?;
            host.read(move|store|serde_json::to_value(store.save_shortlist_json(export)?).map_err(Error::from)).await.map_err(|error|error.to_string())
        }
        "shortlists" => {
            let access:RosterAccess=serde_json::from_value(request.params).map_err(|_|"Liste isteği geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&access.roster_revision)?;
                serde_json::to_value(store.shortlists()?).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "createShortlist" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Create { roster_revision:String, name:String }
            let create:Create=serde_json::from_value(request.params).map_err(|_|"Liste adı geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&create.roster_revision)?;
                serde_json::to_value(store.create_shortlist(&create.name)?).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "deleteEmptyShortlist" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Delete { roster_revision:String, id:i64 }
            let delete:Delete=serde_json::from_value(request.params).map_err(|_|"Liste seçimi geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&delete.roster_revision)?;
                serde_json::to_value(store.delete_empty_shortlist(delete.id)?).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "setShortlisted" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Membership { roster_revision:String, list_id:i64, player_id:u32, selected:bool }
            let membership:Membership=serde_json::from_value(request.params).map_err(|_|"Liste işlemi geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&membership.roster_revision)?;
                if membership.player_id==0 || membership.player_id>i32::MAX as u32 {
                    return Err(Error::Invalid("Oyuncu kimliği geçerli değil.".into()));
                }
                serde_json::to_value(store.set_shortlisted(membership.list_id,membership.player_id,membership.selected)?).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "comparePlayers" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Comparison { roster_revision:String, ids:Vec<u32> }
            let comparison:Comparison=serde_json::from_value(request.params).map_err(|_|"Karşılaştırma seçimi geçerli değil.")?;
            let unique:std::collections::HashSet<_>=comparison.ids.iter().copied().collect();
            if !(2..=3).contains(&comparison.ids.len()) || unique.len()!=comparison.ids.len()
                || comparison.ids.iter().any(|id|*id==0 || *id>i32::MAX as u32) {
                return Err("Karşılaştırmak için iki veya üç farklı oyuncu seç.".into());
            }
            host.read(move|store|{
                require_roster_revision(store,&comparison.roster_revision)?;
                let snapshot=store.visible_snapshot();
                let details=comparison.ids.iter().map(|id|{
                    snapshot.players.iter().find(|player|player.id==*id)
                        .map(|player|crate::analysis::player_detail_with_preferences(player,store.rating_preferences()))
                        .ok_or_else(||Error::Invalid("Karşılaştırılan oyuncu bu kadroda bulunamadı.".into()))
                }).collect::<Result<Vec<_>>>()?;
                serde_json::to_value(details).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "playerHistory" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct History { roster_revision:String, player_id:u32 }
            let history:History=serde_json::from_value(request.params).map_err(|_|"Gelişim isteği geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&history.roster_revision)?;
                serde_json::to_value(store.player_history(history.player_id)?).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "rosterExportOptions"=>{
            let access:RosterAccess=serde_json::from_value(request.params).map_err(|_|"Dışa aktarma seçimi geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&access.roster_revision)?;
                Ok(json!({"scope":"currentRoster","columns":crate::export::column_options(store.hidden_information_enabled()),
                    "maxColumns":crate::export::MAX_ROSTER_EXPORT_COLUMNS,"maxPlayers":crate::model::MAX_PLAYERS}))
            }).await.map_err(|error|error.to_string())
        }
        "exportConversationJson"=>{
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct ExportConversation {roster_revision:String,scope:String}
            let export:ExportConversation=serde_json::from_value(request.params).map_err(|_|"Konuşma dışa aktarma seçimi geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&export.roster_revision)?;
                let (file,count)=store.save_conversation_json(&export.scope)?;
                Ok(json!({"fileName":file.file_name,"location":file.location,"messageCount":count}))
            }).await.map_err(|error|error.to_string())
        }
        "exportRosterCsv" => {
            let access:crate::export::RosterExportRequest=serde_json::from_value(request.params).map_err(|_|"Dışa aktarma isteği geçerli değil.")?;
            host.read(move|store|{
                require_roster_revision(store,&access.roster_revision)?;
                if !store.hidden_information_enabled() && access.columns.as_ref().is_some_and(|columns|columns.iter().any(|key|crate::export::private_column(key))) {
                    return Err(Error::Invalid("Bu sütunları dışa aktarmak için Gizli bilgiler açık olmalı.".into()));
                }
                let snapshot=store.visible_snapshot();
                let exported=crate::export::save_roster_csv_selected(&snapshot,access.columns.as_deref(),access.player_ids.as_deref())?;
                Ok(json!({"fileName":exported.file_name,"location":exported.location,
                    "playerCount":access.player_ids.as_ref().map_or(snapshot.players.len(),|ids|ids.len()),"rosterRevision":store.roster_revision()}))
            }).await.map_err(|e|e.to_string())
        }
        "resumeWorkspace" => {
            empty_params(&request.params)?;
            let context = workspace_context
                .ok_or("Asistan oturum doğrulaması bu bağlantıda hazır değil.")?;
            let mut status = context().await.map_err(|error| error.to_string())?;
            if status.unchanged
                && (!status.connection_ready
                    || status.captured_at.is_none()
                    || status.roster_revision.is_none())
            {
                return Err("Asistan oturum doğrulaması geçerli değil.".into());
            }
            host.read(move |store| {
                // A probe can finish after another capture/import. Native world
                // identity alone cannot authorize reuse of a different Store
                // observation, even when player IDs and timestamps were reused.
                status.unchanged &= store.snapshot().source == crate::Source::Live
                    && store.require_current_observation().is_ok()
                    && status.captured_at.as_ref() == Some(&store.snapshot().captured_at)
                    && status.roster_revision.as_ref() == Some(&store.roster_revision());
                if !status.unchanged {
                    status.captured_at = None;
                    status.roster_revision = None;
                }
                Ok(json!({
                    "connectionReady":status.connection_ready,
                    "unchanged":status.unchanged,
                    "capturedAt":status.captured_at,
                    "rosterRevision":status.roster_revision,
                    "workspacePolicy":store.workspace_policy(),
                    "observationStatus":store.observation_status(),
                }))
            }).await.map_err(|error| error.to_string())
        }
        "workspacePolicy" => {
            empty_params(&request.params)?;
            serde_json::to_value(host.workspace_policy().await.map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())
        }
        "observationStatus" => {
            empty_params(&request.params)?;
            host.read(|store| serde_json::to_value(store.observation_status()).map_err(Error::from))
                .await.map_err(|e| e.to_string())
        }
        "setWorkspacePolicy" => {
            let change: crate::policy::WorkspacePolicyChange = serde_json::from_value(request.params)
                .map_err(|_| "Mod seçimi geçerli değil.".to_owned())?;
            let policy=host.set_workspace_policy(change).await.map_err(|e|e.to_string())?;
            if let Some(adapter)=finance_tables { (adapter.clear)().map_err(|e|e.to_string())?; }
            serde_json::to_value(policy)
                .map_err(|e| e.to_string())
        }
        "dashboard" => {
            empty_params(&request.params)?;
            host.read(|store| serde_json::to_value(store.current_dashboard()?).map_err(Error::from))
                .await.map_err(|e| e.to_string())
        }
        "gameEdits" => {
            let action: EditAction = serde_json::from_value(request.params)
                .map_err(|_| "Düzenleme isteği geçerli değil.".to_owned())?;
            match &action {
                EditAction::Inspect { player_id, .. } | EditAction::Journal { player_id }
                    if *player_id == 0 || *player_id > i32::MAX as u32 =>
                    return Err("Oyuncu kimliği geçerli değil.".into()),
                _ => {}
            }
            let edits = game_edits.ok_or("Oyun düzenleme bağlantısı bu oturumda hazır değil.")?;
            match &action {
                EditAction::Inspect { field, .. } => {
                    host.require_editor_for(*field).await.map_err(|e| e.to_string())?;
                    host.read(|store| store.require_current_observation()).await.map_err(|e| e.to_string())?;
                }
                EditAction::Apply { request } => {
                    host.require_editor_for(request.field).await.map_err(|e| e.to_string())?;
                    host.read(|store| store.require_current_observation()).await.map_err(|e| e.to_string())?;
                }
                EditAction::Undo { operation_id } => {
                    // Off mode still permits explicit restoration of an owned,
                    // current journal entry; it cannot authorize arbitrary writes.
                    let operation_id = operation_id.clone();
                    host.read(move |store| {
                        store.undo_candidate(&operation_id)?;
                        Ok(())
                    }).await.map_err(|e| e.to_string())?;
                }
                EditAction::Journal { .. } => {}
            }
            let result = edits(action.clone()).await.map_err(|error| error.to_string())?;
            let result = edit_result(&action, result).map_err(|error| error.to_string())?;
            // Native work can outlive a policy change. Validate the raw native
            // receipt first, then project under the current policy at return.
            host.read(move |store| {
                match action {
                    EditAction::Inspect { field, .. } => {
                        store.require_editor_for(field)?;
                        store.require_current_observation()?;
                        Ok(result)
                    }
                    EditAction::Apply { .. } | EditAction::Undo { .. } => {
                        let completion:crate::edits::EditCompletion=serde_json::from_value(result)?;
                        store.project_edit_completion(&completion)
                    }
                    EditAction::Journal { .. } => {
                        let entries:Vec<crate::edits::JournalEntry>=serde_json::from_value(result)?;
                        let mut projected=Vec::new();
                        for entry in entries.into_iter().filter(|entry| store.edit_revision_is_current_or_continued(&entry.request.context)
                            && (store.hidden_information_enabled() || !crate::policy::hidden_field(entry.request.field)))
                        {
                            let undo=store.undo_availability(&entry.operation_id)?;
                            let mut row=store.project_edit_receipt(&entry)?;
                            row.as_object_mut().ok_or_else(|| Error::Invalid("Düzenleme geçmişi hazırlanamadı.".into()))?
                                .insert("undo".into(),serde_json::to_value(undo)?);
                            projected.push(row);
                        }
                        Ok(Value::Array(projected))
                    }
                }
            }).await.map_err(|e|e.to_string())
        }
        "rosterPage" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Page {
                captured_at: Option<String>,
                roster_revision: Option<String>,
                search: Option<String>,
                offset: Option<usize>,
            }
            let page: Page = serde_json::from_value(request.params)
                .map_err(|_| "Kadro araması geçerli değil.".to_string())?;
            if page.offset.is_some_and(|offset| offset > crate::model::MAX_PLAYERS) {
                return Err("Kadro sayfası geçerli değil.".into());
            }
            host.read(move |store| {
                store.require_current_observation()?;
                let snapshot = store.visible_snapshot();
                if page.captured_at.as_ref().is_some_and(|date| date != &snapshot.captured_at)
                    || page.roster_revision.as_ref().is_some_and(|revision| revision != &store.roster_revision()) {
                    return Err(Error::Invalid("Kadro yenilendi. Oyuncu listesini yeniden aç.".into()));
                }
                let players = store.players(crate::scouting::PlayerQuery {
                    search: page.search, offset: page.offset, limit: Some(25),
                    ..Default::default()
                })?;
                Ok(json!({"club":snapshot.club,"source":snapshot.source,"playerCount":snapshot.players.len(),"rosterRevision":store.roster_revision(),
                    "capturedAt":snapshot.captured_at,"gameDate":snapshot.game_date,"finances":snapshot.finances,"ratingsRevision":store.rating_preferences().revision,"page":players}))
            }).await.map_err(|e|e.to_string())
        }
        "rosterPlayer" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Selection { captured_at: String, roster_revision: String, id: u32 }
            let selection: Selection = serde_json::from_value(request.params)
                .map_err(|_| "Oyuncu seçimi geçerli değil.".to_string())?;
            host.read(move |store| {
                store.require_current_observation()?;
                let snapshot = store.visible_snapshot();
                if selection.captured_at != snapshot.captured_at || selection.roster_revision != store.roster_revision() {
                    return Err(Error::Invalid("Kadro yenilendi. Oyuncu listesini yeniden aç.".into()));
                }
                let player = snapshot.players.iter().find(|player|player.id == selection.id)
                    .ok_or_else(||Error::Invalid("Oyuncu bu kadroda bulunamadı.".into()))?;
                Ok(json!({"club":snapshot.club,"source":snapshot.source,"playerCount":snapshot.players.len(),"rosterRevision":store.roster_revision(),
                    "capturedAt":snapshot.captured_at,"gameDate":snapshot.game_date,"finances":snapshot.finances,
                    "ratingsRevision":store.rating_preferences().revision,"detail":crate::analysis::player_detail_with_preferences(player,store.rating_preferences())}))
            }).await.map_err(|e|e.to_string())
        }
        "summary" => host.read(|store| {
            store.require_current_observation()?;
            let snapshot = store.snapshot();
            Ok(json!({"club":snapshot.club,"source":snapshot.source,"capturedAt":snapshot.captured_at,"playerCount":snapshot.players.len(),"gameDate":snapshot.game_date,"finances":snapshot.finances,"rosterRevision":store.roster_revision()}))
        }).await.map_err(|e|e.to_string()),
        "captureRoster" => {
            if !request.params.is_null() && !request.params.as_object().is_some_and(|p|p.is_empty()) {
                return Err("Kadro alımında dışarıdan veri veya işlem seçilemez.".into());
            }
            let capture = capture.ok_or("FM27 bağlantısı henüz hazır değil. Kariyer açıldıktan sonra yeniden dene.")?;
            let mut dashboard = capture().await.map_err(|e|e.to_string())?;
            host.read(move |store| {
                store.require_current_observation()?;
                // The callback remains a trusted capture capability, but even
                // its returned analysis must respect the current disclosure mode.
                if !store.hidden_information_enabled() {
                    for slot in &mut dashboard.analysis.slots {
                        if let Some(player) = &mut slot.player {
                            player.current_ability = None;
                            player.potential_ability = None;
                        }
                    }
                }
                serde_json::to_value(dashboard).map_err(Error::from)
            }).await.map_err(|e|e.to_string())
        }
        "state" => serde_json::to_value(host.conversation().await.map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string()),
        "send" => {
            let send: SendRequest = serde_json::from_value(request.params)
                .map_err(|_| "Geçersiz mesaj.".to_string())?;
            serde_json::to_value(
                host.send(send, Client::Game)
                    .await
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())
        }
        "sendOnce" => {
            let send: SendOnceRequest=serde_json::from_value(request.params)
                .map_err(|_|"Geçersiz mesaj işlemi.".to_owned())?;
            serde_json::to_value(host.send_once(send,Client::Game).await.map_err(|e|e.to_string())?)
                .map_err(|e|e.to_string())
        }
        "sendStatus" => {
            #[derive(Deserialize)]
            #[serde(rename_all="camelCase",deny_unknown_fields)]
            struct Status {request_id:String}
            let status:Status=serde_json::from_value(request.params)
                .map_err(|_|"Geçersiz mesaj işlem kimliği.".to_owned())?;
            serde_json::to_value(host.send_status(status.request_id).await.map_err(|e|e.to_string())?)
                .map_err(|e|e.to_string())
        }
        "cancel" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Cancel {
                turn_id: i64,
            }
            let cancel: Cancel = serde_json::from_value(request.params)
                .map_err(|_| "Geçersiz yanıt kimliği.".to_string())?;
            host.cancel(cancel.turn_id).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setModel" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Model {
                scope: String,
                model: Option<String>,
            }
            let model: Model = serde_json::from_value(request.params)
                .map_err(|_| "Geçersiz model.".to_string())?;
            serde_json::to_value(
                host.set_model(model.scope, model.model)
                    .await
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())
        }
        _ => Err("Bu işlem oyun içi bağlantıda desteklenmiyor.".into()),
    }
}

fn empty_params(params: &Value) -> std::result::Result<(), String> {
    if params.is_null() || params.as_object().is_some_and(|value| value.is_empty()) {
        Ok(())
    } else {
        Err("Bu işlem ek alan kabul etmiyor.".into())
    }
}
