//! Public, read-only financial tables inside the existing Assistant game page.
//!Only closed authenticated host text projections reach this module.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FinanceKind {
    Sponsorships,
    DebtsAndLoans,
}
impl FinanceKind {
    fn key(self) -> &'static str {
        match self {
            Self::Sponsorships => "sponsorships",
            Self::DebtsAndLoans => "debtsAndLoans",
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Sponsorships => 0,
            Self::DebtsAndLoans => 1,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Sponsorships => "Sponsorlar",
            Self::DebtsAndLoans => "Borçlar / Krediler",
        }
    }
    fn columns(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Sponsorships => &[
                ("name", "Ad"),
                ("sponsorshipValuePerSeason", "Sezonluk değer"),
                ("duration", "Süre"),
                ("dateString", "Bitiş bilgisi"),
            ],
            Self::DebtsAndLoans => &[
                ("title", "Başlık"),
                ("originalDebt", "İlk borç"),
                ("remainingDebt", "Kalan borç"),
                ("payablePerMonth", "Aylık ödeme"),
                ("interest", "Faiz"),
            ],
        }
    }
}

fn keys(value: &Value, expected: &[&str]) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() == expected.len() && object.keys().all(|key| expected.contains(&key.as_str()))
    })
}
fn label(value: &Value, maximum: usize) -> bool {
    value.as_str().is_some_and(|text| {
        !text.trim().is_empty() && text.len() <= maximum && !text.chars().any(char::is_control)
    })
}
fn uid(value: &Value) -> bool {
    value
        .as_u64()
        .is_some_and(|value| (1..=i32::MAX as u64).contains(&value))
}
fn cell(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        text.len() <= 2048
            && text.encode_utf16().count() <= 512
            && !text
                .chars()
                .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    })
}
fn context(value: &Value) -> bool {
    keys(
        value,
        &[
            "hostInstance",
            "sessionId",
            "contextFingerprint",
            "captureRevision",
            "workspaceScope",
            "managerUid",
            "teamUid",
            "clubUid",
        ],
    ) && label(&value["hostInstance"], 128)
        && value["sessionId"].as_str().is_some_and(|session| {
            session.len() == 32
                && session
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        && digest_string(&value["contextFingerprint"])
        && value["captureRevision"]
            .as_str()
            .is_some_and(valid_revision)
        && label(&value["workspaceScope"], 128)
        && ["managerUid", "teamUid", "clubUid"]
            .iter()
            .all(|key| uid(&value[*key]))
}

pub(super) fn validate_finance_view(
    value: &Value,
    kind: FinanceKind,
    offset: usize,
    revision: &str,
    policy: &Value,
) -> Result<()> {
    if value["state"] == "unavailable" && keys(value, &["state"]) {
        return Ok(());
    }
    if value["state"] != "observed" || !keys(value, &["state", "page"]) {
        return Err("Finans tablosunun gözlem durumu doğrulanamadı.".into());
    }
    let page = &value["page"];
    let current = &page["context"];
    let visible_policy = &page["workspacePolicy"];
    if !keys(
        page,
        &[
            "kind",
            "unit",
            "context",
            "clubName",
            "workspacePolicy",
            "rows",
            "total",
            "offset",
            "limit",
        ],
    ) || page["kind"] != kind.key()
        || page["unit"] != "gameFormattedText"
        || !context(current)
        || current["captureRevision"] != revision
        || current["workspaceScope"] != policy["scope"]
        || !label(&page["clubName"], 512)
        || !keys(
            visible_policy,
            &["scope", "revision", "editorEnabled", "hiddenInformation"],
        )
        || ["scope", "revision", "editorEnabled", "hiddenInformation"]
            .iter()
            .any(|key| visible_policy[*key] != policy[*key])
        || visible_policy["editorEnabled"].as_bool().is_none()
        || visible_policy["hiddenInformation"].as_bool().is_none()
        || (visible_policy["hiddenInformation"] == true && visible_policy["editorEnabled"] != true)
        || visible_policy["revision"].as_u64().is_none()
    {
        return Err(
            "Finans tablosu güncel kulüp, kadro veya bilgi tercihleriyle eşleşmiyor.".into(),
        );
    }
    let total = page["total"]
        .as_u64()
        .filter(|total| *total <= 256)
        .ok_or("Finans tablosunun toplamı doğrulanamadı.")?;
    if offset > 256
        || !offset.is_multiple_of(25)
        || page["offset"].as_u64() != Some(offset as u64)
        || page["limit"] != 25
    {
        return Err("Finans tablosunun sayfa aralığı doğrulanamadı.".into());
    }
    let rows = page["rows"]
        .as_array()
        .filter(|rows| rows.len() as u64 == 25.min(total.saturating_sub(offset as u64)))
        .ok_or("Finans tablosunun satırları eksik veya fazla.".to_owned())?;
    let fields: Vec<_> = kind.columns().iter().map(|(key, _)| *key).collect();
    for (index, row) in rows.iter().enumerate() {
        let value = &row["value"];
        let text = &value["text"];
        if !keys(row, &["ordinal", "value"])
            || row["ordinal"].as_u64() != Some((offset + index) as u64)
            || !keys(value, &["kind", "text"])
            || value["kind"] != kind.key()
            || !keys(text, &fields)
            || fields.iter().any(|field| !cell(&text[*field]))
        {
            return Err("Finans satırının türü, sırası veya oyun metni doğrulanamadı.".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingFinance {
    kind: FinanceKind,
    offset: usize,
    sequence: u64,
}
#[derive(Default)]
pub(super) struct FinanceWorkspace {
    active: Option<FinanceKind>,
    pages: [Value; 2],
    offsets: [usize; 2],
    world: Value,
    policy: Value,
    sequence: u64,
    pending: Option<PendingFinance>,
    notice: Option<String>,
}
impl FinanceWorkspace {
    pub(super) fn active(&self) -> bool {
        self.active.is_some()
    }
    fn back_to_overview(&mut self) -> bool {
        self.active.take().is_some()
    }
    fn advance(&mut self) {
        // At exhaustion no new read can be admitted; an old receipt never
        // regains its identity by wrapping a cache generation.
        self.sequence = self.sequence.saturating_add(1);
        self.pending = None;
    }
    pub(super) fn clear_projection(&mut self) {
        self.advance();
        self.pages = [Value::Null, Value::Null];
        self.world = Value::Null;
        self.policy = Value::Null;
        self.notice = None;
    }
    pub(super) fn cancel_read(&mut self) {
        if self.pending.is_some() {
            self.advance();
            self.notice =
                Some("Okuma tamamlanmadı. Tabloyu yeniden açabilir veya yenileyebilirsin.".into());
        }
    }
    pub(super) fn failed_read(&mut self) -> bool {
        if self.pending.is_some() {
            self.clear_projection();
            self.notice = Some("Finans tablosu okunamadı. Eski satırlar gösterilmiyor; hazır olduğunda yeniden yenile.".into());
            true
        } else {
            false
        }
    }
    fn begin(&mut self, kind: FinanceKind, refresh: bool) -> Result<PendingFinance> {
        if self.pending.is_some() || self.sequence == u64::MAX {
            return Err("Önce mevcut finans okumasının tamamlanmasını bekle.".into());
        }
        self.advance();
        if refresh {
            self.pages = [Value::Null, Value::Null];
            self.offsets[kind.index()] = 0;
        } else {
            self.pages[kind.index()] = Value::Null;
        }
        self.notice = None;
        let request = PendingFinance {
            kind,
            offset: self.offsets[kind.index()],
            sequence: self.sequence,
        };
        self.pending = Some(request);
        Ok(request)
    }
    fn accepts(&self, kind: FinanceKind, offset: usize, sequence: u64) -> bool {
        self.pending
            == Some(PendingFinance {
                kind,
                offset,
                sequence,
            })
            && self.sequence == sequence
            && self.offsets[kind.index()] == offset
    }
    fn install(&mut self, value: Value, policy: Value, request: PendingFinance) -> Result<()> {
        if !self.accepts(request.kind, request.offset, request.sequence) {
            return Ok(());
        }
        if value["state"] == "observed" {
            let world = &value["page"]["context"];
            // Actual LiveGame hostInstance differs from the private bridge
            // descriptor digest in policy. Bind both, never compare them as
            // though they were the same identity representation.
            if (!self.world.is_null() && self.world != *world)
                || (!self.policy.is_null() && self.policy != policy)
            {
                self.clear_projection();
                return Err("Finans tablosunun kulüp bağlantısı değişti. Load Game ile güncel kulübü yükle.".into());
            }
            self.world = world.clone();
        }
        self.policy = policy;
        self.pages[request.kind.index()] = value;
        self.pending = None;
        Ok(())
    }
}

impl State {
    fn finance_read_allowed(&self) -> bool {
        self.context_verified
            && !self.refresh_required
            && !self.refresh_projection
            && !self.resume_needed
            && self.resume_receiver.is_none()
            && self.pending_tactic.is_none()
            && self.pending_staff.is_none()
            && !self.batch_active
            && !self.staff.publication
            && !self.tactic_publication
    }
    fn finance_current(&self, kind: FinanceKind) -> bool {
        let Ok(revision) = self.local_revision() else {
            return false;
        };
        let value = &self.finance.pages[kind.index()];
        !value.is_null()
            && self.finance_read_allowed()
            && response_allowed(&self.finance.policy, &self.policy)
            && validate_finance_view(
                value,
                kind,
                self.finance.offsets[kind.index()],
                &revision,
                &self.policy,
            )
            .is_ok()
            && (value["state"] != "observed" || self.finance.world == value["page"]["context"])
    }
    fn read_finance(&mut self, config: &Config, kind: FinanceKind, refresh: bool) -> Result<()> {
        if !self.finance_read_allowed() {
            self.finance.clear_projection();
            self.render_screen()?;
            return Err("Önce açık işlemin sonucunu ve güncel kulüp görünümünü doğrula. Finans tablosu okunmadı.".into());
        }
        if self.receiver.is_some() {
            return Err("Önce mevcut isteğin tamamlanmasını bekle.".into());
        }
        let request = self.finance.begin(kind, refresh)?;
        if let Err(error) = self.local_read(
            config,
            LocalView::Finance {
                kind,
                offset: request.offset,
                sequence: request.sequence,
            },
            "financeTables",
            json!({"kind":kind.key(),"refresh":refresh,"offset":request.offset,"limit":25}),
            false,
        ) {
            self.finance.failed_read();
            self.render_screen()?;
            return Err(error);
        }
        Ok(())
    }
    pub(super) fn accept_finance(
        &mut self,
        data: Guarded,
        revision: &str,
        kind: FinanceKind,
        offset: usize,
        sequence: u64,
    ) -> Result<()> {
        if !self.finance.accepts(kind, offset, sequence) {
            return Ok(());
        }
        if !self.finance_read_allowed()
            || !response_allowed(&data.policy, &self.policy)
            || !visibility_can_publish(data.observed, self.visibility_barrier)
            || self.local_revision().as_deref() != Ok(revision)
        {
            self.finance.clear_projection();
            return Ok(());
        }
        if let Err(error) = validate_finance_view(&data.value, kind, offset, revision, &self.policy)
        {
            self.finance.failed_read();
            return Err(error);
        }
        self.finance.install(
            data.value,
            data.policy,
            PendingFinance {
                kind,
                offset,
                sequence,
            },
        )
    }
    pub(super) fn finance_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            2500 | 2501 => {
                let kind = if event == 2500 {
                    FinanceKind::Sponsorships
                } else {
                    FinanceKind::DebtsAndLoans
                };
                self.finance.active = Some(kind);
                self.navigation_state.go(Screen::Club);
                if !self.finance_current(kind) {
                    self.read_finance(config, kind, false)?;
                }
            }
            2502 => self.finance.active = None,
            2503 => {
                let kind = self.finance.active.ok_or("Önce bir finans tablosu seç.")?;
                self.read_finance(config, kind, true)?;
            }
            2504..=2506 => {
                let kind = self.finance.active.ok_or("Önce bir finans tablosu seç.")?;
                if !self.finance_current(kind) {
                    return Err("Sayfa değiştirmeden önce finans tablosunu yenile.".into());
                }
                let offset = self.finance.offsets[kind.index()];
                let total = self.finance.pages[kind.index()]["page"]["total"]
                    .as_u64()
                    .unwrap_or(0) as usize;
                let next = match event {
                    2504 => offset.saturating_sub(25),
                    2505 if offset + 25 < total => offset + 25,
                    2506 => 0,
                    _ => offset,
                };
                if next != offset {
                    self.finance.offsets[kind.index()] = next;
                    self.read_finance(config, kind, false)?;
                }
            }
            _ => return Err("Finans sayfası işlemi desteklenmiyor.".into()),
        }
        Ok(())
    }
    pub(super) fn finance_back(&mut self) -> bool {
        self.navigation_state.current == Screen::Club && self.finance.back_to_overview()
    }
    pub(super) fn draw_finance_tabs(&mut self, content: P) -> Result<()> {
        let row = self.row(content)?;
        for (label, event) in [
            ("Finans özeti", 2502),
            ("Sponsorlar", 2500),
            ("Borçlar / Krediler", 2501),
        ] {
            let button = self.command_button(row, label, event)?;
            let enabled = event == 2502 || (self.finance_read_allowed() && self.receiver.is_none());
            self.ui.enabled(&mut self.runtime, button, enabled)?;
        }
        Ok(())
    }
    fn finance_table_row(&mut self, parent: P, cells: &[String], header: bool) -> Result<()> {
        let row = self.row(parent)?;
        self.ui
            .number(&mut self.runtime, row, "marginBottom", 8.0, true)?;
        for (index, text) in cells.iter().enumerate() {
            let cell = self.create(ELEMENT, Some(row))?;
            self.ui
                .number(&mut self.runtime, cell, "flexBasis", 0.0, true)?;
            self.ui.number(
                &mut self.runtime,
                cell,
                "flexGrow",
                if index == 0 { 1.5 } else { 1.0 },
                false,
            )?;
            self.ui
                .number(&mut self.runtime, cell, "flexShrink", 1.0, false)?;
            self.ui
                .number(&mut self.runtime, cell, "minWidth", 0.0, true)?;
            self.ui
                .number(&mut self.runtime, cell, "marginRight", 10.0, true)?;
            self.paragraph(cell, text)?;
        }
        if header {
            self.ui.color(
                &mut self.runtime,
                row,
                "backgroundColor",
                [0.62, 0.28, 0.20],
            )?;
        }
        Ok(())
    }
    pub(super) fn draw_finance(&mut self, content: P) -> Result<()> {
        let Some(kind) = self.finance.active else {
            return Ok(());
        };
        self.heading(content, kind.label())?;
        let value = self.finance.pages[kind.index()].clone();
        let current = self.finance_current(kind);
        let club = if current && value["state"] == "observed" {
            value["page"]["clubName"].as_str()
        } else {
            self.roster
                .as_ref()
                .and_then(|roster| roster.summary["club"].as_str())
        }
        .unwrap_or("Yönettiğin kulüp")
        .to_owned();
        self.paragraph(content, &club)?;
        self.paragraph(
            content,
            "Oyunun hazırladığı metinler gösterilir. Bu tablolarda düzenleme yapılmaz.",
        )?;
        let actions = self.row(content)?;
        let refresh = self.command_button(actions, "Oyundan yenile", 2503)?;
        let refresh_enabled = self.finance_read_allowed() && self.receiver.is_none();
        self.ui
            .enabled(&mut self.runtime, refresh, refresh_enabled)?;
        self.command_button(actions, "Finans özetine dön", 2502)?;
        self.command_button(actions, "Ana sayfa", 1)?;
        if let Some(notice) = self.finance.notice.clone() {
            self.paragraph(content, &notice)?;
        }
        if self.finance.pending.is_some() {
            return self.paragraph(content, "Finans tablosu oyundan okunuyor…");
        }
        if !current {
            self.finance.pages[kind.index()] = Value::Null;
            return self.paragraph(content,"Güncel finans tablosu henüz hazır değil. Eski satırlar gösterilmiyor; Oyundan yenile ile yeniden oku.");
        }
        if value["state"] == "unavailable" {
            return self.paragraph(content,"Bu finans tablosu şu anda oyundan okunamıyor. Bu durum, tablonun boş olduğu anlamına gelmez.");
        }
        let page = &value["page"];
        let total = page["total"].as_u64().ok_or("Finans toplamı eksik.")? as usize;
        let offset = page["offset"].as_u64().ok_or("Finans konumu eksik.")? as usize;
        let rows = page["rows"].as_array().ok_or("Finans satırları eksik.")?;
        self.paragraph(
            content,
            &format!(
                "{}–{} / {total} kayıt",
                if rows.is_empty() { 0 } else { offset + 1 },
                if rows.is_empty() {
                    0
                } else {
                    offset + rows.len()
                }
            ),
        )?;
        let headers: Vec<_> = kind
            .columns()
            .iter()
            .map(|(_, label)| (*label).to_owned())
            .collect();
        self.finance_table_row(content, &headers, true)?;
        for row in rows {
            let fields: Vec<_> = kind
                .columns()
                .iter()
                .map(|(key, _)| row["value"]["text"][*key].as_str().unwrap_or("").to_owned())
                .collect();
            self.finance_table_row(content, &fields, false)?;
        }
        if total == 0 {
            self.paragraph(content, "Oyundan okundu: bu tabloda kayıt yok.")?;
        } else if rows.is_empty() {
            self.paragraph(
                content,
                "Bu sayfada kayıt kalmadı. İlk sayfaya dönerek güncel kayıtları görebilirsin.",
            )?;
        }
        let pagination = self.row(content)?;
        let first = self.command_button(pagination, "İlk sayfa", 2506)?;
        self.ui.enabled(&mut self.runtime, first, offset > 0)?;
        let previous = self.command_button(pagination, "Önceki 25", 2504)?;
        self.ui.enabled(&mut self.runtime, previous, offset > 0)?;
        let next = self.command_button(pagination, "Sonraki 25", 2505)?;
        self.ui
            .enabled(&mut self.runtime, next, offset + 25 < total)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> Value {
        json!({"scope":"workspace:1","revision":4,"editorEnabled":false,"hiddenInformation":false,"hostInstance":"descriptor-digest:1"})
    }
    fn fixture(kind: FinanceKind, offset: usize, total: usize) -> Value {
        let policy = policy();
        let visible_policy: serde_json::Map<String, Value> =
            ["scope", "revision", "editorEnabled", "hiddenInformation"]
                .into_iter()
                .map(|key| (key.to_owned(), policy[key].clone()))
                .collect();
        let text: serde_json::Map<String, Value> = kind
            .columns()
            .iter()
            .map(|(key, _)| ((*key).to_owned(), json!("Source fixture text")))
            .collect();
        let rows: Vec<_> = (offset..total.min(offset + 25))
            .map(|ordinal| json!({"ordinal":ordinal,"value":{"kind":kind.key(),"text":text}}))
            .collect();
        json!({"state":"observed","page":{
            "kind":kind.key(),"unit":"gameFormattedText",
            "context":{"hostInstance":"live-game-host:1","sessionId":"a".repeat(32),"contextFingerprint":"b".repeat(64),"captureRevision":"capture:1","workspaceScope":"workspace:1","managerUid":11,"teamUid":12,"clubUid":13},
            "clubName":"Observed Club Full Name","workspacePolicy":visible_policy,
            "rows":rows,"total":total,"offset":offset,"limit":25}})
    }
    fn checked(value: &Value, kind: FinanceKind, offset: usize) -> Result<()> {
        validate_finance_view(value, kind, offset, "capture:1", &policy())
    }

    #[test]
    fn public_tables_keep_exact_core_text_unions_without_editor_privilege() {
        for kind in [FinanceKind::Sponsorships, FinanceKind::DebtsAndLoans] {
            let value = fixture(kind, 0, 1);
            checked(&value, kind, 0).unwrap();
            // Actual host identity and descriptor digest are intentionally
            // distinct; each is retained in its own authenticated role.
            assert_ne!(
                value["page"]["context"]["hostInstance"],
                policy()["hostInstance"]
            );
            let core: fm27_core::finance_tables::FinanceText =
                serde_json::from_value(value["page"]["rows"][0]["value"].clone()).unwrap();
            assert_eq!(
                serde_json::to_value(core).unwrap(),
                value["page"]["rows"][0]["value"]
            );
            assert_eq!(
                kind.columns().len(),
                if kind == FinanceKind::Sponsorships {
                    4
                } else {
                    5
                }
            );
        }
        assert!(callback(2500).is_ok());
        assert!(callback(2506).is_ok());
        assert!(callback(2507).is_err());
    }
    #[test]
    fn observed_empty_unavailable_and_missing_are_distinct() {
        for kind in [FinanceKind::Sponsorships, FinanceKind::DebtsAndLoans] {
            let empty = fixture(kind, 0, 0);
            checked(&empty, kind, 0).unwrap();
            assert_eq!(empty["page"]["total"], 0);
            assert_eq!(empty["page"]["rows"], json!([]));
            checked(&json!({"state":"unavailable"}), kind, 0).unwrap();
            assert!(checked(&Value::Null, kind, 0).is_err());
            assert!(checked(
                &json!({"state":"unavailable","page":empty["page"]}),
                kind,
                0
            )
            .is_err());
            let mut missing = empty;
            missing["page"].as_object_mut().unwrap().remove("rows");
            assert!(checked(&missing, kind, 0).is_err());
        }
    }
    #[test]
    fn field_units_types_kind_and_requested_page_cannot_be_rebound() {
        for kind in [FinanceKind::Sponsorships, FinanceKind::DebtsAndLoans] {
            let value = fixture(kind, 25, 51);
            checked(&value, kind, 25).unwrap();
            assert_eq!(value["page"]["rows"][0]["ordinal"], 25);
            for change in 0..9 {
                let mut bad = value.clone();
                match change {
                    0 => bad["page"]["unit"] = json!("moneyGbp"),
                    1 => bad["page"]["rows"][0]["value"]["text"][kind.columns()[0].0] = json!(0),
                    2 => bad["page"]["rows"][0]["value"]["text"]["nativeValue"] = json!(7),
                    3 => bad["page"]["rows"][0]["value"]["kind"] = json!("other"),
                    4 => bad["page"]["rows"][0]["ordinal"] = json!(0),
                    5 => bad["page"]["offset"] = json!(0),
                    6 => bad["page"]["limit"] = json!(26),
                    7 => bad["page"]["total"] = json!(257),
                    _ => {
                        bad["page"]["rows"].as_array_mut().unwrap().pop();
                    }
                }
                assert!(checked(&bad, kind, 25).is_err());
            }
        }
    }
    #[test]
    fn current_context_policy_and_exact_string_bounds_are_required() {
        let kind = FinanceKind::Sponsorships;
        let value = fixture(kind, 0, 1);
        for field in [
            "captureRevision",
            "workspaceScope",
            "sessionId",
            "contextFingerprint",
            "managerUid",
            "teamUid",
            "clubUid",
        ] {
            let mut bad = value.clone();
            bad["page"]["context"][field] = Value::Null;
            assert!(checked(&bad, kind, 0).is_err());
        }
        let mut changed = value.clone();
        changed["page"]["workspacePolicy"]["revision"] = json!(5);
        assert!(checked(&changed, kind, 0).is_err());
        let mut boundary = value.clone();
        boundary["page"]["rows"][0]["value"]["text"]["name"] = json!("🙂".repeat(256));
        checked(&boundary, kind, 0).unwrap();
        boundary["page"]["rows"][0]["value"]["text"]["name"] = json!("🙂".repeat(257));
        assert!(checked(&boundary, kind, 0).is_err());
        boundary["page"]["rows"][0]["value"]["text"]["name"] = json!("bad\u{0001}");
        assert!(checked(&boundary, kind, 0).is_err());
        // Actual typed empty strings remain rows; they are never fabricated
        // from absent fields or mistaken for an observed empty table.
        let mut blank = value;
        blank["page"]["rows"][0]["value"]["text"]["name"] = json!("");
        checked(&blank, kind, 0).unwrap();
        for (key, _) in kind.columns() {
            blank["page"]["rows"][0]["value"]["text"][*key] = json!(" ");
        }
        checked(&blank, kind, 0).unwrap();
        assert_eq!(blank["page"]["total"], 1);
        assert_eq!(blank["page"]["rows"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn cache_generation_rejects_detached_or_revoked_old_reads() {
        let kind = FinanceKind::Sponsorships;
        let mut workspace = FinanceWorkspace {
            active: Some(kind),
            offsets: [25, 50],
            ..Default::default()
        };
        let old = workspace.begin(kind, false).unwrap();
        workspace.cancel_read();
        assert!(!workspace.accepts(kind, 25, old.sequence));
        workspace
            .install(fixture(kind, 25, 30), policy(), old)
            .unwrap();
        assert!(workspace.pages.iter().all(Value::is_null));
        let fresh = workspace.begin(kind, false).unwrap();
        assert!(fresh.sequence > old.sequence);
        workspace.clear_projection();
        assert!(!workspace.accepts(kind, 25, fresh.sequence));
        assert_eq!(workspace.active, Some(kind));
        assert_eq!(workspace.offsets, [25, 50]);
        assert!(workspace.world.is_null());
        assert!(workspace.back_to_overview());
        assert!(!workspace.back_to_overview());
        assert!(!FinanceWorkspace::default().active());
    }
    #[test]
    fn refresh_failure_drops_all_rows_and_foreign_club_cannot_share_cache() {
        let mut workspace = FinanceWorkspace::default();
        let sponsor = workspace.begin(FinanceKind::Sponsorships, false).unwrap();
        workspace
            .install(fixture(sponsor.kind, 0, 1), policy(), sponsor)
            .unwrap();
        let debt = workspace.begin(FinanceKind::DebtsAndLoans, false).unwrap();
        let mut foreign = fixture(debt.kind, 0, 1);
        foreign["page"]["context"]["clubUid"] = json!(99);
        assert!(workspace.install(foreign, policy(), debt).is_err());
        assert!(workspace.pages.iter().all(Value::is_null));
        assert!(workspace.pending.is_none());
        let sponsor = workspace.begin(FinanceKind::Sponsorships, false).unwrap();
        workspace
            .install(fixture(sponsor.kind, 0, 1), policy(), sponsor)
            .unwrap();
        let debt = workspace.begin(FinanceKind::DebtsAndLoans, false).unwrap();
        workspace
            .install(fixture(debt.kind, 0, 1), policy(), debt)
            .unwrap();
        assert!(workspace.pages.iter().all(|value| !value.is_null()));
        workspace.begin(FinanceKind::Sponsorships, true).unwrap();
        assert!(workspace.pages.iter().all(Value::is_null));
        assert!(workspace.failed_read());
        assert!(workspace.pages.iter().all(Value::is_null));
        assert!(workspace.pending.is_none());
        assert!(workspace.notice.is_some());
    }
}
