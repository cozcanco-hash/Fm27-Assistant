//! Small, closed AND grammar over the admitted roster. Search text is data;
//! it never selects a native process, a game object outside the snapshot or a
//! hidden-data capability. History follows only proved workspace continuity.
use crate::{
    model::{Foot, Position, ATTRIBUTES, HIDDEN_ATTRIBUTES},
    scouting::{AttributeFilter, PlayerPage, PlayerQuery, PlayerSort},
    Error, Result, Store,
};
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

pub const MAX_QUERY_BYTES: usize = 512;
pub const MAX_QUERY_TERMS: usize = 24;
const MAX_HISTORY: usize = 20;
const MAX_ALL_HISTORY: usize = 1024;

fn invalid(text: &str) -> Error {
    Error::Invalid(text.into())
}

pub fn help() -> serde_json::Value {
    serde_json::json!({
        "scope":"currentRoster", "maxBytes":MAX_QUERY_BYTES, "maxTerms":MAX_QUERY_TERMS,
        "usage":[
            "Yalnız yüklenen kadro aranır. Koşullar birlikte sağlanmalıdır (VE).",
            "Adı doğrudan yaz veya name:\"Mauro Icardi\" kullan. Çok sözcüklü değerleri çift tırnak içine al.",
            "id:123 position:ST foot:left role:keeper available:true; ayak: left, right, both. available:false uygunluk koşulunu kaldırır.",
            "age, condition, form, ca, pa, minutes, score: >=, <=, = veya :alt..üst kullan.",
            "passing>=15 veya attr.passing>=15; gizli özellik için hidden.professionalism>=15.",
            "CA/PA ve gizli özellikler Gizli bilgiler açıkken kullanılabilir. Bilinmeyen değerler filtreyi sağlamaz."
        ],
        "examples":["age:18..23 position:ST condition>=85", "passing>=15 decisions>=14", "name:\"Mauro Icardi\"", "role:keeper score>=70", "hidden.professionalism>=15 pa>=160"]
    })
}

fn tokens(text: &str) -> Result<Vec<String>> {
    if text.len() > MAX_QUERY_BYTES || text.chars().any(char::is_control) {
        return Err(invalid(
            "Hızlı arama en fazla 512 bayt olmalı; satır sonu içeremez.",
        ));
    }
    let mut result = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            if !matches!(ch, '"' | '\\') {
                return Err(invalid(
                    "Tırnak içinde yalnız çift tırnak ve ters eğik çizgi kaçırılabilir.",
                ));
            }
            word.push(ch);
            escaped = false;
        } else if ch == '\\' && quoted {
            escaped = true;
        } else if ch == '"' {
            quoted = !quoted;
        } else if ch.is_whitespace() && !quoted {
            if !word.is_empty() {
                result.push(std::mem::take(&mut word));
            }
        } else {
            word.push(ch);
        }
    }
    if quoted || escaped {
        return Err(invalid("Aramadaki çift tırnak kapatılmamış."));
    }
    if !word.is_empty() {
        result.push(word);
    }
    if result.len() > MAX_QUERY_TERMS {
        return Err(invalid("Hızlı arama en fazla 24 koşul içerebilir."));
    }
    Ok(result)
}

