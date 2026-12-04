//! One bounded, persistent conversation per career, shared by both interfaces.
use crate::{codex::ChatMessage, Error, Result, Store};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

pub const MAX_PROMPT: usize = 8_000;
pub const MAX_ANSWER: usize = 128 * 1024;
pub const MAX_STORED_TEXT: usize = 256 * 1024;
const MAX_SUBMISSIONS: usize = 4096;
const MAX_SUBMISSION_BYTES: usize = 16 * 1024 * 1024;
const MAX_SCOPE_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Client {
    Desktop,
    Game,
}

impl Client {
    fn name(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Game => "game",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub text: String,
    pub state: String,
    pub client: Client,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<MessagePurpose>,
    /// A structurally valid draft from an actual typed-intent admission.
    /// Current policy, membership and applicability still need fresh review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_available: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MessagePurpose {
    Tactics,
    Edits,
}

/// Admission, not generation status. A sealed absence prevents a delayed
/// original request from creating a turn after the caller unlocks its composer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubmissionStatus {
    pub request_id: String,
    pub state: SubmissionState,
    pub sealed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SubmissionState {
    Admitted,
    Absent,
    Retired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnAdmission {
    New(i64),
    Existing(i64),
}

pub fn validate_submission_id(id: &str) -> Result<()> {
    if id.len() != 32
        || !id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(Error::Invalid("Geçersiz mesaj işlem kimliği.".into()));
    }
    Ok(())
}

struct Submission {
    state: String,
    scope: Option<String>,
    prompt: Option<String>,
    client: Option<String>,
    turn_id: Option<i64>,
    purpose: String,
}

// Check SQLite lengths before allocating any persisted variable-size value.
// The journal never evicts IDs: eviction could turn a delayed request into a
// new generation. Exhaustion is explicit and never clears a tombstone.
fn submission(connection: &Connection, id: &str) -> Result<Option<Submission>> {
    let row:Option<Option<Submission>>=connection.query_row(
        "WITH checked AS (SELECT *,length(CAST(state AS BLOB))<=16 AND coalesce(length(CAST(scope AS BLOB)),0)<=? AND coalesce(length(CAST(prompt AS BLOB)),0)<=? AND coalesce(length(CAST(client AS BLOB)),0)<=8 AND length(CAST(purpose AS BLOB))<=16 AS valid FROM assistant_submissions WHERE request_id=?) SELECT valid,CASE WHEN valid THEN state END,CASE WHEN valid THEN scope END,CASE WHEN valid THEN prompt END,CASE WHEN valid THEN client END,CASE WHEN valid THEN turn_id END,CASE WHEN valid THEN purpose END FROM checked",
        params![MAX_SCOPE_BYTES,MAX_PROMPT,id],|r|{
            if !r.get::<_,bool>(0)? {return Ok(None);}
            Ok(Some(Submission{state:r.get(1)?,scope:r.get(2)?,prompt:r.get(3)?,client:r.get(4)?,turn_id:r.get(5)?,purpose:r.get(6)?}))
        },
    ).optional()?;
    let row = match row {
        None => return Ok(None),
        Some(None) => return Err(Error::Invalid("Kayıtlı mesaj işlemi geçersiz.".into())),
        Some(Some(row)) => row,
    };
    let valid = match row.state.as_str() {
        "absent" => {
            row.scope.is_none()
                && row.prompt.is_none()
                && row.client.is_none()
                && row.turn_id.is_none()
        }
        "admitted" => {
            row.scope.as_ref().is_some_and(|s| !s.is_empty())
                && row
                    .prompt
                    .as_ref()
                    .is_some_and(|p| validate_prompt(p).is_ok())
                && row
                    .client
                    .as_deref()
                    .is_some_and(|c| matches!(c, "game" | "desktop"))
                && row.turn_id.is_some_and(|id| id > 0)
        }
        _ => false,
    };
    if !valid || !matches!(row.purpose.as_str(), "chat" | "tactics" | "edits") {
        return Err(Error::Invalid("Kayıtlı mesaj işlemi geçersiz.".into()));
    }
    Ok(Some(row))
}

fn submission_capacity(connection: &Connection, incoming_bytes: usize) -> Result<()> {
    let (count,bytes):(usize,usize)=connection.query_row(
        "SELECT count(*),coalesce(sum(length(CAST(scope AS BLOB))+length(CAST(prompt AS BLOB))),0) FROM assistant_submissions",[],|r|Ok((r.get(0)?,r.get(1)?)),
    )?;
    if count >= MAX_SUBMISSIONS || bytes.saturating_add(incoming_bytes) > MAX_SUBMISSION_BYTES {
        return Err(Error::Invalid("Mesaj işlem geçmişi doldu. Yeni mesaj başlatılamıyor; önceki istekler tekrar gönderilmez.".into()));
    }
    Ok(())
}

fn matching_submission(
    row: Submission,
    scope: &str,
    prompt: &str,
    client: Client,
    purpose: &str,
) -> Result<i64> {
    if row.state == "absent" {
        return Err(Error::Invalid(
            "Bu mesaj isteği kapatıldı. Yeniden göndermek için yeni bir mesaj başlat.".into(),
        ));
    }
    if row.scope.as_deref() != Some(scope)
        || row.prompt.as_deref() != Some(prompt)
        || row.client.as_deref() != Some(client.name())
        || row.purpose != purpose
    {
        return Err(Error::Invalid(
            "Mesaj işlem kimliği başka bir isteğe ait.".into(),
        ));
    }
    row.turn_id
        .ok_or_else(|| Error::Invalid("Mesaj işlem kaydı geçersiz.".into()))
}

pub fn validate_prompt(prompt: &str) -> Result<()> {
    if prompt.trim().is_empty() || prompt.len() > MAX_PROMPT {
        return Err(Error::Invalid(
            "Mesaj boş olamaz ve en fazla 8.000 bayt olabilir.".into(),
        ));
    }
    Ok(())
}

impl Store {
    pub(crate) fn initialize_conversation_submissions(&self) -> Result<()> {
        self.connection.execute_batch("CREATE TABLE IF NOT EXISTS assistant_submissions(request_id TEXT PRIMARY KEY,state TEXT NOT NULL CHECK(state IN('admitted','absent')),scope TEXT,prompt TEXT,client TEXT,turn_id INTEGER,purpose TEXT NOT NULL DEFAULT 'chat');")?;
        let has_purpose:bool=self.connection.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('assistant_submissions') WHERE name='purpose')",[],|r|r.get(0))?;
        if !has_purpose {
            self.connection.execute_batch("ALTER TABLE assistant_submissions ADD COLUMN purpose TEXT NOT NULL DEFAULT 'chat';")?;
        }
        let (count,bytes,bad):(usize,usize,usize)=self.connection.query_row(
            "SELECT count(*),coalesce(sum(coalesce(length(CAST(scope AS BLOB)),0)+coalesce(length(CAST(prompt AS BLOB)),0)),0),coalesce(sum(length(request_id)!=32 OR request_id GLOB '*[^0-9a-f]*'),0) FROM assistant_submissions",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        )?;
        if count > MAX_SUBMISSIONS || bytes > MAX_SUBMISSION_BYTES || bad != 0 {
            return Err(Error::Invalid(
                "Mesaj işlem geçmişi izin verilen sınırları aşıyor.".into(),
            ));
        }
        Ok(())
    }

