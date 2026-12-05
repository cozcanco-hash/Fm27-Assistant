pub use crate::scouting::{PlayerPage, PlayerQuery};
use crate::{
    analysis::{analyze_with_preferences, Analysis, Formation},
    model::{demo_snapshot, parse_persisted_snapshot, parse_snapshot, Snapshot},
    scouting::{
        query_players_with_preferences, HistoryPoint, PlayerHistory, Shortlist, ShortlistEntry,
    },
    Error, Result,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub struct Store {
    pub(crate) connection: Connection,
    snapshot: Snapshot,
    formation: Formation,
    pub(crate) snapshot_id: i64,
    pub(crate) policy: crate::policy::PolicyState,
    pub(crate) workspace_scope: String,
    pub(crate) report_load_scope: Option<String>,
    pub(crate) observation_state: crate::observation::ObservationState,
    pub(crate) observation_operation: Option<crate::edits::OperationId>,
    pub(crate) capture_lineage: Option<crate::observation::CaptureLineage>,
    pub(crate) rating_preferences: crate::ratings::RatingPreferences,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub club: String,
    pub season: String,
    pub source: crate::model::Source,
    pub captured_at: String,
    pub player_count: usize,
    pub analysis: Analysis,
    pub game_date: Option<String>,
    pub roles: Vec<crate::scouting::RoleOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finances: Option<crate::model::ClubFinances>,
    #[serde(default)]
    pub ratings_revision: u64,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_connection(Connection::open(path)?)
    }
    pub fn memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }
    fn from_connection(connection: Connection) -> Result<Self> {
        connection.busy_timeout(std::time::Duration::from_secs(3))?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS snapshots (id INTEGER PRIMARY KEY, body TEXT NOT NULL, imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')));
            CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS scout_lists (id INTEGER PRIMARY KEY, scope TEXT NOT NULL, name TEXT NOT NULL, UNIQUE(scope,name));
            CREATE TABLE IF NOT EXISTS scout_entries (list_id INTEGER NOT NULL REFERENCES scout_lists(id) ON DELETE CASCADE, player_id INTEGER NOT NULL, name TEXT NOT NULL, PRIMARY KEY(list_id,player_id));
            CREATE TABLE IF NOT EXISTS player_history (scope TEXT NOT NULL, player_id INTEGER NOT NULL, name TEXT NOT NULL, game_date TEXT NOT NULL, body TEXT NOT NULL, PRIMARY KEY(scope,player_id,game_date));
            CREATE TABLE IF NOT EXISTS assistant_conversations (scope TEXT PRIMARY KEY, model TEXT);
            CREATE TABLE IF NOT EXISTS assistant_messages (id INTEGER PRIMARY KEY, scope TEXT NOT NULL, role TEXT NOT NULL, text TEXT NOT NULL, state TEXT NOT NULL, client TEXT NOT NULL);
            CREATE INDEX IF NOT EXISTS assistant_messages_scope ON assistant_messages(scope,id);
            CREATE TABLE IF NOT EXISTS observation_status(singleton INTEGER PRIMARY KEY CHECK(singleton=1),snapshot_id INTEGER NOT NULL,state TEXT NOT NULL CHECK(state IN('ready','refreshRequired','unavailable')),operation_id TEXT CHECK(operation_id IS NULL OR length(operation_id)=32));
            UPDATE assistant_messages SET state='interrupted',text='Uygulama kapanırken yanıt tamamlanamadı.' WHERE state='pending';")?;
        // Length is checked in SQLite before allocating the stored payload.
        if let Some(true) = connection
            .query_row(
                "SELECT length(CAST(body AS BLOB)) > ? FROM snapshots ORDER BY id DESC LIMIT 1",
                [crate::model::MAX_IMPORT_BYTES as i64],
                |r| r.get::<_, bool>(0),
            )
            .optional()?
        {
            return Err(Error::Invalid(
                "Kayıtlı kadro izin verilen boyutu aşıyor.".into(),
            ));
        }
        let stored: Option<(i64, String)> = connection
            .query_row(
                "SELECT id,body FROM snapshots ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (snapshot_id, snapshot) = match stored {
            Some((id, body)) => (id, parse_persisted_snapshot(body.as_bytes())?),
            None => (0, demo_snapshot()),
        };
        let formation: Formation = connection
            .query_row(
                "SELECT value FROM settings WHERE key='formation'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        let freshness: Option<(i64, String, Option<String>)> = connection
            .query_row(
                "SELECT snapshot_id,state,operation_id FROM observation_status WHERE singleton=1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let (observation_state, observation_operation) = match freshness {
            Some((id, state, operation)) if id == snapshot_id => (
                match state.as_str() {
                    "ready" => crate::observation::ObservationState::Ready,
                    "refreshRequired" => crate::observation::ObservationState::RefreshRequired,
                    _ => crate::observation::ObservationState::Unavailable,
                },
                operation
                    .map(|id| crate::edits::OperationId::parse(&id))
                    .transpose()?,
            ),
            Some(_) => (crate::observation::ObservationState::Unavailable, None),
            None => (crate::observation::ObservationState::Ready, None),
        };
        let workspace_scope = snapshot_scope(&snapshot, snapshot_id);
        let rating_preferences = crate::ratings::load(&connection)?;
        let mut store = Self {
            connection,
            snapshot,
            formation,
            snapshot_id,
            policy: crate::policy::PolicyState::default(),
            workspace_scope,
            report_load_scope: None,
            observation_state,
            observation_operation,
            capture_lineage: None,
            rating_preferences,
        };
        store.initialize_report_tasks()?;
        if store
            .connection
            .query_row("SELECT count(*) FROM snapshots", [], |r| r.get::<_, i64>(0))?
            == 0
        {
            store.replace(store.snapshot.clone())?;
        }
        store.connection.execute("INSERT INTO scout_lists(scope,name) SELECT ?, 'Takip listem' WHERE NOT EXISTS (SELECT 1 FROM scout_lists WHERE scope=?)", params![store.scope(), store.scope()])?;
        // A crashed/closed host never replays a pending native operation.
        store.initialize_edit_journal()?;
        store.initialize_staff_edit_journal()?;
        store.initialize_edit_batches()?;
        store.initialize_tactic_journal()?;
        store.initialize_conversation_submissions()?;
        store.initialize_edit_templates()?;
        store.initialize_workspace_tools()?;
        store.initialize_quick_search()?;
        if store.snapshot.source == crate::Source::Live
            && store.observation_state == crate::observation::ObservationState::Ready
        {
            // A persisted observation is historical until this host admits a
            // new native capture. Startup never restores a session proof.
            store.mark_observation_unavailable()?;
        }
        Ok(store)
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
    pub fn formation(&self) -> Formation {
        self.formation
    }
    pub fn dashboard(&self) -> Dashboard {
        Dashboard {
            club: self.snapshot.club.clone(),
            season: self.snapshot.season.clone(),
            source: self.snapshot.source,
            captured_at: self.snapshot.captured_at.clone(),
            player_count: self.snapshot.players.len(),
            analysis: analyze_with_preferences(
                &self.visible_snapshot(),
                self.formation,
                &self.rating_preferences,
            ),
            game_date: self.snapshot.game_date.clone(),
            roles: crate::scouting::role_catalog(),
            finances: self.snapshot.finances.clone(),
            ratings_revision: self.rating_preferences.revision,
        }
    }
    pub fn import(&mut self, content: &[u8]) -> Result<Dashboard> {
        let snapshot = parse_snapshot(content)?.imported();
        self.replace(snapshot)?;
        Ok(self.dashboard())
    }
    pub fn reset_demo(&mut self) -> Result<Dashboard> {
        self.replace(demo_snapshot())?;
        Ok(self.dashboard())
    }
    pub fn replace(&mut self, snapshot: Snapshot) -> Result<()> {
        self.replace_snapshot(snapshot, false, None)
    }
    pub(crate) fn replace_snapshot(
        &mut self,
        snapshot: Snapshot,
        continued: bool,
        report_load_scope: Option<String>,
    ) -> Result<()> {
        snapshot.validate()?;
        let body = serde_json::to_string(&snapshot)?;
        if body.len() > crate::model::MAX_IMPORT_BYTES {
            return Err(Error::Invalid("Kayıt boyutu sınırı aşıldı.".into()));
        }
        let transaction = self.connection.transaction()?;
        transaction.execute("INSERT INTO snapshots(body) VALUES (?)", [body])?;
        let snapshot_id = transaction.last_insert_rowid();
        crate::observation::persist_status(
            &transaction,
            snapshot_id,
            crate::observation::ObservationState::Ready,
            None,
        )?;
        let scope = snapshot_scope(&snapshot, snapshot_id);
        let list_scope = if continued {
            &self.workspace_scope
        } else {
            &scope
        };
        transaction.execute("INSERT INTO scout_lists(scope,name) SELECT ?, 'Takip listem' WHERE NOT EXISTS (SELECT 1 FROM scout_lists WHERE scope=?)", params![list_scope, list_scope])?;
        // Game time, never the machine clock, defines development. Missing
        // career identity isolates manual imports rather than mixing careers.
        if snapshot.game_date.is_some()
            && (snapshot.source == crate::Source::Demo || snapshot.career_id.is_some())
        {
            for player in &snapshot.players {
                let point = HistoryPoint::from_player(player, &snapshot);
                transaction.execute("INSERT INTO player_history(scope,player_id,name,game_date,body) VALUES (?,?,?,?,?) ON CONFLICT(scope,player_id,game_date) DO UPDATE SET name=excluded.name,body=excluded.body", params![scope, player.id, player.name, point.game_date, serde_json::to_string(&point)?])?;
                transaction.execute("DELETE FROM player_history WHERE scope=? AND player_id=? AND game_date NOT IN (SELECT game_date FROM player_history WHERE scope=? AND player_id=? ORDER BY game_date DESC LIMIT 24)", params![scope, player.id, scope, player.id])?;
            }
        }
        crate::report_tasks::capture_reports(
            &transaction,
            report_load_scope.as_deref().unwrap_or(list_scope),
            &snapshot,
            &format!("{snapshot_id}:{}", snapshot.captured_at),
            report_load_scope.is_some(),
        )?;
        // Retain the previous two valid snapshots. A failed import never clears one.
        transaction.execute("DELETE FROM snapshots WHERE id NOT IN (SELECT id FROM snapshots ORDER BY id DESC LIMIT 3)", [])?;
        transaction.commit()?;
        self.snapshot = snapshot;
        self.snapshot_id = snapshot_id;
        self.report_load_scope = report_load_scope;
        self.observation_state = crate::observation::ObservationState::Ready;
        self.observation_operation = None;
        if !continued {
            self.workspace_scope = self.scope();
            self.reset_workspace_policy();
        }
        Ok(())
    }
    pub fn set_formation(&mut self, formation: Formation) -> Result<Dashboard> {
        self.require_current_observation()?;
        self.connection.execute("INSERT INTO settings(key,value) VALUES ('formation',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![serde_json::to_string(&formation)?])?;
        self.formation = formation;
        Ok(self.dashboard())
    }
    pub fn players(&self, query: PlayerQuery) -> Result<PlayerPage> {
        self.require_current_observation()?;
        if !self.hidden_information_enabled() && query.requires_hidden_information() {
            return Err(Error::Invalid(
                "Bu filtre veya sıralama için Gizli bilgiler seçeneğini aç.".into(),
            ));
        }
        let members = query
            .list_id
            .map(|id| self.shortlist_member_ids(id))
            .transpose()?;
        query_players_with_preferences(
            &self.visible_snapshot(),
            query,
            members.as_ref(),
            &self.rating_preferences,
        )
    }

    pub fn scope(&self) -> String {
        snapshot_scope(&self.snapshot, self.snapshot_id)
    }

    /// Local list identity follows only an admitted workspace continuation.
    /// Normal capture/import/reconnect still selects a new unknown-career scope.
    fn local_lists_scope(&self) -> &str {
        &self.workspace_scope
    }

    /// Equality guard for a specific committed roster, including file imports
    /// that happen to reuse the same capturedAt or player identifiers.
    pub fn roster_revision(&self) -> String {
        format!("{}:{}", self.snapshot_id, self.snapshot.captured_at)
    }

    pub fn shortlists(&self) -> Result<Vec<Shortlist>> {
        let _read_snapshot = if self.connection.is_autocommit() {
            Some(self.connection.unchecked_transaction()?)
        } else {
            None
        };
        let current: std::collections::HashMap<_, _> = self
            .snapshot
            .players
            .iter()
            .map(|p| (p.id, p.name.as_str()))
            .collect();
        let mut statement = self
            .connection
            .prepare("SELECT id,CASE WHEN length(CAST(name AS BLOB))<=240 THEN name ELSE NULL END FROM scout_lists WHERE scope=? ORDER BY id LIMIT 21")?;
        let rows = statement.query_map([self.local_lists_scope()], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut lists = Vec::new();
        for row in rows {
            if lists.len() >= crate::shortlist_files::MAX_LISTS {
                return Err(Error::Invalid("En fazla 20 liste destekleniyor.".into()));
            }
            let (id, name) = row?;
            let name = name
                .ok_or_else(|| Error::Invalid("Kayıtlı liste adı boyut sınırını aşıyor.".into()))?;
            if id <= 0 || crate::shortlist_files::list_name(&name)? != name {
                return Err(Error::Invalid(
                    "Kayıtlı liste kimliği veya adı geçersiz.".into(),
                ));
            }
            let mut entries = self.connection.prepare("SELECT player_id,CASE WHEN length(CAST(name AS BLOB))<=400 THEN name ELSE NULL END FROM scout_entries WHERE list_id=? ORDER BY name,player_id LIMIT 5001")?;
            let entries = entries
                .query_map([id], |r| {
                    let player_id = r.get::<_, u32>(0)?;
                    Ok((player_id, r.get::<_, Option<String>>(1)?))
                })?
                .map(|row| {
                    let (player_id, name) = row?;
                    let name = name.ok_or_else(|| {
                        Error::Invalid("Kayıtlı oyuncu adı boyut sınırını aşıyor.".into())
                    })?;
                    if player_id == 0 || !crate::shortlist_files::reference_name(&name) {
                        return Err(Error::Invalid("Kayıtlı liste üyesi geçersiz.".into()));
                    }
                    let available = current.get(&player_id).is_some_and(|n| *n == name);
                    Ok(ShortlistEntry {
                        player_id,
                        name,
                        available,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            if entries.len() > crate::shortlist_files::MAX_LIST_ENTRIES {
                return Err(Error::Invalid(
                    "Liste en fazla 5.000 üye içerebilir.".into(),
                ));
            }
            lists.push(Shortlist { id, name, entries });
        }
        if lists.len() > crate::shortlist_files::MAX_LISTS {
            return Err(Error::Invalid("En fazla 20 liste destekleniyor.".into()));
        }
        Ok(lists)
    }

    pub fn create_shortlist(&mut self, name: &str) -> Result<Vec<Shortlist>> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err(Error::Invalid("Liste adı 1–60 karakter olmalı.".into()));
        }
        let lists = self.shortlists()?;
        if lists.len() >= 20
            || lists
                .iter()
                .any(|l| l.name.to_lowercase() == name.to_lowercase())
        {
            return Err(Error::Invalid(
                "Farklı bir liste adı seç. En fazla 20 liste oluşturabilirsin.".into(),
            ));
        }
        self.connection.execute(
            "INSERT INTO scout_lists(scope,name) VALUES (?,?)",
            params![self.local_lists_scope(), name],
        )?;
        self.shortlists()
    }

    pub fn delete_empty_shortlist(&mut self, id: i64) -> Result<Vec<Shortlist>> {
        let lists = self.shortlists()?;
        if lists.len() <= 1 || !lists.iter().any(|l| l.id == id && l.entries.is_empty()) {
            return Err(Error::Invalid(
                "Yalnızca boş bir ek liste silinebilir.".into(),
            ));
        }
        self.connection.execute(
            "DELETE FROM scout_lists WHERE id=? AND scope=?",
            params![id, self.local_lists_scope()],
        )?;
        self.shortlists()
    }

    pub fn set_shortlisted(
        &mut self,
        list_id: i64,
        player_id: u32,
        selected: bool,
    ) -> Result<Vec<Shortlist>> {
        if !self.shortlists()?.iter().any(|l| l.id == list_id) {
            return Err(Error::Invalid("Takip listesi bulunamadı.".into()));
        }
        if selected {
            let count: i64 = self.connection.query_row(
                "SELECT count(*) FROM scout_entries WHERE list_id=?",
                [list_id],
                |r| r.get(0),
            )?;
            let exists: bool = self.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM scout_entries WHERE list_id=? AND player_id=?)",
                params![list_id, player_id],
                |r| r.get(0),
            )?;
            if count >= 5000 && !exists {
                return Err(Error::Invalid(
                    "Bir takip listesi en fazla 5.000 oyuncu içerebilir.".into(),
                ));
            }
            let p = self
                .snapshot
                .players
                .iter()
                .find(|p| p.id == player_id)
                .ok_or_else(|| Error::Invalid("Oyuncu bulunamadı.".into()))?;
            self.connection.execute("INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,?,?) ON CONFLICT(list_id,player_id) DO UPDATE SET name=excluded.name", params![list_id, player_id, p.name])?;
        } else {
            self.connection.execute(
                "DELETE FROM scout_entries WHERE list_id=? AND player_id=?",
                params![list_id, player_id],
            )?;
        }
        self.shortlists()
    }

    pub fn player_history(&self, id: u32) -> Result<PlayerHistory> {
        let p = self
            .snapshot
            .players
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::Invalid("Oyuncu bulunamadı.".into()))?;
        if self.snapshot.source != crate::Source::Demo && self.snapshot.career_id.is_none() {
            return Ok(PlayerHistory {
                points: vec![],
                message: "Gelişim için aynı kariyer kimliğiyle hazırlanmış kayıtlar gerekli."
                    .into(),
            });
        }
        let Some(date) = &self.snapshot.game_date else {
            return Ok(PlayerHistory {
                points: vec![],
                message: "Gelişim için dosyada oyun tarihi bulunmalı.".into(),
            });
        };
        let mut stmt = self.connection.prepare("SELECT CASE WHEN length(CAST(body AS BLOB))<=8192 THEN body ELSE NULL END FROM player_history WHERE scope=? AND player_id=? AND name=? AND game_date<=? ORDER BY game_date DESC LIMIT 24")?;
        let bodies = stmt.query_map(params![self.scope(), id, p.name, date], |r| {
            r.get::<_, Option<String>>(0)
        })?;
        let mut points = Vec::new();
        for body in bodies {
            let body = body?.ok_or_else(|| {
                Error::Invalid("Kayıtlı gelişim verisi izin verilen boyutu aşıyor.".into())
            })?;
            let mut point: HistoryPoint = serde_json::from_str(&body)?;
            point.validate()?;
            if !self.hidden_information_enabled() {
                point.current_ability = None;
                point.potential_ability = None;
            }
            points.push(point);
        }
        points.reverse();
        Ok(PlayerHistory {
            message: if points.len() < 2 {
                "Değişimi görmek için ileri bir oyun tarihinden yeni kadro ekle."
            } else {
                "Aynı kariyerin son 24 oyun tarihi. Yalnızca kaydedilmiş değerler gösterilir."
            }
            .into(),
            points,
        })
    }
}

fn snapshot_scope(snapshot: &Snapshot, id: i64) -> String {
    if snapshot.source == crate::Source::Demo {
        format!("demo:{}", snapshot.career_id.as_deref().unwrap_or("legacy"))
    } else if let Some(career) = &snapshot.career_id {
        format!("career:{career}")
    } else {
        format!("snapshot:{id}")
    }
}
