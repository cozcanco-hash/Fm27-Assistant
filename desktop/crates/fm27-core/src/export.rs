//! Bounded spreadsheet export of the committed snapshot, including unknowns.
use crate::{
    model::{Foot, ATTRIBUTES, HIDDEN_ATTRIBUTES},
    Error, Result, Snapshot, Source, Store,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_EXPORT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ROSTER_EXPORT_COLUMNS: usize =
    20 + ATTRIBUTES.len() + HIDDEN_ATTRIBUTES.len() + crate::preferred_moves::FIELDS.len();

pub struct SavedExport {
    pub file_name: String,
    pub location: &'static str,
}

/// The panel cannot supply a destination. Export only its currently projected
/// observation to a new private file in this user's Downloads directory.
pub fn save_roster_csv(snapshot: &Snapshot) -> Result<SavedExport> {
    save_roster_csv_selected(snapshot, None, None)
}
pub fn save_roster_csv_selected(
    snapshot: &Snapshot,
    columns: Option<&[String]>,
    players: Option<&[u32]>,
) -> Result<SavedExport> {
    save_bytes(
        "Kadro",
        "csv",
        &roster_csv_selected(snapshot, columns, players)?,
    )
}
pub(crate) fn save_bytes(kind: &str, extension: &str, bytes: &[u8]) -> Result<SavedExport> {
    use std::{fs::OpenOptions, io::Write, path::PathBuf};
    if bytes.len() > MAX_EXPORT_BYTES {
        return Err(Error::Invalid("Dışa aktarma 8 MB sınırını aşıyor.".into()));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| Error::Invalid("İndirilenler klasörü bulunamadı.".into()))?;
    let directory = home.join("Downloads");
    if !directory.is_dir() {
        return Err(Error::Invalid("İndirilenler klasörü bulunamadı.".into()));
    }
    let mut random = [0u8; 8];
    getrandom::fill(&mut random)
        .map_err(|_| Error::Invalid("Dışa aktarma kimliği oluşturulamadı.".into()))?;
    let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    let file_name = format!(
        "FM27-{kind}-{}-{suffix}.{extension}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S")
    );
    let path = directory.join(&file_name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|_| Error::Invalid("Yeni dışa aktarma dosyası oluşturulamadı.".into()))?;
    if file.write_all(bytes).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        // Only this attempt's successfully created unique file is removed.
        let _ = std::fs::remove_file(path);
        return Err(Error::Invalid(
            "Dışa aktarma dosyası tamamen kaydedilemedi.".into(),
        ));
    }
    Ok(SavedExport {
        file_name,
        location: "İndirilenler",
    })
}

/// RFC 4180 cells, with text treated literally by spreadsheet applications.
fn cell(value: &str) -> String {
    let formula = value.trim_start().starts_with(['=', '+', '-', '@']);
    format!(
        "\"{}{}\"",
        if formula { "'" } else { "" },
        value.replace('"', "\"\"")
    )
}

fn append_row(output: &mut String, values: impl IntoIterator<Item = String>) -> Result<()> {
    let row = values
        .into_iter()
        .map(|value| cell(&value))
        .collect::<Vec<_>>()
        .join(",");
    if output.len() + row.len() + 2 > MAX_EXPORT_BYTES {
        return Err(Error::Invalid("CSV dosyası 8 MB sınırını aşıyor.".into()));
    }
    output.push_str(&row);
    output.push_str("\r\n");
    Ok(())
}

