//! The Rust host owns the conversation; frontends never supply their own history.
use crate::{
    analysis::prompt_context_with_preferences,
    codex::{ChatEvent, CodexBridge, ModelChoice, Status},
    conversation::{
        bounded_text, validate_prompt, validate_submission_id, Client, Message, SubmissionStatus,
        TurnAdmission,
    },
    Error, Result, Source, Store,
};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

struct ActiveTurn {
    id: i64,
    scope: String,
    live: String,
    cancelled: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub scope: String,
    pub club: String,
    pub source: Source,
    pub captured_at: String,
    pub model: Option<String>,
    pub messages: Vec<Message>,
    pub busy: bool,
    pub live: String,
    pub active_turn_id: Option<i64>,
    pub models: Vec<ModelChoice>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SendRequest {
    pub scope: String,
    pub prompt: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SendOnceRequest {
    pub request_id: String,
    pub scope: String,
    pub prompt: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyedConversation {
    pub request_id: String,
    #[serde(flatten)]
    pub conversation: Conversation,
}

pub struct Assistant {
    pub store: Arc<Mutex<Store>>,
    pub codex: Arc<CodexBridge>,
    active: Arc<Mutex<Option<ActiveTurn>>>,
    gate: Arc<tokio::sync::Mutex<()>>,
    models: Mutex<Vec<ModelChoice>>,
    account: Mutex<Option<Status>>,
    turn_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    error: Mutex<Option<String>>,
    stopping: Arc<AtomicBool>,
    _lease: Option<std::fs::File>,
}

impl Drop for Assistant {
    fn drop(&mut self) {
        // Release ownership explicitly. A concurrently spawned process may
        // still hold a duplicate description until its close-on-exec runs.
        if let Some(lease) = &self._lease {
            let _ = lease.unlock();
        }
    }
}

impl Assistant {
    pub fn open(data_dir: &Path) -> Result<Arc<Self>> {
        std::fs::create_dir_all(data_dir)?;
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lease = options.open(data_dir.join("assistant.lock"))?;
        lease.try_lock().map_err(|_| {
            Error::Invalid("Bu çalışma alanı başka bir FM Assistant uygulamasında açık.".into())
        })?;
        let mut host = Self::new(
            Store::open(&data_dir.join("assistant.sqlite"))?,
            CodexBridge::new(data_dir.join("codex-workspace")),
        );
        Arc::get_mut(&mut host).unwrap()._lease = Some(lease);
        Ok(host)
    }

    pub fn new(store: Store, codex: CodexBridge) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(Mutex::new(store)),
            codex: Arc::new(codex),
            active: Arc::new(Mutex::new(None)),
            gate: Arc::new(tokio::sync::Mutex::new(())),
            models: Mutex::new(Vec::new()),
            account: Mutex::new(None),
            turn_task: Mutex::new(None),
            error: Mutex::new(None),
            stopping: Arc::new(AtomicBool::new(false)),
            _lease: None,
        })
    }

