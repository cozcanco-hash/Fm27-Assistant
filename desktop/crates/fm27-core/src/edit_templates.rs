//! Local edit intent, never a native plan or permission. Templates, cloning
//! and CSV only prepare a review; staging still needs fresh fixed-field native
//! inspections and Save still uses the existing durable batch/journal path.
use crate::{
    edits::{EditField, EditValue, OperationId},
    policy::hidden_field,
    Error, Player, Result, Store,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_TEMPLATE_VALUES: usize = crate::batch::MAX_BATCH_ITEMS;
const MAX_TEMPLATES: usize = 64;
const MAX_TEMPLATE_BODY: usize = 8192;
pub const MAX_PLAN_CSV: usize = 12 * 1024;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateValue {
    pub field: EditField,
    pub value: EditValue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditTemplate {
    pub id: OperationId,
    pub name: String,
    pub category: String,
    pub values: Vec<TemplateValue>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TemplateDraft {
    pub name: String,
    pub category: String,
    pub values: Vec<TemplateValue>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PlanObservation {
    Change,
    Unchanged,
    Unobserved,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlannedValue {
    pub player_id: u32,
    pub player_name: String,
    pub field: EditField,
    pub before: Option<EditValue>,
    pub after: EditValue,
    pub observation: PlanObservation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanPreview {
    pub roster_revision: String,
    pub policy_revision: u64,
    pub items: Vec<PlannedValue>,
    pub warnings: Vec<String>,
    pub requires_inspection: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuiltinPlan {
    FullCondition,
    PreserveHistory,
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TemplateCommand {
    List {
        roster_revision: String,
    },
    Save {
        roster_revision: String,
        id: Option<OperationId>,
        template: TemplateDraft,
    },
    Delete {
        roster_revision: String,
        id: OperationId,
    },
    Preview {
        roster_revision: String,
        id: OperationId,
        players: Vec<u32>,
    },
    Values {
        roster_revision: String,
        values: Vec<TemplateValue>,
        players: Vec<u32>,
    },
    Clone {
        roster_revision: String,
        source: u32,
        targets: Vec<u32>,
        fields: Vec<EditField>,
    },
    Builtin {
        roster_revision: String,
        kind: BuiltinPlan,
        players: Vec<u32>,
    },
    Csv {
        roster_revision: String,
        csv: String,
    },
}
impl TemplateCommand {
    pub fn execute(self, store: &mut Store) -> Result<serde_json::Value> {
        let revision = match &self {
            Self::List { roster_revision }
            | Self::Save {
                roster_revision, ..
            }
            | Self::Delete {
                roster_revision, ..
            }
            | Self::Preview {
                roster_revision, ..
            }
            | Self::Values {
                roster_revision, ..
            }
            | Self::Clone {
                roster_revision, ..
            }
            | Self::Builtin {
                roster_revision, ..
            }
            | Self::Csv {
                roster_revision, ..
            } => roster_revision,
        };
        store.require_current_observation()?;
        if revision != &store.roster_revision() {
            return Err(invalid("Kadro değişti. Şablon önizlemesini yeniden aç."));
        }
        match self {
            Self::List { .. } => Ok(serde_json::to_value(store.edit_templates()?)?),
            Self::Save { id, template, .. } => Ok(serde_json::to_value(
                store.save_edit_template(id, template)?,
            )?),
            Self::Delete { id, .. } => {
                store.delete_edit_template(&id)?;
                Ok(serde_json::Value::Null)
            }
            Self::Preview { id, players, .. } => Ok(serde_json::to_value(
                store.preview_edit_template(&id, &players)?,
            )?),
            Self::Values {
                values, players, ..
            } => Ok(serde_json::to_value(
                store.preview_template_values(&values, &players)?,
            )?),
            Self::Clone {
                source,
                targets,
                fields,
                ..
            } => Ok(serde_json::to_value(
                store.preview_player_clone(source, &targets, &fields)?,
            )?),
            Self::Builtin { kind, players, .. } => Ok(serde_json::to_value(
                store.preview_builtin_plan(kind, &players)?,
            )?),
            Self::Csv { csv, .. } => Ok(serde_json::to_value(store.preview_edit_csv(&csv)?)?),
        }
    }
}

fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}
fn label(text: &str, limit: usize) -> bool {
    !text.trim().is_empty() && text.len() <= limit && !text.chars().any(char::is_control)
}

impl TemplateDraft {
    fn validate(&self) -> Result<()> {
        if !label(&self.name, 120) || !label(&self.category, 80) {
            return Err(invalid(
                "Şablon adı ve kategorisi boş olamaz; uzunluk sınırını aşamaz.",
            ));
        }
        validate_values(&self.values)
    }
}

fn validate_values(values: &[TemplateValue]) -> Result<()> {
    let mut fields = HashSet::new();
    if values.is_empty() || values.len() > MAX_TEMPLATE_VALUES {
        return Err(invalid("Bir şablonda 1–16 farklı alan olabilir."));
    }
    for item in values {
        item.field.validate_requested(item.value)?;
        if !fields.insert(item.field.name()) {
            return Err(invalid("Bir şablonda aynı alan iki kez bulunamaz."));
        }
    }
    Ok(())
}

fn validate_template(template: &EditTemplate) -> Result<()> {
    TemplateDraft {
        name: template.name.clone(),
        category: template.category.clone(),
        values: template.values.clone(),
    }
    .validate()?;
    if !label(&template.updated_at, 64) {
        return Err(invalid("Kayıtlı şablon tarihi geçersiz."));
    }
    Ok(())
}

fn read_template(
    connection: &rusqlite::Connection,
    id: &OperationId,
) -> Result<Option<EditTemplate>> {
    let row: Option<(usize, Option<String>)> = connection
        .query_row(
            "SELECT length(CAST(body AS BLOB)),CASE WHEN length(CAST(body AS BLOB)) BETWEEN 1 AND ? THEN body ELSE NULL END FROM edit_templates WHERE id=?",
            params![MAX_TEMPLATE_BODY,id.as_str()],
            |r| Ok((r.get(0)?,r.get(1)?)),
        )
        .optional()?;
    let Some((size, text)) = row else {
        return Ok(None);
    };
    if size == 0 || size > MAX_TEMPLATE_BODY {
        return Err(invalid("Kayıtlı şablon çok büyük."));
    }
    let text = text.ok_or_else(|| invalid("Kayıtlı şablon gövdesi okunamadı."))?;
    let template: EditTemplate = serde_json::from_str(&text)?;
    if &template.id != id {
        return Err(invalid("Kayıtlı şablon kimliği eşleşmiyor."));
    }
    validate_template(&template)?;
    Ok(Some(template))
}

/// Snapshot display value only. This function never reconstructs a native
/// pointer/guard or converts game-authored money/date strings into raw units.
pub(crate) fn observed(player: &Player, field: EditField) -> Option<EditValue> {
    // Only an actual present Boolean observation is usable. Absence is unknown,
    // never false; a numeric attribute/training label is not trait membership.
    if field.is_preferred_move() {
        return player
            .preferred_moves
            .get(field.name())
            .copied()
            .map(EditValue::Boolean);
    }
    match field {
        EditField::ConditionPercent => player.condition.map(EditValue::ConditionPercent),
        EditField::CurrentAbility => player.current_ability.map(EditValue::Ability),
        EditField::PotentialAbility => player.potential_ability.map(EditValue::Ability),
        field if field.is_attribute() => {
            let values = if hidden_field(field) {
                &player.hidden_attributes
            } else {
                &player.attributes
            };
            values.get(field.name()).copied().map(EditValue::Attribute)
        }
        _ => None,
    }
    .filter(|value| field.validate(*value).is_ok())
}

impl Store {
    pub(crate) fn initialize_edit_templates(&self) -> Result<()> {
        self.connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS edit_templates(id TEXT PRIMARY KEY,body TEXT NOT NULL);",
        )?;
        let (count, max,bad): (usize, usize,usize) = self.connection.query_row(
            "SELECT count(*),coalesce(max(length(CAST(body AS BLOB))),0),coalesce(sum(length(CAST(id AS BLOB))!=32 OR id GLOB '*[^0-9a-f]*'),0) FROM edit_templates",
            [],
            |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?)),
        )?;
        if count > MAX_TEMPLATES || max > MAX_TEMPLATE_BODY || bad != 0 {
            return Err(invalid("Şablon geçmişi sınırları aşıyor."));
        }
        Ok(())
    }

    pub fn edit_templates(&self) -> Result<Vec<EditTemplate>> {
        self.require_editor()?;
        self.initialize_edit_templates()?;
        // The metadata scan cannot bound a later read by itself: another
        // SQLite writer can replace/insert rows between statements. Cap each
        // returned identifier in SQL and detect an overflow row explicitly.
        let mut statement = self.connection.prepare(
            "SELECT CASE WHEN length(CAST(id AS BLOB))=32 AND id NOT GLOB '*[^0-9a-f]*' THEN id ELSE NULL END FROM edit_templates ORDER BY id LIMIT ?",
        )?;
        let ids = statement
            .query_map([MAX_TEMPLATES + 1], |r| r.get::<_, Option<String>>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ids.len() > MAX_TEMPLATES {
            return Err(invalid("Şablon geçmişi kayıt sınırını aşıyor."));
        }
        let mut result = Vec::new();
        for id in ids {
            let id = id.ok_or_else(|| invalid("Kayıtlı şablon kimliği geçersiz."))?;
            let id = OperationId::parse(&id)?;
            let template = read_template(&self.connection, &id)?
                .ok_or_else(|| invalid("Şablon bulunamadı."))?;
            if self.hidden_information_enabled()
                || !template.values.iter().any(|item| hidden_field(item.field))
            {
                result.push(template);
            }
        }
        Ok(result)
    }

    pub fn save_edit_template(
        &mut self,
        id: Option<OperationId>,
        draft: TemplateDraft,
    ) -> Result<EditTemplate> {
        self.require_editor()?;
        draft.validate()?;
        for value in &draft.values {
            self.require_editor_for(value.field)?;
        }
        self.initialize_edit_templates()?;
        let id = match id {
            Some(id) => {
                let old = read_template(&self.connection, &id)?
                    .ok_or_else(|| invalid("Güncellenecek şablon bulunamadı."))?;
                for value in old.values {
                    self.require_editor_for(value.field)?;
                }
                id
            }
            None => {
                let count: usize =
                    self.connection
                        .query_row("SELECT count(*) FROM edit_templates", [], |r| r.get(0))?;
                if count >= MAX_TEMPLATES {
                    return Err(invalid("En fazla 64 şablon kaydedilebilir."));
                }
                OperationId::new()?
            }
        };
        let template = EditTemplate {
            id,
            name: draft.name.trim().into(),
            category: draft.category.trim().into(),
            values: draft.values,
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        let body = serde_json::to_string(&template)?;
        if body.len() > MAX_TEMPLATE_BODY {
            return Err(invalid("Şablon çok büyük."));
        }
        self.connection.execute("INSERT INTO edit_templates(id,body) VALUES (?,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body",params![template.id.as_str(),body])?;
        Ok(template)
    }

    pub fn delete_edit_template(&mut self, id: &OperationId) -> Result<()> {
        self.require_editor()?;
        let template = read_template(&self.connection, id)?
            .ok_or_else(|| invalid("Silinecek şablon bulunamadı."))?;
        for value in template.values {
            self.require_editor_for(value.field)?;
        }
        self.connection
            .execute("DELETE FROM edit_templates WHERE id=?", [id.as_str()])?;
        Ok(())
    }

    pub fn preview_edit_template(&self, id: &OperationId, players: &[u32]) -> Result<PlanPreview> {
        self.require_editor()?;
        let template =
            read_template(&self.connection, id)?.ok_or_else(|| invalid("Şablon bulunamadı."))?;
        self.preview_template_values(&template.values, players)
    }

    pub fn preview_builtin_plan(&self, kind: BuiltinPlan, players: &[u32]) -> Result<PlanPreview> {
        let value = match kind {
            BuiltinPlan::FullCondition => TemplateValue {
                field: EditField::ConditionPercent,
                value: EditValue::ConditionPercent(100),
            },
            BuiltinPlan::PreserveHistory => TemplateValue {
                field: EditField::KeepHistoryAfterRetirement,
                value: EditValue::Boolean(true),
            },
        };
        self.preview_template_values(&[value], players)
    }

    pub fn preview_template_values(
        &self,
        values: &[TemplateValue],
        players: &[u32],
    ) -> Result<PlanPreview> {
        self.require_current_observation()?;
        self.require_editor()?;
        validate_values(values)?;
        let unique: HashSet<_> = players.iter().copied().collect();
        if players.is_empty()
            || unique.len() != players.len()
            || players.len().saturating_mul(values.len()) > MAX_TEMPLATE_VALUES
        {
            return Err(invalid("Önizleme 1–16 farklı oyuncu/alan çifti içermeli."));
        }
        for item in values {
            self.require_editor_for(item.field)?;
        }
        if values.iter().any(|item| item.field.is_club()) && players.len() != 1 {
            return Err(invalid(
                "Kulüp maliye alanları tek bir oyuncunun bağlı kulübü üzerinden incelenir.",
            ));
        }
        let snapshot = self.visible_snapshot();
        let mut items = Vec::new();
        for player_id in players {
            let player = snapshot
                .players
                .iter()
                .find(|p| p.id == *player_id)
                .ok_or_else(|| invalid("Hedef oyuncu güncel kadroda bulunamadı."))?;
            for value in values {
                let before = observed(player, value.field);
                items.push(PlannedValue {
                    player_id: *player_id,
                    player_name: player.name.clone(),
                    field: value.field,
                    before,
                    after: value.value,
                    observation: match before {
                        Some(v) if v == value.value => PlanObservation::Unchanged,
                        Some(_) => PlanObservation::Change,
                        None => PlanObservation::Unobserved,
                    },
                });
            }
        }
        self.finish_plan(items)
    }

    pub fn preview_player_clone(
        &self,
        source: u32,
        targets: &[u32],
        fields: &[EditField],
    ) -> Result<PlanPreview> {
        self.require_current_observation()?;
        self.require_editor()?;
        if targets.contains(&source) {
            return Err(invalid("Kaynak oyuncu kendi üzerine kopyalanamaz."));
        }
        let snapshot = self.visible_snapshot();
        let player = snapshot
            .players
            .iter()
            .find(|p| p.id == source)
            .ok_or_else(|| invalid("Kaynak oyuncu güncel kadroda bulunamadı."))?;
        if fields.is_empty() || fields.len() > MAX_TEMPLATE_VALUES {
            return Err(invalid("Kopyalanacak 1–16 alan seç."));
        }
        let mut values = Vec::new();
        for field in fields {
            self.require_editor_for(*field)?;
            if field.is_club() {
                return Err(invalid("Oyuncu kopyalama kulüp maliyesini kopyalamaz."));
            }
            let value = observed(player, *field).ok_or_else(|| {
                invalid(
                    "Kaynak oyuncunun seçilen alanı gözlenmemiş; bilinmeyen değer kopyalanamaz.",
                )
            })?;
            values.push(TemplateValue {
                field: *field,
                value,
            });
        }
        self.preview_template_values(&values, targets)
    }

    pub(crate) fn finish_plan(&self, items: Vec<PlannedValue>) -> Result<PlanPreview> {
        let mut warnings = Vec::new();
        if items
            .iter()
            .any(|item| item.observation == PlanObservation::Unobserved)
        {
            warnings.push("Bazı başlangıç değerleri kadro gözleminde yok. Oyundan inceleme yapılmadan Kaydet uygulanamaz.".into());
        }
        // This is a UI preview, not a promise of eligibility. In particular,
        // CA/PA and all native units are rechecked during real inspection.
        warnings.push("Bu önizleme oyunu değiştirmez. Sepete almadan önce her alan oyundan yeniden incelenir.".into());
        Ok(PlanPreview {
            roster_revision: self.roster_revision(),
            policy_revision: self.workspace_policy().revision,
            items,
            warnings,
            requires_inspection: true,
        })
    }

    /// Closed, deliberately small interchange format. No destination path,
    /// native context, raw address, command or dispatch guard is accepted.
    pub fn preview_edit_csv(&self, csv: &str) -> Result<PlanPreview> {
        self.require_current_observation()?;
        self.require_editor()?;
        let rows = parse_plan_csv(csv)?;
        if rows.first()
            != Some(&vec![
                "playerId".to_owned(),
                "field".to_owned(),
                "unit".to_owned(),
                "value".to_owned(),
            ])
            || rows.len() < 2
            || rows.len() > MAX_TEMPLATE_VALUES + 1
        {
            return Err(invalid(
                "CSV başlığı playerId,field,unit,value olmalı; 1–16 veri satırı içermeli.",
            ));
        }
        let snapshot = self.visible_snapshot();
        let mut pairs = HashSet::new();
        let mut items = Vec::new();
        for row in rows.into_iter().skip(1) {
            if row.len() != 4 {
                return Err(invalid("CSV satırında dört sütun olmalı."));
            }
            let player_id: u32 = row[0]
                .parse()
                .map_err(|_| invalid("CSV oyuncu kimliği geçersiz."))?;
            let field: EditField =
                serde_json::from_value(serde_json::Value::String(row[1].clone()))
                    .map_err(|_| invalid("CSV alanı desteklenmiyor."))?;
            self.require_editor_for(field)?;
            if field.unit() != row[2] || !pairs.insert((player_id, field.name())) {
                return Err(invalid(
                    "CSV birimi yanlış veya oyuncu/alan çifti yineleniyor.",
                ));
            }
            let display: serde_json::Value = if field == EditField::ContractEndDate {
                serde_json::Value::String(row[3].clone())
            } else {
                serde_json::from_str(&row[3]).map_err(|_| {
                    invalid("CSV değeri tam sayı veya true/false; tarih alanı YYYY-MM-DD olmalı.")
                })?
            };
            let after = field.parse_display(&display)?;
            field.validate_requested(after)?;
            let player = snapshot
                .players
                .iter()
                .find(|p| p.id == player_id)
                .ok_or_else(|| invalid("CSV oyuncusu güncel kadroda bulunamadı."))?;
            let before = observed(player, field);
            items.push(PlannedValue {
                player_id,
                player_name: player.name.clone(),
                field,
                before,
                after,
                observation: match before {
                    Some(v) if v == after => PlanObservation::Unchanged,
                    Some(_) => PlanObservation::Change,
                    None => PlanObservation::Unobserved,
                },
            });
        }
        let club_targets: HashSet<_> = items
            .iter()
            .filter(|item| item.field.is_club())
            .map(|item| item.player_id)
            .collect();
        if club_targets.len() > 1 {
            return Err(invalid(
                "CSV kulüp maliye alanları tek bir oyuncunun bağlı kulübü üzerinden incelenir.",
            ));
        }
        self.finish_plan(items)
    }
}

/// RFC4180 quoted cells, with strict row/column/cell and total-size bounds.
fn parse_plan_csv(csv: &str) -> Result<Vec<Vec<String>>> {
    if csv.len() > MAX_PLAN_CSV || csv.contains('\0') {
        return Err(invalid("Düzenleme CSV dosyası en fazla 12 KB olabilir."));
    }
    let mut chars = csv
        .strip_prefix('\u{feff}')
        .unwrap_or(csv)
        .chars()
        .peekable();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut closed = false;
    let mut started = false;
    while let Some(c) = chars.next() {
        started = true;
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                cell.push(c);
            }
        } else {
            match c {
                '"' if cell.is_empty() && !closed => quoted = true,
                ',' => {
                    row.push(std::mem::take(&mut cell));
                    closed = false;
                }
                '\r' | '\n' => {
                    if c == '\r' && chars.next() != Some('\n') {
                        return Err(invalid("CSV satır sonu geçersiz."));
                    }
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                    closed = false;
                    started = false;
                }
                _ if closed || c == '"' => return Err(invalid("CSV tırnak biçimi geçersiz.")),
                _ => cell.push(c),
            }
        }
        if cell.len() > 256 || row.len() > 4 || rows.len() > MAX_TEMPLATE_VALUES + 1 {
            return Err(invalid("CSV hücre veya satır sınırını aşıyor."));
        }
    }
    if quoted {
        return Err(invalid("CSV tırnağı kapatılmamış."));
    }
    if started || !row.is_empty() || !cell.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_numeric_attribute_keys_do_not_fabricate_trait_observations() {
        let store = Store::memory().unwrap();
        let mut player = store.snapshot().players[0].clone();
        let field = EditField::TraitRunsWithBallOften;
        player.attributes.insert(field.name().into(), 1);
        player.hidden_attributes.insert(field.name().into(), 0);
        assert_eq!(observed(&player, field), None);
    }
    fn editor(hidden: bool) -> Store {
        let mut store = Store::memory().unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: hidden,
            })
            .unwrap();
        store
    }
    fn draft(field: EditField, value: EditValue) -> TemplateDraft {
        TemplateDraft {
            name: "Kişisel şablon".into(),
            category: "Oyuncu".into(),
            values: vec![TemplateValue { field, value }],
        }
    }
    #[test]
    fn editor_off_rejects_all_template_mutations_and_previews() {
        let mut store = Store::memory().unwrap();
        let id = store.snapshot().players[0].id;
        assert!(store.edit_templates().is_err());
        assert!(store
            .save_edit_template(None, draft(EditField::Pace, EditValue::Attribute(18)))
            .is_err());
        assert!(store
            .preview_builtin_plan(BuiltinPlan::FullCondition, &[id])
            .is_err());
        assert!(store
            .preview_edit_csv("playerId,field,unit,value\n1,pace,attribute,18")
            .is_err());
    }
    #[test]
    fn hidden_templates_are_filtered_and_cannot_be_edited_through_known_id() {
        let mut store = editor(true);
        let template = store
            .save_edit_template(
                None,
                draft(EditField::Consistency, EditValue::Attribute(19)),
            )
            .unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: false,
            })
            .unwrap();
        assert!(store.edit_templates().unwrap().is_empty());
        assert!(store.delete_edit_template(&template.id).is_err());
        assert!(store
            .save_edit_template(
                Some(template.id),
                draft(EditField::Pace, EditValue::Attribute(18))
            )
            .is_err());
    }
    #[test]
    fn named_template_preview_only_describes_intent() {
        let mut store = editor(false);
        let id = store.snapshot().players[0].id;
        let before = serde_json::to_vec(store.snapshot()).unwrap();
        let revision = store.roster_revision();
        let template = store
            .save_edit_template(
                None,
                draft(
                    EditField::ConditionPercent,
                    EditValue::ConditionPercent(100),
                ),
            )
            .unwrap();
        let preview = store.preview_edit_template(&template.id, &[id]).unwrap();
        assert!(preview.requires_inspection);
        assert_eq!(preview.roster_revision, revision);
        assert_eq!(serde_json::to_vec(store.snapshot()).unwrap(), before);
        let json = serde_json::to_string(&preview).unwrap();
        assert!(!json.contains("sessionId"));
        assert!(!json.contains("nativeContextId"));
    }
    #[test]
    fn clone_uses_only_observed_source_values_and_unique_existing_targets() {
        let store = editor(false);
        let source = store.snapshot().players[0].id;
        let target = store.snapshot().players[1].id;
        let result = store
            .preview_player_clone(source, &[target], &[EditField::Pace])
            .unwrap();
        assert_eq!(
            result.items[0].after,
            EditValue::Attribute(store.snapshot().players[0].attributes["pace"])
        );
        assert!(store
            .preview_player_clone(source, &[source], &[EditField::Pace])
            .is_err());
        assert!(store
            .preview_player_clone(source, &[target, target], &[EditField::Pace])
            .is_err());
        assert!(store
            .preview_player_clone(source, &[target], &[EditField::KeepHistoryAfterRetirement])
            .is_err());
        assert!(store
            .preview_player_clone(source, &[target], &[EditField::CurrentAbility])
            .is_err());
    }
    #[test]
    fn units_duplicates_limits_and_unknown_native_fields_are_rejected() {
        let mut store = editor(false);
        assert!(store
            .save_edit_template(None, draft(EditField::Pace, EditValue::Ability(18)))
            .is_err());
        let id = store.snapshot().players[0].id;
        let value = TemplateValue {
            field: EditField::Pace,
            value: EditValue::Attribute(18),
        };
        assert!(store
            .preview_template_values(&[value, value], &[id])
            .is_err());
        assert!(store
            .preview_template_values(&[value], &[u32::MAX])
            .is_err());
        let payload = serde_json::json!({"action":"values","rosterRevision":store.roster_revision(),"values":[{"field":"pace","value":{"unit":"attribute","value":18},"nativeOffset":123}],"players":[id]});
        assert!(serde_json::from_value::<TemplateCommand>(payload).is_err());
    }
    #[test]
    fn csv_supports_quotes_bom_and_crlf_but_not_extra_columns_or_bad_units() {
        let store = editor(false);
        let id = store.snapshot().players[0].id;
        let text =
            format!("\u{feff}\"playerId\",field,unit,value\r\n{id},\"pace\",attribute,18\r\n");
        assert_eq!(store.preview_edit_csv(&text).unwrap().items.len(), 1);
        assert!(store
            .preview_edit_csv(&format!("playerId,field,unit,value\n{id},pace,ability,18"))
            .is_err());
        assert!(store
            .preview_edit_csv(&format!(
                "playerId,field,unit,value\n{id},pace,attribute,18\n{id},pace,attribute,19"
            ))
            .is_err());
        assert!(store
            .preview_edit_csv(&format!(
                "playerId,field,unit,value,offset\n{id},pace,attribute,18,2"
            ))
            .is_err());
        assert!(parse_plan_csv("\"unclosed").is_err());
        assert!(parse_plan_csv(&"x".repeat(MAX_PLAN_CSV + 1)).is_err());
    }
    #[test]
    fn unknown_initial_values_stay_unknown_and_preserve_history_is_not_heal() {
        let store = editor(false);
        let id = store.snapshot().players[0].id;
        let preview = store
            .preview_builtin_plan(BuiltinPlan::PreserveHistory, &[id])
            .unwrap();
        assert_eq!(preview.items[0].before, None);
        assert_eq!(preview.items[0].observation, PlanObservation::Unobserved);
        assert_eq!(
            preview.items[0].field,
            EditField::KeepHistoryAfterRetirement
        );
        assert_eq!(preview.items.len(), 1);
    }
    #[test]
    fn stale_revision_and_dirty_observation_cannot_prepare_plans() {
        let mut store = Store::memory().unwrap();
        let mut snapshot = store.snapshot().clone();
        snapshot.source = crate::Source::Live;
        store.replace(snapshot).unwrap();
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: false,
            })
            .unwrap();
        let id = store.snapshot().players[0].id;
        assert!(TemplateCommand::Builtin {
            roster_revision: "old".into(),
            kind: BuiltinPlan::FullCondition,
            players: vec![id]
        }
        .execute(&mut store)
        .is_err());
        store.mark_observation_unavailable().unwrap();
        assert!(store
            .preview_builtin_plan(BuiltinPlan::FullCondition, &[id])
            .is_err());
    }

    #[test]
    fn contract_csv_dates_are_calendar_strings_and_never_inferred_from_display_observations() {
        let store = editor(true);
        let id = store.snapshot().players[0].id;
        let csv=format!("playerId,field,unit,value\r\n{id},contractEndDate,calendarDate,2028-06-30\r\n{id},playerWeeklyWage,weeklyWageGbp,50000\r\n");
        let preview = store.preview_edit_csv(&csv).unwrap();
        assert!(preview.requires_inspection);
        assert_eq!(preview.items.len(), 2);
        assert!(preview
            .items
            .iter()
            .all(|item| item.before.is_none() && item.observation == PlanObservation::Unobserved));
        assert_eq!(
            serde_json::to_value(preview.items[0].after).unwrap(),
            serde_json::json!({"unit":"calendarDate","value":"2028-06-30"})
        );
        assert!(store
            .preview_edit_csv(&csv.replace("2028-06-30", "2027-02-29"))
            .is_err());
        assert!(store.preview_edit_csv(&csv.replace("50000", "0")).is_err());
        assert!(store
            .preview_edit_csv(&csv.replace("50000", "1000001"))
            .is_err());
    }
}