    pub fn existing_conversation_submission(
        &self,
        id: &str,
        scope: &str,
        prompt: &str,
        client: Client,
    ) -> Result<Option<i64>> {
        self.existing_conversation_submission_for(id, scope, prompt, client, "chat")
    }

    pub(crate) fn existing_conversation_submission_for(
        &self,
        id: &str,
        scope: &str,
        prompt: &str,
        client: Client,
        purpose: &str,
    ) -> Result<Option<i64>> {
        validate_submission_id(id)?;
        submission(&self.connection, id)?
            .map(|row| matching_submission(row, scope, prompt, client, purpose))
            .transpose()
    }

    pub fn conversation_submission_status(&mut self, id: &str) -> Result<SubmissionStatus> {
        validate_submission_id(id)?;
        let current_scope = self.conversation_scope();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let row = submission(&transaction, id)?;
        let (state, turn_id) = match row {
            None => {
                submission_capacity(&transaction, 0)?;
                transaction.execute(
                    "INSERT INTO assistant_submissions(request_id,state) VALUES (?,'absent')",
                    [id],
                )?;
                (SubmissionState::Absent, None)
            }
            Some(row) if row.state == "absent" => (SubmissionState::Absent, None),
            Some(row) => {
                let retained= row.scope.as_deref()==Some(current_scope.as_str()) && transaction.query_row(
                    "SELECT EXISTS(SELECT 1 FROM assistant_messages WHERE scope=? AND id=? AND role='assistant')",params![current_scope,row.turn_id],|r|r.get::<_,bool>(0),
                )?;
                if retained {
                    (SubmissionState::Admitted, row.turn_id)
                } else {
                    (SubmissionState::Retired, None)
                }
            }
        };
        transaction.commit()?;
        Ok(SubmissionStatus {
            request_id: id.to_owned(),
            state,
            sealed: true,
            turn_id,
        })
    }