    pub async fn read<T: Send + 'static>(
        &self,
        op: impl FnOnce(&mut Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            let mut store = store
                .lock()
                .map_err(|_| Error::Invalid("Çalışma alanı kullanılamıyor.".into()))?;
            op(&mut store)
        })
        .await
        .map_err(|_| Error::Invalid("İşlem tamamlanamadı.".into()))?
    }

    /// A roster, formation or model cannot change underneath an active AI turn.
    pub async fn mutate<T: Send + 'static>(
        &self,
        op: impl FnOnce(&mut Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let _permit = self
            .gate
            .clone()
            .try_lock_owned()
            .map_err(|_| Error::Invalid("Önce devam eden asistan yanıtını durdur.".into()))?;
        self.read(op).await
    }

    /// Keep imports/AI turns from changing the roster across a durable native
    /// edit intent and its acknowledgement. The host uses read() for the short
    /// journal transactions while holding this permit, never a Store mutex
    /// across a game/network await.
    pub fn game_edit_permit(&self) -> Result<tokio::sync::OwnedMutexGuard<()>> {
        self.gate.clone().try_lock_owned().map_err(|_| {
            Error::Invalid("Önce devam eden asistan işlemini tamamla veya durdur.".into())
        })
    }

    pub async fn workspace_policy(&self) -> Result<crate::policy::WorkspacePolicy> {
        self.read(|store| Ok(store.workspace_policy())).await
    }

    pub async fn reset_workspace_policy(&self) -> Result<crate::policy::WorkspacePolicy> {
        let active = self.active.clone();
        self.read(move |store| {
            let policy = store.reset_workspace_policy();
            if let Some(turn) = active
                .lock()
                .map_err(|_| Error::Invalid("Asistan durumu kullanılamıyor.".into()))?
                .as_ref()
            {
                turn.cancelled.store(true, Ordering::Release);
            }
            Ok(policy)
        })
        .await
    }

    /// Ingress is a native std::thread and must invalidate a disconnected
    /// session without entering an async runtime or acquiring the edit gate.
    pub fn reset_workspace_policy_now(&self) -> Result<crate::policy::WorkspacePolicy> {
        let mut store = self
            .store
            .lock()
            .map_err(|_| Error::Invalid("Çalışma alanı kullanılamıyor.".into()))?;
        let policy = store.reset_workspace_policy();
        let observation = store.mark_observation_unavailable();
        if let Some(turn) = self
            .active
            .lock()
            .map_err(|_| Error::Invalid("Asistan durumu kullanılamıyor.".into()))?
            .as_ref()
        {
            turn.cancelled.store(true, Ordering::Release);
        }
        observation?;
        Ok(policy)
    }

    /// A late read of an older native adapter cannot invalidate a newer
    /// imported/captured workspace. Compare and revoke under one Store lock.
    pub fn invalidate_live_observation_now(
        &self,
        revision: &str,
        captured_at: &str,
    ) -> Result<bool> {
        let mut store = self
            .store
            .lock()
            .map_err(|_| Error::Invalid("Çalışma alanı kullanılamıyor.".into()))?;
        if store.snapshot().source != Source::Live
            || store.roster_revision() != revision
            || store.snapshot().captured_at != captured_at
        {
            return Ok(false);
        }
        store.reset_workspace_policy();
        let observation = store.mark_observation_unavailable();
        if let Some(turn) = self
            .active
            .lock()
            .map_err(|_| Error::Invalid("Asistan durumu kullanılamıyor.".into()))?
            .as_ref()
        {
            turn.cancelled.store(true, Ordering::Release);
        }
        observation?;
        Ok(true)
    }

    pub async fn set_workspace_policy(
        &self,
        change: crate::policy::WorkspacePolicyChange,
    ) -> Result<crate::policy::WorkspacePolicy> {
        let current = self.workspace_policy().await?;
        let expands = (change.editor_enabled && !current.editor_enabled)
            || (change.hidden_information && !current.hidden_information);
        if expands {
            // Additional authority cannot be granted beneath an active turn
            // or edit. Store still verifies the request's scope and revision.
            return self
                .mutate(move |store| store.set_workspace_policy(change))
                .await;
        }
        // Revocation must not wait for the AI/native operation permit. The
        // Store lock serializes this update with the final edit-intent check;
        // already dispatched work keeps its journal and is never replayed or
        // automatically reversed by switching modes.
        let active = self.active.clone();
        self.read(move |store| {
            let policy = store.set_workspace_policy(change)?;
            let scope = store.conversation_scope();
            if let Some(turn) = active
                .lock()
                .map_err(|_| Error::Invalid("Asistan durumu kullanılamıyor.".into()))?
                .as_ref()
                .filter(|turn| turn.scope != scope)
            {
                turn.cancelled.store(true, Ordering::Release);
            }
            Ok(policy)
        })
        .await
    }

    pub async fn require_editor(&self) -> Result<()> {
        self.read(|store| store.require_editor()).await
    }

    pub async fn require_editor_for(&self, field: crate::edits::EditField) -> Result<()> {
        self.read(move |store| store.require_editor_for(field))
            .await
    }

    pub async fn conversation(&self) -> Result<Conversation> {
        let models = self.models.lock().unwrap().clone();
        let error = self.error.lock().unwrap().clone();
        let active = self.active.clone();
        self.read(move |store| {
            // One Store -> active critical section is the projection boundary.
            // OFF cannot change the disclosure scope between persisted history
            // and live-delta selection.
            let scope = store.conversation_scope();
            let active = active
                .lock()
                .map_err(|_| Error::Invalid("Asistan durumu kullanılamıyor.".into()))?;
            let current = active.as_ref().filter(|turn| turn.scope == scope);
            Ok(Conversation {
                scope,
                club: store.snapshot().club.clone(),
                source: store.snapshot().source,
                captured_at: store.snapshot().captured_at.clone(),
                model: store.conversation_model()?,
                messages: store.conversation()?,
                busy: current.is_some(),
                live: current.map(|t| t.live.clone()).unwrap_or_default(),
                active_turn_id: current.map(|t| t.id),
                models,
                error,
            })
        })
        .await
    }

    pub async fn status(&self) -> Status {
        // Status discovery uses the same Codex transport; do not queue it behind a long turn.
        if self.active.lock().unwrap().is_some() {
            return self.account.lock().unwrap().clone().unwrap_or(Status {
                state: "busy".into(),
                message: "Yanıt işlenirken hesap durumu kontrol edilemiyor. Yanıt sonrasında yeniden kontrol et.".into(),
                plan: None,
                models: self.models.lock().unwrap().clone(),
            });
        }
        let status = self.codex.status().await;
        *self.models.lock().unwrap() = status.models.clone();
        *self.account.lock().unwrap() = Some(status.clone());
        status
    }

    pub async fn set_model(&self, scope: String, model: Option<String>) -> Result<Conversation> {
        self.mutate(move |store| {
            check_scope(store, &scope)?;
            store.set_conversation_model(model)
        })
        .await?;
        self.conversation().await
    }

    pub async fn send(
        self: &Arc<Self>,
        request: SendRequest,
        client: Client,
    ) -> Result<Conversation> {
        let host = self.clone();
        // Once admission starts, a disconnected frontend cannot drop the
        // owner between the durable turn transaction and generation startup.
        tokio::spawn(async move { host.send_internal(request, client, None, None).await })
            .await
            .map_err(|_| Error::Invalid("Mesaj işleme görevi tamamlanamadı.".into()))?
    }

    pub async fn send_once(
        self: &Arc<Self>,
        request: SendOnceRequest,
        client: Client,
    ) -> Result<KeyedConversation> {
        self.send_once_context(request, client, None).await
    }

    pub async fn send_tactic_once(
        self: &Arc<Self>,
        request: SendOnceRequest,
        client: Client,
        context: crate::tactics::TacticPromptContext,
    ) -> Result<KeyedConversation> {
        self.send_once_context(request, client, Some(IntentContext::Tactics(context)))
            .await
    }

    pub async fn send_edit_once(
        self: &Arc<Self>,
        request: SendOnceRequest,
        client: Client,
        context: crate::ai_edits::EditPromptContext,
    ) -> Result<KeyedConversation> {
        self.send_once_context(request, client, Some(IntentContext::Edits(context)))
            .await
    }

    async fn send_once_context(
        self: &Arc<Self>,
        request: SendOnceRequest,
        client: Client,
        context: Option<IntentContext>,
    ) -> Result<KeyedConversation> {
        validate_submission_id(&request.request_id)?;
        validate_prompt(&request.prompt)?;
        let id = request.request_id.clone();
        let scope = request.scope.clone();
        let prompt = request.prompt.clone();
        let purpose = context.as_ref().map_or("chat", IntentContext::purpose);
        let existing = self
            .read(move |store| {
                check_scope(store, &scope)?;
                store.existing_conversation_submission_for(&id, &scope, &prompt, client, purpose)
            })
            .await?;
        let conversation = if existing.is_some() {
            // An exact duplicate never acquires or restarts generation, even
            // when the original task is still active or the host restarted.
            self.conversation().await?
        } else {
            let host = self.clone();
            let id = request.request_id.clone();
            tokio::spawn(async move {
                host.send_internal(
                    SendRequest {
                        scope: request.scope,
                        prompt: request.prompt,
                    },
                    client,
                    Some(id),
                    context,
                )
                .await
            })
            .await
            .map_err(|_| Error::Invalid("Mesaj işleme görevi tamamlanamadı.".into()))??
        };
        Ok(KeyedConversation {
            request_id: request.request_id,
            conversation,
        })
    }

    pub async fn send_status(&self, request_id: String) -> Result<SubmissionStatus> {
        self.read(move |store| store.conversation_submission_status(&request_id))
            .await
    }

    async fn send_internal(
        self: &Arc<Self>,
        request: SendRequest,
        client: Client,
        request_id: Option<String>,
        intent_context: Option<IntentContext>,
    ) -> Result<Conversation> {
        validate_prompt(&request.prompt)?;
        let permit = self.gate.clone().try_lock_owned().map_err(|_| {
            Error::Invalid(
                "Diğer arayüzde bir yanıt hazırlanıyor. Tamamlanmasını bekle veya durdur.".into(),
            )
        })?;
        let scope = request.scope.clone();
        let prompt = request.prompt.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let preparing_cancelled = cancelled.clone();
        let active = self.active.clone();
        let stopping = self.stopping.clone();
        let prepared = self
            .read(move |store| {
                check_scope(store, &scope)?;
                store.require_current_observation()?;
                let history = store.conversation_history()?;
                let model = store.conversation_model()?;
                let mut context = prompt_context_with_preferences(
                    &store.visible_snapshot(),
                    store.formation(),
                    store.rating_preferences(),
                );
                let purpose = if let Some(IntentContext::Tactics(tactics)) = &intent_context {
                    if tactics.roster_revision != store.roster_revision()
                        || tactics.policy_revision.is_some_and(|revision| revision != store.workspace_policy().revision) {
                        return Err(Error::Invalid(
                            "AI taktik isteğinden önce kadro veya tercihler değişti; taslağı yeniden başlat."
                                .into(),
                        ));
                    }
                    context.push_str(&tactics.text);
                    "tactics"
                } else if let Some(IntentContext::Edits(edits))=&intent_context {
                    store.require_editor()?;
                    if edits.roster_revision!=store.roster_revision() || edits.policy_revision!=store.workspace_policy().revision {
                        return Err(Error::Invalid("AI düzenleme isteği hazırlanırken kadro veya tercihler değişti. Güncel ekranda yeni bir istek başlat.".into()));
                    }
                    context.push_str(&edits.text);
                    "edits"
                } else {
                    "chat"
                };
                // Registration and policy revocation share the Store lock,
                // then the active-turn lock. OFF cannot fall between context
                // preparation and cancellation-capable turn registration.
                let mut active = active
                    .lock()
                    .map_err(|_| Error::Invalid("Asistan durumu kullanılamıyor.".into()))?;
                if stopping.load(Ordering::Acquire) {
                    return Err(Error::Invalid(
                        "Asistan kapanıyor; yeni mesaj başlatılmadı.".into(),
                    ));
                }
                let id = match request_id {
                    Some(ref request_id) => {
                        match store.begin_keyed_conversation_turn_for(
                            request_id, &prompt, client, purpose,
                        )? {
                            TurnAdmission::New(id) => id,
                            TurnAdmission::Existing(_) => return Ok(None),
                        }
                    }
                    None => store.begin_conversation_turn(&prompt, client)?,
                };
                *active = Some(ActiveTurn {
                    id,
                    scope,
                    live: String::new(),
                    cancelled: preparing_cancelled,
                });
                Ok(Some((id, context, history, model)))
            })
            .await?;
        let Some((id, context, history, model)) = prepared else {
            return self.conversation().await;
        };
        *self.error.lock().unwrap() = None;
        let host = self.clone();
        let (start, ready) = tokio::sync::oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            // Register the JoinHandle before this task can finish/release the
            // gate. A fast completion can never let an older parent overwrite
            // a later turn's shutdown handle.
            if ready.await.is_err() {
                let mut active = host.active.lock().unwrap();
                if active.as_ref().is_some_and(|turn| turn.id == id) {
                    *active = None;
                }
                return;
            }
            let result = host
                .codex
                .chat_with_cancel(
                    request.prompt,
                    history,
                    context,
                    model,
                    cancelled.clone(),
                    |event| {
                        let mut active = host.active.lock().unwrap();
                        if let Some(turn) = active.as_mut().filter(|t| t.id == id) {
                            match event {
                                ChatEvent::Delta { text } => {
                                    if turn.live.len() + text.len()
                                        <= crate::conversation::MAX_ANSWER
                                    {
                                        turn.live.push_str(&text);
                                    }
                                }
                                ChatEvent::Complete { text } => {
                                    turn.live = bounded_text(&text, crate::conversation::MAX_ANSWER)
                                }
                                ChatEvent::Interrupted => {}
                            }
                        }
                    },
                )
                .await;
            let (text, state) = match result {
                Ok(answer) if !cancelled.load(Ordering::Acquire) => (answer, "complete"),
                Ok(_) => ("Yanıt durduruldu.".into(), "interrupted"),
                Err(message) => (
                    bounded_text(&message, 8000),
                    if cancelled.load(Ordering::Acquire) {
                        "interrupted"
                    } else {
                        "failed"
                    },
                ),
            };
            let scope = request.scope;
            let persisted = host
                .read(move |store| store.finish_conversation_turn(&scope, id, &text, state))
                .await;
            if persisted.is_err() {
                *host.error.lock().unwrap() = Some(
                    "Yanıt kaydedilemedi. Konuşmanın son durumu yeniden açılışta kontrol edilecek."
                        .into(),
                );
            }
            *host.active.lock().unwrap() = None;
            drop(permit);
        });
        *self.turn_task.lock().unwrap() = Some(task);
        let _ = start.send(());
        self.conversation().await
    }

    pub fn cancel(&self, id: i64) -> Result<()> {
        let active = self.active.lock().unwrap();
        if let Some(turn) = active.as_ref().filter(|t| t.id == id) {
            turn.cancelled.store(true, Ordering::Release);
            Ok(())
        } else {
            Err(Error::Invalid("Bu yanıt artık etkin değil.".into()))
        }
    }

    pub async fn shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(turn) = self.active.lock().unwrap().as_ref() {
            turn.cancelled.store(true, Ordering::Release);
        }
        let timed_out = tokio::time::timeout(std::time::Duration::from_secs(5), self.gate.lock())
            .await
            .is_err();
        let task = self.turn_task.lock().unwrap().take();
        if let Some(task) = task {
            if timed_out {
                task.abort();
            }
            let _ = task.await;
        }
        self.codex.shutdown().await;
    }
}

