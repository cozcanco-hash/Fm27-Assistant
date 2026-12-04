//! Durable, bounded edit jobs. Drafts describe intent, never native authority.
//! Unfinished work is interrupted on process open and is never replayed.
use crate::{edits::*, Error, Result, Store};
use chrono::Utc;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const MAX_BATCH_ITEMS: usize = 16;
pub const MAX_BATCH_BYTES: usize = 12 * 1024;
pub const MAX_JOB_BYTES: usize = 128 * 1024;
pub const MAX_BATCH_JOBS: usize = 256;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum BatchAction {
    Start {
        batch_id: String,
        requests: Vec<EditRequest>,
    },
    Status {
        batch_id: String,
    },
    Cancel {
        batch_id: String,
    },
}
impl BatchAction {
    pub fn id(&self) -> &str {
        match self {
            Self::Start { batch_id, .. }
            | Self::Status { batch_id }
            | Self::Cancel { batch_id } => batch_id,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchState {
    Queued,
    Running,
    Completed,
    Partial,
    Cancelled,
    Interrupted,
}
impl BatchState {
    pub fn terminal(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatchItemState {
    Queued,
    Running,
    Confirmed,
    Rejected,
    Indeterminate,
    Skipped,
    Cancelled,
    Interrupted,
}
impl BatchItemState {
    pub fn terminal(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BatchItem {
    pub index: usize,
    pub request: EditRequest,
    pub state: BatchItemState,
    pub operation_id: Option<OperationId>,
    pub completion: Option<EditCompletion>,
    pub message: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BatchJob {
    pub batch_id: String,
    pub state: BatchState,
    pub cancel_requested: bool,
    pub items: Vec<BatchItem>,
    pub execution_order: Vec<usize>,
    pub created_at: String,
    pub updated_at: String,
}
fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}
fn valid_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn label(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
}
fn validate_requests(batch_id: &str, requests: &[EditRequest]) -> Result<()> {
    if !valid_id(batch_id)
        || requests.is_empty()
        || requests.len() > MAX_BATCH_ITEMS
        || serde_json::to_vec(&json!({"batchId":batch_id,"requests":requests}))?.len()
            > MAX_BATCH_BYTES
    {
        return Err(invalid(
            "Kaydet sepeti en fazla 16 alan ve 12 KiB olabilir; iş kimliği geçerli olmalı.",
        ));
    }
    let first = &requests[0].context;
    let mut targets = BTreeSet::new();
    for request in requests {
        let context = &request.context;
        request.field.validate(request.expected_before)?;
        request.field.validate_requested(request.requested_after)?;
        let target = if request.field.is_club() {
            format!(
                "club:{}:{}",
                context.club_id.unwrap_or(0),
                request.field.name()
            )
        } else {
            format!("player:{}:{}", context.player_uid, request.field.name())
        };
        if !targets.insert(target)
            || request.expected_before == request.requested_after
            || context.player_uid == 0
            || context.player_uid > i32::MAX as u32
            || !valid_id(&context.session_id)
            || context.native_context_id.len() != 64
            || !context
                .native_context_id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !label(&context.capture_revision, 128)
            || context.career_id.as_ref().is_some_and(|s| !label(s, 128))
            || request.field.is_club() != context.club_id.is_some()
            || context
                .club_id
                .is_some_and(|id| id == 0 || id > i32::MAX as u32)
            || context.session_id != first.session_id
            || context.career_id != first.career_id
        {
            return Err(invalid(
                "Sepette yinelenen, değişmeyen veya başka oyun bağlamına ait bir alan var.",
            ));
        }
    }
    Ok(())
}
fn load(connection: &rusqlite::Connection, id: &str) -> Result<Option<BatchJob>> {
    let row:Option<(i64,Option<String>)>=connection.query_row(
        "SELECT length(CAST(body AS BLOB)),CASE WHEN length(CAST(body AS BLOB))<=? THEN body ELSE NULL END FROM edit_batches WHERE batch_id=?",
        params![MAX_JOB_BYTES as i64,id],|row|Ok((row.get(0)?,row.get(1)?))).optional()?;
    let Some((length, body)) = row else {
        return Ok(None);
    };
    if length < 0 || length as usize > MAX_JOB_BYTES {
        return Err(invalid("Kaydet işi depolama sınırını aşıyor."));
    }
    let job: BatchJob =
        serde_json::from_str(&body.ok_or_else(|| invalid("Kaydet işi okunamadı."))?)?;
    validate_job_for_action(
        &BatchAction::Status {
            batch_id: id.into(),
        },
        &job,
    )?;
    Ok(Some(job))
}
fn serialized_job(job: &BatchJob) -> Result<String> {
    validate_job_for_action(
        &BatchAction::Status {
            batch_id: job.batch_id.clone(),
        },
        job,
    )?;
    let body = serde_json::to_string(job)?;
    if body.len() > MAX_JOB_BYTES {
        return Err(invalid("Kaydet işi depolama sınırını aşıyor."));
    }
    Ok(body)
}
fn save(connection: &rusqlite::Connection, job: &BatchJob) -> Result<()> {
    let body = serialized_job(job)?;
    connection.execute(
        "UPDATE edit_batches SET state=?,body=? WHERE batch_id=?",
        params![serde_json::to_string(&job.state)?, body, job.batch_id],
    )?;
    Ok(())
}

pub fn validate_job_for_action(action: &BatchAction, job: &BatchJob) -> Result<()> {
    if !valid_id(action.id())
        || action.id() != job.batch_id
        || job.items.is_empty()
        || job.items.len() > MAX_BATCH_ITEMS
        || job.execution_order.len() != job.items.len()
        || job.created_at.len() > 128
        || job.updated_at.len() > 128
    {
        return Err(invalid("Kaydet işi yanıtı bu isteğe ait değil."));
    }
    let requests = job
        .items
        .iter()
        .map(|item| item.request.clone())
        .collect::<Vec<_>>();
    validate_requests(&job.batch_id, &requests)?;
    if let BatchAction::Start {
        requests: expected, ..
    } = action
    {
        if expected != &requests {
            return Err(invalid("Kaydet işi başka bir sepet içeriyor."));
        }
    }
    if job.items.iter().enumerate().any(|(index, item)| {
        item.index != index || item.message.as_ref().is_some_and(|m| m.len() > 1000)
    }) || job.execution_order.iter().copied().collect::<BTreeSet<_>>()
        != (0..job.items.len()).collect()
        || job.state.terminal() && job.items.iter().any(|item| !item.state.terminal())
        || job.state == BatchState::Completed
            && job
                .items
                .iter()
                .any(|item| item.state != BatchItemState::Confirmed)
    {
        return Err(invalid("Kaydet işi ilerlemesi geçersiz."));
    }
    for item in &job.items {
        if let Some(completion) = &item.completion {
            let mut original = item.request.clone();
            original.context.capture_revision =
                completion.entry.request.context.capture_revision.clone();
            if item.state != BatchItemState::Confirmed
                || completion.entry.state != EditState::Confirmed
                || completion.entry.direction != EditDirection::Apply
                || completion.entry.request != original
                || item.operation_id.as_ref() != Some(&completion.entry.operation_id)
            {
                return Err(invalid(
                    "Kaydet işinin doğrulanmış sonucu özgün taslakla eşleşmiyor.",
                ));
            }
        } else if item.state == BatchItemState::Confirmed {
            return Err(invalid("Doğrulanmış kaydet işleminin alındısı eksik."));
        }
    }
    Ok(())
}
impl Store {
    /// Called once by Store::open after the ordinary journal initializer.
    pub fn initialize_edit_batches(&mut self) -> Result<usize> {
        self.connection.execute_batch("CREATE TABLE IF NOT EXISTS edit_batches(batch_id TEXT PRIMARY KEY,state TEXT NOT NULL,body TEXT NOT NULL); CREATE TABLE IF NOT EXISTS edit_batch_absence(batch_id TEXT PRIMARY KEY);")?;
        let count: i64 = self.connection.query_row(
            "SELECT (SELECT COUNT(*) FROM edit_batches)+(SELECT COUNT(*) FROM edit_batch_absence)",
            [],
            |row| row.get(0),
        )?;
        if count < 0 || count as usize > MAX_BATCH_JOBS {
            return Err(invalid("Kaydet işi arşivi sınırını aşıyor."));
        }
        let mut statement=self.connection.prepare("SELECT CASE WHEN length(CAST(batch_id AS BLOB))=32 THEN batch_id ELSE NULL END FROM edit_batches WHERE state=? OR state=? LIMIT ?")?;
        let ids = statement
            .query_map(
                params![
                    serde_json::to_string(&BatchState::Queued)?,
                    serde_json::to_string(&BatchState::Running)?,
                    (MAX_BATCH_JOBS + 1) as i64
                ],
                |row| row.get::<_, Option<String>>(0),
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(statement);
        if ids.len() > MAX_BATCH_JOBS {
            return Err(invalid("Bekleyen kaydet işleri sınırı aşıldı."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut interrupted = 0;
        for id in ids {
            let id = id.ok_or_else(|| invalid("Kaydet işi kimliği depoda geçersiz."))?;
            let mut job =
                load(&transaction, &id)?.ok_or_else(|| invalid("Kaydet işi kayboldu."))?;
            if !job.state.terminal() {
                job.state = BatchState::Interrupted;
                job.updated_at = Utc::now().to_rfc3339();
                for item in &mut job.items {
                    if !item.state.terminal() {
                        item.state = BatchItemState::Interrupted;
                        item.message = Some(
                            "Asistan yeniden açıldı; bu işlem otomatik tekrarlanmayacak.".into(),
                        );
                    }
                }
                save(&transaction, &job)?;
                interrupted += 1;
            }
        }
        transaction.commit()?;
        Ok(interrupted)
    }
    pub fn create_edit_batch(
        &mut self,
        batch_id: String,
        requests: Vec<EditRequest>,
    ) -> Result<(BatchJob, bool)> {
        validate_requests(&batch_id, &requests)?;
        if let Some(existing) = load(&self.connection, &batch_id)? {
            validate_job_for_action(&BatchAction::Start { batch_id, requests }, &existing)?;
            return Ok((existing, false));
        }
        let sealed: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM edit_batch_absence WHERE batch_id=?)",
            [&batch_id],
            |row| row.get(0),
        )?;
        if sealed {
            return Err(invalid(
                "Bu iş kimliğinin yokluğu doğrulanıp kapatıldı; aynı kimlikle başlatılamaz.",
            ));
        }
        self.require_current_observation()?;
        for request in &requests {
            self.require_editor_for(request.field)?;
            if !self.edit_revision_is_current_or_continued(&request.context) {
                return Err(invalid("Sepet güncel doğrulanmış kariyere ait değil."));
            }
        }
        let count: i64 = self.connection.query_row(
            "SELECT (SELECT COUNT(*) FROM edit_batches)+(SELECT COUNT(*) FROM edit_batch_absence)",
            [],
            |row| row.get(0),
        )?;
        if count < 0 || count as usize >= MAX_BATCH_JOBS {
            return Err(invalid(
                "Kaydet işi arşivi dolu. Kimlikler silinmez veya yeniden kullanılmaz.",
            ));
        }
        let now = Utc::now().to_rfc3339();
        let job = BatchJob {
            batch_id,
            state: BatchState::Queued,
            cancel_requested: false,
            execution_order: (0..requests.len()).collect(),
            items: requests
                .into_iter()
                .enumerate()
                .map(|(index, request)| BatchItem {
                    index,
                    request,
                    state: BatchItemState::Queued,
                    operation_id: None,
                    completion: None,
                    message: None,
                })
                .collect(),
            created_at: now.clone(),
            updated_at: now,
        };
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Recheck both admission and the absence seal in the same transaction:
        // a delayed Start cannot overtake a successful absent Status.
        if let Some(existing) = load(&transaction, &job.batch_id)? {
            validate_job_for_action(
                &BatchAction::Start {
                    batch_id: job.batch_id.clone(),
                    requests: job.items.iter().map(|i| i.request.clone()).collect(),
                },
                &existing,
            )?;
            transaction.commit()?;
            return Ok((existing, false));
        }
        let sealed: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM edit_batch_absence WHERE batch_id=?)",
            [&job.batch_id],
            |row| row.get(0),
        )?;
        if sealed {
            return Err(invalid(
                "Bu iş kimliğinin yokluğu doğrulanıp kapatıldı; aynı kimlikle başlatılamaz.",
            ));
        }
        let count: i64 = transaction.query_row(
            "SELECT (SELECT COUNT(*) FROM edit_batches)+(SELECT COUNT(*) FROM edit_batch_absence)",
            [],
            |row| row.get(0),
        )?;
        if count < 0 || count as usize >= MAX_BATCH_JOBS {
            return Err(invalid("Kaydet işi kimlik arşivi dolu."));
        }
        transaction.execute(
            "INSERT INTO edit_batches(batch_id,state,body) VALUES(?,?,?)",
            params![
                job.batch_id,
                serde_json::to_string(&job.state)?,
                serialized_job(&job)?
            ],
        )?;
        transaction.commit()?;
        Ok((job, true))
    }
    pub fn find_edit_batch(&self, id: &str) -> Result<Option<BatchJob>> {
        if !valid_id(id) {
            return Err(invalid("Kaydet işi kimliği geçersiz."));
        }
        load(&self.connection, id)
    }
    /// A successful absent response seals this id against an old delayed Start.
    pub fn lookup_edit_batch(&mut self, id: &str) -> Result<Option<BatchJob>> {
        if !valid_id(id) {
            return Err(invalid("Kaydet işi kimliği geçersiz."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(job) = load(&transaction, id)? {
            transaction.commit()?;
            return Ok(Some(job));
        }
        let exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM edit_batch_absence WHERE batch_id=?)",
            [id],
            |row| row.get(0),
        )?;
        if !exists {
            let count:i64=transaction.query_row("SELECT (SELECT COUNT(*) FROM edit_batches)+(SELECT COUNT(*) FROM edit_batch_absence)",[],|row|row.get(0))?;
            if count < 0 || count as usize >= MAX_BATCH_JOBS {
                return Err(invalid("Kaydet işi kimlik arşivi dolu."));
            }
            transaction.execute("INSERT INTO edit_batch_absence(batch_id) VALUES(?)", [id])?;
        }
        transaction.commit()?;
        Ok(None)
    }
    pub fn edit_batch(&self, id: &str) -> Result<BatchJob> {
        if !valid_id(id) {
            return Err(invalid("Kaydet işi kimliği geçersiz."));
        }
        load(&self.connection, id)?.ok_or_else(|| invalid("Kaydet işi bulunamadı."))
    }
    fn change_edit_batch(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut BatchJob) -> Result<()>,
    ) -> Result<BatchJob> {
        if !valid_id(id) {
            return Err(invalid("Kaydet işi kimliği geçersiz."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut job = load(&transaction, id)?.ok_or_else(|| invalid("Kaydet işi bulunamadı."))?;
        change(&mut job)?;
        job.updated_at = Utc::now().to_rfc3339();
        save(&transaction, &job)?;
        transaction.commit()?;
        Ok(job)
    }
    pub fn cancel_edit_batch(&mut self, id: &str) -> Result<BatchJob> {
        self.change_edit_batch(id, |job| {
            if !job.state.terminal() {
                job.cancel_requested = true;
            }
            Ok(())
        })
    }
    pub fn order_edit_batch(&mut self, id: &str, order: Vec<usize>) -> Result<BatchJob> {
        self.change_edit_batch(id, |job| {
            if job.state != BatchState::Queued
                || order.len() != job.items.len()
                || order.iter().copied().collect::<BTreeSet<_>>() != (0..job.items.len()).collect()
            {
                return Err(invalid("Kaydet sırası bu işe ait değil."));
            }
            job.execution_order = order;
            Ok(())
        })
    }
    pub fn begin_edit_batch_item(&mut self, id: &str, index: usize) -> Result<BatchJob> {
        self.change_edit_batch(id, |job| {
            if job.state.terminal()
                || job.cancel_requested
                || job.items.iter().any(|i| i.state == BatchItemState::Running)
                || job
                    .execution_order
                    .iter()
                    .find(|i| !job.items[**i].state.terminal())
                    .copied()
                    != Some(index)
            {
                return Err(invalid("Kaydet işi durdu veya bu adımın sırası değişti."));
            }
            job.state = BatchState::Running;
            job.items[index].state = BatchItemState::Running;
            Ok(())
        })
    }
    pub fn finish_edit_batch_item(
        &mut self,
        id: &str,
        index: usize,
        state: BatchItemState,
        completion: Option<EditCompletion>,
        operation_id: Option<OperationId>,
        message: Option<String>,
    ) -> Result<BatchJob> {
        if !matches!(
            state,
            BatchItemState::Confirmed
                | BatchItemState::Rejected
                | BatchItemState::Indeterminate
                | BatchItemState::Cancelled
        ) || message.as_ref().is_some_and(|m| m.len() > 1000)
        {
            return Err(invalid("Kaydet sonucu geçersiz."));
        }
        if let Some(completion) = &completion {
            if self.game_edit(&completion.entry.operation_id)?.as_ref() != Some(&completion.entry) {
                return Err(invalid("Kaydet alındısı doğrulanmış oyun günlüğünde yok."));
            }
        }
        let job = self.change_edit_batch(id, |job| {
            let item = job
                .items
                .get_mut(index)
                .ok_or_else(|| invalid("Kaydet adımı yok."))?;
            if job.state.terminal() || item.state != BatchItemState::Running {
                return Err(invalid("Kaydet adımı daha önce sonuçlandı."));
            }
            item.state = state;
            item.operation_id = operation_id;
            item.completion = completion;
            item.message = message;
            Ok(())
        })?;
        validate_job_for_action(
            &BatchAction::Status {
                batch_id: id.into(),
            },
            &job,
        )?;
        Ok(job)
    }
    pub fn stop_edit_batch(
        &mut self,
        id: &str,
        state: BatchState,
        message: Option<String>,
    ) -> Result<BatchJob> {
        if !state.terminal() || message.as_ref().is_some_and(|m| m.len() > 1000) {
            return Err(invalid("Kaydet işi sonlandırılamadı."));
        }
        self.change_edit_batch(id, |job| {
            if job.state.terminal() {
                return Ok(());
            }
            if job
                .items
                .iter()
                .any(|item| item.state == BatchItemState::Running)
            {
                return Err(invalid("Devam eden adımın sonucu beklenmeli."));
            }
            if state == BatchState::Completed
                && job
                    .items
                    .iter()
                    .any(|item| item.state != BatchItemState::Confirmed)
            {
                return Err(invalid("Bütün kaydet adımları doğrulanmadı."));
            }
            for item in &mut job.items {
                if item.state == BatchItemState::Queued {
                    item.state = if state == BatchState::Cancelled {
                        BatchItemState::Cancelled
                    } else if state == BatchState::Interrupted {
                        BatchItemState::Interrupted
                    } else {
                        BatchItemState::Skipped
                    };
                    item.message = message.clone();
                }
            }
            job.state = state;
            Ok(())
        })
    }
    pub fn reject_edit_batch_plan(
        &mut self,
        id: &str,
        index: usize,
        message: String,
    ) -> Result<BatchJob> {
        if message.len() > 1000 {
            return Err(invalid("Kaydet planı hata metni sınırı aşıldı."));
        }
        self.change_edit_batch(id, |job| {
            if job.state != BatchState::Queued
                || job
                    .items
                    .iter()
                    .any(|item| item.state != BatchItemState::Queued)
                || index >= job.items.len()
            {
                return Err(invalid("Kaydet planı daha önce başladı."));
            }
            job.state = if job.cancel_requested {
                BatchState::Cancelled
            } else {
                BatchState::Partial
            };
            for item in &mut job.items {
                item.state = if job.cancel_requested {
                    BatchItemState::Cancelled
                } else if item.index == index {
                    BatchItemState::Rejected
                } else {
                    BatchItemState::Skipped
                };
                item.message = Some(message.clone());
            }
            Ok(())
        })
    }
    pub fn interrupt_edit_batch(&mut self, id: &str, message: &str) -> Result<BatchJob> {
        if message.len() > 1000 {
            return Err(invalid("Kaydet işi hata metni sınırı aşıldı."));
        }
        self.change_edit_batch(id, |job| {
            if !job.state.terminal() {
                job.state = BatchState::Interrupted;
                for item in &mut job.items {
                    if !item.state.terminal() {
                        item.state = BatchItemState::Interrupted;
                        item.message = Some(message.into());
                    }
                }
            }
            Ok(())
        })
    }
    pub fn project_edit_batch(&self, job: &BatchJob) -> Result<Value> {
        // A later step may have committed after the transport callback read.
        // Project the latest durable job under the policy held by this lock.
        let stored = self.edit_batch(&job.batch_id)?;
        let job = &stored;
        validate_job_for_action(
            &BatchAction::Status {
                batch_id: job.batch_id.clone(),
            },
            job,
        )?;
        let mut items = Vec::with_capacity(job.items.len());
        for item in &job.items {
            let private = crate::policy::hidden_field(item.request.field)
                && !self.hidden_information_enabled();
            let request = if private {
                json!({"field":item.request.field,"context":{"playerUid":item.request.context.player_uid,"captureRevision":item.request.context.capture_revision},"redacted":true})
            } else {
                json!({"field":item.request.field,"context":{"playerUid":item.request.context.player_uid,"captureRevision":item.request.context.capture_revision},
                    "expectedBefore":item.request.expected_before,"requestedAfter":item.request.requested_after})
            };
            let refresh_confirmed = item
                .completion
                .as_ref()
                .is_some_and(|c| c.refresh.state == EditRefreshState::Refreshed);
            let refresh_current = item.completion.as_ref().is_some_and(|c| {
                refresh_confirmed
                    && self.require_current_observation().is_ok()
                    && c.refresh.roster_revision.as_ref() == Some(&self.roster_revision())
                    && c.refresh.captured_at.as_ref() == Some(&self.snapshot().captured_at)
            });
            let completion = item.completion.as_ref().map(|c| {
                let mut value=self.project_edit_completion(c)?;
                value["request"]["context"]=json!({"playerUid":c.entry.request.context.player_uid,"captureRevision":c.entry.request.context.capture_revision});
                Ok::<_,Error>(value)
            }).transpose()?;
            items.push(json!({"index":item.index,"playerId":item.request.context.player_uid,"field":item.request.field,"state":item.state,
                "request":request,"operationId":item.operation_id,"completion":completion,"message":item.message,
                "refreshConfirmed":refresh_confirmed,"refreshCurrent":refresh_current}));
        }
        Ok(
            json!({"batchId":job.batch_id,"state":job.state,"cancelRequested":job.cancel_requested,"total":job.items.len(),
            "confirmed":job.items.iter().filter(|i|i.state==BatchItemState::Confirmed).count(),"finished":job.items.iter().filter(|i|i.state.terminal()).count(),
            "requiresRefresh":self.require_current_observation().is_err(),"observation":self.observation_status(),"items":items}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Store {
        let mut store = Store::memory().unwrap();
        let mut snapshot = crate::demo_snapshot();
        snapshot.source = crate::Source::Live;
        snapshot.career_id = None;
        store.replace(snapshot).unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: true,
            })
            .unwrap();
        store
    }
    fn request(store: &Store) -> EditRequest {
        EditRequest {
            context: EditContext {
                career_id: None,
                session_id: "12".repeat(16),
                native_context_id: "34".repeat(32),
                capture_revision: store.roster_revision(),
                player_uid: store.snapshot().players[0].id,
                club_id: None,
            },
            field: EditField::CurrentAbility,
            expected_before: EditValue::Ability(120),
            requested_after: EditValue::Ability(121),
        }
    }
    #[test]
    fn durable_start_is_idempotent_but_changed_payload_and_sealed_absence_never_replay() {
        let mut store = fixture();
        let id = "a".repeat(32);
        let original = request(&store);
        assert!(
            store
                .create_edit_batch(id.clone(), vec![original.clone()])
                .unwrap()
                .1
        );
        assert!(
            !store
                .create_edit_batch(id.clone(), vec![original.clone()])
                .unwrap()
                .1
        );
        let mut changed = original.clone();
        changed.requested_after = EditValue::Ability(122);
        assert!(store.create_edit_batch(id, vec![changed]).is_err());
        let absent = "b".repeat(32);
        assert!(store.lookup_edit_batch(&absent).unwrap().is_none());
        assert!(store.create_edit_batch(absent, vec![original]).is_err());
    }

    #[test]
    fn requested_value_bounds_apply_before_a_durable_batch_can_be_created() {
        let store = fixture();
        for (field, before, after) in [
            (
                EditField::HeightCm,
                EditValue::Centimetres(180),
                EditValue::Centimetres(149),
            ),
            (
                EditField::PositionStriker,
                EditValue::PositionProficiency(14),
                EditValue::PositionProficiency(0),
            ),
            (
                EditField::CurrentReputation,
                EditValue::Reputation(8000),
                EditValue::Reputation(0),
            ),
            (
                EditField::ClubYouthCoaching,
                EditValue::FacilityLevel(14),
                EditValue::FacilityLevel(0),
            ),
        ] {
            let mut intent = request(&store);
            intent.field = field;
            intent.expected_before = before;
            intent.requested_after = after;
            intent.context.club_id = field.is_club().then_some(1871);
            assert!(validate_requests(&"a".repeat(32), &[intent]).is_err());
        }
    }
    #[test]
    fn unfinished_jobs_interrupt_without_becoming_new_writes_and_private_drafts_are_revoked() {
        let mut store = fixture();
        let id = "a".repeat(32);
        let original = request(&store);
        store.create_edit_batch(id.clone(), vec![original]).unwrap();
        store.begin_edit_batch_item(&id, 0).unwrap();
        assert_eq!(store.initialize_edit_batches().unwrap(), 1);
        let job = store.edit_batch(&id).unwrap();
        assert_eq!(job.state, BatchState::Interrupted);
        assert_eq!(job.items[0].state, BatchItemState::Interrupted);
        assert!(store.game_edits(100).unwrap().is_empty());
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        let projected = store.project_edit_batch(&job).unwrap();
        assert_eq!(projected["items"][0]["request"]["redacted"], true);
        assert!(projected["items"][0]["request"]
            .get("expectedBefore")
            .is_none());
        assert!(projected["items"][0]["request"]["context"]
            .get("nativeContextId")
            .is_none());
    }
    #[test]
    fn oversized_persisted_job_is_rejected_before_json_deserialization() {
        let mut store = fixture();
        let id = "a".repeat(32);
        store
            .connection
            .execute(
                "INSERT INTO edit_batches(batch_id,state,body) VALUES(?,?,?)",
                params![id, "\"queued\"", " ".repeat(MAX_JOB_BYTES + 1)],
            )
            .unwrap();
        assert!(store.find_edit_batch(&"a".repeat(32)).is_err());
        assert!(store.initialize_edit_batches().is_err());
    }
    #[test]
    fn identity_archive_is_finite_and_absence_ids_are_never_reused() {
        let mut store = fixture();
        for n in 0..MAX_BATCH_JOBS {
            assert!(store
                .lookup_edit_batch(&format!("{n:032x}"))
                .unwrap()
                .is_none());
        }
        assert!(store
            .lookup_edit_batch(&format!("{:032x}", MAX_BATCH_JOBS))
            .is_err());
        assert!(store
            .lookup_edit_batch(&format!("{:032x}", 0))
            .unwrap()
            .is_none());
    }
}
