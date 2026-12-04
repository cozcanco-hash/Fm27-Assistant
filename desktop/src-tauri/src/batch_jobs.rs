//! One supervised durable batch per prepared game. Only future steps can be
//! cancelled; a sent native action is awaited once and is never replayed.
use crate::live_game::LiveGame;
use fm27_core::{assistant::Assistant, batch::*, edits::*};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
type Result<T> = std::result::Result<T, String>;
struct Active {
    id: String,
    cancel: Arc<AtomicBool>,
}
pub struct BatchJobs {
    assistant: Arc<Assistant>,
    game: std::sync::Weak<LiveGame>,
    active: tokio::sync::Mutex<Option<Active>>,
    stopping: Arc<AtomicBool>,
}
impl Drop for BatchJobs {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
    }
}
impl BatchJobs {
    pub fn new(assistant: Arc<Assistant>, game: Arc<LiveGame>) -> Arc<Self> {
        Arc::new(Self {
            assistant,
            game: Arc::downgrade(&game),
            active: tokio::sync::Mutex::new(None),
            stopping: Arc::new(AtomicBool::new(false)),
        })
    }
    pub fn matches(&self, game: &Arc<LiveGame>) -> bool {
        self.game.as_ptr() == Arc::as_ptr(game)
    }
    pub async fn dispatch(self: &Arc<Self>, action: BatchAction) -> Result<BatchJob> {
        match action {
            BatchAction::Status { batch_id } => self
                .assistant
                .read(move |store| store.edit_batch(&batch_id))
                .await
                .map_err(|e| e.to_string()),
            BatchAction::Cancel { batch_id } => {
                let id = batch_id.clone();
                let result = self
                    .assistant
                    .read(move |store| store.cancel_edit_batch(&id))
                    .await
                    .map_err(|e| e.to_string())?;
                if let Some(active) = self
                    .active
                    .lock()
                    .await
                    .as_ref()
                    .filter(|a| a.id == batch_id)
                {
                    active.cancel.store(true, Ordering::Release);
                }
                Ok(result)
            }
            BatchAction::Start { batch_id, requests } => {
                let game = self
                    .game
                    .upgrade()
                    .ok_or("Kaydet için oyun bağlantısı gerekli.")?;
                let mut active = self.active.lock().await;
                if active.as_ref().is_some_and(|a| a.id != batch_id) {
                    let action = BatchAction::Start {
                        batch_id: batch_id.clone(),
                        requests: requests.clone(),
                    };
                    let id = batch_id.clone();
                    if let Some(existing) = self
                        .assistant
                        .read(move |store| store.find_edit_batch(&id))
                        .await
                        .map_err(|e| e.to_string())?
                    {
                        validate_job_for_action(&action, &existing).map_err(|e| e.to_string())?;
                        return Ok(existing);
                    }
                    return Err("Önce devam eden Kaydet işini tamamla veya durdur.".into());
                }
                let id = batch_id.clone();
                let (job, created) = self
                    .assistant
                    .read(move |store| store.create_edit_batch(id, requests))
                    .await
                    .map_err(|e| e.to_string())?;
                if !created {
                    return Ok(job);
                }
                let cancel = Arc::new(AtomicBool::new(false));
                *active = Some(Active {
                    id: batch_id.clone(),
                    cancel: cancel.clone(),
                });
                let assistant = self.assistant.clone();
                let stopping = self.stopping.clone();
                let weak = Arc::downgrade(self);
                tokio::spawn(async move {
                    let task_assistant = assistant.clone();
                    let task_id = batch_id.clone();
                    let outcome = tokio::spawn(async move {
                        run(task_assistant, game, task_id, cancel, stopping).await
                    })
                    .await;
                    if !matches!(outcome, Ok(Ok(()))) {
                        let id = batch_id.clone();
                        let _=assistant.read(move|store|store.interrupt_edit_batch(&id,"Kaydet işi durdu; tamamlanmayan adımlar otomatik tekrarlanmayacak.")).await;
                    }
                    if let Some(owner) = weak.upgrade() {
                        let mut active = owner.active.lock().await;
                        if active.as_ref().is_some_and(|a| a.id == batch_id) {
                            *active = None;
                        }
                    }
                });
                Ok(job)
            }
        }
    }
}
fn cancelled(cancel: &AtomicBool, stopping: &AtomicBool) -> bool {
    cancel.load(Ordering::Acquire) || stopping.load(Ordering::Acquire)
}
async fn stop(assistant: &Assistant, id: String, state: BatchState, message: &str) -> Result<()> {
    let message = message.to_owned();
    assistant
        .read(move |store| store.stop_edit_batch(&id, state, Some(message)))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}