enum IntentContext {
    Tactics(crate::tactics::TacticPromptContext),
    Edits(crate::ai_edits::EditPromptContext),
}
impl IntentContext {
    fn purpose(&self) -> &'static str {
        match self {
            Self::Tactics(_) => "tactics",
            Self::Edits(_) => "edits",
        }
    }
}

fn check_scope(store: &Store, expected: &str) -> Result<()> {
    if store.conversation_scope() != expected {
        return Err(Error::Invalid(
            "Kadro veya kariyer değişti. Güncel konuşmayı açıp yeniden gönder.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_owner_releases_its_lease_even_while_a_spawn_duplicate_is_open() {
        let directory = tempfile::tempdir().unwrap();
        let owner = Assistant::open(directory.path()).unwrap();
        // A concurrent process spawn can temporarily duplicate open file
        // descriptions before close-on-exec closes the child's copy.
        let duplicate = owner._lease.as_ref().unwrap().try_clone().unwrap();
        assert!(Assistant::open(directory.path()).is_err());
        drop(owner);
        let reopened = Assistant::open(directory.path());
        assert!(
            reopened.is_ok(),
            "The exiting owner must release the workspace lease"
        );
        drop(duplicate);
    }

    #[test]
    fn late_native_read_cannot_invalidate_a_newer_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = Store::memory().unwrap();
        let mut old = store.snapshot().clone();
        old.source = Source::Live;
        store.replace(old).unwrap();
        let revision = store.roster_revision();
        let captured_at = store.snapshot().captured_at.clone();
        let mut new = store.snapshot().clone();
        new.source = Source::Manual;
        store.replace(new).unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: false,
            })
            .unwrap();
        let host = Assistant::new(store, CodexBridge::new(directory.path().join("unused")));
        assert!(!host
            .invalidate_live_observation_now(&revision, &captured_at)
            .unwrap());
        let store = host.store.lock().unwrap();
        assert!(store.require_current_observation().is_ok());
        assert!(store.workspace_policy().editor_enabled);
    }

    #[test]
    fn matching_lost_native_read_revokes_and_cancels_under_one_lock() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = Store::memory().unwrap();
        let mut snapshot = store.snapshot().clone();
        snapshot.source = Source::Live;
        store.replace(snapshot).unwrap();
        let revision = store.roster_revision();
        let captured_at = store.snapshot().captured_at.clone();
        let scope = store.conversation_scope();
        let host = Assistant::new(store, CodexBridge::new(directory.path().join("unused")));
        let cancelled = Arc::new(AtomicBool::new(false));
        *host.active.lock().unwrap() = Some(ActiveTurn {
            id: 2,
            scope,
            live: String::new(),
            cancelled: cancelled.clone(),
        });
        assert!(host
            .invalidate_live_observation_now(&revision, &captured_at)
            .unwrap());
        assert!(cancelled.load(Ordering::Acquire));
        assert!(host
            .store
            .lock()
            .unwrap()
            .require_current_observation()
            .is_err());
    }
}
