//! Closed local display preferences. No game policy or editing capability is
//! persisted here, and an unknown write is resolved by reading this row again.
use crate::{Error, Result, Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
const MAX_BODY: usize = 4096;
const KEY: &str = "assistant_appearance_v1";
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowDensity {
    #[default]
    Normal,
    Compact,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Appearance {
    pub revision: u64,
    pub text_scale: f64,
    pub row_density: RowDensity,
    pub high_contrast: bool,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            revision: 0,
            text_scale: 1.0,
            row_density: RowDensity::Normal,
            high_contrast: false,
        }
    }
}
impl Appearance {
    fn validate(&self) -> Result<()> {
        if ![1.0, 1.15, 1.3].contains(&self.text_scale) {
            return Err(Error::Invalid(
                "Yazı boyutu yalnız %100, %115 veya %130 olabilir.".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Update {
    pub revision: u64,
    pub text_scale: f64,
    pub row_density: RowDensity,
    pub high_contrast: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reset {
    pub revision: u64,
}
fn load(connection: &Connection) -> Result<Appearance> {
    let body:Option<Option<String>>=connection.query_row("SELECT CASE WHEN length(CAST(value AS BLOB))<=? THEN value ELSE NULL END FROM settings WHERE key=?",params![MAX_BODY,KEY],|row|row.get(0)).optional()?;
    let Some(body) = body else {
        return Ok(Appearance::default());
    };
    let value: Appearance = serde_json::from_str(&body.ok_or_else(|| {
        Error::Invalid("Kayıtlı görünüm ayarları boyut sınırını aşıyor.".into())
    })?)?;
    value.validate()?;
    Ok(value)
}
impl Store {
    pub fn appearance_settings(&self) -> Result<Appearance> {
        load(&self.connection)
    }
    fn commit_appearance(&mut self, mut next: Appearance) -> Result<Appearance> {
        next.validate()?;
        let expected = next.revision;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&transaction)?.revision != expected {
            return Err(Error::Invalid(
                "Görünüm ayarları değişti. Güncel ayarları yeniden oku.".into(),
            ));
        }
        next.revision = expected
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("Görünüm ayarları sürüm sınırına ulaştı.".into()))?;
        let body = serde_json::to_string(&next)?;
        if body.len() > MAX_BODY {
            return Err(Error::Invalid(
                "Görünüm ayarları boyut sınırını aşıyor.".into(),
            ));
        }
        transaction.execute("INSERT INTO settings(key,value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![KEY,body])?;
        transaction.commit()?;
        Ok(next)
    }
    pub fn set_appearance_settings(&mut self, update: Update) -> Result<Appearance> {
        self.commit_appearance(Appearance {
            revision: update.revision,
            text_scale: update.text_scale,
            row_density: update.row_density,
            high_contrast: update.high_contrast,
        })
    }
    pub fn reset_appearance_settings(&mut self, reset: Reset) -> Result<Appearance> {
        self.commit_appearance(Appearance {
            revision: reset.revision,
            ..Default::default()
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_preferences_restore_and_stale_cas_cannot_overwrite_them() {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("appearance.sqlite");
        let mut store = Store::open(&database).unwrap();
        assert_eq!(store.appearance_settings().unwrap(), Appearance::default());
        let saved = store
            .set_appearance_settings(Update {
                revision: 0,
                text_scale: 1.3,
                row_density: RowDensity::Compact,
                high_contrast: true,
            })
            .unwrap();
        assert_eq!(saved.revision, 1);
        assert_eq!(store.appearance_settings().unwrap(), saved);
        let mut other = Store::open(&database).unwrap();
        assert_eq!(other.appearance_settings().unwrap(), saved);
        assert!(store
            .reset_appearance_settings(Reset { revision: 0 })
            .is_err());
        assert_eq!(store.appearance_settings().unwrap(), saved);
        let reset = other
            .reset_appearance_settings(Reset { revision: 1 })
            .unwrap();
        assert_eq!(
            reset,
            Appearance {
                revision: 2,
                ..Default::default()
            }
        );
        assert!(store
            .reset_appearance_settings(Reset { revision: 1 })
            .is_err());
        assert_eq!(store.appearance_settings().unwrap(), reset);
    }
    #[test]
    fn arbitrary_values_privilege_fields_and_oversized_restore_are_rejected() {
        let mut store = Store::memory().unwrap();
        for text_scale in [0.0, -1.0, 1.2, 100.0, f64::NAN] {
            assert!(store
                .set_appearance_settings(Update {
                    revision: 0,
                    text_scale,
                    row_density: RowDensity::Normal,
                    high_contrast: false
                })
                .is_err());
        }
        assert!(serde_json::from_value::<Update>(serde_json::json!({"revision":0,"textScale":1.0,"rowDensity":"normal","highContrast":false,"editorEnabled":true})).is_err());
        assert!(serde_json::from_value::<Update>(serde_json::json!({"revision":0,"textScale":1.0,"rowDensity":"unbounded","highContrast":false})).is_err());
        store
            .connection
            .execute(
                "INSERT INTO settings(key,value) VALUES (?,zeroblob(4097))",
                [KEY],
            )
            .unwrap();
        assert!(store.appearance_settings().is_err());
    }
}