#[derive(Clone, Copy)]
enum Operator {
    Lower,
    Upper,
    Equal,
    Colon,
}
fn split_term(term: &str) -> Option<(&str, Operator, &str)> {
    [
        (">=", Operator::Lower),
        ("<=", Operator::Upper),
        ("=", Operator::Equal),
        (":", Operator::Colon),
    ]
    .into_iter()
    .filter_map(|(operator, kind)| term.find(operator).map(|index| (index, operator, kind)))
    .min_by_key(|(index, _, _)| *index)
    .map(|(index, operator, kind)| (&term[..index], kind, &term[index + operator.len()..]))
}
fn numeric<T: FromStr>(value: &str) -> Result<T> {
    if value.is_empty()
        || value.len() > 24
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return Err(invalid("Sayısal arama koşulu geçersiz."));
    }
    value
        .parse()
        .map_err(|_| invalid("Sayısal arama koşulu geçersiz."))
}
fn bounds<T: Copy + FromStr>(
    lower: &mut Option<T>,
    upper: &mut Option<T>,
    operator: Operator,
    value: &str,
) -> Result<()> {
    let (a, b) = match operator {
        Operator::Lower => (Some(numeric(value)?), None),
        Operator::Upper => (None, Some(numeric(value)?)),
        Operator::Equal => {
            let value = numeric(value)?;
            (Some(value), Some(value))
        }
        Operator::Colon => {
            if let Some((a, b)) = value.split_once("..") {
                (Some(numeric(a)?), Some(numeric(b)?))
            } else {
                let value = numeric(value)?;
                (Some(value), Some(value))
            }
        }
    };
    if a.is_some() && lower.is_some() || b.is_some() && upper.is_some() {
        return Err(invalid(
            "Aynı koşulun alt veya üst sınırı birden çok kez verilmiş.",
        ));
    }
    if a.is_some() {
        *lower = a;
    }
    if b.is_some() {
        *upper = b;
    }
    Ok(())
}
fn once<T>(target: &mut Option<T>, value: T) -> Result<()> {
    if target.replace(value).is_some() {
        return Err(invalid("Aynı arama seçeneği birden çok kez verilmiş."));
    }
    Ok(())
}

