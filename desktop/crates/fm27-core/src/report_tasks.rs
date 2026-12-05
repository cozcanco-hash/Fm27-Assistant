//! Local observation reports. The clock is the admitted game date; no timer,
//! game capture, AI call or edit is initiated here. Unknown career identity
//! keeps rules in the same isolated/continued workspace as other local tools.
use crate::{edits::OperationId, Error, Result, Snapshot, Store};
use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const MAX_TASKS: usize = 16;
const MAX_ALL_TASKS: usize = 128;
const MAX_TASK_IDS: usize = 2048;
const MAX_REPORTS: usize = 32;
const MAX_ALL_REPORTS: usize = 512;
const MAX_BODY: usize = 16 * 1024;
const PAGE_SIZE: usize = 10;
fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}
fn date(text: &str) -> Result<NaiveDate> {
    if text.len() != 10 {
        return Err(invalid("Raporun oyun tarihi geçerli değil."));
    }
    let value = NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| invalid("Raporun oyun tarihi geçerli değil."))?;
    if value.format("%Y-%m-%d").to_string() != text {
        return Err(invalid("Raporun oyun tarihi geçerli değil."));
    }
    Ok(value)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportKind {
    Fitness,
    SquadSummary,
}
impl ReportKind {
    fn key(self) -> &'static str {
        match self {
            Self::Fitness => "fitness",
            Self::SquadSummary => "squadSummary",
        }
    }
    fn parse(text: &str) -> Result<Self> {
        match text {
            "fitness" => Ok(Self::Fitness),
            "squadSummary" => Ok(Self::SquadSummary),
            _ => Err(invalid("Rapor türü geçerli değil.")),
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportTask {
    pub id: OperationId,
    pub revision: u64,
    pub name: String,
    pub kind: ReportKind,
    pub interval_days: u16,
    pub enabled: bool,
    pub last_game_date: Option<String>,
    pub next_game_date: Option<String>,
    pub clock_behind: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReportPlayer {
    pub player_id: u32,
    pub name: String,
    pub note: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObservationReport {
    pub kind: ReportKind,
    pub task_name: String,
    pub club: String,
    pub game_date: String,
    pub observed_at: String,
    pub roster_revision: String,
    pub source: crate::Source,
    pub summary: Vec<String>,
    pub players: Vec<ReportPlayer>,
    pub omitted_players: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportSummary {
    pub id: OperationId,
    pub task_id: OperationId,
    pub task_name: String,
    pub game_date: String,
    pub kind: ReportKind,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportWorkspace {
    pub roster_revision: String,
    pub tasks: Vec<ReportTask>,
    pub reports: Vec<ReportSummary>,
    pub selected: Option<ObservationReport>,
    pub selected_id: Option<OperationId>,
    pub offset: usize,
    pub total_reports: usize,
    pub page_size: usize,
    pub max_tasks: usize,
    pub periodic_ready: bool,
    pub status_note: String,
}
#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ReportCommand {
    Workspace {
        roster_revision: String,
        offset: Option<usize>,
        report_id: Option<OperationId>,
    },
    Save {
        roster_revision: String,
        id: OperationId,
        revision: u64,
        name: String,
        kind: ReportKind,
        interval_days: u16,
        enabled: bool,
    },
    Delete {
        roster_revision: String,
        id: OperationId,
        revision: u64,
    },
    Run {
        roster_revision: String,
        id: OperationId,
        revision: u64,
    },
    Recover {
        roster_revision: String,
        id: OperationId,
        revision: u64,
    },
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 120
        && name.chars().count() <= 60
        && !name.chars().any(char::is_control)
}
fn periodic_ready(snapshot: &Snapshot, verified_load: bool) -> bool {
    snapshot.source == crate::Source::Demo
        || snapshot.career_id.is_some()
        || (snapshot.source == crate::Source::Live && verified_load)
}
fn valid_interval(days: u16) -> bool {
    matches!(days, 1 | 7 | 30)
}
fn read_tasks(
    connection: &Connection,
    scope: &str,
    current_date: Option<&str>,
) -> Result<Vec<ReportTask>> {
    let mut statement=connection.prepare("SELECT CASE WHEN length(CAST(id AS BLOB))=32 THEN id ELSE 'invalid' END,revision,CASE WHEN length(CAST(name AS BLOB))<=240 THEN name ELSE NULL END,CASE WHEN length(CAST(kind AS BLOB))<=16 THEN kind ELSE 'invalid' END,interval_days,enabled,CASE WHEN last_game_date IS NULL OR length(CAST(last_game_date AS BLOB))<=10 THEN last_game_date ELSE 'invalid' END FROM report_tasks WHERE scope=? ORDER BY name,id LIMIT ?")?;
    let rows = statement
        .query_map(params![scope, MAX_TASKS + 1], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, u16>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if rows.len() > MAX_TASKS {
        return Err(invalid("Kayıtlı rapor görevleri sınırı aşıyor."));
    }
    rows.into_iter()
        .map(
            |(id, revision, name, kind, interval_days, enabled, last_game_date)| {
                let name = name
                    .filter(|s| valid_name(s))
                    .ok_or_else(|| invalid("Kayıtlı rapor adı geçerli değil."))?;
                if revision == 0 || revision >= i64::MAX as u64 || !valid_interval(interval_days) {
                    return Err(invalid("Kayıtlı rapor ayarları geçerli değil."));
                }
                let previous = last_game_date.as_deref().map(date).transpose()?;
                let current = current_date.map(date).transpose()?;
                let next_game_date = previous
                    .and_then(|d| d.checked_add_signed(Duration::days(i64::from(interval_days))))
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .filter(|text| date(text).is_ok());
                Ok(ReportTask {
                    id: OperationId::parse(&id)?,
                    revision,
                    name,
                    kind: ReportKind::parse(&kind)?,
                    interval_days,
                    enabled,
                    last_game_date,
                    next_game_date,
                    clock_behind: previous.zip(current).is_some_and(|(p, c)| c < p),
                })
            },
        )
        .collect()
}
fn due(task: &ReportTask, current: NaiveDate) -> Result<bool> {
    if !task.enabled {
        return Ok(false);
    }
    let Some(previous) = task.last_game_date.as_deref().map(date).transpose()? else {
        return Ok(true);
    };
    Ok(current.signed_duration_since(previous).num_days() >= i64::from(task.interval_days))
}
fn build(task: &ReportTask, snapshot: &Snapshot, revision: &str) -> Result<ObservationReport> {
    let game_date = snapshot
        .game_date
        .clone()
        .ok_or_else(|| invalid("Rapor için gözlenen oyun tarihi gerekli."))?;
    date(&game_date)?;
    let mut report = ObservationReport {
        kind: task.kind,
        task_name: task.name.clone(),
        club: snapshot.club.clone(),
        game_date,
        observed_at: snapshot.captured_at.clone(),
        roster_revision: revision.into(),
        source: snapshot.source,
        summary: Vec::new(),
        players: Vec::new(),
        omitted_players: 0,
    };
    let count = snapshot.players.len();
    report.summary.push(format!(
        "Yüklü kadro: {count} oyuncu. Bu rapor yalnız belirtilen gözleme dayanır."
    ));
    match task.kind {
        ReportKind::Fitness => {
            let known = snapshot
                .players
                .iter()
                .filter(|p| p.condition.is_some())
                .count();
            let injury_known = snapshot
                .players
                .iter()
                .filter(|p| p.injured.is_some())
                .count();
            let injured = snapshot
                .players
                .iter()
                .filter(|p| p.injured == Some(true))
                .count();
            report.summary.push(format!(
                "Kondisyonu bilinen: {known}; bilinmeyen: {}. Düşük kondisyon eşiği: %85.",
                count - known
            ));
            report.summary.push(format!("Sakatlık durumu bilinen: {injury_known}; sakat olarak gözlenen: {injured}; durumu bilinmeyen: {}.",count-injury_known));
            let mut players: Vec<_> = snapshot
                .players
                .iter()
                .filter(|p| p.condition.is_some_and(|v| v < 85) || p.injured == Some(true))
                .collect();
            players.sort_by_key(|p| (p.injured != Some(true), p.condition.unwrap_or(101), p.id));
            report.omitted_players = players.len().saturating_sub(20);
            report.players = players
                .into_iter()
                .take(20)
                .map(|p| ReportPlayer {
                    player_id: p.id,
                    name: p.name.clone(),
                    note: format!(
                        "Kondisyon: {}; sakatlık: {}.",
                        p.condition
                            .map(|v| format!("%{v}"))
                            .unwrap_or_else(|| "bilinmiyor".into()),
                        match p.injured {
                            Some(true) => "var",
                            Some(false) => "yok",
                            None => "bilinmiyor",
                        }
                    ),
                })
                .collect();
            if report.players.is_empty() {
                report.summary.push("Gözlenen değerlerde %85 altı kondisyon veya sakatlık işareti yok. Bilinmeyen alanlar sağlıklı kabul edilmedi.".into());
            }
        }
        ReportKind::SquadSummary => {
            let ages: Vec<_> = snapshot.players.iter().filter_map(|p| p.age).collect();
            if ages.is_empty() {
                report.summary.push("Yaş ortalaması: bilinmiyor.".into());
            } else {
                report.summary.push(format!(
                    "Bilinen {} oyuncunun yaş ortalaması: {:.1}; yaşı bilinmeyen: {}.",
                    ages.len(),
                    ages.iter().map(|v| f64::from(*v)).sum::<f64>() / ages.len() as f64,
                    count - ages.len()
                ));
            }
            let forms: Vec<_> = snapshot.players.iter().filter_map(|p| p.form).collect();
            if forms.is_empty() {
                report.summary.push("Form ortalaması: bilinmiyor.".into());
            } else {
                report.summary.push(format!(
                    "Bilinen {} oyuncunun form ortalaması: {:.2}; formu bilinmeyen: {}.",
                    forms.len(),
                    forms.iter().sum::<f64>() / forms.len() as f64,
                    count - forms.len()
                ));
            }
            for position in [
                crate::model::Position::GK,
                crate::model::Position::DC,
                crate::model::Position::DL,
                crate::model::Position::DR,
                crate::model::Position::DM,
                crate::model::Position::MC,
                crate::model::Position::AML,
                crate::model::Position::AMR,
                crate::model::Position::AMC,
                crate::model::Position::ST,
            ] {
                let players = snapshot
                    .players
                    .iter()
                    .filter(|p| p.positions.contains(&position))
                    .count();
                report.summary.push(format!(
                    "{position:?}: {players} oyuncu bu gözlemde listeleniyor."
                ));
            }
            report.summary.push("Çok pozisyonlu oyuncular birden fazla satırda sayılır. Bu özet taktik uyumu veya kesin kullanılabilirlik kanıtı değildir.".into());
        }
    }
    if serde_json::to_vec(&report)?.len() > MAX_BODY {
        return Err(invalid("Rapor boyutu sınırı aşıldı."));
    }
    Ok(report)
}
fn persist_report(
    connection: &Connection,
    scope: &str,
    task: &ReportTask,
    snapshot: &Snapshot,
    revision: &str,
) -> Result<()> {
    let report = build(task, snapshot, revision)?;
    let id = OperationId::new()?;
    connection.execute("INSERT INTO report_results(id,scope,task_id,game_date,kind,name,body) VALUES (?,?,?,?,?,?,?) ON CONFLICT(scope,task_id,game_date) DO UPDATE SET kind=excluded.kind,name=excluded.name,body=excluded.body",params![id.as_str(),scope,task.id.as_str(),report.game_date,report.kind.key(),report.task_name,serde_json::to_string(&report)?])?;
    // A backwards-loaded game never silently resets a rule's periodic clock.
    connection.execute("UPDATE report_tasks SET last_game_date=CASE WHEN last_game_date IS NULL OR last_game_date<? THEN ? ELSE last_game_date END WHERE scope=? AND id=?",params![report.game_date,report.game_date,scope,task.id.as_str()])?;
    connection.execute("DELETE FROM report_results WHERE scope=? AND rowid NOT IN (SELECT rowid FROM report_results WHERE scope=? ORDER BY (task_id=? AND game_date=?) DESC,game_date DESC,rowid DESC LIMIT ?)",params![scope,scope,task.id.as_str(),report.game_date,MAX_REPORTS])?;
    connection.execute("DELETE FROM report_results WHERE rowid NOT IN (SELECT rowid FROM report_results ORDER BY (scope=? AND task_id=? AND game_date=?) DESC,rowid DESC LIMIT ?)",params![scope,task.id.as_str(),report.game_date,MAX_ALL_REPORTS])?;
    Ok(())
}
/// Called inside the same transaction as the new admitted snapshot. It neither
/// commits nor publishes. A failed report cannot leave a half-published capture.
pub(crate) fn capture_reports(
    connection: &Connection,
    scope: &str,
    snapshot: &Snapshot,
    revision: &str,
    verified_load: bool,
) -> Result<()> {
    if !periodic_ready(snapshot, verified_load) {
        return Ok(());
    }
    let Some(current) = snapshot.game_date.as_deref().map(date).transpose()? else {
        return Ok(());
    };
    for task in read_tasks(connection, scope, snapshot.game_date.as_deref())? {
        if due(&task, current)? {
            persist_report(connection, scope, &task, snapshot, revision)?;
        }
    }
    Ok(())
}

// Consumed creation IDs are deliberately retained after task deletion. A lost
// create reply can never make a delayed duplicate recreate a deleted task.
fn consume_id(
    connection: &Connection,
    scope: &str,
    id: &OperationId,
    require_new: bool,
) -> Result<()> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM report_task_ids WHERE scope=? AND id=?)",
        params![scope, id.as_str()],
        |r| r.get(0),
    )?;
    if exists {
        return if require_new {
            Err(invalid(
                "Rapor görevi kimliği daha önce kullanıldı; yeni bir görev hazırla.",
            ))
        } else {
            Ok(())
        };
    }
    let count: usize =
        connection.query_row("SELECT count(*) FROM report_task_ids", [], |r| r.get(0))?;
    if count >= MAX_TASK_IDS {
        return Err(invalid("Yerel rapor oluşturma geçmişi dolu."));
    }
    connection.execute(
        "INSERT INTO report_task_ids(scope,id) VALUES (?,?)",
        params![scope, id.as_str()],
    )?;
    Ok(())
}

impl Store {
    pub(crate) fn initialize_report_tasks(&self) -> Result<()> {
        self.connection.execute_batch("CREATE TABLE IF NOT EXISTS report_task_ids(scope TEXT NOT NULL,id TEXT NOT NULL,PRIMARY KEY(scope,id)); CREATE TABLE IF NOT EXISTS report_tasks(scope TEXT NOT NULL,id TEXT NOT NULL,revision INTEGER NOT NULL,name TEXT NOT NULL,kind TEXT NOT NULL,interval_days INTEGER NOT NULL,enabled INTEGER NOT NULL,last_game_date TEXT,PRIMARY KEY(scope,id)); CREATE TABLE IF NOT EXISTS report_results(id TEXT PRIMARY KEY,scope TEXT NOT NULL,task_id TEXT NOT NULL,game_date TEXT NOT NULL,kind TEXT NOT NULL,name TEXT NOT NULL,body TEXT NOT NULL,UNIQUE(scope,task_id,game_date),FOREIGN KEY(scope,task_id) REFERENCES report_tasks(scope,id) ON DELETE CASCADE); CREATE INDEX IF NOT EXISTS report_results_scope ON report_results(scope,game_date);")?;
        let (tasks,reports,max,ids):(usize,usize,usize,usize)=self.connection.query_row("SELECT (SELECT count(*) FROM report_tasks),count(*),coalesce(max(length(CAST(body AS BLOB))),0),(SELECT count(*) FROM report_task_ids) FROM report_results",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        if tasks > MAX_ALL_TASKS
            || reports > MAX_ALL_REPORTS
            || max > MAX_BODY
            || ids > MAX_TASK_IDS
        {
            return Err(invalid("Yerel rapor geçmişi sınırları aşıyor."));
        }
        Ok(())
    }
    fn report_access(&self, revision: &str) -> Result<()> {
        self.require_current_observation()?;
        if revision != self.roster_revision() {
            return Err(invalid("Kadro değişti; rapor ekranını güncel kadroda aç."));
        }
        Ok(())
    }
    fn report_scope(&self) -> &str {
        self.report_load_scope
            .as_deref()
            .unwrap_or(&self.workspace_scope)
    }

    pub fn report_workspace(
        &self,
        revision: &str,
        offset: usize,
        id: Option<OperationId>,
    ) -> Result<ReportWorkspace> {
        self.report_access(revision)?;
        if offset > MAX_REPORTS || !offset.is_multiple_of(PAGE_SIZE) {
            return Err(invalid("Rapor sayfası geçerli değil."));
        }
        let _transaction = if self.connection.is_autocommit() {
            Some(self.connection.unchecked_transaction()?)
        } else {
            None
        };
        let scope = self.report_scope();
        let tasks = read_tasks(
            &self.connection,
            scope,
            self.snapshot().game_date.as_deref(),
        )?;
        let max_date = self.snapshot().game_date.as_deref().unwrap_or("");
        let total_reports: usize = self.connection.query_row(
            "SELECT count(*) FROM report_results WHERE scope=? AND game_date<=?",
            params![scope, max_date],
            |r| r.get(0),
        )?;
        if total_reports > MAX_REPORTS {
            return Err(invalid("Rapor geçmişi sınırı aşıldı."));
        }
        let mut statement=self.connection.prepare("SELECT CASE WHEN length(CAST(r.id AS BLOB))=32 THEN r.id ELSE 'invalid' END,CASE WHEN length(CAST(r.task_id AS BLOB))=32 THEN r.task_id ELSE 'invalid' END,CASE WHEN length(CAST(r.game_date AS BLOB))=10 THEN r.game_date ELSE 'invalid' END,CASE WHEN length(CAST(r.kind AS BLOB))<=16 THEN r.kind ELSE 'invalid' END,CASE WHEN length(CAST(r.name AS BLOB))<=240 THEN r.name ELSE NULL END FROM report_results r WHERE r.scope=? AND r.game_date<=? ORDER BY r.game_date DESC,r.rowid DESC LIMIT ? OFFSET ?")?;
        let raw = statement
            .query_map(params![scope, max_date, PAGE_SIZE, offset], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let reports = raw
            .into_iter()
            .map(|(id, task_id, game_date, kind, name)| {
                date(&game_date)?;
                Ok(ReportSummary {
                    id: OperationId::parse(&id)?,
                    task_id: OperationId::parse(&task_id)?,
                    task_name: name
                        .filter(|s| valid_name(s))
                        .ok_or_else(|| invalid("Rapor adı geçerli değil."))?,
                    game_date,
                    kind: ReportKind::parse(&kind)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let selected_id = id.or_else(|| reports.first().map(|r| r.id.clone()));
        let selected = if let Some(id) = &selected_id {
            let stored:Option<(Option<String>,String,String,Option<String>)>=self.connection.query_row("SELECT CASE WHEN length(CAST(body AS BLOB))<=? THEN body ELSE NULL END,CASE WHEN length(CAST(game_date AS BLOB))=10 THEN game_date ELSE 'invalid' END,CASE WHEN length(CAST(kind AS BLOB))<=16 THEN kind ELSE 'invalid' END,CASE WHEN length(CAST(name AS BLOB))<=240 THEN name ELSE NULL END FROM report_results WHERE scope=? AND id=? AND game_date<=?",params![MAX_BODY,scope,id.as_str(),max_date],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
            let (body, row_date, row_kind, row_name) =
                stored.ok_or_else(|| invalid("Bu çalışma alanında rapor bulunamadı."))?;
            let body = body.ok_or_else(|| invalid("Bu çalışma alanında rapor bulunamadı."))?;
            let value: ObservationReport = serde_json::from_str(&body)?;
            if value.game_date != row_date
                || value.game_date.as_str() > max_date
                || value.kind.key() != row_kind
                || Some(value.task_name.as_str()) != row_name.as_deref()
                || value.players.len() > 20
                || value.summary.len() > 20
                || value.summary.iter().any(|s| s.len() > 1024)
                || !valid_name(&value.task_name)
                || value.club.len() > 400
                || value.observed_at.len() > 64
                || value.roster_revision.len() > 512
                || date(&value.game_date).is_err()
                || value.players.iter().any(|p| {
                    p.player_id == 0
                        || p.player_id > i32::MAX as u32
                        || p.name.len() > 400
                        || p.note.len() > 1024
                })
            {
                return Err(invalid("Kayıtlı rapor yapısı geçerli değil."));
            }
            Some(value)
        } else {
            None
        };
        let verified_load = self.report_load_scope.is_some();
        let periodic_ready = periodic_ready(self.snapshot(), verified_load);
        let status_note = if verified_load {
            "Takvim bu oyun yüklemesi ve bağlantı boyunca geçerli. FM'de kayıt yeniden açılırsa veya bağlantı değişirse yeni görev oluştur."
        } else if periodic_ready {
            "Geri tarihli yüklemede takvim önceki raporun tarihine yetişene kadar bekler."
        } else {
            "Doğrulanmış bir oyun yüklemesi bulunamadı. Şimdi hazırla seçeneğiyle son kadro gözleminden rapor alabilirsin."
        }
        .into();
        Ok(ReportWorkspace {
            roster_revision: revision.into(),
            tasks,
            reports,
            selected,
            selected_id,
            offset,
            total_reports,
            page_size: PAGE_SIZE,
            max_tasks: MAX_TASKS,
            periodic_ready,
            status_note,
        })
    }
}
impl ReportCommand {
    pub fn execute(self, store: &mut Store) -> Result<serde_json::Value> {
        let revision = match &self {
            Self::Workspace {
                roster_revision, ..
            }
            | Self::Save {
                roster_revision, ..
            }
            | Self::Delete {
                roster_revision, ..
            }
            | Self::Run {
                roster_revision, ..
            }
            | Self::Recover {
                roster_revision, ..
            } => roster_revision.clone(),
        };
        store.report_access(&revision)?;
        if let Self::Workspace {
            offset, report_id, ..
        } = self
        {
            return Ok(serde_json::to_value(store.report_workspace(
                &revision,
                offset.unwrap_or(0),
                report_id,
            )?)?);
        }
        let scope = store.report_scope().to_owned();
        let verified_load = store.report_load_scope.is_some();
        let snapshot = store.snapshot().clone();
        let roster_revision = store.roster_revision();
        let transaction = store
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Self::Recover { id, revision, .. } = &self {
            if *revision >= i64::MAX as u64 - 1 {
                return Err(invalid("Rapor kurtarma sürümü geçerli değil."));
            }
            let current: Option<u64> = transaction
                .query_row(
                    "SELECT revision FROM report_tasks WHERE scope=? AND id=?",
                    params![scope, id.as_str()],
                    |r| r.get(0),
                )
                .optional()?;
            let (state, current_revision) = match current {
                Some(current) if current > *revision => ("changed", Some(current)),
                Some(current) if current == *revision => {
                    transaction.execute("UPDATE report_tasks SET revision=revision+1 WHERE scope=? AND id=? AND revision=?",params![scope,id.as_str(),current])?;
                    ("sealed", Some(current + 1))
                }
                Some(_) => return Err(invalid("Rapor kurtarma isteği güncel görevden ileride.")),
                None => {
                    consume_id(&transaction, &scope, id, false)?;
                    ("absent", None)
                }
            };
            transaction.commit()?;
            return Ok(
                serde_json::json!({"resolved":true,"state":state,"currentRevision":current_revision,"rosterRevision":roster_revision,"needsRefresh":true}),
            );
        }
        let task_id = match self {
            Self::Save {
                id,
                revision,
                name,
                kind,
                interval_days,
                enabled,
                ..
            } => {
                if enabled && !periodic_ready(&snapshot, verified_load) {
                    return Err(invalid("Oyun yüklemesi doğrulandığında otomatik takvimi açabilirsin. Şimdi hazırla seçeneği mevcut gözlemi kullanır."));
                }
                let name = name.trim();
                if !valid_name(name)
                    || !valid_interval(interval_days)
                    || revision >= i64::MAX as u64 - 1
                {
                    return Err(invalid("Rapor adı, aralığı veya sürümü geçerli değil."));
                }
                let existing: Option<u64> = transaction
                    .query_row(
                        "SELECT revision FROM report_tasks WHERE scope=? AND id=?",
                        params![scope, id.as_str()],
                        |r| r.get(0),
                    )
                    .optional()?;
                if existing.unwrap_or(0) != revision {
                    return Err(invalid("Rapor görevi değişti; güncel listeyi yeniden oku."));
                }
                if existing.is_none() {
                    consume_id(&transaction, &scope, &id, true)?;
                    let (local, all): (usize, usize) = transaction.query_row(
                        "SELECT coalesce(sum(scope=?),0),count(*) FROM report_tasks",
                        [&scope],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )?;
                    if local >= MAX_TASKS || all >= MAX_ALL_TASKS {
                        return Err(invalid("Rapor görevleri dolu; önce bir görev sil."));
                    }
                }
                transaction.execute("INSERT INTO report_tasks(scope,id,revision,name,kind,interval_days,enabled) VALUES (?,?,?,?,?,?,?) ON CONFLICT(scope,id) DO UPDATE SET revision=excluded.revision,name=excluded.name,kind=excluded.kind,interval_days=excluded.interval_days,enabled=excluded.enabled",params![scope,id.as_str(),revision+1,name,kind.key(),interval_days,enabled])?;
                Some(id)
            }
            Self::Delete { id, revision, .. } => {
                if revision == 0
                    || transaction.execute(
                        "DELETE FROM report_tasks WHERE scope=? AND id=? AND revision=?",
                        params![scope, id.as_str(), revision],
                    )? != 1
                {
                    return Err(invalid("Rapor görevi değişti; güncel listeyi yeniden oku."));
                }
                None
            }
            Self::Run { id, revision, .. } => {
                let task = read_tasks(&transaction, &scope, snapshot.game_date.as_deref())?
                    .into_iter()
                    .find(|task| task.id == id && task.revision == revision)
                    .ok_or_else(|| invalid("Rapor görevi değişti; güncel listeyi yeniden oku."))?;
                if revision >= i64::MAX as u64 - 1 {
                    return Err(invalid("Rapor görevinin sürüm sınırı aşıldı."));
                }
                persist_report(&transaction, &scope, &task, &snapshot, &roster_revision)?;
                transaction.execute("UPDATE report_tasks SET revision=revision+1 WHERE scope=? AND id=? AND revision=?",params![scope,id.as_str(),revision])?;
                Some(id)
            }
            Self::Workspace { .. } | Self::Recover { .. } => unreachable!(),
        };
        capture_reports(
            &transaction,
            &scope,
            &snapshot,
            &roster_revision,
            verified_load,
        )?;
        transaction.commit()?;
        // A compact mutation acknowledgement avoids resending or guessing an
        // uncertain write. The page reads its committed workspace afterwards.
        Ok(serde_json::json!({"saved":true,"taskId":task_id,"rosterRevision":roster_revision}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn task_id() -> OperationId {
        OperationId::parse("00112233445566778899aabbccddeeff").unwrap()
    }
    fn save(store: &mut Store, revision: u64, enabled: bool) -> Result<serde_json::Value> {
        ReportCommand::Save {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision,
            name: "Haftalık kondisyon".into(),
            kind: ReportKind::Fitness,
            interval_days: 7,
            enabled,
        }
        .execute(store)
    }
    fn on_day(store: &mut Store, day: NaiveDate) {
        let mut snapshot = store.snapshot().clone();
        snapshot.game_date = Some(day.format("%Y-%m-%d").to_string());
        store.replace(snapshot).unwrap();
    }
    #[test]
    fn game_days_not_machine_time_generate_one_report_per_task_day() {
        let mut store = Store::memory().unwrap();
        let first = date(store.snapshot().game_date.as_deref().unwrap()).unwrap();
        save(&mut store, 0, true).unwrap();
        assert!(save(&mut store, 0, true).is_err());
        assert_eq!(
            store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap()
                .total_reports,
            1
        );
        on_day(&mut store, first);
        on_day(&mut store, first + Duration::days(6));
        assert_eq!(
            store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap()
                .total_reports,
            1
        );
        on_day(&mut store, first + Duration::days(7));
        let reports = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert_eq!(reports.total_reports, 2);
        assert_eq!(reports.tasks[0].revision, 1); // automatic observation is not a user setting update
        save(&mut store, 1, false).unwrap();
        on_day(&mut store, first + Duration::days(30));
        assert_eq!(
            store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap()
                .total_reports,
            2
        );
        let count: usize = store
            .connection
            .query_row("SELECT count(*) FROM assistant_messages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
    #[test]
    fn verified_live_load_keeps_the_schedule_across_observations() {
        let mut store = Store::memory().unwrap();
        let mut snapshot = store.snapshot().clone();
        let first = date(snapshot.game_date.as_deref().unwrap()).unwrap();
        snapshot.source = crate::Source::Live;
        snapshot.career_id = None;
        let load = "a".repeat(64);
        store
            .replace_captured(snapshot.clone(), None, Some(&load))
            .unwrap();
        let list_scope = store.workspace_scope.clone();
        save(&mut store, 0, true).unwrap();
        for (days, expected) in [(0, 1), (6, 1), (7, 2), (7, 2)] {
            snapshot.game_date = Some((first + Duration::days(days)).to_string());
            store
                .replace_captured(snapshot.clone(), None, Some(&load))
                .unwrap();
            let workspace = store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap();
            assert!(workspace.periodic_ready);
            assert_eq!(workspace.total_reports, expected);
            assert_ne!(store.workspace_scope, list_scope);
            assert_eq!(store.snapshot().career_id, None);
        }
        store
            .replace_captured(snapshot.clone(), None, Some(&"b".repeat(64)))
            .unwrap();
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert!(
            workspace.periodic_ready && workspace.tasks.is_empty() && workspace.reports.is_empty()
        );

        store.replace_captured(snapshot, None, None).unwrap();
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert!(!workspace.periodic_ready);
    }

    #[test]
    fn backwards_load_waits_and_manual_run_does_not_reset_periodic_baseline() {
        let mut store = Store::memory().unwrap();
        let first = date(store.snapshot().game_date.as_deref().unwrap()).unwrap();
        save(&mut store, 0, true).unwrap();
        on_day(&mut store, first + Duration::days(14));
        on_day(&mut store, first - Duration::days(1));
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert!(workspace.tasks[0].clock_behind);
        assert_eq!(workspace.total_reports, 0); // future branch observations are not displayed
        ReportCommand::Run {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision: 1,
        }
        .execute(&mut store)
        .unwrap();
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert!(workspace.tasks[0].clock_behind);
        assert_eq!(workspace.total_reports, 1);
        assert_eq!(
            workspace.tasks[0].last_game_date,
            Some((first + Duration::days(14)).format("%Y-%m-%d").to_string())
        );
    }
    #[test]
    fn reports_use_public_observations_and_name_the_unknowns() {
        let mut store = Store::memory().unwrap();
        let mut snapshot = store.snapshot().clone();
        for p in &mut snapshot.players {
            p.condition = None;
            p.injured = None;
            p.current_ability = Some(200);
            p.potential_ability = Some(200);
            p.hidden_attributes.insert("professionalism".into(), 20);
        }
        store.replace(snapshot).unwrap();
        save(&mut store, 0, true).unwrap();
        let report = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap()
            .selected
            .unwrap();
        let json = serde_json::to_string(&report).unwrap();
        assert!(
            !json.contains("currentAbility")
                && !json.contains("potentialAbility")
                && !json.contains("professionalism")
        );
        assert!(report.summary.iter().any(|s| s.contains("bilinmeyen")));
        assert!(report.players.is_empty());
    }
    #[test]
    fn unknown_career_replacement_does_not_inherit_rules_or_report_authority() {
        let mut store = Store::memory().unwrap();
        let mut snapshot = store.snapshot().clone();
        snapshot.source = crate::Source::Manual;
        snapshot.career_id = None;
        store.replace(snapshot.clone()).unwrap();
        assert!(save(&mut store, 0, true).is_err());
        save(&mut store, 0, false).unwrap();
        ReportCommand::Run {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision: 1,
        }
        .execute(&mut store)
        .unwrap();
        assert!(
            !store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap()
                .periodic_ready
        );
        let old = store.roster_revision();
        store.replace(snapshot).unwrap();
        assert!(store.report_workspace(&old, 0, None).is_err());
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert!(workspace.tasks.is_empty() && workspace.reports.is_empty());
    }
    #[test]
    fn failed_report_keeps_old_capture_and_delete_requires_current_rule_revision() {
        let mut store = Store::memory().unwrap();
        save(&mut store, 0, true).unwrap();
        let before = store.roster_revision();
        store
            .connection
            .execute(
                "UPDATE report_tasks SET kind='invalid' WHERE id=?",
                [task_id().as_str()],
            )
            .unwrap();
        assert!(store.replace(store.snapshot().clone()).is_err());
        assert_eq!(store.roster_revision(), before);
        store
            .connection
            .execute(
                "UPDATE report_tasks SET kind='fitness' WHERE id=?",
                [task_id().as_str()],
            )
            .unwrap();
        let delete = |revision| ReportCommand::Delete {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision,
        };
        assert!(delete(0).execute(&mut store).is_err());
        ReportCommand::Delete {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision: 1,
        }
        .execute(&mut store)
        .unwrap();
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert!(workspace.tasks.is_empty() && workspace.reports.is_empty());
    }
    #[test]
    fn commands_and_stored_payload_reads_are_bounded() {
        let mut store = Store::memory().unwrap();
        save(&mut store, 0, true).unwrap();
        assert!(serde_json::from_value::<ReportCommand>(serde_json::json!({"action":"run","rosterRevision":store.roster_revision(),"id":task_id(),"revision":1,"nativeAddress":1})).is_err());
        assert!(store
            .report_workspace(&store.roster_revision(), 1, None)
            .is_err());
        store
            .connection
            .execute(
                "UPDATE report_results SET body=?",
                ["x".repeat(MAX_BODY + 1)],
            )
            .unwrap();
        assert!(store
            .report_workspace(&store.roster_revision(), 0, None)
            .is_err());
        assert!(save(&mut store, 1, true).is_ok()); // not due: does not rewrite the corrupted report
        store
            .connection
            .execute("UPDATE report_tasks SET name=?", ["x".repeat(241)])
            .unwrap();
        assert!(store
            .report_workspace(&store.roster_revision(), 0, None)
            .is_err());
    }
    #[test]
    fn recovery_seals_delayed_creates_and_setting_updates_without_replaying() {
        let mut store = Store::memory().unwrap();
        let recover = |store: &mut Store, revision| {
            ReportCommand::Recover {
                roster_revision: store.roster_revision(),
                id: task_id(),
                revision,
            }
            .execute(store)
        };
        let response = recover(&mut store, 0).unwrap();
        assert_eq!(response["state"], "absent");
        assert!(save(&mut store, 0, true).is_err());
        // New creation uses a new ID. Its normal commit consumes that ID too.
        let new_id = OperationId::parse("11112222333344445555666677778888").unwrap();
        let make = |store: &Store, revision, enabled| ReportCommand::Save {
            roster_revision: store.roster_revision(),
            id: new_id.clone(),
            revision,
            name: "Kadro özeti".into(),
            kind: ReportKind::SquadSummary,
            interval_days: 30,
            enabled,
        };
        make(&store, 0, true).execute(&mut store).unwrap();
        let response = ReportCommand::Recover {
            roster_revision: store.roster_revision(),
            id: new_id.clone(),
            revision: 1,
        }
        .execute(&mut store)
        .unwrap();
        assert_eq!(response["state"], "sealed");
        assert_eq!(response["currentRevision"], 2);
        assert!(make(&store, 1, false).execute(&mut store).is_err());
        assert!(
            store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap()
                .tasks[0]
                .enabled
        );
        make(&store, 2, false).execute(&mut store).unwrap();
        let response = ReportCommand::Recover {
            roster_revision: store.roster_revision(),
            id: new_id.clone(),
            revision: 2,
        }
        .execute(&mut store)
        .unwrap();
        assert_eq!(response["state"], "changed");
        ReportCommand::Delete {
            roster_revision: store.roster_revision(),
            id: new_id.clone(),
            revision: 3,
        }
        .execute(&mut store)
        .unwrap();
        assert!(make(&store, 0, true).execute(&mut store).is_err());
    }
    #[test]
    fn explicit_run_advances_version_and_stored_body_is_bound_to_its_dated_row() {
        let mut store = Store::memory().unwrap();
        save(&mut store, 0, true).unwrap();
        let run = |store: &Store| ReportCommand::Run {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision: 1,
        };
        run(&store).execute(&mut store).unwrap();
        assert!(run(&store).execute(&mut store).is_err());
        let mut workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert_eq!(workspace.tasks[0].revision, 2);
        assert_eq!(workspace.total_reports, 1);
        let mut report = workspace.selected.take().unwrap();
        let current = date(&report.game_date).unwrap();
        report.game_date = (current + Duration::days(30))
            .format("%Y-%m-%d")
            .to_string();
        store
            .connection
            .execute(
                "UPDATE report_results SET body=?",
                [serde_json::to_string(&report).unwrap()],
            )
            .unwrap();
        assert!(store
            .report_workspace(&store.roster_revision(), 0, None)
            .is_err());
        report.game_date = current.format("%Y-%m-%d").to_string();
        report.kind = ReportKind::SquadSummary;
        store
            .connection
            .execute(
                "UPDATE report_results SET body=?",
                [serde_json::to_string(&report).unwrap()],
            )
            .unwrap();
        assert!(store
            .report_workspace(&store.roster_revision(), 0, None)
            .is_err());
    }
    #[test]
    fn manual_backwards_report_survives_full_later_dated_retention_window() {
        let mut store = Store::memory().unwrap();
        let first = date(store.snapshot().game_date.as_deref().unwrap()).unwrap();
        save(&mut store, 0, true).unwrap();
        for week in 1..32 {
            on_day(&mut store, first + Duration::days(week * 7));
        }
        assert_eq!(
            store
                .report_workspace(&store.roster_revision(), 0, None)
                .unwrap()
                .total_reports,
            32
        );
        on_day(&mut store, first - Duration::days(1));
        ReportCommand::Run {
            roster_revision: store.roster_revision(),
            id: task_id(),
            revision: 1,
        }
        .execute(&mut store)
        .unwrap();
        let workspace = store
            .report_workspace(&store.roster_revision(), 0, None)
            .unwrap();
        assert_eq!(workspace.total_reports, 1);
        assert_eq!(
            workspace.selected.unwrap().game_date,
            (first - Duration::days(1)).format("%Y-%m-%d").to_string()
        );
        let retained: usize = store
            .connection
            .query_row("SELECT count(*) FROM report_results", [], |row| row.get(0))
            .unwrap();
        assert_eq!(retained, 32);
    }
}
