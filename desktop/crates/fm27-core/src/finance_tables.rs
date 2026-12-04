//! Read-only game-formatted financial tables for the current managed Club.
//! Native rows are UI records, not sponsor/loan identities or money editors.
//! Evidence: fm27-financial-container-closure-20261108 and its row-semantics
//! continuation. Native type/ownership proofs belong to the trusted adapter.
use crate::{policy::WorkspacePolicy, Error, Result, Source, Store};
use serde::{Deserialize, Serialize};

pub const MAX_FINANCE_ROWS: usize = 256;
pub const MAX_FINANCE_BYTES: usize = 128 * 1024;
pub const MAX_FINANCE_CELL_UTF16: usize = 512;
pub const MAX_FINANCE_CELL_BYTES: usize = 2048;
pub const FINANCE_PAGE_SIZE: usize = 25;
pub const FINANCE_UNIT: &str = "gameFormattedText";

fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}
fn uid(value: u32) -> bool {
    value > 0 && value <= i32::MAX as u32
}
fn label(value: &str, maximum: usize) -> bool {
    value.len() <= maximum && !value.trim().is_empty() && !value.chars().any(char::is_control)
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
fn cell(value: &str) -> bool {
    value.len() <= MAX_FINANCE_CELL_BYTES
        && value.encode_utf16().count() <= MAX_FINANCE_CELL_UTF16
        && !value
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
}

/// Counts compact JSON bytes without retaining or writing serialized data.
/// The serializer stops at the first chunk exceeding the aggregate budget.
#[derive(Default)]
struct JsonBudget {
    bytes: usize,
}
impl std::io::Write for JsonBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_FINANCE_BYTES - self.bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Financial JSON exceeds its byte budget",
            ));
        }
        self.bytes += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn within_json_limit(value: &impl Serialize) -> bool {
    serde_json::to_writer(JsonBudget::default(), value).is_ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FinanceTableKind {
    Sponsorships,
    DebtsAndLoans,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FinanceContext {
    pub host_instance: String,
    pub session_id: String,
    pub context_fingerprint: String,
    pub capture_revision: String,
    pub workspace_scope: String,
    pub manager_uid: u32,
    pub team_uid: u32,
    pub club_uid: u32,
}
impl FinanceContext {
    pub fn validate(&self) -> Result<()> {
        if !label(&self.host_instance, 128)
            || !hex(&self.session_id, 32)
            || !hex(&self.context_fingerprint, 64)
            || !label(&self.capture_revision, 128)
            || !label(&self.workspace_scope, 128)
            || !uid(self.manager_uid)
            || !uid(self.team_uid)
            || !uid(self.club_uid)
        {
            return Err(invalid("Mali tablo güncel oyun bağlamıyla eşleşmiyor."));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SponsorshipText {
    pub name: String,
    pub sponsorship_value_per_season: String,
    pub duration: String,
    pub date_string: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DebtLoanText {
    pub title: String,
    pub original_debt: String,
    pub remaining_debt: String,
    pub payable_per_month: String,
    pub interest: String,
}

/// Only actual game-formatted text. Native dates, presence flags, raw ptvl,
/// counter IDs, references and currency assumptions cannot enter this shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "text",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub enum FinanceText {
    Sponsorships(SponsorshipText),
    DebtsAndLoans(DebtLoanText),
}
impl FinanceText {
    pub fn kind(&self) -> FinanceTableKind {
        match self {
            Self::Sponsorships(_) => FinanceTableKind::Sponsorships,
            Self::DebtsAndLoans(_) => FinanceTableKind::DebtsAndLoans,
        }
    }
    fn values(&self) -> Vec<&str> {
        match self {
            Self::Sponsorships(row) => vec![
                &row.name,
                &row.sponsorship_value_per_season,
                &row.duration,
                &row.date_string,
            ],
            Self::DebtsAndLoans(row) => vec![
                &row.title,
                &row.original_debt,
                &row.remaining_debt,
                &row.payable_per_month,
                &row.interest,
            ],
        }
    }
    fn validate(&self, kind: FinanceTableKind) -> Result<()> {
        let values = self.values();
        if self.kind() != kind || values.iter().any(|value| !cell(value)) {
            return Err(invalid(
                "Mali tablonun satır türü veya metin alanları geçersiz.",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FinanceRow {
    /// Position in this one complete observation, never a persistent UID.
    pub ordinal: u16,
    pub value: FinanceText,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FinanceTable {
    pub kind: FinanceTableKind,
    pub context: FinanceContext,
    pub club_name: String,
    pub rows: Vec<FinanceRow>,
}
impl FinanceTable {
    pub fn validate(&self) -> Result<()> {
        self.context.validate()?;
        if !label(&self.club_name, 512) || self.rows.len() > MAX_FINANCE_ROWS {
            return Err(invalid("Mali tablonun kulübü veya kayıt sınırı geçersiz."));
        }
        for (index, row) in self.rows.iter().enumerate() {
            if usize::from(row.ordinal) != index {
                return Err(invalid(
                    "Mali tablonun tamamı ve satır sırası doğrulanamadı.",
                ));
            }
            row.value.validate(self.kind)?;
        }
        if !within_json_limit(self) {
            return Err(invalid("Mali tablo boyut sınırını aşıyor."));
        }
        Ok(())
    }
}
pub fn parse_table(bytes: &[u8]) -> Result<FinanceTable> {
    if bytes.len() > MAX_FINANCE_BYTES {
        return Err(invalid("Mali tablo boyut sınırını aşıyor."));
    }
    let value: FinanceTable = serde_json::from_slice(bytes)?;
    value.validate()?;
    Ok(value)
}

fn default_limit() -> usize {
    FINANCE_PAGE_SIZE
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FinanceRequest {
    pub kind: FinanceTableKind,
    pub roster_revision: String,
    #[serde(default)]
    pub refresh: bool,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
impl FinanceRequest {
    pub fn validate(&self) -> Result<()> {
        if !label(&self.roster_revision, 128)
            || self.offset > MAX_FINANCE_ROWS
            || !(1..=FINANCE_PAGE_SIZE).contains(&self.limit)
        {
            return Err(invalid("Mali tablo isteği veya sayfa aralığı geçersiz."));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinancePage {
    pub unit: &'static str,
    pub kind: FinanceTableKind,
    pub context: FinanceContext,
    pub club_name: String,
    pub workspace_policy: WorkspacePolicy,
    pub rows: Vec<FinanceRow>,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum FinanceView {
    Unavailable,
    Observed { page: Box<FinancePage> },
}
impl FinanceView {
    pub fn unavailable() -> Self {
        Self::Unavailable
    }
    pub fn validate_for(&self, request: &FinanceRequest) -> Result<()> {
        request.validate()?;
        let Self::Observed { page } = self else {
            return Ok(());
        };
        page.context.validate()?;
        if page.unit != FINANCE_UNIT
            || page.kind != request.kind
            || page.context.capture_revision != request.roster_revision
            || page.offset != request.offset
            || page.limit != request.limit
            || page.total > MAX_FINANCE_ROWS
            || page.context.workspace_scope != page.workspace_policy.scope
            || page.workspace_policy.hidden_information && !page.workspace_policy.editor_enabled
            || !label(&page.club_name, 512)
            || page.rows.len() != page.total.saturating_sub(page.offset).min(page.limit)
        {
            return Err(invalid(
                "Mali tablo sayfası bu istek ve bilgi tercihleriyle eşleşmiyor.",
            ));
        }
        for (position, row) in page.rows.iter().enumerate() {
            if usize::from(row.ordinal) != page.offset + position {
                return Err(invalid("Mali tablo sayfasının kayıt sırası doğrulanamadı."));
            }
            row.value.validate(page.kind)?;
        }
        if !within_json_limit(self) {
            return Err(invalid("Mali tablo sayfası boyut sınırını aşıyor."));
        }
        Ok(())
    }
}

/// Parsing data is not proof of origin. This value is only built after the
/// host's native read, exact peer/context checks and actual root cleanup.
pub struct VerifiedFinanceTable {
    table: FinanceTable,
    policy: WorkspacePolicy,
}
impl Store {
    fn require_finance_context(&self, context: &FinanceContext) -> Result<()> {
        self.require_current_observation()?;
        context.validate()?;
        let policy = self.workspace_policy();
        if self.snapshot().source != Source::Live
            || context.capture_revision != self.roster_revision()
            || context.workspace_scope != policy.scope
            || self
                .snapshot()
                .finances
                .as_ref()
                .is_some_and(|known| known.club_id != context.club_uid)
        {
            return Err(invalid(
                "Mali tablolar için güncel canlı oyun kadrosu gerekli.",
            ));
        }
        Ok(())
    }
    pub fn admit_finance_table(
        &self,
        table: FinanceTable,
        context: &FinanceContext,
        verify_live: impl FnOnce(&FinanceTable) -> Result<()>,
    ) -> Result<VerifiedFinanceTable> {
        self.require_finance_context(context)?;
        table.validate()?;
        if table.context != *context {
            return Err(invalid("Mali tablonun oyun bağlantısı değişti."));
        }
        verify_live(&table)?;
        Ok(VerifiedFinanceTable {
            table,
            policy: self.workspace_policy(),
        })
    }
    pub fn finance_table_page(
        &self,
        verified: &VerifiedFinanceTable,
        context: &FinanceContext,
        request: &FinanceRequest,
    ) -> Result<FinanceView> {
        self.require_finance_context(context)?;
        request.validate()?;
        if verified.table.context != *context
            || verified.policy != self.workspace_policy()
            || verified.table.kind != request.kind
            || request.roster_revision != context.capture_revision
        {
            return Err(invalid(
                "Oyun veya bilgi tercihleri değişti; mali tabloyu yenile.",
            ));
        }
        Ok(FinanceView::Observed {
            page: Box::new(FinancePage {
                unit: FINANCE_UNIT,
                kind: request.kind,
                context: context.clone(),
                club_name: verified.table.club_name.clone(),
                workspace_policy: verified.policy.clone(),
                rows: verified
                    .table
                    .rows
                    .iter()
                    .skip(request.offset)
                    .take(request.limit)
                    .cloned()
                    .collect(),
                total: verified.table.rows.len(),
                offset: request.offset,
                limit: request.limit,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    //! Fictional pure boundary fixtures, never native/financial observations.
    use super::*;
    use serde_json::json;
    fn table(kind: FinanceTableKind) -> FinanceTable {
        let text = match kind {
            FinanceTableKind::Sponsorships => FinanceText::Sponsorships(SponsorshipText {
                name: "Kurgusal sponsor".into(),
                sponsorship_value_per_season: "€ 1,2 milyon\t/ sezon".into(),
                duration: "3 sezon".into(),
                date_string: "Haziran — oyunun metni".into(),
            }),
            FinanceTableKind::DebtsAndLoans => FinanceText::DebtsAndLoans(DebtLoanText {
                title: "Kurgusal borç".into(),
                original_debt: "£ 4,500".into(),
                remaining_debt: "£ 2,500".into(),
                payable_per_month: "—".into(),
                interest: "Oyunun biçimlediği metin\n% 4,5".into(),
            }),
        };
        FinanceTable {
            kind,
            club_name: "Kurgusal kulüp".into(),
            context: FinanceContext {
                host_instance: "host-fixture".into(),
                session_id: "a".repeat(32),
                context_fingerprint: "b".repeat(64),
                capture_revision: "fixture:1".into(),
                workspace_scope: "scope-fixture".into(),
                manager_uid: 11,
                team_uid: 22,
                club_uid: 33,
            },
            rows: vec![FinanceRow {
                ordinal: 0,
                value: text,
            }],
        }
    }
    fn live_store() -> Store {
        let mut store = Store::memory().unwrap();
        let mut snapshot = crate::demo_snapshot();
        snapshot.source = Source::Live;
        snapshot.finances = None;
        store.replace(snapshot).unwrap();
        store
    }
    fn align(mut table: FinanceTable, store: &Store) -> FinanceTable {
        table.context.capture_revision = store.roster_revision();
        table.context.workspace_scope = store.workspace_policy().scope;
        table
    }
    fn request(table: &FinanceTable) -> FinanceRequest {
        FinanceRequest {
            kind: table.kind,
            roster_revision: table.context.capture_revision.clone(),
            refresh: false,
            offset: 0,
            limit: 25,
        }
    }
    #[test]
    fn finite_nine_string_columns_preserve_localized_text_and_reject_raw_authority() {
        for kind in [
            FinanceTableKind::Sponsorships,
            FinanceTableKind::DebtsAndLoans,
        ] {
            let source = table(kind);
            let wire = serde_json::to_value(&source).unwrap();
            assert_eq!(
                parse_table(&serde_json::to_vec(&wire).unwrap()).unwrap(),
                source
            );
            for key in [
                "nativeKey",
                "address",
                "currency",
                "loanUid",
                "propertyValue",
                "endDate",
            ] {
                let mut invalid = wire.clone();
                invalid["rows"][0]["value"]["text"][key] = json!(1);
                assert!(parse_table(&serde_json::to_vec(&invalid).unwrap()).is_err());
            }
            let first = wire["rows"][0]["value"]["text"]
                .as_object()
                .unwrap()
                .keys()
                .next()
                .unwrap()
                .clone();
            for invalid_value in [json!(500), json!(null), json!({"amount":100})] {
                let mut invalid = wire.clone();
                invalid["rows"][0]["value"]["text"][&first] = invalid_value;
                assert!(parse_table(&serde_json::to_vec(&invalid).unwrap()).is_err());
            }
            let mut missing = wire;
            missing["rows"][0]["value"]["text"]
                .as_object_mut()
                .unwrap()
                .remove(&first);
            assert!(parse_table(&serde_json::to_vec(&missing).unwrap()).is_err());
        }
    }
    #[test]
    fn whole_table_type_order_row_cell_and_aggregate_bounds_fail_closed() {
        let original = table(FinanceTableKind::Sponsorships);
        let mut wrong_kind = original.clone();
        wrong_kind.kind = FinanceTableKind::DebtsAndLoans;
        let mut gap = original.clone();
        gap.rows[0].ordinal = 1;
        let mut duplicate = original.clone();
        duplicate.rows.push(duplicate.rows[0].clone());
        for invalid in [wrong_kind, gap, duplicate] {
            assert!(invalid.validate().is_err());
        }
        for name in [
            "x".repeat(MAX_FINANCE_CELL_BYTES + 1),
            "😀".repeat(257),
            "bad\0cell".into(),
        ] {
            let mut invalid = original.clone();
            let FinanceText::Sponsorships(row) = &mut invalid.rows[0].value else {
                panic!()
            };
            row.name = name;
            assert!(invalid.validate().is_err());
        }
        let mut aggregate = original.clone();
        let FinanceText::Sponsorships(row) = &mut aggregate.rows[0].value else {
            panic!()
        };
        row.name = "x".repeat(512);
        row.duration = "x".repeat(512);
        let cell = aggregate.rows[0].value.clone();
        aggregate.rows = (0..MAX_FINANCE_ROWS)
            .map(|ordinal| FinanceRow {
                ordinal: ordinal as u16,
                value: cell.clone(),
            })
            .collect();
        assert!(aggregate.validate().is_err());
        let mut too_many = original;
        let cell = too_many.rows[0].value.clone();
        too_many.rows = (0..=MAX_FINANCE_ROWS)
            .map(|ordinal| FinanceRow {
                ordinal: ordinal as u16,
                value: cell.clone(),
            })
            .collect();
        assert!(too_many.validate().is_err());
    }
    #[test]
    fn huge_typed_cell_fails_before_serialization_and_counter_never_exceeds_budget() {
        use std::io::Write;
        let mut invalid = table(FinanceTableKind::Sponsorships);
        let FinanceText::Sponsorships(row) = &mut invalid.rows[0].value else {
            panic!()
        };
        row.name = "x".repeat(MAX_FINANCE_BYTES * 4);
        assert!(invalid
            .validate()
            .unwrap_err()
            .to_string()
            .contains("metin alanları"));
        let mut budget = JsonBudget {
            bytes: MAX_FINANCE_BYTES - 1,
        };
        budget.write_all(b"a").unwrap();
        assert_eq!(budget.bytes, MAX_FINANCE_BYTES);
        assert!(budget.write_all(b"b").is_err());
        assert_eq!(budget.bytes, MAX_FINANCE_BYTES);
        // Escaping contributes actual encoded JSON bytes, not only UTF-8 cell
        // length. No serialized Vec is created even for an oversized value.
        assert!(within_json_limit(&"\"\\\n".repeat(64)));
        assert!(!within_json_limit(&"\"".repeat(MAX_FINANCE_BYTES / 2)));
    }
    #[test]
    fn editor_off_public_projection_has_derived_unit_and_observed_empty_is_not_unavailable() {
        let store = live_store();
        let mut source = align(table(FinanceTableKind::Sponsorships), &store);
        source.rows.clear();
        let query = request(&source);
        let context = source.context.clone();
        assert!(!store.workspace_policy().editor_enabled);
        let verified = store
            .admit_finance_table(source, &context, |_| Ok(()))
            .unwrap();
        let view = serde_json::to_value(
            store
                .finance_table_page(&verified, &context, &query)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(view["state"], "observed");
        assert_eq!(view["page"]["unit"], FINANCE_UNIT);
        assert_eq!(view["page"]["total"], 0);
        assert_eq!(view["page"]["rows"], json!([]));
        assert_eq!(
            serde_json::to_value(FinanceView::unavailable()).unwrap(),
            json!({"state":"unavailable"})
        );
    }
    #[test]
    fn provenance_policy_ready_capture_and_pagination_remain_bound_at_publication() {
        let mut store = live_store();
        let source = align(table(FinanceTableKind::DebtsAndLoans), &store);
        let context = source.context.clone();
        let query = request(&source);
        assert!(store
            .admit_finance_table(source.clone(), &context, |_| Err(invalid(
                "No native source proof"
            )))
            .is_err());
        let verified = store
            .admit_finance_table(source.clone(), &context, |_| Ok(()))
            .unwrap();
        assert!(store
            .finance_table_page(&verified, &context, &query)
            .is_ok());
        let mut wrong = query.clone();
        wrong.kind = FinanceTableKind::Sponsorships;
        assert!(store
            .finance_table_page(&verified, &context, &wrong)
            .is_err());
        for changed in 0..8 {
            let mut other = context.clone();
            match changed {
                0 => other.host_instance = "other".into(),
                1 => other.session_id = "c".repeat(32),
                2 => other.context_fingerprint = "d".repeat(64),
                3 => other.capture_revision = "other".into(),
                4 => other.workspace_scope = "other".into(),
                5 => other.manager_uid += 1,
                6 => other.team_uid += 1,
                _ => other.club_uid += 1,
            }
            assert!(store.finance_table_page(&verified, &other, &query).is_err());
        }
        let policy = store.workspace_policy();
        store
            .set_workspace_policy(crate::policy::WorkspacePolicyChange {
                scope: policy.scope,
                revision: policy.revision,
                editor_enabled: true,
                hidden_information: false,
            })
            .unwrap();
        assert!(store
            .finance_table_page(&verified, &context, &query)
            .is_err());
        store.mark_observation_unavailable().unwrap();
        assert!(store
            .admit_finance_table(source, &context, |_| Ok(()))
            .is_err());
        assert!(store
            .finance_table_page(&verified, &context, &query)
            .is_err());
    }
    #[test]
    fn finite_request_accepts_no_writer_parser_units_or_unbounded_pages() {
        let source = table(FinanceTableKind::Sponsorships);
        let original = serde_json::to_value(request(&source)).unwrap();
        for key in [
            "context", "address", "path", "fieldId", "unit", "amount", "action",
        ] {
            let mut invalid = original.clone();
            invalid[key] = json!(1);
            assert!(serde_json::from_value::<FinanceRequest>(invalid).is_err());
        }
        for (field, value) in [
            ("limit", json!(0)),
            ("limit", json!(26)),
            ("offset", json!(257)),
        ] {
            let mut invalid = original.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<FinanceRequest>(invalid)
                .unwrap()
                .validate()
                .is_err());
        }
        let mut alias = original;
        alias["kind"] = json!("sponsors");
        assert!(serde_json::from_value::<FinanceRequest>(alias).is_err());
    }
    #[test]
    fn paginated_bridge_projection_keeps_total_ordinals_context_and_fixed_unit() {
        let store = live_store();
        let mut source = align(table(FinanceTableKind::Sponsorships), &store);
        let value = source.rows[0].value.clone();
        source.rows = (0..27)
            .map(|ordinal| FinanceRow {
                ordinal,
                value: value.clone(),
            })
            .collect();
        let context = source.context.clone();
        let mut query = request(&source);
        query.offset = 25;
        let verified = store
            .admit_finance_table(source, &context, |_| Ok(()))
            .unwrap();
        let view = store
            .finance_table_page(&verified, &context, &query)
            .unwrap();
        view.validate_for(&query).unwrap();
        let FinanceView::Observed { page } = &view else {
            panic!()
        };
        assert_eq!(page.total, 27);
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.rows[0].ordinal, 25);
        for changed in 0..5 {
            let mut invalid = view.clone();
            let FinanceView::Observed { page } = &mut invalid else {
                panic!()
            };
            match changed {
                0 => page.unit = "GBP",
                1 => page.kind = FinanceTableKind::DebtsAndLoans,
                2 => page.rows[0].ordinal = 0,
                3 => page.workspace_policy.scope = "other".into(),
                _ => {
                    page.rows.pop();
                }
            }
            assert!(invalid.validate_for(&query).is_err());
        }
    }
}