pub fn parse(text: &str) -> Result<PlayerQuery> {
    let mut query = PlayerQuery::default();
    let mut names = Vec::new();
    let mut available = None;
    for term in tokens(text)? {
        let Some((key, operator, value)) = split_term(&term) else {
            if term.contains(['>', '<']) {
                return Err(invalid("Sayı karşılaştırmaları için >= veya <= kullan."));
            }
            names.push(term);
            continue;
        };
        if key.is_empty() || value.is_empty() {
            return Err(invalid("Arama koşulunun adı ve değeri dolu olmalı."));
        }
        match key {
            "name" if matches!(operator, Operator::Colon) => names.push(value.into()),
            "id" if matches!(operator, Operator::Colon | Operator::Equal) => {
                once(&mut query.id, numeric(value)?)?;
            }
            "position" if matches!(operator, Operator::Colon | Operator::Equal) => {
                let position = match value.to_ascii_uppercase().as_str() {
                    "GK" => Position::GK,
                    "DC" => Position::DC,
                    "DL" => Position::DL,
                    "DR" => Position::DR,
                    "DM" => Position::DM,
                    "MC" => Position::MC,
                    "AML" => Position::AML,
                    "AMR" => Position::AMR,
                    "AMC" => Position::AMC,
                    "ST" => Position::ST,
                    _ => return Err(invalid("Pozisyon GK/DC/DL/DR/DM/MC/AML/AMR/AMC/ST olmalı.")),
                };
                once(&mut query.position, position)?;
            }
            "foot" if matches!(operator, Operator::Colon | Operator::Equal) => {
                let foot = match value {
                    "left" => Foot::Left,
                    "right" => Foot::Right,
                    "both" => Foot::Both,
                    _ => return Err(invalid("foot için left, right veya both kullan.")),
                };
                once(&mut query.foot, foot)?;
            }
            "role" if matches!(operator, Operator::Colon | Operator::Equal) => {
                once(&mut query.role_id, value.into())?;
            }
            "available" if matches!(operator, Operator::Colon | Operator::Equal) => {
                let value = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(invalid("available için true veya false kullan.")),
                };
                once(&mut available, value)?;
            }
            "age" => bounds(&mut query.min_age, &mut query.max_age, operator, value)?,
            "condition" => bounds(
                &mut query.min_condition,
                &mut query.max_condition,
                operator,
                value,
            )?,
            "form" => bounds(&mut query.min_form, &mut query.max_form, operator, value)?,
            "ca" => bounds(&mut query.min_ca, &mut query.max_ca, operator, value)?,
            "pa" => bounds(&mut query.min_pa, &mut query.max_pa, operator, value)?,
            "minutes" => bounds(
                &mut query.min_minutes,
                &mut query.max_minutes,
                operator,
                value,
            )?,
            "score" => bounds(
                &mut query.min_role_score,
                &mut query.max_role_score,
                operator,
                value,
            )?,
            key => {
                let (hidden, attribute) = if let Some(key) = key.strip_prefix("hidden.") {
                    (true, key)
                } else {
                    (false, key.strip_prefix("attr.").unwrap_or(key))
                };
                if !(if hidden {
                    HIDDEN_ATTRIBUTES
                } else {
                    ATTRIBUTES
                })
                .contains(&attribute)
                {
                    return Err(invalid(
                        "Bilinmeyen hızlı arama alanı. Yardımdaki anahtarları kullan.",
                    ));
                }
                let index = query
                    .attributes
                    .iter()
                    .position(|row| row.hidden == hidden && row.key == attribute)
                    .unwrap_or_else(|| {
                        query.attributes.push(AttributeFilter {
                            key: attribute.into(),
                            hidden,
                            ..Default::default()
                        });
                        query.attributes.len() - 1
                    });
                let filter = &mut query.attributes[index];
                bounds(&mut filter.min, &mut filter.max, operator, value)?;
            }
        }
    }
    query.available_only = available.unwrap_or(false);
    if !names.is_empty() {
        query.search = Some(names.join(" "));
    }
    query.validate()?;
    Ok(query)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuickSearchRequest {
    pub roster_revision: String,
    pub query: String,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
    #[serde(default)]
    pub sort: PlayerSort,
    #[serde(default)]
    pub descending: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickSearchPage {
    #[serde(flatten)]
    pub page: PlayerPage,
    pub query: String,
    pub scope: &'static str,
    pub ratings_revision: u64,
}
#[derive(Serialize)]
pub struct HistoryEntry {
    pub query: String,
    pub private: bool,
}
#[derive(Serialize)]
pub struct SearchHistory {
    pub entries: Vec<HistoryEntry>,
    pub scope: &'static str,
}
impl Store {
    pub(crate) fn initialize_quick_search(&self) -> Result<()> {
        self.connection.execute_batch("CREATE TABLE IF NOT EXISTS quick_search_history(scope TEXT NOT NULL,query TEXT NOT NULL,private INTEGER NOT NULL CHECK(private IN(0,1)),used_at INTEGER NOT NULL,PRIMARY KEY(scope,query));")?;
        Ok(())
    }
    fn require_search_revision(&self, revision: &str) -> Result<()> {
        self.require_current_observation()?;
        if revision != self.roster_revision() {
            return Err(invalid(
                "Kadro değişti; aramayı güncel çalışma alanında aç.",
            ));
        }
        Ok(())
    }
    pub fn quick_search_players(&mut self, request: QuickSearchRequest) -> Result<QuickSearchPage> {
        self.require_search_revision(&request.roster_revision)?;
        if request
            .offset
            .is_some_and(|offset| offset > crate::model::MAX_PLAYERS)
            || request
                .limit
                .is_some_and(|limit| !(1..=100).contains(&limit))
        {
            return Err(invalid("Hızlı arama sayfası geçersiz."));
        }
        let text = request.query.trim();
        // Validate the original bytes as well: trimming must not hide controls
        // or allow a huge prefix/suffix to evade the input limit.
        tokens(&request.query)?;
        let mut query = parse(text)?;
        query.offset = request.offset;
        query.limit = request.limit;
        query.sort = request.sort;
        query.descending = request.descending;
        let private = query.requires_hidden_information();
        let page = self.players(query)?;
        if !text.is_empty() {
            let scope = self.workspace_scope.clone();
            let transaction = self
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            let next: i64 = transaction.query_row(
                "SELECT coalesce(max(used_at),0) FROM quick_search_history",
                [],
                |r| r.get(0),
            )?;
            let next = next
                .checked_add(1)
                .ok_or_else(|| invalid("Arama geçmişi sıra sınırına ulaştı."))?;
            transaction.execute("INSERT INTO quick_search_history(scope,query,private,used_at) VALUES (?,?,?,?) ON CONFLICT(scope,query) DO UPDATE SET private=excluded.private,used_at=excluded.used_at",params![scope,text,private,next])?;
            transaction.execute("DELETE FROM quick_search_history WHERE scope=? AND query NOT IN (SELECT query FROM quick_search_history WHERE scope=? ORDER BY used_at DESC,query LIMIT ?)",params![scope,scope,MAX_HISTORY])?;
            transaction.execute("DELETE FROM quick_search_history WHERE rowid NOT IN (SELECT rowid FROM quick_search_history ORDER BY used_at DESC,rowid DESC LIMIT ?)",[MAX_ALL_HISTORY])?;
            transaction.commit()?;
        }
        Ok(QuickSearchPage {
            page,
            query: text.into(),
            scope: "currentRoster",
            ratings_revision: self.rating_preferences().revision,
        })
    }
    pub fn quick_search_history(&self, revision: &str) -> Result<SearchHistory> {
        self.require_search_revision(revision)?;
        let hidden = self.hidden_information_enabled();
        let mut statement=self.connection.prepare("SELECT CASE WHEN length(CAST(query AS BLOB))<=? THEN query ELSE NULL END,private FROM quick_search_history WHERE scope=? AND (private=0 OR ?=1) ORDER BY used_at DESC,query LIMIT ?")?;
        let rows = statement.query_map(
            params![MAX_QUERY_BYTES, self.workspace_scope, hidden, MAX_HISTORY],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, bool>(1)?)),
        )?;
        let mut entries = Vec::new();
        for row in rows {
            let (text, private) = row?;
            let text =
                text.ok_or_else(|| invalid("Kayıtlı hızlı arama izin verilen boyutu aşıyor."))?;
            let query = parse(&text)?;
            // Corrupt or old history cannot mislabel a private expression as
            // public. Recompute its privacy before returning any text.
            if !hidden && (private || query.requires_hidden_information()) {
                continue;
            }
            entries.push(HistoryEntry {
                query: text,
                private: private || query.requires_hidden_information(),
            });
        }
        Ok(SearchHistory {
            entries,
            scope: "currentRoster",
        })
    }
    pub fn clear_quick_search_history(&mut self, revision: &str) -> Result<SearchHistory> {
        self.require_search_revision(revision)?;
        if self.hidden_information_enabled() {
            self.connection.execute(
                "DELETE FROM quick_search_history WHERE scope=?",
                [&self.workspace_scope],
            )?;
        } else {
            // Apply the same parsed projection as reading, including a damaged
            // privacy flag. Known hidden expressions remain inaccessible.
            let visible = self.quick_search_history(revision)?;
            let transaction = self
                .connection
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            for entry in visible.entries {
                transaction.execute(
                    "DELETE FROM quick_search_history WHERE scope=? AND query=? AND private=0",
                    params![self.workspace_scope, entry.query],
                )?;
            }
            transaction.commit()?;
        }
        self.quick_search_history(revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn search(store: &mut Store, text: &str) -> Result<QuickSearchPage> {
        store.quick_search_players(QuickSearchRequest {
            roster_revision: store.roster_revision(),
            query: text.into(),
            offset: None,
            limit: Some(100),
            sort: PlayerSort::Name,
            descending: false,
        })
    }
    fn hidden(store: &mut Store, enabled: bool) {
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: enabled,
                hidden_information: enabled,
            })
            .unwrap();
    }
    #[test]
    fn parser_preserves_quoted_names_and_combines_typed_bounds() {
        let query=parse("name:\"Mauro >= Icardi\" age>=18 age<=23 position:st condition:80..100 passing>=15 attr.passing<=18").unwrap();
        assert_eq!(query.search.as_deref(), Some("Mauro >= Icardi"));
        assert_eq!((query.min_age, query.max_age), (Some(18), Some(23)));
        assert_eq!(query.position, Some(Position::ST));
        assert_eq!(query.attributes.len(), 1);
        assert_eq!(
            (query.attributes[0].min, query.attributes[0].max),
            (Some(15), Some(18))
        );
        for text in [
            "age:30..20",
            "age>=18 age>=20",
            "condition>70",
            "role:made-up",
            "hidden.unknown>=10",
            "name:\"unfinished",
            "ca>=201",
            "form=NaN",
            "id:0",
            "position:WB",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(parse(&"x".repeat(MAX_QUERY_BYTES + 1)).is_err());
        assert!(parse(&vec!["a"; MAX_QUERY_TERMS + 1].join(" ")).is_err());
        assert!(parse("name:test\n").is_err());
    }
    #[test]
    fn private_upper_bounds_and_history_cannot_bypass_disclosure_policy() {
        let mut store = Store::memory().unwrap();
        assert!(search(&mut store, "pa<=180").is_err());
        hidden(&mut store, true);
        search(&mut store, "pa<=180 hidden.professionalism>=1").unwrap();
        search(&mut store, "age<=23").unwrap();
        hidden(&mut store, false);
        let revision = store.roster_revision();
        let history = store.quick_search_history(&revision).unwrap();
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].query, "age<=23");
        store.clear_quick_search_history(&revision).unwrap();
        assert!(store
            .quick_search_history(&revision)
            .unwrap()
            .entries
            .is_empty());
        hidden(&mut store, true);
        assert_eq!(
            store.quick_search_history(&revision).unwrap().entries.len(),
            1
        );
        store
            .connection
            .execute("UPDATE quick_search_history SET private=0", [])
            .unwrap();
        hidden(&mut store, false);
        assert!(store
            .quick_search_history(&revision)
            .unwrap()
            .entries
            .is_empty());
    }
    #[test]
    fn current_scope_revision_history_deduplication_and_limits_are_real() {
        let mut store = Store::memory().unwrap();
        let original = store.workspace_scope.clone();
        for i in 0..30 {
            search(&mut store, &format!("name:player{i}")).unwrap();
        }
        search(&mut store, "name:player29").unwrap();
        let revision = store.roster_revision();
        let history = store.quick_search_history(&revision).unwrap();
        assert_eq!(history.entries.len(), MAX_HISTORY);
        assert_eq!(history.entries[0].query, "name:player29");
        store.workspace_scope = "other-unproved-world".into();
        assert!(store
            .quick_search_history(&revision)
            .unwrap()
            .entries
            .is_empty());
        store.workspace_scope = original;
        assert!(store.quick_search_history("stale").is_err());
        assert!(search(&mut store, " \n").is_err());
        store
            .connection
            .execute(
                "INSERT INTO quick_search_history(scope,query,private,used_at) VALUES (?,?,0,100)",
                params![store.workspace_scope, "x".repeat(MAX_QUERY_BYTES + 1)],
            )
            .unwrap();
        assert!(store.quick_search_history(&revision).is_err());
    }
    #[test]
    fn absent_measurements_do_not_match_upper_bounds_or_zero_minutes() {
        let mut snapshot = crate::demo_snapshot();
        snapshot.players.truncate(1);
        let player = &mut snapshot.players[0];
        player.condition = None;
        player.form = None;
        player.minutes = None;
        player.age = None;
        let mut store = Store::memory().unwrap();
        store.replace(snapshot).unwrap();
        for text in ["age<=23", "condition<=100", "form<=10", "minutes=0"] {
            assert_eq!(search(&mut store, text).unwrap().page.total, 0, "{text}");
        }
        assert_eq!(search(&mut store, "").unwrap().page.total, 1);
    }
}