    pub fn begin_keyed_conversation_turn(
        &mut self,
        id: &str,
        prompt: &str,
        client: Client,
    ) -> Result<TurnAdmission> {
        self.begin_keyed_conversation_turn_for(id, prompt, client, "chat")
    }

    pub(crate) fn begin_keyed_conversation_turn_for(
        &mut self,
        id: &str,
        prompt: &str,
        client: Client,
        purpose: &str,
    ) -> Result<TurnAdmission> {
        if !matches!(purpose, "chat" | "tactics" | "edits") {
            return Err(Error::Invalid("Geçersiz mesaj amacı.".into()));
        }
        if purpose == "edits" {
            self.require_editor()?;
        }
        validate_submission_id(id)?;
        validate_prompt(prompt)?;
        let scope = self.conversation_scope();
        if scope.len() > MAX_SCOPE_BYTES {
            return Err(Error::Invalid("Konuşma kapsamı çok uzun.".into()));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(row) = submission(&transaction, id)? {
            return matching_submission(row, &scope, prompt, client, purpose)
                .map(TurnAdmission::Existing);
        }
        submission_capacity(&transaction, scope.len() + prompt.len())?;
        let turn = insert_turn(&transaction, &scope, prompt, client)?;
        transaction.execute("INSERT INTO assistant_submissions(request_id,state,scope,prompt,client,turn_id,purpose) VALUES (?,'admitted',?,?,?,?,?)",params![id,scope,prompt,client.name(),turn,purpose])?;
        transaction.commit()?;
        Ok(TurnAdmission::New(turn))
    }

    pub fn conversation_model(&self) -> Result<Option<String>> {
        Ok(self
            .connection
            .query_row(
                "SELECT model FROM assistant_conversations WHERE scope=?",
                [self.conversation_scope()],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    pub fn set_conversation_model(&mut self, model: Option<String>) -> Result<()> {
        let model = model.filter(|m| !m.is_empty());
        if model
            .as_ref()
            .is_some_and(|m| m.len() > 160 || m.chars().any(char::is_control))
        {
            return Err(Error::Invalid("Geçersiz model seçimi.".into()));
        }
        self.connection.execute(
            "INSERT INTO assistant_conversations(scope,model) VALUES (?,?) ON CONFLICT(scope) DO UPDATE SET model=excluded.model",
            params![self.conversation_scope(), model],
        )?;
        Ok(())
    }

    pub fn conversation(&self) -> Result<Vec<Message>> {
        let scope = self.conversation_scope();
        let (count, bytes): (usize, usize) = self.connection.query_row(
            "SELECT count(*),coalesce(sum(length(CAST(text AS BLOB))),0) FROM assistant_messages WHERE scope=?",
            [&scope], |r| Ok((r.get(0)?,r.get(1)?)),
        )?;
        if count > 40 || bytes > MAX_STORED_TEXT {
            return Err(Error::Invalid(
                "Kayıtlı konuşma izin verilen boyutu aşıyor.".into(),
            ));
        }
        let mut statement = self.connection.prepare(
            "SELECT id,role,text,state,client,role='assistant' AND EXISTS(SELECT 1 FROM assistant_submissions WHERE turn_id=assistant_messages.id AND scope=assistant_messages.scope AND state='admitted' AND purpose='tactics'),role='assistant' AND EXISTS(SELECT 1 FROM assistant_submissions WHERE turn_id=assistant_messages.id AND scope=assistant_messages.scope AND state='admitted' AND purpose='edits') FROM assistant_messages WHERE scope=? ORDER BY id",
        )?;
        let mut messages = statement
            .query_map([scope], |r| {
                let client: String = r.get(4)?;
                Ok(Message {
                    id: r.get(0)?,
                    role: r.get(1)?,
                    text: r.get(2)?,
                    state: r.get(3)?,
                    client: if client == "game" {
                        Client::Game
                    } else {
                        Client::Desktop
                    },
                    purpose: if r.get::<_, bool>(5)? {
                        Some(MessagePurpose::Tactics)
                    } else if r.get::<_, bool>(6)? {
                        Some(MessagePurpose::Edits)
                    } else {
                        None
                    },
                    draft_available: None,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for message in &mut messages {
            if !matches!(message.role.as_str(), "user" | "assistant")
                || !matches!(
                    message.state.as_str(),
                    "complete" | "pending" | "failed" | "interrupted"
                )
                || message.text.len() > MAX_ANSWER
            {
                return Err(Error::Invalid("Kayıtlı konuşma geçersiz.".into()));
            }
            if message.role == "assistant" && message.state == "complete" {
                message.draft_available = match message.purpose {
                    Some(MessagePurpose::Tactics) => Some(
                        crate::tactics::parse_tactic_answer(&message.text).is_ok()
                            || crate::tactic_files::parse_answer(&message.text).is_ok(),
                    ),
                    Some(MessagePurpose::Edits) => {
                        Some(crate::ai_edits::parse_edit_answer(&message.text).is_ok())
                    }
                    None => None,
                };
            }
        }
        Ok(messages)
    }

    pub fn conversation_history(&self) -> Result<Vec<ChatMessage>> {
        let messages = self.conversation()?;
        let completed: Vec<_> = messages
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|pair| {
                pair[0].role == "user"
                    && pair[1].role == "assistant"
                    && pair.iter().all(|m| m.state == "complete")
            })
            .collect();
        Ok(completed
            .iter()
            .rev()
            .take(8)
            .rev()
            .flat_map(|pair| pair.iter())
            .map(|m| ChatMessage {
                role: m.role.clone(),
                text: bounded_text(&m.text, 3500),
            })
            .collect())
    }

    pub fn begin_conversation_turn(&mut self, prompt: &str, client: Client) -> Result<i64> {
        validate_prompt(prompt)?;
        let scope = self.conversation_scope();
        let transaction = self.connection.transaction()?;
        let id = insert_turn(&transaction, &scope, prompt, client)?;
        transaction.commit()?;
        Ok(id)
    }

    pub fn finish_conversation_turn(
        &mut self,
        scope: &str,
        id: i64,
        text: &str,
        state: &str,
    ) -> Result<()> {
        if text.len() > MAX_ANSWER || !matches!(state, "complete" | "failed" | "interrupted") {
            return Err(Error::Invalid("Geçersiz asistan yanıtı.".into()));
        }
        let transaction = self.connection.transaction()?;
        let changed = transaction.execute("UPDATE assistant_messages SET text=?,state=? WHERE scope=? AND id=? AND state='pending' AND role='assistant'",params![text,state,scope,id])?;
        if changed != 1 {
            return Err(Error::Invalid("Konuşma yanıtı artık güncel değil.".into()));
        }
        trim(&transaction, scope)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn game_bridge_enabled(&self) -> Result<bool> {
        Ok(self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key='game_bridge_enabled'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .as_deref()
            == Some("true"))
    }

    pub fn set_game_bridge_enabled(&mut self, enabled: bool) -> Result<()> {
        self.connection.execute("INSERT INTO settings(key,value) VALUES ('game_bridge_enabled',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[if enabled { "true" } else { "false" }])?;
        Ok(())
    }
}

fn insert_turn(
    transaction: &Transaction<'_>,
    scope: &str,
    prompt: &str,
    client: Client,
) -> Result<i64> {
    // SQLite INTEGER PRIMARY KEY may reuse an ID after deletion. Retained
    // submission mappings must never accidentally identify a later turn.
    let high:i64=transaction.query_row("SELECT max(coalesce((SELECT max(id) FROM assistant_messages),0),coalesce((SELECT max(turn_id) FROM assistant_submissions),0))",[],|r|r.get(0))?;
    let user_id = high
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("Mesaj kimlik alanı doldu.".into()))?;
    let id = high
        .checked_add(2)
        .ok_or_else(|| Error::Invalid("Mesaj kimlik alanı doldu.".into()))?;
    transaction.execute("INSERT INTO assistant_messages(id,scope,role,text,state,client) VALUES (?,?,'user',?,'complete',?)",params![user_id,scope,prompt.trim(),client.name()])?;
    transaction.execute("INSERT INTO assistant_messages(id,scope,role,text,state,client) VALUES (?,?,'assistant','','pending',?)",params![id,scope,client.name()])?;
    trim(transaction, scope)?;
    Ok(id)
}

fn trim(transaction: &Transaction<'_>, scope: &str) -> Result<()> {
    loop {
        let (count,bytes):(usize,usize) = transaction.query_row("SELECT count(*),coalesce(sum(length(CAST(text AS BLOB))),0) FROM assistant_messages WHERE scope=?",[scope],|r|Ok((r.get(0)?,r.get(1)?)))?;
        if count <= 40 && bytes <= MAX_STORED_TEXT {
            return Ok(());
        }
        transaction.execute("DELETE FROM assistant_messages WHERE id IN (SELECT id FROM assistant_messages WHERE scope=? ORDER BY id LIMIT 2)",[scope])?;
    }
}

pub(crate) fn bounded_text(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod submission_tests {
    use super::*;
    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn sealed_absence_blocks_a_late_original_admission() {
        let mut store = Store::memory().unwrap();
        let status = store.conversation_submission_status(ID).unwrap();
        assert_eq!(status.state, SubmissionState::Absent);
        assert!(status.sealed);
        assert!(store
            .begin_keyed_conversation_turn(ID, "late", Client::Game)
            .is_err());
        assert!(store.conversation().unwrap().is_empty());
    }

    #[test]
    fn exact_duplicate_retains_one_turn_but_changed_payload_is_rejected() {
        let mut store = Store::memory().unwrap();
        let TurnAdmission::New(id) = store
            .begin_keyed_conversation_turn(ID, "tactic", Client::Game)
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(
            store
                .begin_keyed_conversation_turn(ID, "tactic", Client::Game)
                .unwrap(),
            TurnAdmission::Existing(id)
        );
        assert!(store
            .begin_keyed_conversation_turn(ID, "tactic ", Client::Game)
            .is_err());
        assert!(store
            .begin_keyed_conversation_turn(ID, "tactic", Client::Desktop)
            .is_err());
        assert_eq!(store.conversation().unwrap().len(), 2);
        assert_eq!(
            store.conversation_submission_status(ID).unwrap().turn_id,
            Some(id)
        );
    }

    #[test]
    fn map_and_messages_commit_atomically() {
        let mut store = Store::memory().unwrap();
        store.connection.execute_batch("CREATE TRIGGER reject_submission BEFORE INSERT ON assistant_submissions BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        assert!(store
            .begin_keyed_conversation_turn(ID, "tactic", Client::Game)
            .is_err());
        assert!(store.conversation().unwrap().is_empty());
        assert!(store
            .existing_conversation_submission(
                ID,
                &store.conversation_scope(),
                "tactic",
                Client::Game
            )
            .unwrap()
            .is_none());
    }

    #[test]
    fn retired_status_discloses_neither_old_scope_prompt_nor_turn_id() {
        let mut store = Store::memory().unwrap();
        store
            .begin_keyed_conversation_turn(ID, "private words", Client::Game)
            .unwrap();
        store.workspace_scope = "different-workspace".into();
        let value =
            serde_json::to_string(&store.conversation_submission_status(ID).unwrap()).unwrap();
        assert!(value.contains("retired"));
        assert!(!value.contains("private words"));
        assert!(!value.contains("turnId"));
        assert!(!value.contains("scope"));
    }

    #[test]
    fn trimmed_or_deleted_turn_is_retired_and_its_id_is_not_reused() {
        let mut store = Store::memory().unwrap();
        let TurnAdmission::New(old) = store
            .begin_keyed_conversation_turn(ID, "old", Client::Game)
            .unwrap()
        else {
            panic!()
        };
        store
            .connection
            .execute("DELETE FROM assistant_messages", [])
            .unwrap();
        assert_eq!(
            store.conversation_submission_status(ID).unwrap().state,
            SubmissionState::Retired
        );
        let new = store.begin_conversation_turn("new", Client::Game).unwrap();
        assert!(new > old);
        assert_eq!(
            store.conversation_submission_status(ID).unwrap().state,
            SubmissionState::Retired
        );
        assert_eq!(
            store
                .begin_keyed_conversation_turn(ID, "old", Client::Game)
                .unwrap(),
            TurnAdmission::Existing(old)
        );
        assert_eq!(store.conversation().unwrap().len(), 2);
    }

    #[test]
    fn restart_interrupts_without_replaying_or_replacing_submission() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("assistant.sqlite");
        let mut store = Store::open(&path).unwrap();
        let TurnAdmission::New(id) = store
            .begin_keyed_conversation_turn(ID, "old", Client::Game)
            .unwrap()
        else {
            panic!()
        };
        drop(store);
        let mut store = Store::open(&path).unwrap();
        assert_eq!(
            store.conversation_submission_status(ID).unwrap().turn_id,
            Some(id)
        );
        assert_eq!(store.conversation().unwrap()[1].state, "interrupted");
        assert_eq!(
            store
                .begin_keyed_conversation_turn(ID, "old", Client::Game)
                .unwrap(),
            TurnAdmission::Existing(id)
        );
        assert_eq!(store.conversation().unwrap().len(), 2);
    }

    #[test]
    fn persisted_oversized_payload_is_refused_before_loading_text() {
        let mut store = Store::memory().unwrap();
        store.connection.execute("INSERT INTO assistant_submissions(request_id,state,scope,prompt,client,turn_id) VALUES (?,'admitted','s',zeroblob(?),'game',2)",params![ID,MAX_PROMPT+1]).unwrap();
        assert!(store.conversation_submission_status(ID).is_err());
    }

    #[test]
    fn finite_journal_never_evicts_a_seal_to_make_room() {
        let mut store = Store::memory().unwrap();
        for id in 0..MAX_SUBMISSIONS {
            store
                .connection
                .execute(
                    "INSERT INTO assistant_submissions(request_id,state) VALUES (?,'absent')",
                    [format!("{id:032x}")],
                )
                .unwrap();
        }
        assert!(store.conversation_submission_status(ID).is_err());
        assert!(store
            .begin_keyed_conversation_turn(ID, "new", Client::Game)
            .is_err());
        assert_eq!(
            store
                .conversation_submission_status(&format!("{:032x}", 0))
                .unwrap()
                .state,
            SubmissionState::Absent
        );
    }

    #[test]
    fn one_request_id_cannot_switch_between_chat_and_tactic_generation() {
        let mut store = Store::memory().unwrap();
        store
            .begin_keyed_conversation_turn_for(ID, "request", Client::Game, "tactics")
            .unwrap();
        assert!(store
            .begin_keyed_conversation_turn(ID, "request", Client::Game)
            .is_err());
        assert!(store
            .existing_conversation_submission(
                ID,
                &store.conversation_scope(),
                "request",
                Client::Game
            )
            .is_err());
        assert_eq!(store.conversation().unwrap().len(), 2);
    }

    #[test]
    fn legacy_submission_schema_migrates_without_reopening_a_sealed_id() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("assistant.sqlite");
        let connection = Connection::open(&path).unwrap();
        connection.execute_batch("CREATE TABLE assistant_submissions(request_id TEXT PRIMARY KEY,state TEXT NOT NULL,scope TEXT,prompt TEXT,client TEXT,turn_id INTEGER);").unwrap();
        connection
            .execute(
                "INSERT INTO assistant_submissions(request_id,state) VALUES (?,'absent')",
                [ID],
            )
            .unwrap();
        drop(connection);
        let mut store = Store::open(&path).unwrap();
        assert_eq!(
            store.conversation_submission_status(ID).unwrap().state,
            SubmissionState::Absent
        );
        assert!(store
            .begin_keyed_conversation_turn_for(ID, "request", Client::Game, "tactics")
            .is_err());
    }
}
