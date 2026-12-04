//! Local, current-workspace favourites and saved player filters. These never
//! search outside the admitted snapshot or grant game editing authority.
use crate::{
    edits::OperationId,
    scouting::{PlayerPage, PlayerQuery},
    Error, Result, Store,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

const MAX_FILTERS: usize = 32;
const MAX_ALL_FILTERS: usize = 256;
const MAX_FILTER_BYTES: usize = 8192;
const MAX_FAVOURITES: usize = 128;
const MAX_ALL_FAVOURITES: usize = 2048;

fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 120 && !name.chars().any(char::is_control)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedPlayerFilter {
    pub id: OperationId,
    pub name: String,
    pub query: PlayerQuery,
}
impl SavedPlayerFilter {
    fn validate(&self) -> Result<()> {
        if !valid_name(&self.name) || self.query.offset.is_some() || self.query.limit.is_some() {
            return Err(invalid("Kayıtlı filtre adı veya sayfalama alanı geçersiz."));
        }
        self.query.validate()
    }
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavouritePlayer {
    pub player_id: u32,
    pub name: Option<String>,
    pub available: bool,
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum WorkspaceToolCommand {
    Favourites {
        roster_revision: String,
    },
    Favourite {
        roster_revision: String,
        player_id: u32,
        selected: bool,
    },
    Filters {
        roster_revision: String,
    },
    SaveFilter {
        roster_revision: String,
        id: Option<OperationId>,
        name: String,
        query: Box<PlayerQuery>,
    },
    DeleteFilter {
        roster_revision: String,
        id: OperationId,
    },
    RunFilter {
        roster_revision: String,
        id: OperationId,
        offset: usize,
    },
}
impl WorkspaceToolCommand {
    pub fn execute(self, store: &mut Store) -> Result<serde_json::Value> {
        let revision = match &self {
            Self::Favourites { roster_revision }
            | Self::Favourite {
                roster_revision, ..
            }
            | Self::Filters { roster_revision }
            | Self::SaveFilter {
                roster_revision, ..
            }
            | Self::DeleteFilter {
                roster_revision, ..
            }
            | Self::RunFilter {
                roster_revision, ..
            } => roster_revision,
        };
        store.require_current_observation()?;
        if revision != &store.roster_revision() {
            return Err(invalid("Kadro değişti; güncel çalışma alanını aç."));
        }
        match self {
            Self::Favourites { .. } => Ok(serde_json::to_value(store.favourite_players()?)?),
            Self::Favourite {
                player_id,
                selected,
                ..
            } => {
                store.set_favourite_player(player_id, selected)?;
                Ok(serde_json::to_value(store.favourite_players()?)?)
            }
            Self::Filters { .. } => Ok(serde_json::to_value(store.saved_player_filters()?)?),
            Self::SaveFilter {
                id, name, query, ..
            } => Ok(serde_json::to_value(
                store.save_player_filter(id, &name, *query)?,
            )?),
            Self::DeleteFilter { id, .. } => {
                store.delete_player_filter(&id)?;
                Ok(serde_json::Value::Null)
            }
            Self::RunFilter { id, offset, .. } => Ok(serde_json::to_value(
                store.run_saved_player_filter(&id, offset)?,
            )?),
        }
    }
}

impl Store {
    pub(crate) fn initialize_workspace_tools(&self) -> Result<()> {
        self.connection.execute_batch("CREATE TABLE IF NOT EXISTS workspace_favourites(scope TEXT NOT NULL,player_id INTEGER NOT NULL,PRIMARY KEY(scope,player_id)); CREATE TABLE IF NOT EXISTS workspace_player_filters(scope TEXT NOT NULL,id TEXT NOT NULL,body TEXT NOT NULL,PRIMARY KEY(scope,id));")?;
        let (filters,max):(usize,usize)=self.connection.query_row("SELECT count(*),coalesce(max(length(CAST(body AS BLOB))),0) FROM workspace_player_filters",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let favourites: usize =
            self.connection
                .query_row("SELECT count(*) FROM workspace_favourites", [], |r| {
                    r.get(0)
                })?;
        if filters > MAX_ALL_FILTERS || max > MAX_FILTER_BYTES || favourites > MAX_ALL_FAVOURITES {
            return Err(invalid(
                "Yerel filtre veya favori geçmişi sınırları aşıyor.",
            ));
        }
        Ok(())
    }

    pub fn favourite_players(&self) -> Result<Vec<FavouritePlayer>> {
        self.require_current_observation()?;
        let mut statement = self.connection.prepare(
            "SELECT player_id FROM workspace_favourites WHERE scope=? ORDER BY player_id LIMIT ?",
        )?;
        let ids = statement
            .query_map(params![self.workspace_scope, MAX_FAVOURITES + 1], |r| {
                r.get::<_, u32>(0)
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ids.len() > MAX_FAVOURITES || ids.iter().any(|id| *id == 0 || *id > i32::MAX as u32) {
            return Err(invalid("Favori oyuncu listesi geçersiz."));
        }
        Ok(ids
            .into_iter()
            .map(|player_id| {
                let player = self.snapshot().players.iter().find(|p| p.id == player_id);
                FavouritePlayer {
                    player_id,
                    name: player.map(|p| p.name.clone()),
                    available: player.is_some(),
                }
            })
            .collect())
    }

    pub fn set_favourite_player(&mut self, player_id: u32, selected: bool) -> Result<()> {
        self.require_current_observation()?;
        if player_id == 0 || player_id > i32::MAX as u32 {
            return Err(invalid("Favori oyuncu kimliği geçersiz."));
        }
        if !selected {
            self.connection.execute(
                "DELETE FROM workspace_favourites WHERE scope=? AND player_id=?",
                params![self.workspace_scope, player_id],
            )?;
            return Ok(());
        }
        if !self.snapshot().players.iter().any(|p| p.id == player_id) {
            return Err(invalid("Bu oyuncu güncel kadroda yok."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_favourites WHERE scope=? AND player_id=?)",
            params![self.workspace_scope, player_id],
            |r| r.get(0),
        )?;
        if !exists {
            let (local, all): (usize, usize) = transaction.query_row(
                "SELECT sum(scope=?),count(*) FROM workspace_favourites",
                [&self.workspace_scope],
                |r| Ok((r.get::<_, Option<usize>>(0)?.unwrap_or(0), r.get(1)?)),
            )?;
            if local >= MAX_FAVOURITES || all >= MAX_ALL_FAVOURITES {
                return Err(invalid(
                    "Favori listesi dolu; önce bir oyuncuyu favorilerden çıkar.",
                ));
            }
            transaction.execute(
                "INSERT INTO workspace_favourites(scope,player_id) VALUES (?,?)",
                params![self.workspace_scope, player_id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    fn read_player_filter(&self, id: &OperationId) -> Result<Option<SavedPlayerFilter>> {
        let result:Option<Option<String>>=self.connection.query_row("SELECT CASE WHEN length(CAST(body AS BLOB))<=? THEN body ELSE NULL END FROM workspace_player_filters WHERE scope=? AND id=?",params![MAX_FILTER_BYTES,self.workspace_scope,id.as_str()],|r|r.get(0)).optional()?;
        let Some(body) = result else {
            return Ok(None);
        };
        let body = body.ok_or_else(|| invalid("Kayıtlı filtre çok büyük."))?;
        let filter: SavedPlayerFilter = serde_json::from_str(&body)?;
        filter.validate()?;
        if &filter.id != id {
            return Err(invalid("Kayıtlı filtre kimliği eşleşmiyor."));
        }
        Ok(Some(filter))
    }

    fn require_filter_visibility(&self, query: &PlayerQuery) -> Result<()> {
        if query.requires_hidden_information() && !self.hidden_information_enabled() {
            return Err(invalid(
                "Bu filtre gizli bilgiler içeriyor. Gizli bilgileri açmadan kullanılamaz.",
            ));
        }
        Ok(())
    }

    pub fn saved_player_filters(&self) -> Result<Vec<SavedPlayerFilter>> {
        self.require_current_observation()?;
        let mut statement=self.connection.prepare("SELECT CASE WHEN length(CAST(id AS BLOB))=32 AND id NOT GLOB '*[^0-9a-f]*' THEN id ELSE NULL END FROM workspace_player_filters WHERE scope=? ORDER BY id LIMIT ?")?;
        let ids = statement
            .query_map(params![self.workspace_scope, MAX_FILTERS + 1], |r| {
                r.get::<_, Option<String>>(0)
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ids.len() > MAX_FILTERS {
            return Err(invalid("Kayıtlı filtre sayısı sınırı aşıyor."));
        }
        let mut result = Vec::new();
        for id in ids {
            let id = OperationId::parse(
                &id.ok_or_else(|| invalid("Kayıtlı filtre kimliği geçersiz."))?,
            )?;
            let filter = self
                .read_player_filter(&id)?
                .ok_or_else(|| invalid("Kayıtlı filtre bulunamadı."))?;
            if self.require_filter_visibility(&filter.query).is_ok() {
                result.push(filter);
            }
        }
        Ok(result)
    }

    pub fn save_player_filter(
        &mut self,
        id: Option<OperationId>,
        name: &str,
        mut query: PlayerQuery,
    ) -> Result<SavedPlayerFilter> {
        self.require_current_observation()?;
        query.validate()?;
        self.require_filter_visibility(&query)?;
        if !valid_name(name) {
            return Err(invalid(
                "Filtre adı boş olamaz ve en fazla 120 bayt olabilir.",
            ));
        }
        if let Some(list) = query.list_id {
            if !self.shortlists()?.iter().any(|item| item.id == list) {
                return Err(invalid(
                    "Filtrenin takip listesi bu çalışma alanına ait değil.",
                ));
            }
        }
        query.offset = None;
        query.limit = None;
        let creating = id.is_none();
        let id = match id {
            Some(id) => {
                let old = self
                    .read_player_filter(&id)?
                    .ok_or_else(|| invalid("Güncellenecek filtre bulunamadı."))?;
                self.require_filter_visibility(&old.query)?;
                id
            }
            None => OperationId::new()?,
        };
        let filter = SavedPlayerFilter {
            id,
            name: name.trim().into(),
            query,
        };
        filter.validate()?;
        let body = serde_json::to_string(&filter)?;
        if body.len() > MAX_FILTER_BYTES {
            return Err(invalid("Filtre çok büyük."));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if creating {
            let (local, all): (usize, usize) = transaction.query_row(
                "SELECT sum(scope=?),count(*) FROM workspace_player_filters",
                [&self.workspace_scope],
                |r| Ok((r.get::<_, Option<usize>>(0)?.unwrap_or(0), r.get(1)?)),
            )?;
            if local >= MAX_FILTERS || all >= MAX_ALL_FILTERS {
                return Err(invalid("Kayıtlı filtre listesi dolu."));
            }
            transaction.execute(
                "INSERT INTO workspace_player_filters(scope,id,body) VALUES (?,?,?)",
                params![self.workspace_scope, filter.id.as_str(), body],
            )?;
        } else if transaction.execute(
            "UPDATE workspace_player_filters SET body=? WHERE scope=? AND id=?",
            params![body, self.workspace_scope, filter.id.as_str()],
        )? != 1
        {
            return Err(invalid("Güncellenecek filtre işlem sırasında kaldırıldı."));
        }
        transaction.commit()?;
        Ok(filter)
    }

    pub fn delete_player_filter(&mut self, id: &OperationId) -> Result<()> {
        self.require_current_observation()?;
        let old = self
            .read_player_filter(id)?
            .ok_or_else(|| invalid("Silinecek filtre bulunamadı."))?;
        self.require_filter_visibility(&old.query)?;
        self.connection.execute(
            "DELETE FROM workspace_player_filters WHERE scope=? AND id=?",
            params![self.workspace_scope, id.as_str()],
        )?;
        Ok(())
    }

    pub fn run_saved_player_filter(&self, id: &OperationId, offset: usize) -> Result<PlayerPage> {
        if offset > 10_000 {
            return Err(invalid("Filtre sayfa sınırı aşıldı."));
        }
        let filter = self
            .read_player_filter(id)?
            .ok_or_else(|| invalid("Filtre bulunamadı."))?;
        let mut query = filter.query;
        query.offset = Some(offset);
        query.limit = Some(25);
        self.players(query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observer_can_save_public_filters_and_favourites_without_editor() {
        let mut store = Store::memory().unwrap();
        let id = store.snapshot().players[0].id;
        assert!(!store.workspace_policy().editor_enabled);
        store.set_favourite_player(id, true).unwrap();
        store.set_favourite_player(id, true).unwrap();
        assert_eq!(store.favourite_players().unwrap().len(), 1);
        let filter = store
            .save_player_filter(
                None,
                "Kondisyon",
                PlayerQuery {
                    min_condition: Some(80),
                    offset: Some(100),
                    limit: Some(1),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(filter.query.offset.is_none());
        assert!(filter.query.limit.is_none());
        assert!(store.run_saved_player_filter(&filter.id, 0).is_ok());
        store.set_favourite_player(id, false).unwrap();
        assert!(store.favourite_players().unwrap().is_empty());
    }
    #[test]
    fn hidden_filters_are_not_listed_run_deleted_or_overwritten_after_off() {
        let mut store = Store::memory().unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: true,
            })
            .unwrap();
        let filter = store
            .save_player_filter(
                None,
                "Potansiyel",
                PlayerQuery {
                    min_pa: Some(180),
                    ..Default::default()
                },
            )
            .unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        assert!(store.saved_player_filters().unwrap().is_empty());
        assert!(store.run_saved_player_filter(&filter.id, 0).is_err());
        assert!(store.delete_player_filter(&filter.id).is_err());
        assert!(store
            .save_player_filter(Some(filter.id), "Başka", PlayerQuery::default())
            .is_err());
    }
    #[test]
    fn workspace_change_does_not_carry_over_uids_or_list_ids() {
        let mut store = Store::memory().unwrap();
        let id = store.snapshot().players[0].id;
        store.set_favourite_player(id, true).unwrap();
        let filter = store
            .save_player_filter(None, "İlk", PlayerQuery::default())
            .unwrap();
        store.workspace_scope = "different-world".into();
        assert!(store.favourite_players().unwrap().is_empty());
        assert!(store.saved_player_filters().unwrap().is_empty());
        assert!(store.run_saved_player_filter(&filter.id, 0).is_err());
    }
    #[test]
    fn malformed_oversized_filter_body_and_id_are_bounded_in_sql() {
        let store = Store::memory().unwrap();
        let id = OperationId::parse("00112233445566778899aabbccddeeff").unwrap();
        store
            .connection
            .execute(
                "INSERT INTO workspace_player_filters(scope,id,body) VALUES (?,?,zeroblob(?))",
                params![store.workspace_scope, id.as_str(), MAX_FILTER_BYTES + 1],
            )
            .unwrap();
        assert!(store.saved_player_filters().is_err());
        store
            .connection
            .execute("DELETE FROM workspace_player_filters", [])
            .unwrap();
        store
            .connection
            .execute(
                "INSERT INTO workspace_player_filters(scope,id,body) VALUES (?,?,'{}')",
                params![store.workspace_scope, "x".repeat(8192)],
            )
            .unwrap();
        assert!(store.saved_player_filters().is_err());
    }
    #[test]
    fn invalid_foreign_shortlist_unknown_player_and_stale_revision_are_rejected() {
        let mut store = Store::memory().unwrap();
        assert!(store.set_favourite_player(u32::MAX, true).is_err());
        assert!(store
            .save_player_filter(
                None,
                "Liste",
                PlayerQuery {
                    list_id: Some(i64::MAX),
                    ..Default::default()
                }
            )
            .is_err());
        assert!(WorkspaceToolCommand::Favourite {
            roster_revision: "old".into(),
            player_id: store.snapshot().players[0].id,
            selected: true
        }
        .execute(&mut store)
        .is_err());
        assert!(store.favourite_players().unwrap().is_empty());
    }
    #[test]
    fn dirty_observation_hides_cached_local_current_workspace_views() {
        let mut store = Store::memory().unwrap();
        // A game disconnect invalidates live observations, not offline demo data.
        let mut snapshot = store.snapshot().clone();
        snapshot.source = crate::Source::Live;
        store.replace(snapshot).unwrap();
        let id = store.snapshot().players[0].id;
        store.set_favourite_player(id, true).unwrap();
        store
            .save_player_filter(None, "Kadro", PlayerQuery::default())
            .unwrap();
        store.mark_observation_unavailable().unwrap();
        assert!(store.favourite_players().is_err());
        assert!(store.saved_player_filters().is_err());
        assert!(store.set_favourite_player(id, false).is_err());
    }
}
