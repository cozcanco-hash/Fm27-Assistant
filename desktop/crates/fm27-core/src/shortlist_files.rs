//! Assistant-owned lists only. Portable files carry references, never live
//! provenance, game values, editor capabilities or arbitrary destinations.
use crate::{scouting::Shortlist, Error, Result, Store};
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_PORTABLE_BYTES: usize = 7 * 1024;
pub const MAX_PORTABLE_ENTRIES: usize = 128;
pub const MAX_LISTS: usize = 20;
pub const MAX_LIST_ENTRIES: usize = 5_000;
pub const MAX_FILE_BYTES: usize = 3 * 1024 * 1024;

fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
pub(crate) fn list_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 240
        || name.chars().count() > 60
        || name.chars().any(char::is_control)
    {
        return Err(invalid(
            "Liste adı 1–60 karakter olmalı; satır sonu içeremez.",
        ));
    }
    Ok(name.into())
}
pub(crate) fn reference_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 400
        && name.chars().count() <= 100
        && !name.chars().any(char::is_control)
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PortableEntry {
    pub player_id: u32,
    pub name: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PortableShortlist {
    schema_version: u8,
    kind: String,
    pub(crate) name: String,
    pub(crate) entries: Vec<PortableEntry>,
}
pub(crate) fn parse_portable(json: &str) -> Result<PortableShortlist> {
    parse_limited(json, MAX_PORTABLE_BYTES, MAX_PORTABLE_ENTRIES)
}
pub(crate) fn parse_limited(
    json: &str,
    max_bytes: usize,
    max_entries: usize,
) -> Result<PortableShortlist> {
    if json.len() > max_bytes {
        return Err(invalid(
            "Liste JSON’u seçilen alma yönteminin boyut sınırını aşıyor.",
        ));
    }
    let mut file: PortableShortlist = serde_json::from_str(json).map_err(|_| {
        invalid("Bu dosya Asistan liste JSON biçiminde değil. Yalnız desteklenen alanları kullan.")
    })?;
    file.name = list_name(&file.name)?;
    if file.schema_version != 1
        || file.kind != "fmAssistantShortlist"
        || file.entries.len() > max_entries
    {
        return Err(invalid(
            "Liste JSON’unun biçimi veya üye sayısı bu alma yöntemine uygun değil.",
        ));
    }
    let mut ids = HashSet::new();
    if file.entries.iter().any(|entry| {
        entry.player_id == 0 || !ids.insert(entry.player_id) || !reference_name(&entry.name)
    }) {
        return Err(invalid(
            "Liste JSON’unda farklı pozitif oyuncu kimlikleri ve geçerli adlar olmalı.",
        ));
    }
    Ok(file)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RenameRequest {
    pub roster_revision: String,
    pub list_id: i64,
    pub name: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListAccess {
    pub roster_revision: String,
    pub list_id: i64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewRequest {
    pub roster_revision: String,
    pub json: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportRequest {
    pub roster_revision: String,
    pub name: String,
    pub json: String,
    pub matched_only: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListChange {
    pub selected_list_id: i64,
    pub lists: Vec<Shortlist>,
}
#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum MatchState {
    Matched,
    Absent,
    NameMismatch,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    pub player_id: u32,
    pub source_name: String,
    pub state: MatchState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_name: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub scope: &'static str,
    pub roster_revision: String,
    pub name: String,
    pub total: usize,
    pub matched: usize,
    pub absent: usize,
    pub name_mismatch: usize,
    pub items: Vec<PreviewRow>,
    pub can_import: bool,
    pub requires_matched_only_confirmation: bool,
    pub max_bytes: usize,
    pub max_entries: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListExport {
    pub file_name: String,
    pub location: &'static str,
    pub entry_count: usize,
}

pub(crate) fn names(connection: &Connection, scope: &str) -> Result<Vec<(i64, String)>> {
    let mut statement=connection.prepare("SELECT id,CASE WHEN length(CAST(name AS BLOB))<=240 THEN name ELSE NULL END FROM scout_lists WHERE scope=? ORDER BY id LIMIT 21")?;
    let rows = statement.query_map([scope], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    let mut result = Vec::new();
    for row in rows {
        let (id, name) = row?;
        let name = name.ok_or_else(|| invalid("Kayıtlı liste adı boyut sınırını aşıyor."))?;
        if id <= 0 || list_name(&name)? != name {
            return Err(invalid("Kayıtlı liste kimliği veya adı geçersiz."));
        }
        result.push((id, name));
    }
    if result.len() > MAX_LISTS {
        return Err(invalid("Kayıtlı liste sayısı 20 sınırını aşıyor."));
    }
    Ok(result)
}
pub(crate) fn destination(
    connection: &Connection,
    scope: &str,
    name: &str,
    except: Option<i64>,
) -> Result<()> {
    let lists = names(connection, scope)?;
    if except.is_none() && lists.len() >= MAX_LISTS {
        return Err(invalid("En fazla 20 liste oluşturabilirsin."));
    }
    if lists
        .iter()
        .any(|(id, existing)| Some(*id) != except && existing.to_lowercase() == name.to_lowercase())
    {
        return Err(invalid(
            "Bu çalışma alanında aynı adlı bir liste var. Farklı bir ad seç.",
        ));
    }
    Ok(())
}
pub(crate) fn references(
    connection: &Connection,
    scope: &str,
    id: i64,
) -> Result<(String, Vec<PortableEntry>)> {
    // Scope/name and members must describe one SQLite snapshot. Mutation
    // callers already hold their Immediate transaction; read callers pin one.
    let _read_snapshot = if connection.is_autocommit() {
        Some(connection.unchecked_transaction()?)
    } else {
        None
    };
    let name = names(connection, scope)?
        .into_iter()
        .find(|(found, _)| *found == id)
        .map(|(_, name)| name)
        .ok_or_else(|| invalid("Liste bu çalışma alanında bulunamadı."))?;
    let mut statement=connection.prepare("SELECT player_id,CASE WHEN length(CAST(name AS BLOB))<=400 THEN name ELSE NULL END FROM scout_entries WHERE list_id=? ORDER BY name,player_id LIMIT 5001")?;
    let rows = statement.query_map([id], |row| {
        Ok((row.get::<_, u32>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    let mut entries = Vec::new();
    for row in rows {
        let (player_id, name) = row?;
        let name = name.ok_or_else(|| invalid("Kayıtlı oyuncu adı boyut sınırını aşıyor."))?;
        if player_id == 0 || !reference_name(&name) {
            return Err(invalid("Kayıtlı liste üyesi geçersiz."));
        }
        entries.push(PortableEntry { player_id, name });
    }
    if entries.len() > MAX_LIST_ENTRIES {
        return Err(invalid("Liste en fazla 5.000 üye içerebilir."));
    }
    Ok((name, entries))
}
impl Store {
    pub(crate) fn require_shortlist_revision(&self, revision: &str) -> Result<()> {
        self.require_current_observation()?;
        if revision != self.roster_revision() {
            return Err(invalid(
                "Kadro değişti. Liste işlemini güncel kadroda yeniden hazırla.",
            ));
        }
        Ok(())
    }
    pub fn rename_shortlist(&mut self, request: RenameRequest) -> Result<ListChange> {
        let id = self.rename_shortlist_id(request)?;
        Ok(ListChange {
            selected_list_id: id,
            lists: self.shortlists()?,
        })
    }
    pub(crate) fn rename_shortlist_id(&mut self, request: RenameRequest) -> Result<i64> {
        self.require_shortlist_revision(&request.roster_revision)?;
        let name = list_name(&request.name)?;
        let scope = self.workspace_scope.clone();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !names(&transaction, &scope)?
            .iter()
            .any(|(id, _)| *id == request.list_id)
        {
            return Err(invalid("Liste bu çalışma alanında bulunamadı."));
        }
        destination(&transaction, &scope, &name, Some(request.list_id))?;
        transaction.execute(
            "UPDATE scout_lists SET name=? WHERE scope=? AND id=?",
            params![name, scope, request.list_id],
        )?;
        transaction.commit()?;
        Ok(request.list_id)
    }
    pub fn duplicate_shortlist(&mut self, request: RenameRequest) -> Result<ListChange> {
        let id = self.duplicate_shortlist_id(request)?;
        Ok(ListChange {
            selected_list_id: id,
            lists: self.shortlists()?,
        })
    }
    pub(crate) fn duplicate_shortlist_id(&mut self, request: RenameRequest) -> Result<i64> {
        self.require_shortlist_revision(&request.roster_revision)?;
        let name = list_name(&request.name)?;
        let scope = self.workspace_scope.clone();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, entries) = references(&transaction, &scope, request.list_id)?;
        destination(&transaction, &scope, &name, None)?;
        transaction.execute(
            "INSERT INTO scout_lists(scope,name) VALUES (?,?)",
            params![scope, name],
        )?;
        let id = transaction.last_insert_rowid();
        for entry in entries {
            transaction.execute(
                "INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,?,?)",
                params![id, entry.player_id, entry.name],
            )?;
        }
        transaction.commit()?;
        Ok(id)
    }
    pub(crate) fn preview_portable(&self, file: &PortableShortlist) -> ImportPreview {
        let current: HashMap<_, _> = self
            .snapshot()
            .players
            .iter()
            .map(|player| (player.id, player.name.as_str()))
            .collect();
        let items: Vec<_> = file
            .entries
            .iter()
            .map(|entry| {
                let name = current.get(&entry.player_id).copied();
                PreviewRow {
                    player_id: entry.player_id,
                    source_name: entry.name.clone(),
                    state: match name {
                        None => MatchState::Absent,
                        Some(name) if name == entry.name => MatchState::Matched,
                        Some(_) => MatchState::NameMismatch,
                    },
                    current_name: name.map(str::to_owned),
                }
            })
            .collect();
        let matched = items
            .iter()
            .filter(|row| row.state == MatchState::Matched)
            .count();
        let absent = items
            .iter()
            .filter(|row| row.state == MatchState::Absent)
            .count();
        let name_mismatch = items
            .iter()
            .filter(|row| row.state == MatchState::NameMismatch)
            .count();
        ImportPreview {
            scope: "currentRoster",
            roster_revision: self.roster_revision(),
            name: file.name.clone(),
            total: items.len(),
            matched,
            absent,
            name_mismatch,
            items,
            can_import: matched > 0,
            requires_matched_only_confirmation: true,
            max_bytes: MAX_PORTABLE_BYTES,
            max_entries: MAX_PORTABLE_ENTRIES,
        }
    }
    pub fn preview_shortlist_import(&self, request: PreviewRequest) -> Result<ImportPreview> {
        self.require_shortlist_revision(&request.roster_revision)?;
        Ok(self.preview_portable(&parse_portable(&request.json)?))
    }
    pub fn import_shortlist(&mut self, request: ImportRequest) -> Result<ListChange> {
        let id = self.import_shortlist_id(request)?;
        Ok(ListChange {
            selected_list_id: id,
            lists: self.shortlists()?,
        })
    }
    pub(crate) fn import_shortlist_id(&mut self, request: ImportRequest) -> Result<i64> {
        self.require_shortlist_revision(&request.roster_revision)?;
        if !request.matched_only {
            return Err(invalid(
                "Yalnız tam eşleşen üyelerin alınacağını açıkça onayla.",
            ));
        }
        let file = parse_portable(&request.json)?;
        self.import_entries_id(&request.name, &file)
    }
    pub(crate) fn import_entries_id(
        &mut self,
        name: &str,
        file: &PortableShortlist,
    ) -> Result<i64> {
        self.require_current_observation()?;
        let preview = self.preview_portable(file);
        if !preview.can_import {
            return Err(invalid(
                "Güncel kadroda kimlik ve adı birlikte eşleşen üye yok. Liste oluşturulmadı.",
            ));
        }
        let name = list_name(name)?;
        let scope = self.workspace_scope.clone();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        destination(&transaction, &scope, &name, None)?;
        transaction.execute(
            "INSERT INTO scout_lists(scope,name) VALUES (?,?)",
            params![scope, name],
        )?;
        let id = transaction.last_insert_rowid();
        for row in preview
            .items
            .into_iter()
            .filter(|row| row.state == MatchState::Matched)
        {
            let actual = row
                .current_name
                .ok_or_else(|| invalid("Eşleşen oyuncu adı doğrulanamadı."))?;
            transaction.execute(
                "INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,?,?)",
                params![id, row.player_id, actual],
            )?;
        }
        transaction.commit()?;
        Ok(id)
    }
    fn shortlist_json_with_count(&self, access: &ListAccess) -> Result<(Vec<u8>, usize)> {
        self.shortlist_json_limited(access, true)
    }
    fn shortlist_json_limited(
        &self,
        access: &ListAccess,
        portable: bool,
    ) -> Result<(Vec<u8>, usize)> {
        self.require_shortlist_revision(&access.roster_revision)?;
        let (name, entries) = references(&self.connection, &self.workspace_scope, access.list_id)?;
        if portable && entries.len() > MAX_PORTABLE_ENTRIES {
            return Err(invalid("Taşınabilir Asistan JSON’u en fazla 128 üye içerebilir. Bu liste yerel olarak kullanılmaya devam eder."));
        }
        let count = entries.len();
        let file = PortableShortlist {
            schema_version: 1,
            kind: "fmAssistantShortlist".into(),
            name,
            entries,
        };
        // Formatting whitespace must not consume the portable roundtrip budget.
        let bytes = serde_json::to_vec(&file)?;
        if bytes.len()
            > if portable {
                MAX_PORTABLE_BYTES
            } else {
                MAX_FILE_BYTES
            }
        {
            return Err(invalid("Bu listenin taşınabilir JSON’u 7 KiB sınırını aşıyor. Daha küçük bir liste oluştur."));
        }
        Ok((bytes, count))
    }
    pub fn shortlist_json(&self, access: &ListAccess) -> Result<Vec<u8>> {
        self.shortlist_json_with_count(access)
            .map(|(bytes, _)| bytes)
    }
    pub fn save_shortlist_json(&self, access: ListAccess) -> Result<ListExport> {
        let (bytes, count) = self.shortlist_json_limited(&access, false)?;
        let saved = crate::export::save_bytes("Liste", "json", &bytes)?;
        Ok(ListExport {
            file_name: saved.file_name,
            location: saved.location,
            entry_count: count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn list(store: &mut Store, name: &str) -> i64 {
        store
            .create_shortlist(name)
            .unwrap()
            .into_iter()
            .find(|list| list.name == name)
            .unwrap()
            .id
    }
    #[test]
    fn near_limit_compact_import_roundtrips_without_pretty_whitespace_or_count_reparse() {
        let mut store = Store::memory().unwrap();
        let base = store.snapshot().players[0].clone();
        let mut chosen = None;
        for width in 1..=80 {
            let players: Vec<_> = (1..=MAX_PORTABLE_ENTRIES as u32)
                .map(|id| {
                    let mut player = base.clone();
                    player.id = id;
                    player.name = format!("{id:03} {}", "p".repeat(width));
                    player
                })
                .collect();
            let file = PortableShortlist {
                schema_version: 1,
                kind: "fmAssistantShortlist".into(),
                name: "Near limit".into(),
                entries: players
                    .iter()
                    .map(|player| PortableEntry {
                        player_id: player.id,
                        name: player.name.clone(),
                    })
                    .collect(),
            };
            let bytes = serde_json::to_vec(&file).unwrap();
            if bytes.len() > MAX_PORTABLE_BYTES {
                break;
            }
            chosen = Some((players, String::from_utf8(bytes).unwrap()));
        }
        let (players, json) = chosen.unwrap();
        assert!(json.len() > MAX_PORTABLE_BYTES - 256);
        assert!(
            serde_json::to_vec_pretty(&parse_portable(&json).unwrap())
                .unwrap()
                .len()
                > MAX_PORTABLE_BYTES
        );
        let mut snapshot = store.snapshot().clone();
        snapshot.players = players;
        store.replace(snapshot).unwrap();
        let revision = store.roster_revision();
        let preview = store
            .preview_shortlist_import(PreviewRequest {
                roster_revision: revision.clone(),
                json: json.clone(),
            })
            .unwrap();
        assert_eq!(preview.matched, MAX_PORTABLE_ENTRIES);
        let imported = store
            .import_shortlist(ImportRequest {
                roster_revision: revision.clone(),
                name: "Near limit".into(),
                json: json.clone(),
                matched_only: true,
            })
            .unwrap();
        let access = ListAccess {
            roster_revision: revision,
            list_id: imported.selected_list_id,
        };
        let (bytes, count) = store.shortlist_json_with_count(&access).unwrap();
        assert_eq!(count, MAX_PORTABLE_ENTRIES);
        assert_eq!(bytes, json.as_bytes());
        assert_eq!(store.shortlist_json(&access).unwrap(), bytes);
        assert_eq!(
            parse_portable(std::str::from_utf8(&bytes).unwrap())
                .unwrap()
                .entries
                .len(),
            count
        );
    }
    #[test]
    fn rename_and_duplicate_are_scoped_transactional_and_preserve_unavailable_references() {
        let mut store = Store::memory().unwrap();
        let source = list(&mut store, "Kaynak");
        let player = store.snapshot().players[0].id;
        store.set_shortlisted(source, player, true).unwrap();
        store.connection.execute("INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,999999,'Eski referans')",[source]).unwrap();
        let revision = store.roster_revision();
        let change = store
            .duplicate_shortlist(RenameRequest {
                roster_revision: revision.clone(),
                list_id: source,
                name: "Kopya".into(),
            })
            .unwrap();
        let copied = change
            .lists
            .iter()
            .find(|list| list.id == change.selected_list_id)
            .unwrap();
        assert_eq!(copied.entries.len(), 2);
        assert!(copied
            .entries
            .iter()
            .any(|entry| entry.player_id == 999999 && !entry.available));
        assert!(store
            .rename_shortlist(RenameRequest {
                roster_revision: revision.clone(),
                list_id: source,
                name: "kopya".into()
            })
            .is_err());
        store
            .connection
            .execute(
                "INSERT INTO scout_lists(scope,name) VALUES ('different-world','Foreign')",
                [],
            )
            .unwrap();
        let foreign = store.connection.last_insert_rowid();
        assert!(store
            .rename_shortlist(RenameRequest {
                roster_revision: revision.clone(),
                list_id: foreign,
                name: "Denied".into()
            })
            .is_err());
        assert!(store
            .shortlist_json(&ListAccess {
                roster_revision: revision.clone(),
                list_id: foreign
            })
            .is_err());
        let renamed = store
            .rename_shortlist(RenameRequest {
                roster_revision: revision,
                list_id: source,
                name: "Yeni ad".into(),
            })
            .unwrap();
        assert_eq!(renamed.selected_list_id, source);
        assert!(renamed
            .lists
            .iter()
            .any(|list| list.id == source && list.name == "Yeni ad"));
    }
    #[test]
    fn portable_import_previews_and_requires_explicit_exact_current_matches() {
        let mut store = Store::memory().unwrap();
        let first = store.snapshot().players[0].clone();
        let second = store.snapshot().players[1].clone();
        let revision = store.roster_revision();
        let file=json!({"schemaVersion":1,"kind":"fmAssistantShortlist","name":"Taşınan","entries":[
            {"playerId":first.id,"name":first.name},{"playerId":second.id,"name":"Farklı ad"},{"playerId":999999,"name":"Dış referans"}]}).to_string();
        let count = store.shortlists().unwrap().len();
        let preview = store
            .preview_shortlist_import(PreviewRequest {
                roster_revision: revision.clone(),
                json: file.clone(),
            })
            .unwrap();
        assert_eq!(
            (preview.matched, preview.absent, preview.name_mismatch),
            (1, 1, 1)
        );
        assert_eq!(store.shortlists().unwrap().len(), count);
        assert!(store
            .import_shortlist(ImportRequest {
                roster_revision: revision.clone(),
                name: "Alınan".into(),
                json: file.clone(),
                matched_only: false
            })
            .is_err());
        let imported = store
            .import_shortlist(ImportRequest {
                roster_revision: revision.clone(),
                name: "Alınan".into(),
                json: file.clone(),
                matched_only: true,
            })
            .unwrap();
        let list = imported
            .lists
            .iter()
            .find(|list| list.id == imported.selected_list_id)
            .unwrap();
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].player_id, first.id);
        assert_eq!(list.entries[0].name, first.name);
        let bytes = store
            .shortlist_json(&ListAccess {
                roster_revision: revision.clone(),
                list_id: list.id,
            })
            .unwrap();
        assert!(bytes.len() <= MAX_PORTABLE_BYTES);
        let roundtrip = parse_portable(std::str::from_utf8(&bytes).unwrap()).unwrap();
        assert_eq!(roundtrip.entries.len(), 1);
        let mut snapshot = store.snapshot().clone();
        snapshot.players[0].name = "Changed actual name".into();
        store.replace(snapshot).unwrap();
        assert!(store
            .import_shortlist(ImportRequest {
                roster_revision: revision,
                name: "Stale".into(),
                json: file,
                matched_only: true
            })
            .is_err());
    }
    #[test]
    fn portable_files_reject_authority_unknown_members_empty_matches_and_asymmetric_caps() {
        let mut store = Store::memory().unwrap();
        let revision = store.roster_revision();
        let entry = json!({"playerId":999999,"name":"Absent"});
        let file=json!({"schemaVersion":1,"kind":"fmAssistantShortlist","name":"Test","entries":[entry.clone()]}).to_string();
        assert!(store
            .import_shortlist(ImportRequest {
                roster_revision: revision.clone(),
                name: "No matches".into(),
                json: file,
                matched_only: true
            })
            .is_err());
        for extra in [
            json!({"source":"live"}),
            json!({"nativeContextId":"fake"}),
            json!({"path":"/tmp/file"}),
        ] {
            let mut file =
                json!({"schemaVersion":1,"kind":"fmAssistantShortlist","name":"Test","entries":[]});
            file.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            assert!(parse_portable(&file.to_string()).is_err());
        }
        assert!(parse_portable(&json!({"schemaVersion":1,"kind":"fmAssistantShortlist","name":"Test","entries":[entry.clone(),entry]}).to_string()).is_err());
        assert!(parse_portable(&" ".repeat(MAX_PORTABLE_BYTES + 1)).is_err());
        assert!(parse_portable(&json!({"schemaVersion":1,"kind":{"fmAssistantShortlist":null},"name":"Test","entries":[]}).to_string()).is_err());
        let source = list(&mut store, "Too big portable");
        for index in 0..129u32 {
            store.connection.execute("INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,?,'Stored reference')",params![source,800000+index]).unwrap();
        }
        assert!(store
            .shortlist_json(&ListAccess {
                roster_revision: revision,
                list_id: source
            })
            .is_err());
        assert_eq!(
            store
                .shortlists()
                .unwrap()
                .iter()
                .find(|list| list.id == source)
                .unwrap()
                .entries
                .len(),
            129
        );
    }
    #[test]
    fn bounded_existing_reads_reject_oversized_stored_names_before_decoding() {
        let mut store = Store::memory().unwrap();
        let source = list(&mut store, "Guard");
        store.connection.execute("INSERT INTO scout_entries(list_id,player_id,name) VALUES (?,999999,zeroblob(1048576))",[source]).unwrap();
        assert!(store.shortlists().is_err());
        assert!(store
            .shortlist_json(&ListAccess {
                roster_revision: store.roster_revision(),
                list_id: source
            })
            .is_err());
    }
}
