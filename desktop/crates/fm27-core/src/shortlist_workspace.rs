//! Bounded native list projections. Legacy Vec<Shortlist> library wrappers stay
//! available, but this transport never serializes every stored member at once.
use crate::{
    scouting::ShortlistEntry,
    shortlist_disk,
    shortlist_files::{
        self, ImportPreview, ImportRequest, RenameRequest, MAX_FILE_BYTES, MAX_LIST_ENTRIES,
    },
    Error, Result, Store,
};
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceRequest {
    pub roster_revision: String,
    pub list_id: Option<i64>,
    pub offset: Option<usize>,
    pub player_id: Option<u32>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: i64,
    pub name: String,
    pub total: usize,
    pub available: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub list_id: i64,
    pub offset: usize,
    pub total: usize,
    pub entries: Vec<ShortlistEntry>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    pub player_id: u32,
    pub listed: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub scope: &'static str,
    pub roster_revision: String,
    pub lists: Vec<Summary>,
    pub selected_list_id: Option<i64>,
    pub page: Option<Page>,
    pub selected_player_membership: Option<Membership>,
}
#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Mutation {
    Create {
        roster_revision: String,
        name: String,
    },
    Rename {
        roster_revision: String,
        list_id: i64,
        name: String,
    },
    Duplicate {
        roster_revision: String,
        list_id: i64,
        name: String,
    },
    SetMember {
        roster_revision: String,
        list_id: i64,
        player_id: u32,
        selected: bool,
    },
    DeleteEmpty {
        roster_revision: String,
        list_id: i64,
    },
    PasteImport {
        roster_revision: String,
        name: String,
        json: String,
        matched_only: bool,
    },
    FileImport {
        roster_revision: String,
        name: String,
        file_name: String,
        sha256: String,
        matched_only: bool,
    },
}
impl Mutation {
    fn revision(&self) -> &str {
        match self {
            Self::Create {
                roster_revision, ..
            }
            | Self::Rename {
                roster_revision, ..
            }
            | Self::Duplicate {
                roster_revision, ..
            }
            | Self::SetMember {
                roster_revision, ..
            }
            | Self::DeleteEmpty {
                roster_revision, ..
            }
            | Self::PasteImport {
                roster_revision, ..
            }
            | Self::FileImport {
                roster_revision, ..
            } => roster_revision,
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MutationAck {
    pub scope: &'static str,
    pub roster_revision: String,
    pub selected_list_id: Option<i64>,
    pub reload: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FilePreviewRequest {
    pub roster_revision: String,
    pub file_name: String,
    pub offset: Option<usize>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    #[serde(flatten)]
    pub preview: ImportPreview,
    pub file_name: String,
    pub sha256: String,
    pub byte_count: u64,
    pub offset: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Files {
    pub scope: &'static str,
    pub roster_revision: String,
    #[serde(flatten)]
    pub disk: shortlist_disk::DiskFiles,
}
impl Store {
    pub(crate) fn shortlist_member_ids(&self, id: i64) -> Result<HashSet<u32>> {
        let (_, entries) =
            shortlist_files::references(&self.connection, &self.workspace_scope, id)?;
        let current: HashMap<_, _> = self
            .snapshot()
            .players
            .iter()
            .map(|player| (player.id, player.name.as_str()))
            .collect();
        Ok(entries
            .into_iter()
            .filter(|entry| {
                current
                    .get(&entry.player_id)
                    .is_some_and(|name| *name == entry.name)
            })
            .map(|entry| entry.player_id)
            .collect())
    }
    pub fn shortlist_workspace(&self, request: WorkspaceRequest) -> Result<Workspace> {
        self.require_shortlist_revision(&request.roster_revision)?;
        let _read_snapshot = if self.connection.is_autocommit() {
            Some(self.connection.unchecked_transaction()?)
        } else {
            None
        };
        let offset = request.offset.unwrap_or(0);
        if offset > MAX_LIST_ENTRIES {
            return Err(invalid("Liste sayfası sınırı aşıyor."));
        }
        let current: HashMap<_, _> = self
            .snapshot()
            .players
            .iter()
            .map(|player| (player.id, player.name.as_str()))
            .collect();
        if request
            .player_id
            .is_some_and(|id| !current.contains_key(&id))
        {
            return Err(invalid("Seçili oyuncu güncel kadroda bulunamadı."));
        }
        let names = shortlist_files::names(&self.connection, &self.workspace_scope)?;
        // A deleted/stale UI selection falls back to an actual list in this
        // workspace; the response always names the selection it really read.
        let selected = request
            .list_id
            .filter(|id| names.iter().any(|(known, _)| known == id))
            .or_else(|| names.first().map(|(id, _)| *id));
        let mut lists = Vec::with_capacity(names.len());
        let mut page = None;
        let mut membership = None;
        for (id, name) in names {
            let (_, entries) =
                shortlist_files::references(&self.connection, &self.workspace_scope, id)?;
            let total = entries.len();
            let available = entries
                .iter()
                .filter(|entry| {
                    current
                        .get(&entry.player_id)
                        .is_some_and(|name| *name == entry.name)
                })
                .count();
            if Some(id) == selected {
                membership = request.player_id.map(|player_id| Membership {
                    player_id,
                    listed: entries.iter().any(|entry| {
                        entry.player_id == player_id
                            && current
                                .get(&player_id)
                                .is_some_and(|name| *name == entry.name)
                    }),
                });
                let offset = offset.min(total.saturating_sub(1) / 25 * 25);
                page = Some(Page {
                    list_id: id,
                    offset,
                    total,
                    entries: entries
                        .into_iter()
                        .skip(offset)
                        .take(25)
                        .map(|entry| {
                            let available = current
                                .get(&entry.player_id)
                                .is_some_and(|name| *name == entry.name);
                            ShortlistEntry {
                                player_id: entry.player_id,
                                name: entry.name,
                                available,
                            }
                        })
                        .collect(),
                });
            }
            lists.push(Summary {
                id,
                name,
                total,
                available,
            });
        }
        Ok(Workspace {
            scope: "currentRoster",
            roster_revision: self.roster_revision(),
            lists,
            selected_list_id: selected,
            page,
            selected_player_membership: membership,
        })
    }
    pub fn mutate_shortlist(&mut self, request: Mutation) -> Result<MutationAck> {
        self.require_shortlist_revision(request.revision())?;
        let selected = match request {
            Mutation::Rename {
                roster_revision,
                list_id,
                name,
            } => Some(self.rename_shortlist_id(RenameRequest {
                roster_revision,
                list_id,
                name,
            })?),
            Mutation::Duplicate {
                roster_revision,
                list_id,
                name,
            } => Some(self.duplicate_shortlist_id(RenameRequest {
                roster_revision,
                list_id,
                name,
            })?),
            Mutation::PasteImport {
                roster_revision,
                name,
                json,
                matched_only,
            } => Some(self.import_shortlist_id(ImportRequest {
                roster_revision,
                name,
                json,
                matched_only,
            })?),
            Mutation::FileImport {
                name,
                file_name,
                sha256,
                matched_only,
                ..
            } => {
                if !matched_only || !shortlist_disk::valid_digest(&sha256) {
                    return Err(invalid("Dosyanın güncel önizlemesini ve yalnız eşleşen üyelerin alınacağını onayla."));
                }
                let loaded = shortlist_disk::read(&file_name)?;
                if loaded.sha256 != sha256 {
                    return Err(invalid(
                        "Dosya önizlemeden sonra değişti. Yeniden önizle; liste oluşturulmadı.",
                    ));
                }
                let file =
                    shortlist_files::parse_limited(&loaded.json, MAX_FILE_BYTES, MAX_LIST_ENTRIES)?;
                Some(self.import_entries_id(&name, &file)?)
            }
            Mutation::Create { name, .. } => {
                let name = shortlist_files::list_name(&name)?;
                let scope = self.workspace_scope.clone();
                let transaction = self
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                shortlist_files::destination(&transaction, &scope, &name, None)?;
                transaction.execute(
                    "INSERT INTO scout_lists(scope,name) VALUES (?,?)",
                    params![scope, name],
                )?;
                let id = transaction.last_insert_rowid();
                transaction.commit()?;
                Some(id)
            }
            Mutation::SetMember {
                list_id,
                player_id,
                selected,
                ..
            } => {
                if player_id == 0 {
                    return Err(invalid("Oyuncu kimliği pozitif olmalı."));
                }
                let name = if selected {
                    Some(
                        self.snapshot()
                            .players
                            .iter()
                            .find(|player| player.id == player_id)
                            .ok_or_else(|| invalid("Oyuncu güncel kadroda bulunamadı."))?
                            .name
                            .clone(),
                    )
                } else {
                    None
                };
                let scope = self.workspace_scope.clone();
                let transaction = self
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                if !shortlist_files::names(&transaction, &scope)?
                    .iter()
                    .any(|(id, _)| *id == list_id)
                {
                    return Err(invalid("Liste bu çalışma alanında bulunamadı."));
                }
                if let Some(name) = name {
                    let (count,exists):(usize,bool)=transaction.query_row("SELECT count(*),coalesce(max(player_id=?),0) FROM scout_entries WHERE list_id=?",params![player_id,list_id],|row|Ok((row.get(0)?,row.get(1)?)))?;
                    if count > MAX_LIST_ENTRIES || (count == MAX_LIST_ENTRIES && !exists) {
                        return Err(invalid("Liste en fazla 5.000 üye içerebilir."));
                    }
                    transaction.execute("INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,?,?) ON CONFLICT(list_id,player_id) DO UPDATE SET name=excluded.name",params![list_id,player_id,name])?;
                } else {
                    transaction.execute(
                        "DELETE FROM scout_entries WHERE list_id=? AND player_id=?",
                        params![list_id, player_id],
                    )?;
                }
                transaction.commit()?;
                Some(list_id)
            }
            Mutation::DeleteEmpty { list_id, .. } => {
                let scope = self.workspace_scope.clone();
                let transaction = self
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let names = shortlist_files::names(&transaction, &scope)?;
                if names.len() <= 1 || !names.iter().any(|(id, _)| *id == list_id) {
                    return Err(invalid("Yalnız boş bir ek liste silinebilir."));
                }
                let count: usize = transaction.query_row(
                    "SELECT count(*) FROM scout_entries WHERE list_id=?",
                    [list_id],
                    |row| row.get(0),
                )?;
                if count != 0 {
                    return Err(invalid("Yalnız boş bir ek liste silinebilir."));
                }
                transaction.execute(
                    "DELETE FROM scout_lists WHERE id=? AND scope=?",
                    params![list_id, scope],
                )?;
                let selected = names
                    .into_iter()
                    .find(|(id, _)| *id != list_id)
                    .map(|(id, _)| id);
                transaction.commit()?;
                selected
            }
        };
        Ok(MutationAck {
            scope: "currentRoster",
            roster_revision: self.roster_revision(),
            selected_list_id: selected,
            reload: true,
        })
    }
    pub fn shortlist_files(&self, revision: &str) -> Result<Files> {
        self.require_shortlist_revision(revision)?;
        Ok(Files {
            scope: "currentRoster",
            roster_revision: self.roster_revision(),
            disk: shortlist_disk::enumerate()?,
        })
    }
    pub fn preview_shortlist_file(&self, request: FilePreviewRequest) -> Result<FilePreview> {
        self.require_shortlist_revision(&request.roster_revision)?;
        let offset = request.offset.unwrap_or(0);
        if offset > MAX_LIST_ENTRIES {
            return Err(invalid("Dosya önizleme sayfası sınırı aşıyor."));
        }
        let loaded = shortlist_disk::read(&request.file_name)?;
        let file = shortlist_files::parse_limited(&loaded.json, MAX_FILE_BYTES, MAX_LIST_ENTRIES)?;
        let mut preview = self.preview_portable(&file);
        let offset = offset.min(preview.total.saturating_sub(1) / 25 * 25);
        preview.items = preview.items.into_iter().skip(offset).take(25).collect();
        preview.max_bytes = MAX_FILE_BYTES;
        preview.max_entries = MAX_LIST_ENTRIES;
        Ok(FilePreview {
            preview,
            file_name: request.file_name,
            sha256: loaded.sha256,
            byte_count: loaded.byte_count,
            offset,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortlist_files::ListAccess;
    #[test]
    fn twenty_full_lists_keep_transport_small_and_selected_filter_reads_only_its_members() {
        let mut store = Store::memory().unwrap();
        let revision = store.roster_revision();
        for index in 1..20 {
            store
                .mutate_shortlist(Mutation::Create {
                    roster_revision: revision.clone(),
                    name: format!("List {index}"),
                })
                .unwrap();
        }
        let names = shortlist_files::names(&store.connection, &store.workspace_scope).unwrap();
        let player = store.snapshot().players[0].clone();
        let transaction = store.connection.transaction().unwrap();
        for (id, _) in &names {
            transaction.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4999) INSERT INTO scout_entries(list_id,player_id,name) SELECT ?,900000+i,printf('%096d',i) FROM n",[id]).unwrap();
            transaction
                .execute(
                    "INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,?,?)",
                    params![id, player.id, player.name],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
        let selected = names[0].0;
        let workspace = store
            .shortlist_workspace(WorkspaceRequest {
                roster_revision: revision.clone(),
                list_id: Some(selected),
                offset: Some(4975),
                player_id: Some(player.id),
            })
            .unwrap();
        assert_eq!(workspace.lists.len(), 20);
        assert!(workspace
            .lists
            .iter()
            .all(|list| list.total == 5000 && list.available == 1));
        assert_eq!(workspace.page.as_ref().unwrap().entries.len(), 25);
        assert!(
            workspace
                .selected_player_membership
                .as_ref()
                .unwrap()
                .listed
        );
        assert!(serde_json::to_vec(&workspace).unwrap().len() < 32 * 1024);
        assert!(
            serde_json::to_vec(&store.shortlists().unwrap())
                .unwrap()
                .len()
                > crate::bridge::MAX_RESPONSE
        );
        // A corrupt member in another list must not be read by this filter.
        store.connection.execute("UPDATE scout_entries SET name=zeroblob(1048576) WHERE list_id=? AND player_id=900001",[names[1].0]).unwrap();
        let page = store
            .players(crate::scouting::PlayerQuery {
                list_id: Some(selected),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.players[0].id, player.id);
    }
    #[test]
    fn local_mutation_ack_has_no_nested_member_payload_and_full_files_keep_their_own_budget() {
        let mut store = Store::memory().unwrap();
        let revision = store.roster_revision();
        let ack = store
            .mutate_shortlist(Mutation::Create {
                roster_revision: revision.clone(),
                name: "Large own file".into(),
            })
            .unwrap();
        let id = ack.selected_list_id.unwrap();
        assert!(serde_json::to_value(&ack).unwrap().get("lists").is_none());
        assert!(serde_json::to_vec(&ack).unwrap().len() < 512);
        store.connection.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<5000) INSERT INTO scout_entries(list_id,player_id,name) SELECT ?,800000+i,printf('Reference %d',i) FROM n",[id]).unwrap();
        assert!(store
            .shortlist_json(&ListAccess {
                roster_revision: revision.clone(),
                list_id: id
            })
            .is_err());
        let (_, entries) =
            shortlist_files::references(&store.connection, &store.workspace_scope, id).unwrap();
        let json=serde_json::json!({"schemaVersion":1,"kind":"fmAssistantShortlist","name":"Full","entries":entries}).to_string();
        assert!(json.len() > shortlist_files::MAX_PORTABLE_BYTES);
        assert!(shortlist_files::parse_limited(&json, MAX_FILE_BYTES, MAX_LIST_ENTRIES).is_ok());
        assert!(shortlist_files::parse_portable(&json).is_err());
        assert!(store
            .shortlist_workspace(WorkspaceRequest {
                roster_revision: "stale".into(),
                list_id: Some(id),
                offset: Some(0),
                player_id: None
            })
            .is_err());
        assert!(store
            .mutate_shortlist(Mutation::FileImport {
                roster_revision: revision,
                name: "Denied".into(),
                file_name: "../outside.json".into(),
                sha256: "a".repeat(64),
                matched_only: false
            })
            .is_err());
    }
}