fn observed(value: Option<impl ToString>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

/// Export only observed values. A CSV's source column describes its snapshot;
/// exporting a file never creates a live connection or a new live admission.
pub fn roster_csv(snapshot: &Snapshot) -> Result<Vec<u8>> {
    roster_csv_selected(snapshot, None, None)
}
fn headers() -> Vec<String> {
    let mut headers = [
        "id",
        "name",
        "club",
        "season",
        "gameDate",
        "capturedAt",
        "source",
        "age",
        "positions",
        "foot",
        "condition",
        "morale",
        "form",
        "minutes",
        "injured",
        "currentAbility",
        "potentialAbility",
    ]
    .map(str::to_owned)
    .to_vec();
    headers.extend(ATTRIBUTES.iter().map(|key| format!("attributes.{key}")));
    headers.extend(
        HIDDEN_ATTRIBUTES
            .iter()
            .map(|key| format!("hiddenAttributes.{key}")),
    );
    headers.extend(
        [
            "contract.wageDisplay",
            "contract.endDateDisplay",
            "contract.timeRemainingDisplay",
        ]
        .map(str::to_owned),
    );
    headers.extend(
        crate::preferred_moves::FIELDS
            .iter()
            .map(|entry| format!("preferredMoves.{}", entry.field.name())),
    );
    headers
}
pub fn private_column(key: &str) -> bool {
    matches!(key, "currentAbility" | "potentialAbility")
        || key.starts_with("hiddenAttributes.")
        || key.strip_prefix("preferredMoves.").is_some_and(|field| {
            crate::preferred_moves::FIELDS
                .iter()
                .any(|entry| entry.field.name() == field && entry.requires_hidden_information)
        })
}
#[derive(Serialize)]
pub struct ExportColumn {
    pub key: String,
    pub label: String,
    pub private: bool,
}
pub fn column_options(hidden: bool) -> Vec<ExportColumn> {
    headers()
        .into_iter()
        .filter(|key| hidden || !private_column(key))
        .map(|key| {
            let label = match key.as_str() {
                "id" => "Oyuncu kimliği",
                "name" => "Oyuncu adı",
                "club" => "Kulüp",
                "season" => "Sezon",
                "gameDate" => "Oyun tarihi",
                "capturedAt" => "Okuma zamanı",
                "source" => "Veri kaynağı",
                "age" => "Yaş",
                "positions" => "Pozisyonlar",
                "foot" => "Tercih edilen ayak",
                "condition" => "Kondisyon",
                "morale" => "Moral",
                "form" => "Form",
                "minutes" => "Oynanan dakika",
                "injured" => "Sakatlık gözlemi",
                "currentAbility" => "CA",
                "potentialAbility" => "PA",
                "contract.wageDisplay" => "Oyundaki maaş gösterimi",
                "contract.endDateDisplay" => "Oyundaki sözleşme bitiş gösterimi",
                "contract.timeRemainingDisplay" => "Oyundaki kalan sözleşme süresi",
                _ => key
                    .strip_prefix("preferredMoves.")
                    .and_then(|field| {
                        crate::preferred_moves::FIELDS
                            .iter()
                            .find(|entry| entry.field.name() == field)
                    })
                    .map(|entry| entry.label)
                    .or_else(|| {
                        crate::model::attribute_label(
                            key.strip_prefix("attributes.")
                                .or_else(|| key.strip_prefix("hiddenAttributes."))
                                .unwrap_or(&key),
                        )
                    })
                    .unwrap_or("Gözlenen değer"),
            }
            .to_owned();
            ExportColumn {
                private: private_column(&key),
                key,
                label,
            }
        })
        .collect()
}
pub fn roster_csv_selected(
    snapshot: &Snapshot,
    columns: Option<&[String]>,
    players: Option<&[u32]>,
) -> Result<Vec<u8>> {
    snapshot.validate()?;
    let mut output = String::from("\u{feff}"); // UTF-8 BOM for spreadsheet readers.
    let headers = headers();
    let indices = if let Some(columns) = columns {
        if columns.is_empty() || columns.len() > headers.len() {
            return Err(Error::Invalid(
                "Dışa aktarma için en az bir farklı sütun seç.".into(),
            ));
        }
        let mut seen = HashSet::new();
        columns
            .iter()
            .map(|key| {
                if !seen.insert(key) {
                    return Err(Error::Invalid(
                        "Aynı dışa aktarma sütunu iki kez seçilemez.".into(),
                    ));
                }
                headers
                    .iter()
                    .position(|column| column == key)
                    .ok_or_else(|| Error::Invalid("Dışa aktarma sütunu desteklenmiyor.".into()))
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        (0..headers.len()).collect()
    };
    let selected = players
        .map(|players| {
            let selected: HashSet<_> = players.iter().copied().collect();
            if players.is_empty()
                || players.len() > crate::model::MAX_PLAYERS
                || selected.len() != players.len()
                || selected
                    .iter()
                    .any(|id| !snapshot.players.iter().any(|player| player.id == *id))
            {
                return Err(Error::Invalid(
                    "Dışa aktarma oyuncuları güncel kadrodan farklı kimlikler olmalı.".into(),
                ));
            }
            Ok(selected)
        })
        .transpose()?;
    append_row(
        &mut output,
        indices.iter().map(|index| headers[*index].clone()),
    )?;
    let source = match snapshot.source {
        Source::Demo => "demo",
        Source::Manual => "manual",
        Source::Live => "live",
    };
    for player in &snapshot.players {
        if selected
            .as_ref()
            .is_some_and(|selected| !selected.contains(&player.id))
        {
            continue;
        }
        let positions = player
            .positions
            .iter()
            .map(|position| format!("{position:?}"))
            .collect::<Vec<_>>()
            .join("/");
        let foot = player.foot.map(|foot| match foot {
            Foot::Left => "left",
            Foot::Right => "right",
            Foot::Both => "both",
        });
        let mut values = vec![
            player.id.to_string(),
            player.name.clone(),
            snapshot.club.clone(),
            snapshot.season.clone(),
            snapshot.game_date.clone().unwrap_or_default(),
            snapshot.captured_at.clone(),
            source.to_owned(),
            observed(player.age),
            positions,
            observed(foot),
            observed(player.condition),
            observed(player.morale),
            observed(player.form),
            observed(player.minutes),
            observed(player.injured),
            observed(player.current_ability),
            observed(player.potential_ability),
        ];
        values.extend(
            ATTRIBUTES
                .iter()
                .map(|key| observed(player.attributes.get(*key))),
        );
        values.extend(
            HIDDEN_ATTRIBUTES
                .iter()
                .map(|key| observed(player.hidden_attributes.get(*key))),
        );
        values.extend([
            player
                .contract
                .as_ref()
                .and_then(|value| value.wage_display.clone())
                .unwrap_or_default(),
            player
                .contract
                .as_ref()
                .and_then(|value| value.end_date_display.clone())
                .unwrap_or_default(),
            player
                .contract
                .as_ref()
                .and_then(|value| value.time_remaining_display.clone())
                .unwrap_or_default(),
        ]);
        values.extend(
            crate::preferred_moves::FIELDS
                .iter()
                .map(|entry| observed(player.preferred_moves.get(entry.field.name()))),
        );
        append_row(
            &mut output,
            indices.iter().map(|index| values[*index].clone()),
        )?;
    }
    Ok(output.into_bytes())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RosterExportRequest {
    pub roster_revision: String,
    pub columns: Option<Vec<String>>,
    pub player_ids: Option<Vec<u32>>,
}
impl Store {
    fn conversation_json_with_count(&self, scope: &str) -> Result<(Vec<u8>, usize)> {
        self.require_current_observation()?;
        if scope != self.conversation_scope() {
            return Err(Error::Invalid(
                "Konuşma veya bilgi tercihleri değişti. Güncel sohbeti aç.".into(),
            ));
        }
        let messages = self.conversation()?;
        let count = messages.len();
        let rows:Vec<_>=messages.into_iter().map(|message|serde_json::json!({"role":message.role,"text":message.text,"state":message.state,"client":message.client,"purpose":message.purpose})).collect();
        let snapshot = self.snapshot();
        let bytes = serde_json::to_vec_pretty(
            &serde_json::json!({"schemaVersion":1,"kind":"fmAssistantConversation","club":snapshot.club,
            "source":snapshot.source,"season":snapshot.season,"gameDate":snapshot.game_date,"capturedAt":snapshot.captured_at,
            "hiddenInformation":self.hidden_information_enabled(),"messages":rows}),
        )?;
        if bytes.len() > MAX_EXPORT_BYTES {
            return Err(Error::Invalid(
                "Konuşma dışa aktarma boyut sınırını aşıyor.".into(),
            ));
        }
        Ok((bytes, count))
    }
    pub fn conversation_json(&self, scope: &str) -> Result<Vec<u8>> {
        self.conversation_json_with_count(scope)
            .map(|(bytes, _)| bytes)
    }
    pub fn save_conversation_json(&self, scope: &str) -> Result<(SavedExport, usize)> {
        let (bytes, count) = self.conversation_json_with_count(scope)?;
        Ok((save_bytes("Sohbet", "json", &bytes)?, count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spreadsheet_text_is_literal_and_quotes_cannot_create_a_new_cell() {
        assert_eq!(cell("Name, \"quoted\""), "\"Name, \"\"quoted\"\"\"");
        assert_eq!(
            cell("  =HYPERLINK(\"url\")"),
            "\"'  =HYPERLINK(\"\"url\"\")\""
        );
        assert_eq!(cell("+SUM(A1)"), "\"'+SUM(A1)\"");
        assert_eq!(cell("normal-name"), "\"normal-name\"");
    }
    #[test]
    fn export_preserves_missing_values_and_rejects_oversized_output() {
        let mut snapshot = crate::demo_snapshot();
        snapshot.players.truncate(1);
        let player = &mut snapshot.players[0];
        player.name = "Test, \"quoted\"".into();
        player.age = None;
        player.morale = None;
        player.attributes.clear();
        player.hidden_attributes.clear();
        let csv = String::from_utf8(roster_csv(&snapshot).unwrap()).unwrap();
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("\"Test, \"\"quoted\"\"\""));
        assert!(csv.contains("\"attributes.throwing\""));
        assert!(csv.ends_with("\"\"\r\n"));
        assert_eq!(snapshot.players[0].age, None);
        let mut full = "x".repeat(MAX_EXPORT_BYTES - 3);
        assert!(append_row(&mut full, ["overflow".to_owned()]).is_err());
        assert_eq!(full.len(), MAX_EXPORT_BYTES - 3);
    }

    #[test]
    fn selected_columns_and_players_are_exact_closed_and_keep_unknowns_blank() {
        let mut snapshot = crate::demo_snapshot();
        let id = snapshot.players[0].id;
        snapshot.players[0].condition = None;
        let columns = vec!["name".into(), "id".into(), "condition".into()];
        let csv =
            String::from_utf8(roster_csv_selected(&snapshot, Some(&columns), Some(&[id])).unwrap())
                .unwrap();
        let lines: Vec<_> = csv.split("\r\n").collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "\u{feff}\"name\",\"id\",\"condition\"");
        assert!(lines[1].ends_with(&format!(",\"{id}\",\"\"")));
        assert!(!csv.contains("currentAbility"));
        assert!(roster_csv_selected(&snapshot, Some(&[]), None).is_err());
        assert!(
            roster_csv_selected(&snapshot, Some(&["name".into(), "name".into()]), None).is_err()
        );
        assert!(roster_csv_selected(&snapshot, Some(&["nativeAddress".into()]), None).is_err());
        assert!(roster_csv_selected(&snapshot, None, Some(&[id, id])).is_err());
        assert!(roster_csv_selected(&snapshot, None, Some(&[u32::MAX])).is_err());
        assert_eq!(headers().len(), MAX_ROSTER_EXPORT_COLUMNS);
        assert_eq!(column_options(true).len(), MAX_ROSTER_EXPORT_COLUMNS);
        assert!(column_options(false).iter().all(|column| !column.private));
        assert!(column_options(true)
            .iter()
            .any(|column| column.key == "attributes.passing" && column.label == "Pas"));
    }

    #[test]
    fn conversation_json_stays_in_current_mode_and_omits_transport_authority() {
        use crate::{conversation::Client, policy::WorkspacePolicyChange};
        let mut store = Store::memory().unwrap();
        // A game disconnect invalidates live observations, not offline demo data.
        let mut snapshot = store.snapshot().clone();
        snapshot.source = crate::Source::Live;
        store.replace(snapshot).unwrap();
        let public = store.conversation_scope();
        let turn = store
            .begin_conversation_turn("Kadro raporu", Client::Game)
            .unwrap();
        store
            .finish_conversation_turn(&public, turn, "Gözlenen rapor", "complete")
            .unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: true,
            })
            .unwrap();
        let hidden = store.conversation_scope();
        let turn = store
            .begin_conversation_turn("Özel CA raporu", Client::Game)
            .unwrap();
        store
            .finish_conversation_turn(&hidden, turn, "Gizli değer 199", "complete")
            .unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: false,
                hidden_information: false,
            })
            .unwrap();
        assert!(store.conversation_json(&hidden).is_err());
        let value: serde_json::Value =
            serde_json::from_slice(&store.conversation_json(&public).unwrap()).unwrap();
        assert_eq!(value["messages"].as_array().unwrap().len(), 2);
        assert_eq!(value["messages"][1]["text"], "Gözlenen rapor");
        assert_eq!(value["hiddenInformation"], false);
        for key in [
            "scope",
            "sessionId",
            "token",
            "nativeContextId",
            "discoveryPath",
            "configuration",
        ] {
            assert!(value.get(key).is_none());
        }
        assert!(!value.to_string().contains("Gizli değer 199"));
        store.mark_observation_unavailable().unwrap();
        assert!(store.conversation_json(&public).is_err());
    }
}