async fn run(
    assistant: Arc<Assistant>,
    game: Arc<LiveGame>,
    id: String,
    cancel: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
) -> Result<()> {
    let query = id.clone();
    let job = assistant
        .read(move |store| store.edit_batch(&query))
        .await
        .map_err(|e| e.to_string())?;
    let mut order = job.execution_order.clone();
    // Plan CA/PA before the first mutation. The values below come from actual
    // fresh private inspections, never cached attributes or client arithmetic.
    for item in &job.items {
        if cancelled(&cancel, &stopping) {
            return stop(
                &assistant,
                id,
                BatchState::Cancelled,
                "Durdurma istendi; henüz başlamayan adımlar uygulanmadı.",
            )
            .await;
        }
        if item.request.field != EditField::CurrentAbility {
            continue;
        }
        let uid = item.request.context.player_uid;
        if let Some(pa) = job.items.iter().find(|other| {
            other.request.context.player_uid == uid
                && other.request.field == EditField::PotentialAbility
        }) {
            match game.batch_ability_order(&item.request, &pa.request).await {
                Ok(pa_first) => {
                    let a = order
                        .iter()
                        .position(|i| *i == item.index)
                        .ok_or("CA adımı kayboldu.")?;
                    let b = order
                        .iter()
                        .position(|i| *i == pa.index)
                        .ok_or("PA adımı kayboldu.")?;
                    if (pa_first && b > a) || (!pa_first && a > b) {
                        order.swap(a, b);
                    }
                }
                Err(error) => {
                    let query = id.clone();
                    let index = item.index;
                    assistant
                        .read(move |store| store.reject_edit_batch_plan(&query, index, error))
                        .await
                        .map_err(|e| e.to_string())?;
                    return Ok(());
                }
            }
        }
    }
    let query = id.clone();
    let order = assistant
        .read(move |store| store.order_edit_batch(&query, order))
        .await
        .map_err(|e| e.to_string())?
        .execution_order;
    for index in order {
        let query = id.clone();
        let current = assistant
            .read(move |store| store.edit_batch(&query))
            .await
            .map_err(|e| e.to_string())?;
        if current.cancel_requested || cancelled(&cancel, &stopping) {
            return stop(
                &assistant,
                id,
                BatchState::Cancelled,
                "Durdurma istendi; önceki doğrulanmış değişiklikler korunur.",
            )
            .await;
        }
        let original = current.items[index].request.clone();
        let query = id.clone();
        assistant
            .read(move |store| store.begin_edit_batch_item(&query, index))
            .await
            .map_err(|e| e.to_string())?;
        let before_ids = assistant
            .read(|store| {
                Ok(store
                    .game_edits(100)?
                    .into_iter()
                    .map(|entry| entry.operation_id)
                    .collect::<Vec<_>>())
            })
            .await
            .map_err(|e| e.to_string())?;
        let result = async {
            let rebound = game.rebind_batch_edit(&original).await?;
            if cancelled(&cancel, &stopping) {
                return Err("Kaydet adımı gönderilmeden durduruldu.".into());
            }
            game.apply_game_edit(rebound).await
        }
        .await;
        match result {
            Ok(completion) => {
                let refresh_ok = completion.refresh.state == EditRefreshState::Refreshed;
                let operation = completion.entry.operation_id.clone();
                let query = id.clone();
                assistant
                    .read(move |store| {
                        store.finish_edit_batch_item(
                            &query,
                            index,
                            BatchItemState::Confirmed,
                            Some(completion),
                            Some(operation),
                            None,
                        )
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                if !refresh_ok {
                    return stop(
                        &assistant,
                        id,
                        BatchState::Partial,
                        "Değişiklik doğrulandı; kadro yenilenemedi. Sonraki adımlar gönderilmedi.",
                    )
                    .await;
                }
            }
            Err(error) => {
                let query = id.clone();
                let request = original.clone();
                let cancel_requested = cancelled(&cancel, &stopping);
                assistant
                    .read(move |store| {
                        let uncertain = store.game_edits(100)?.into_iter().find(|entry| {
                            !before_ids.contains(&entry.operation_id)
                                && entry.request.field == request.field
                                && entry.request.context.player_uid == request.context.player_uid
                                && matches!(
                                    entry.state,
                                    EditState::Pending | EditState::Indeterminate
                                )
                        });
                        let state = if uncertain.is_some() {
                            BatchItemState::Indeterminate
                        } else if cancel_requested {
                            BatchItemState::Cancelled
                        } else {
                            BatchItemState::Rejected
                        };
                        store.finish_edit_batch_item(
                            &query,
                            index,
                            state,
                            None,
                            uncertain.map(|entry| entry.operation_id),
                            Some(error),
                        )
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                let state = if cancelled(&cancel, &stopping) {
                    BatchState::Cancelled
                } else {
                    BatchState::Partial
                };
                return stop(
                    &assistant,
                    id,
                    state,
                    "Kaydet işi durdu; sonraki adımlar otomatik gönderilmeyecek.",
                )
                .await;
            }
        }
    }
    stop(
        &assistant,
        id,
        BatchState::Completed,
        "Bütün alanlar oyundan geri okunarak doğrulandı.",
    )
    .await
}

pub fn adapter(manager: Arc<BatchJobs>) -> fm27_core::bridge::EditBatches {
    Arc::new(move |action| {
        let manager = manager.clone();
        Box::pin(async move {
            let job = manager
                .dispatch(action)
                .await
                .map_err(fm27_core::Error::Invalid)?;
            serde_json::to_value(job).map_err(Into::into)
        })
    })
}
