//! In-game file workflow. These actions only call the Rust file host; they do
//! not inspect or apply the game's active tactic.
use super::*;

fn validate_review(value: &Value, revision: &str, policy: &Value) -> Result<()> {
    let generated = value["formationGenerated"]
        .as_bool()
        .ok_or("Taktik üretim türü doğrulanamadı.")?;
    if value["state"] != "filePreview"
        || value["rosterRevision"] != revision
        || value["policyRevision"] != policy["revision"]
        || value["manualLoadRequired"] != true
        || value["gameChanged"] != false
        || value["gameImportVerified"] != false
        || value["formationAndRolesPreserved"].as_bool() != Some(!generated)
        || value["individualInstructionsReset"].as_bool() != Some(generated)
        || value["playerOverridesCleared"].as_bool() != Some(generated)
        || value["resultRoles"]
            .as_array()
            .is_none_or(|v| v.len() != 22)
        || !digest_string(&value["payloadSha256"])
        || value["changes"]
            .as_array()
            .is_none_or(|v| (!generated && v.is_empty()) || v.len() > 28)
        || value["template"]["roles"]
            .as_array()
            .is_none_or(|v| v.len() != 22)
    {
        return Err("Taktik dosyası incelemesi güncel taslakla eşleşmiyor.".into());
    }
    Ok(())
}
impl State {
    pub(super) fn accept_tactic_file_review(
        &mut self,
        data: Guarded,
        revision: &str,
        turn: i64,
        scope: String,
        host: String,
    ) -> Result<()> {
        validate_review(&data.value, revision, &data.policy)?;
        self.tactics.file_review = data.value;
        self.tactics.file_policy = data.policy;
        self.tactics.file_saved = Value::Null;
        self.tactics.file_turn = Some(AiDraftTurn {
            id: turn,
            scope,
            host,
        });
        self.tactics.reload = self.tactics.files.is_null();
        self.navigation_state.go(Screen::Tactics);
        self.render_screen()
    }
    fn tactic_file_save_ready(&self) -> bool {
        self.context_verified
            && !self.refresh_required
            && self.tactics.file_saved.is_null()
            && self.tactics.file_policy == self.policy
            && self.ai_draft_turn_ready(self.tactics.file_turn.as_ref(), "tactics")
            && self
                .local_revision()
                .is_ok_and(|revision| self.tactics.file_review["rosterRevision"] == revision)
            && self.ai.last_tactic_turn.as_ref().is_some_and(|latest| {
                self.tactics.file_turn.as_ref().is_some_and(|review| {
                    latest.id == review.id
                        && latest.scope == review.scope
                        && latest.host == review.host
                })
            })
    }
    pub(super) fn tactic_file_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            1620 => {
                if self.ai.action_receiver.is_some()
                    || self.ai.pending.is_some()
                    || self.conversation["busy"] == true
                {
                    return Err("Önce mevcut AI isteğinin tamamlanmasını bekle veya durdur.".into());
                }
                self.ai.purpose = AiPurpose::Tactics;
                self.navigation_state.go(Screen::Chat);
                self.begin_ai_poll(config)?;
            }
            1621 => {
                if !self.tactic_file_save_ready() {
                    return Err("Önce güncel AI taktik dosyasını incele. Kaydedilen dosyayı oyunun Taktikler ekranından yükleyebilirsin.".into());
                }
                let revision = self.local_revision()?;
                let turn = self
                    .tactics
                    .file_turn
                    .as_ref()
                    .ok_or("İncelenen AI yanıtı bulunamadı.")?
                    .id;
                let policy = self.policy["revision"].clone();
                let payload = self.tactics.file_review["payloadSha256"].clone();
                let path = config.bridge.clone();
                self.begin(move || {
                    let data = guarded_read(&path,"exportTacticFileTurn",json!({"rosterRevision":revision,"policyRevision":policy,"turnId":turn,"payloadSha256":payload}))?;
                    if data.value["state"] != "fileSaved" || data.value["payloadSha256"] != payload
                        || data.value["manualLoadRequired"] != true || data.value["gameChanged"] != false || data.value["gameImportVerified"] != false
                        || !digest_string(&data.value["sha256"]) {return Err("Taktik dosyasının kaydetme sonucu doğrulanamadı. Yeniden kaydetmeden önce Tactics klasörünü kontrol et.".into());}
                    Ok(Response::TacticFileSaved {data,revision})
                })?;
            }
            1622 => self.begin_tactics_read(config)?,
            1623 => self.tactics.file_options_open = !self.tactics.file_options_open,
            1624 => self.tactics.file_index = self.tactics.file_index.saturating_sub(1),
            1625 => {
                let count = self.tactics.files["savedTactics"]
                    .as_array()
                    .map_or(0, Vec::len);
                self.tactics.file_index =
                    (self.tactics.file_index + 1).min(count.saturating_sub(1));
            }
            _ => {}
        }
        self.render_screen()
    }
    pub(super) fn draw_tactics(&mut self, content: P) -> Result<()> {
        self.quiet(content, "Hazırla → İncele → .fmf kaydet → FM’de yükle")?;
        let toolbar = self.row(content)?;
        self.ui
            .number(&mut self.runtime, toolbar, "marginTop", 16.0, true)?;
        let prepare = self.command_button(toolbar, "AI ile taktik hazırla", 1620)?;
        self.primary(prepare)?;
        let review = self.command_button(toolbar, "Son taktik yanıtını incele", 57)?;
        let review_ready = self.ai_tactic_review_ready() && self.receiver.is_none();
        self.ui.enabled(&mut self.runtime, review, review_ready)?;
        self.command_button(
            toolbar,
            if self.tactics.file_options_open {
                "Taktik listesini kapat"
            } else {
                "Kaydedilmiş taktikler"
            },
            1623,
        )?;
        if self.tactics.file_review.is_null() {
            let empty = self.panel(content)?;
            self.heading(empty, "Sen oyun tarzını anlat, Asistan planı hazırlasın.")?;
            self.paragraph(empty, "Topa sahipken ve top rakipteyken dizilişini, oyuncu rollerini ve takım talimatlarını kadrona göre birlikte oluştur.")?;
            self.quiet(
                empty,
                "AI yanıtını incelediğinde iki evre ve kaydetme düğmesi burada görünecek.",
            )?;
        } else {
            let review = self.tactics.file_review.clone();
            let proposal = self.panel(content)?;
            self.heading(
                proposal,
                review["proposal"]["name"]
                    .as_str()
                    .unwrap_or("Taktik dosyan"),
            )?;
            self.paragraph(
                proposal,
                review["proposal"]["explanation"]
                    .as_str()
                    .unwrap_or("Açıklama okunamadı."),
            )?;
            if self.tactics.file_saved.is_null() {
                let button =
                    self.command_button(proposal, "Tactics klasörüne kaydet (.fmf)", 1621)?;
                self.primary(button)?;
                let enabled = self.receiver.is_none() && self.tactic_file_save_ready();
                self.ui.enabled(&mut self.runtime, button, enabled)?;
                self.quiet(proposal, "Bu adım bir dosya oluşturur. Etkin taktiği FM’nin kendi Taktikler ekranından yükleyebilirsin.")?;
            } else {
                let saved = self.tactics.file_saved.clone();
                let done = self.label(
                    proposal,
                    &format!(
                        "Taktik dosyan hazır · {}",
                        saved["fileName"].as_str().unwrap_or("Dosya adı okunamadı.")
                    ),
                )?;
                self.ui
                    .rgb(&mut self.runtime, done, "color", page_design::POSITIVE)?;
                self.ui
                    .number(&mut self.runtime, done, "marginBottom", 6.0, true)?;
                self.quiet(proposal, "FM’de Taktikler ekranındaki yükleme menüsünden bu dosyayı seçebilirsin. Önceki taktiğine dönmek için onun dosyasını yeniden yükle.")?;
            }
            let phases = self.row(content)?;
            for (phase, title, formation) in [
                ("inPossession", "Topa sahipken", "inPossessionFormation"),
                (
                    "outOfPossession",
                    "Top rakipteyken",
                    "outOfPossessionFormation",
                ),
            ] {
                let panel = self.panel(phases)?;
                self.ui
                    .number(&mut self.runtime, panel, "flexGrow", 1.0, false)?;
                self.ui
                    .number(&mut self.runtime, panel, "flexBasis", 300.0, true)?;
                self.ui
                    .number(&mut self.runtime, panel, "marginRight", 12.0, true)?;
                self.heading(panel, title)?;
                let formation_label = self.label(
                    panel,
                    review[formation].as_str().unwrap_or("Serbest diziliş"),
                )?;
                self.ui
                    .number(&mut self.runtime, formation_label, "fontSize", 23.0, true)?;
                self.ui.number(
                    &mut self.runtime,
                    formation_label,
                    "marginBottom",
                    16.0,
                    true,
                )?;
                for (index, role) in review["resultRoles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|role| role["phase"] == phase)
                    .take(11)
                    .enumerate()
                {
                    let row = self.row(panel)?;
                    self.ui
                        .enumeration(&mut self.runtime, row, "flexWrap", "Wrap", "NoWrap")?;
                    self.pad(row, 8.0, 7.0)?;
                    if index % 2 == 0 {
                        self.ui
                            .rgb(&mut self.runtime, row, "backgroundColor", RAIL)?;
                    }
                    let position = self.quiet(
                        row,
                        &format!(
                            "{} · {}",
                            role["slot"].as_u64().unwrap_or(0) + 1,
                            role["position"].as_str().unwrap_or("Konum")
                        ),
                    )?;
                    self.ui
                        .number(&mut self.runtime, position, "width", 82.0, true)?;
                    self.ui
                        .number(&mut self.runtime, position, "flexShrink", 0.0, false)?;
                    let label = self.label(row, role["role"].as_str().unwrap_or("Rol"))?;
                    self.ui
                        .number(&mut self.runtime, label, "flexGrow", 1.0, false)?;
                    self.ui
                        .number(&mut self.runtime, label, "flexBasis", 0.0, true)?;
                }
            }
            self.heading(content, "Takım talimatları")?;
            for change in review["changes"].as_array().into_iter().flatten().take(28) {
                self.tool_instruction(content, change)?;
            }
            if review["changes"].as_array().is_some_and(Vec::is_empty) {
                self.quiet(content, "Takım talimatları taban dosyadan korundu.")?;
            }
            if review["individualInstructionsReset"] == true {
                self.quiet(content, "Diziliş ve roller yeniden üretildi. Önceki oyuncuya özel talimatlar temizlendi. Aynı numara oyuncunun iki evredeki görevini eşleştirir; bu dosya ilk on biri seçmez.")?;
            }
        }
        if self.tactics.file_review.is_null() && !self.tactics.file_saved.is_null() {
            let saved = self.tactics.file_saved.clone();
            let panel = self.panel(content)?;
            self.heading(
                panel,
                saved["name"].as_str().unwrap_or("Taktik dosyan hazır"),
            )?;
            self.paragraph(
                panel,
                saved["fileName"].as_str().unwrap_or("Dosya adı okunamadı."),
            )?;
            self.quiet(panel, "FM’de Taktikler ekranındaki yükleme menüsünden bu dosyayı seçebilirsin. Önceki taktiğine dönmek için onun dosyasını yeniden yükle.")?;
        }
        if self.tactics.file_options_open {
            self.heading(content, "Kaydedilmiş taktikler")?;
            self.command_button(content, "Taktik dosyalarını yenile", 1622)?;
            let files = self.tactics.files.clone();
            if let Some(path) = files["location"].as_str() {
                self.quiet(content, path)?;
            }
            if let Some(tactics) = files["savedTactics"].as_array() {
                if let Some(tactic) = tactics.get(self.tactics.file_index) {
                    let row = self.row(content)?;
                    self.template_button(row, "Önceki dosya", 1624, self.tactics.file_index > 0)?;
                    self.template_button(
                        row,
                        "Sonraki dosya",
                        1625,
                        self.tactics.file_index + 1 < tactics.len(),
                    )?;
                    self.heading(content, tactic["name"].as_str().unwrap_or("Taktik"))?;
                    self.quiet(content, tactic["fileName"].as_str().unwrap_or("FMF"))?;
                    for (phase, heading, formation) in [
                        ("inPossession", "Topa sahipken", "inPossessionFormation"),
                        (
                            "outOfPossession",
                            "Top rakipteyken",
                            "outOfPossessionFormation",
                        ),
                    ] {
                        let title = match tactic[formation].as_str() {
                            Some(shape) => format!("{heading} · {shape}"),
                            None => heading.to_owned(),
                        };
                        self.heading(content, &title)?;
                        for role in tactic["roles"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|role| role["phase"] == phase)
                            .take(11)
                        {
                            if let (Some(position), Some(name)) =
                                (role["position"].as_str(), role["role"].as_str())
                            {
                                self.paragraph(content, &format!("{position} · {name}"))?;
                            }
                        }
                    }
                    self.heading(content, "Dosyadaki takım talimatları")?;
                    for setting in tactic["settings"].as_array().into_iter().flatten().take(28) {
                        self.tool_instruction(content, setting)?;
                    }
                } else {
                    self.quiet(content, "Okunabilir bir .fmf dosyası bulunamadı.")?;
                }
            }
            self.quiet(content, "Aktif taktiği incelemek veya yedeklemek için FM’nin Taktikler menüsünden Kaydet’i seç, ardından dosyaları yenile. Bir yedeğe dönmek için dosyasını FM’de yükle.")?;
            self.quiet(content, "Eski bir taktiğin adı kariyeri açınca değişirse dosyayı FM’de yükle. Taktik menüsündeki Kaydet ekranında Başlık alanını doldur, ardından kariyeri kaydet.")?;
            if files["ignoredFiles"].as_u64().is_some_and(|n| n > 0) {
                self.quiet(
                    content,
                    "Bazı dosyaların taktik biçimi bu sürümde okunamadı.",
                )?;
            }
            if files["truncated"] == true {
                self.quiet(
                    content,
                    "Dosya sınırı nedeniyle listenin bir bölümü gösteriliyor.",
                )?;
            }
            self.quiet(content, "AI iki evrede serbest diziliş ve rol üretebilir. FR/FL geniş forvet, FCR/FC/FCL merkez forvet konumlarıdır.")?;
        }
        self.quiet(
            content,
            "Kaydedilen .fmf dosyasını FM’nin kendi Taktikler ekranından yükleyebilirsin.",
        )?;
        Ok(())
    }
    fn tool_instruction(&mut self, content: P, change: &Value) -> Result<()> {
        let row = self.row(content)?;
        self.ui
            .number(&mut self.runtime, row, "marginBottom", 8.0, true)?;
        let label = self.quiet(
            row,
            change["instructionLabel"].as_str().unwrap_or("Talimat"),
        )?;
        self.ui
            .number(&mut self.runtime, label, "width", 240.0, true)?;
        self.label(row, change["optionLabel"].as_str().unwrap_or("Seçenek"))?;
        Ok(())
    }
}
