//! The public staff list stays in the same real Assistant content page.
//!This module only renders closed host projections; it never reads game RAM.
use super::*;

fn keys(value: &Value, expected: &[&str]) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() == expected.len() && object.keys().all(|key| expected.contains(&key.as_str()))
    })
}
fn text(value: &Value, maximum: usize) -> bool {
    value.as_str().is_some_and(|text| {
        !text.trim().is_empty() && text.len() <= maximum && !text.chars().any(char::is_control)
    })
}
fn uid(value: &Value) -> bool {
    value
        .as_u64()
        .is_some_and(|uid| (1..=i32::MAX as u64).contains(&uid))
}
fn capability(value: &Value, available: bool, reason: Option<&str>) -> bool {
    keys(value, &["available", "reason"])
        && value["available"].as_bool() == Some(available)
        && match reason {
            Some(reason) => value["reason"] == reason,
            None => value["reason"].is_null(),
        }
}
pub(super) fn validate_staff_view(value: &Value, revision: &str, policy: &Value) -> Result<()> {
    let observed = match value["state"].as_str() {
        Some("unavailable") if keys(value, &["state", "capabilities"]) => false,
        Some("observed") if keys(value, &["state", "capabilities", "page"]) => true,
        _ => return Err("Personel görünümünün durumu doğrulanamadı.".into()),
    };
    let capabilities = &value["capabilities"];
    if !keys(
        capabilities,
        &["membershipRead", "details", "hiddenInformation", "editing"],
    ) || !capability(
        &capabilities["membershipRead"],
        observed,
        (!observed).then_some("nativeReadAdapterUnavailable"),
    ) || !capability(
        &capabilities["details"],
        false,
        Some("staffDetailsUnproven"),
    ) || !capability(
        &capabilities["hiddenInformation"],
        false,
        Some("hiddenStaffDetailsUnavailable"),
    ) || !capability(&capabilities["editing"], false, Some("readOnlyDomain"))
    {
        return Err("Personel görünümünün destek kapsamı doğrulanamadı.".into());
    }
    if !observed {
        return Ok(());
    }
    let page = &value["page"];
    let context = &page["context"];
    let visible_policy = &page["workspacePolicy"];
    if !keys(
        page,
        &[
            "source",
            "membershipScope",
            "context",
            "workspacePolicy",
            "members",
            "total",
            "offset",
            "limit",
        ],
    ) || page["source"] != "currentTeamStaffAllList"
        || page["membershipScope"] != "ordinaryReturnedClubAggregate"
        || !keys(
            context,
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
        )
        || !text(&context["hostInstance"], 128)
        || context["sessionId"].as_str().is_none_or(|session| {
            session.len() != 32
                || !session
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        || !digest_string(&context["contextFingerprint"])
        || context["captureRevision"] != revision
        || context["workspaceScope"] != policy["scope"]
        || !uid(&context["managerUid"])
        || !uid(&context["teamUid"])
        || !uid(&context["clubUid"])
        || !keys(
            visible_policy,
            &["scope", "revision", "editorEnabled", "hiddenInformation"],
        )
        || ["scope", "revision", "editorEnabled", "hiddenInformation"]
            .iter()
            .any(|key| visible_policy[*key] != policy[*key])
    {
        return Err("Personel sayfası güncel kadro veya bilgi tercihleriyle eşleşmiyor.".into());
    }
    let total = page["total"]
        .as_u64()
        .filter(|total| *total <= 256)
        .ok_or("Personel toplamı doğrulanamadı.")?;
    let offset = page["offset"]
        .as_u64()
        .filter(|offset| *offset <= 256 && *offset % 25 == 0)
        .ok_or("Personel sayfası konumu doğrulanamadı.")?;
    let members = page["members"]
        .as_array()
        .filter(|members| members.len() <= 25)
        .ok_or("Personel satırları doğrulanamadı.")?;
    if page["limit"] != 25 || members.len() as u64 != 25.min(total.saturating_sub(offset)) {
        return Err("Personel sayfasının uzunluğu doğrulanamadı.".into());
    }
    let (mut identifiers, mut ordinals) = (HashSet::new(), HashSet::new());
    for member in members {
        if !keys(member, &["personUid", "name", "membershipOrdinal"])
            || !uid(&member["personUid"])
            || !identifiers.insert(member["personUid"].as_u64())
            || !text(&member["name"], 256)
            || member["name"]
                .as_str()
                .is_none_or(|name| name.chars().count() > 120)
            || member["membershipOrdinal"]
                .as_u64()
                .is_none_or(|ordinal| ordinal >= 256 || !ordinals.insert(ordinal))
        {
            return Err("Personelin gözlenen adı veya kimliği doğrulanamadı.".into());
        }
    }
    Ok(())
}

impl State {
    pub(super) fn read_staff(&mut self, config: &Config, refresh: bool) -> Result<()> {
        if self.pending_staff.is_some() {
            return Err(
                "Önce personel işleminin durumunu doğrula; listeyi yenilemek bu engeli kaldırmaz."
                    .into(),
            );
        }
        let search = self
            .local
            .fields
            .get("staffSearch")
            .map(|text| text.trim())
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        if search.as_ref().is_some_and(|text| {
            text.len() > 256 || text.chars().count() > 120 || text.chars().any(char::is_control)
        }) {
            return Err("Personel adı en fazla 120 karakter olabilir.".into());
        }
        self.local.staff = Value::Null;
        self.local_read(config,LocalView::Staff,"staffPage",json!({"refresh":refresh,"query":{"search":search,"sort":"membershipOrder","offset":self.local.staff_offset,"limit":25}}),false)
    }

    pub(super) fn staff_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            2300 => {
                self.navigation_state.go(Screen::Staff);
                if self.local.staff.is_null()
                    && self.context_verified
                    && !self.refresh_required
                    && self.pending_staff.is_none()
                {
                    self.read_staff(config, false)?;
                }
            }
            2301 => {
                self.local.staff_offset = 0;
                self.read_staff(config, true)?;
            }
            2302 => {
                self.local.staff_offset = self.local.staff_offset.saturating_sub(25);
                self.read_staff(config, false)?;
            }
            2303 => {
                let total = self.local.staff["page"]["total"].as_u64().unwrap_or(0) as usize;
                if self.local.staff_offset + 25 < total {
                    self.local.staff_offset += 25;
                    self.read_staff(config, false)?;
                }
            }
            2304 => {
                self.local.staff_offset = 0;
                self.read_staff(config, false)?;
            }
            2305 => {
                self.local.fields.remove("staffSearch");
                self.local.staff_offset = 0;
                self.read_staff(config, false)?;
            }
            2320 => self.staff_read_editor(config, StaffReadKind::Inspect, "currentAbility")?,
            2321 => self.staff_read_editor(config, StaffReadKind::Inspect, "potentialAbility")?,
            2328 => self.staff_read_editor(config, StaffReadKind::Inspect, "currentReputation")?,
            2329 => self.staff_read_editor(config, StaffReadKind::Inspect, "homeReputation")?,
            2330 => self.staff_read_editor(config, StaffReadKind::Inspect, "worldReputation")?,
            2331..=2345 => {
                let field = STAFF_ATTRIBUTE_BUTTONS
                    .iter()
                    .find(|(_, callback)| *callback == event)
                    .map(|(field, _)| *field)
                    .ok_or("Personel alanı desteklenmiyor.")?;
                self.staff_read_editor(config, StaffReadKind::Inspect, field)?;
            }
            2322 => self.staff_mutation(config, None)?,
            2323 => self.staff_read_editor(config, StaffReadKind::Journal, "currentAbility")?,
            2324 => self.staff_status(config)?,
            2325 => self.navigation_state.go(Screen::StaffProfile),
            2326 => self.staff.offset = self.staff.offset.saturating_sub(10),
            2327 => {
                let total = self.staff.journal["entries"].as_array().map_or(0, Vec::len);
                if self.staff.offset + 10 < total {
                    self.staff.offset += 10;
                }
            }
            2400..=2424 => {
                let revision = self.local_revision()?;
                validate_staff_view(&self.local.staff, &revision, &self.policy)?;
                let member = self.local.staff["page"]["members"]
                    .as_array()
                    .and_then(|members| members.get(event - 2400))
                    .ok_or("Bu personel satırı artık görünür değil.")?;
                let person = StaffPerson {
                    uid: member["personUid"].as_u64().ok_or("Kişi kimliği eksik.")?,
                    name: member["name"]
                        .as_str()
                        .ok_or("Personel adı eksik.")?
                        .to_owned(),
                    context: self.local.staff["page"]["context"].clone(),
                };
                self.staff.clear_projection();
                self.staff.person = Some(person);
                self.staff.notice = None;
                self.navigation_state.go(Screen::StaffProfile);
            }
            2430..=2439 => {
                let entry = self.staff.journal["entries"]
                    .as_array()
                    .and_then(|entries| entries.get(self.staff.offset + event - 2430))
                    .cloned()
                    .ok_or("Geri alma satırı artık görünür değil.")?;
                self.staff_mutation(config, Some(entry))?;
            }
            _ => return Err("Bilinmeyen personel işlemi.".into()),
        }
        Ok(())
    }

    pub(super) fn draw_staff(&mut self, content: P) -> Result<()> {
        self.paragraph(content,"Oyunun kulüple ilişkili personel listesi. İsimle arayabilir ve kayıtlar arasında gezinebilirsin.")?;
        let search = self.row(content)?;
        self.local_input(search, "staffSearch", "Personel adı", 300.0)?;
        self.command_button(search, "Ara", 2304)?;
        self.command_button(search, "Aramayı temizle", 2305)?;
        self.command_button(content, "Personeli oyundan yenile", 2301)?;
        let value = self.local.staff.clone();
        if value.is_null() {
            return self.paragraph(
                content,
                if self.receiver.is_some() {
                    "Personel bilgileri okunuyor…"
                } else {
                    "Personel listesini açmak için yenile."
                },
            );
        }
        let revision = self.local_revision()?;
        if validate_staff_view(&value, &revision, &self.policy).is_err() {
            self.local.staff = Value::Null;
            return self.paragraph(
                content,
                "Kadro veya bilgi tercihleri değişti. Personel listesini yenile.",
            );
        }
        if value["state"] == "unavailable" {
            return self.paragraph(content, "Personel bağlantısı bu sürümde henüz hazır değil.");
        }
        let page = &value["page"];
        let total = page["total"].as_u64().ok_or("Personel toplamı eksik.")? as usize;
        let offset = page["offset"].as_u64().ok_or("Personel konumu eksik.")? as usize;
        self.paragraph(content, &format!("{total} eşleşen kayıt"))?;
        self.local_table_row(
            content,
            &["AD".into(), "KİŞİ KİMLİĞİ".into()],
            &[380.0, 180.0],
            true,
        )?;
        let members = page["members"]
            .as_array()
            .ok_or("Personel listesi eksik.")?;
        for (index, member) in members.iter().enumerate() {
            let name = member["name"].as_str().ok_or("Personel adı eksik.")?;
            let person = member["personUid"]
                .as_u64()
                .ok_or("Personel kimliği eksik.")?;
            let row = self.row(content)?;
            self.command_button(row, name, 2400 + index)?;
            self.label(row, &person.to_string())?;
        }
        if members.is_empty() {
            self.paragraph(content, "Bu aramada eşleşen kayıt bulunamadı.")?;
        }
        let navigation = self.row(content)?;
        let previous = self.command_button(navigation, "Önceki", 2302)?;
        self.ui.enabled(&mut self.runtime, previous, offset > 0)?;
        let next = self.command_button(navigation, "Sonraki", 2303)?;
        self.ui
            .enabled(&mut self.runtime, next, offset + 25 < total)?;
        Ok(())
    }
}

/// Public identity and private editor projections have deliberately separate
/// lifetimes. This is a Person UID, never a player-row identifier.
#[derive(Clone)]
pub(super) struct StaffPerson {
    uid: u64,
    name: String,
    context: Value,
}
#[derive(Default)]
pub(super) struct StaffWorkspace {
    person: Option<StaffPerson>,
    inspection: Value,
    inspection_policy: Value,
    journal: Value,
    journal_policy: Value,
    draft: String,
    pub(super) input: Option<usize>,
    offset: usize,
    notice: Option<String>,
    pub(super) publication: bool,
}
impl StaffWorkspace {
    pub(super) fn clear_projection(&mut self) {
        self.inspection = Value::Null;
        self.inspection_policy = Value::Null;
        self.journal = Value::Null;
        self.journal_policy = Value::Null;
        self.draft.clear();
        self.input = None;
        self.offset = 0;
    }
}
#[derive(Clone)]
pub(super) struct PendingStaff {
    id: String,
    direction: String,
    undo_of: Option<String>,
    host: String,
    person: StaffPerson,
    field: String,
}
#[derive(Clone, Copy)]
pub(super) enum StaffReadKind {
    Inspect,
    Journal,
}
fn operation(value: &Value) -> bool {
    value.as_str().is_some_and(|value| {
        value.len() == 32
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}
#[derive(Clone, Copy)]
struct StaffFieldSpec {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    maximum: u16,
    native_factor: i64,
    undo_scope: &'static str,
}
const STAFF_FIELDS: &[StaffFieldSpec] = &[
    StaffFieldSpec {
        key: "currentAbility",
        label: "Mevcut yetenek (CA)",
        unit: "ability",
        maximum: 200,
        native_factor: 1,
        undo_scope: "staffAbilityFieldsOnly",
    },
    StaffFieldSpec {
        key: "potentialAbility",
        label: "Potansiyel yetenek (PA)",
        unit: "ability",
        maximum: 200,
        native_factor: 1,
        undo_scope: "staffAbilityFieldsOnly",
    },
    StaffFieldSpec {
        key: "currentReputation",
        label: "Mevcut itibar",
        unit: "rawReputation",
        maximum: 10000,
        native_factor: 1,
        undo_scope: "staffReputationFieldsOnly",
    },
    StaffFieldSpec {
        key: "homeReputation",
        label: "Ülke içi itibar",
        unit: "rawReputation",
        maximum: 10000,
        native_factor: 1,
        undo_scope: "staffReputationFieldsOnly",
    },
    StaffFieldSpec {
        key: "worldReputation",
        label: "Dünya itibarı",
        unit: "rawReputation",
        maximum: 10000,
        native_factor: 1,
        undo_scope: "staffReputationFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingAttacking",
        label: "Hücum antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingDefending",
        label: "Savunma antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingFitness",
        label: "Kondisyon antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "judgingPlayerAbility",
        label: "Yetenek değerlendirme",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "judgingPlayerPotential",
        label: "Potansiyel değerlendirme",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "analysingData",
        label: "Veri analizi",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingGoalkeeping",
        label: "Kaleci antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "judgingStaffAbility",
        label: "Personel yeteneği değerlendirme",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "motivating",
        label: "Motive etme",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "peopleManagement",
        label: "İnsan yönetimi",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingPossession",
        label: "Topa sahip olma antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingSetPieces",
        label: "Duran top antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingTactical",
        label: "Taktik antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "coachingTechnical",
        label: "Teknik antrenörlüğü",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
    StaffFieldSpec {
        key: "determination",
        label: "Kararlılık",
        unit: "attribute",
        maximum: 20,
        native_factor: 5,
        undo_scope: "staffAttributeFieldsOnly",
    },
];
const STAFF_ATTRIBUTE_BUTTONS: [(&str, usize); 15] = [
    ("coachingAttacking", 2331),
    ("coachingDefending", 2332),
    ("coachingFitness", 2333),
    ("judgingPlayerAbility", 2334),
    ("judgingPlayerPotential", 2335),
    ("analysingData", 2336),
    ("coachingGoalkeeping", 2337),
    ("judgingStaffAbility", 2338),
    ("motivating", 2339),
    ("peopleManagement", 2340),
    ("coachingPossession", 2341),
    ("coachingSetPieces", 2342),
    ("coachingTactical", 2343),
    ("coachingTechnical", 2344),
    ("determination", 2345),
];
fn field_spec(key: &str) -> Option<&'static StaffFieldSpec> {
    STAFF_FIELDS.iter().find(|field| field.key == key)
}
fn field(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|value| field_spec(value).is_some())
}
fn scalar(value: &Value, spec: &StaffFieldSpec) -> bool {
    value
        .as_u64()
        .is_some_and(|value| (1..=u64::from(spec.maximum)).contains(&value))
}
fn observed_scalar(
    value: &Value,
    native: &Value,
    codec: Option<&Value>,
    spec: &StaffFieldSpec,
) -> bool {
    if !scalar(value, spec) {
        return false;
    }
    match codec {
        None => {
            native.as_i64()
                == value
                    .as_i64()
                    .and_then(|value| value.checked_mul(spec.native_factor))
        }
        Some(codec) => {
            spec.unit == "attribute"
                && codec == "positiveStoredAttribute"
                && native.as_i64().is_some_and(|raw| {
                    (1..=100).contains(&raw) && value.as_i64() == Some(((raw + 2) / 5).clamp(1, 20))
                })
        }
    }
}
fn selected_values_match(
    spec: &StaffFieldSpec,
    before: &Value,
    after: &Value,
    before_pair: &Value,
    after_pair: &Value,
) -> bool {
    if !scalar(before, spec) || !scalar(after, spec) || !pair(before_pair) || !pair(after_pair) {
        return false;
    }
    if spec.unit == "ability" {
        let companion = if spec.key == "currentAbility" {
            "potentialAbility"
        } else {
            "currentAbility"
        };
        before_pair[spec.key] == *before
            && after_pair[spec.key] == *after
            && before_pair[companion] == after_pair[companion]
    } else {
        // These are real CA/PA owner anchors. Other scalars never become an
        // ability value, and editing them preserves the complete pair.
        before_pair == after_pair
    }
}
fn ability(value: &Value) -> bool {
    value
        .as_u64()
        .is_some_and(|value| (1..=200).contains(&value))
}
fn pair(value: &Value) -> bool {
    keys(value, &["currentAbility", "potentialAbility"])
        && ability(&value["currentAbility"])
        && ability(&value["potentialAbility"])
        && value["currentAbility"].as_u64() <= value["potentialAbility"].as_u64()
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
    ) && text(&value["hostInstance"], 128)
        && operation(&value["sessionId"])
        && digest_string(&value["contextFingerprint"])
        && value["captureRevision"]
            .as_str()
            .is_some_and(valid_revision)
        && text(&value["workspaceScope"], 128)
        && ["managerUid", "teamUid", "clubUid"]
            .iter()
            .all(|key| uid(&value[*key]))
}
fn same_world(left: &Value, right: &Value) -> bool {
    context(left)
        && context(right)
        && [
            "hostInstance",
            "sessionId",
            "contextFingerprint",
            "workspaceScope",
            "managerUid",
            "teamUid",
            "clubUid",
        ]
        .iter()
        .all(|key| left[*key] == right[*key])
}
fn private_enabled(policy: &Value) -> bool {
    policy["editorEnabled"] == true && policy["hiddenInformation"] == true
}
fn person_matches(request: &Value, person: &StaffPerson) -> bool {
    request["personUid"].as_u64() == Some(person.uid)
        && request["personName"].as_str() == Some(person.name.as_str())
        && same_world(&request["context"], &person.context)
}
fn validate_inspection(value: &Value, person: &StaffPerson, revision: &str) -> Result<()> {
    let inspection = &value["inspection"];
    let selected = inspection["field"].as_str().unwrap_or("");
    let spec = field_spec(selected).ok_or("Personel alanı desteklenmiyor.")?;
    if !keys(value, &["state", "inspection"])
        || value["state"] != "inspected"
        || !keys(
            inspection,
            &[
                "context",
                "personUid",
                "personName",
                "field",
                "guard",
                "unit",
                "value",
                "currentAbility",
                "potentialAbility",
                "min",
                "max",
                "canEdit",
            ],
        )
        || !person_matches(inspection, person)
        || inspection["context"]["captureRevision"] != revision
        || inspection["unit"] != spec.unit
        || !digest_string(&inspection["guard"])
        || !scalar(&inspection["value"], spec)
        || !ability(&inspection["currentAbility"])
        || !ability(&inspection["potentialAbility"])
        || inspection["currentAbility"].as_u64() > inspection["potentialAbility"].as_u64()
        || (spec.unit == "ability" && inspection["value"] != inspection[selected])
        || inspection["min"] != 1
        || inspection["max"] != spec.maximum
        || inspection["canEdit"] != true
    {
        return Err("Personel incelemesi güncel kişi, alan veya gerçek birimle eşleşmiyor.".into());
    }
    Ok(())
}
fn valid_undo(value: &Value, entry: &Value) -> bool {
    value.is_null()
        || (keys(value, &["operationId", "personUid", "rosterRevision"])
            && operation(&value["operationId"])
            && value["operationId"] == entry["operationId"]
            && value["personUid"] == entry["request"]["personUid"]
            && value["rosterRevision"].as_str().is_some_and(valid_revision)
            && entry["state"] == "confirmed"
            && entry["direction"] == "apply")
}
fn validate_entry(entry: &Value, person: &StaffPerson) -> Result<()> {
    let redacted = entry["redacted"] == true;
    let expected = if redacted {
        &[
            "operationId",
            "state",
            "direction",
            "undoOf",
            "indeterminateReason",
            "request",
            "redacted",
            "unit",
            "undoScope",
            "workflowNote",
            "undo",
        ][..]
    } else {
        &[
            "operationId",
            "request",
            "policy",
            "guard",
            "beforePair",
            "afterPair",
            "direction",
            "undoOf",
            "state",
            "indeterminateReason",
            "readback",
            "unit",
            "undoScope",
            "workflowNote",
            "undo",
        ][..]
    };
    let request = &entry["request"];
    let spec = field_spec(request["field"].as_str().unwrap_or(""))
        .ok_or("Personel işlem alanı desteklenmiyor.")?;
    let request_keys = if redacted {
        &["context", "personUid", "personName", "field"][..]
    } else {
        &[
            "context",
            "personUid",
            "personName",
            "field",
            "expectedBefore",
            "requestedAfter",
        ][..]
    };
    if !keys(entry, expected)
        || !keys(request, request_keys)
        || !person_matches(request, person)
        || !field(&request["field"])
        || entry["unit"] != spec.unit
        || !operation(&entry["operationId"])
        || !matches!(
            entry["state"].as_str(),
            Some("pending" | "confirmed" | "rejected" | "indeterminate" | "undone")
        )
        || !matches!(entry["direction"].as_str(), Some("apply" | "undo"))
        || (entry["direction"] == "apply") != entry["undoOf"].is_null()
        || (!entry["undoOf"].is_null()
            && (!operation(&entry["undoOf"]) || entry["undoOf"] == entry["operationId"]))
        || !(entry["indeterminateReason"].is_null()
            || matches!(
                entry["indeterminateReason"].as_str(),
                Some(
                    "timeout"
                        | "disconnected"
                        | "restart"
                        | "unknownNativeOutcome"
                        | "identityConflict"
                        | "unexpectedReadback"
                )
            ))
        || entry["undoScope"] != spec.undo_scope
        || !text(&entry["workflowNote"], 512)
        || !valid_undo(&entry["undo"], entry)
    {
        return Err("Personel işlem kaydı doğrulanamadı; aynı isteği yeniden gönderme.".into());
    }
    if !redacted {
        if !selected_values_match(
            spec,
            &request["expectedBefore"],
            &request["requestedAfter"],
            &entry["beforePair"],
            &entry["afterPair"],
        ) || request["expectedBefore"] == request["requestedAfter"]
            || !digest_string(&entry["guard"])
            || !keys(
                &entry["policy"],
                &["scope", "revision", "editorEnabled", "hiddenInformation"],
            )
            || entry["policy"]["scope"] != request["context"]["workspaceScope"]
            || entry["policy"]["revision"].as_u64().is_none()
            || entry["policy"]["editorEnabled"].as_bool().is_none()
            || entry["policy"]["hiddenInformation"].as_bool().is_none()
        {
            return Err("Personel işlemindeki alan, gerçek CA/PA çapaları veya bilgi kapsamı doğrulanamadı.".into());
        }
        let readback = &entry["readback"];
        if !readback.is_null() {
            let mut readback_keys = vec![
                "guard",
                "before",
                "after",
                "nativeBefore",
                "nativeAfter",
                "beforePair",
                "afterPair",
                "independentReadback",
                "undoScope",
                "outcome",
            ];
            if readback.get("codec").is_some() {
                readback_keys.push("codec");
            }
            if readback.get("writeKind").is_some() {
                readback_keys.push("writeKind");
            }
            let positive = readback.get("codec").is_some();
            let raw_restore = readback["writeKind"] == "originalAttributeByte";
            if !keys(readback, &readback_keys)
                || (positive
                    && (readback["codec"] != "positiveStoredAttribute" || spec.unit != "attribute"))
                || readback.get("writeKind").is_some_and(|kind| {
                    kind != "normalModelSetter" && kind != "originalAttributeByte"
                })
                || (raw_restore
                    && (!positive || entry["direction"] != "undo" || entry["undoOf"].is_null()))
                || readback["guard"] != entry["guard"]
                || readback["independentReadback"].as_bool().is_none()
                || readback["undoScope"] != spec.undo_scope
                || !matches!(
                    readback["outcome"].as_str(),
                    Some("applied" | "rejectedBeforeWrite" | "unknown")
                )
            {
                return Err("Personelin bağımsız işlem okuması doğrulanamadı.".into());
            }
            for (value_key, native_key, pair_key) in [
                ("before", "nativeBefore", "beforePair"),
                ("after", "nativeAfter", "afterPair"),
            ] {
                let value = &readback[value_key];
                let native = &readback[native_key];
                let values = &readback[pair_key];
                if !(value.is_null() && native.is_null() && values.is_null())
                    && (!observed_scalar(value, native, readback.get("codec"), spec)
                        || !pair(values)
                        || (spec.unit == "ability" && values[spec.key] != *value))
                {
                    return Err("Personelin geri okunan değeri alanın birimi ve gerçek CA/PA çapalarıyla eşleşmiyor.".into());
                }
            }
            if readback["outcome"] == "applied" {
                let canonical_after = readback["nativeAfter"].as_i64()
                    == readback["after"]
                        .as_i64()
                        .and_then(|value| value.checked_mul(spec.native_factor));
                let canonical_before = readback["nativeBefore"].as_i64()
                    == readback["before"]
                        .as_i64()
                        .and_then(|value| value.checked_mul(spec.native_factor));
                if (!raw_restore && !canonical_after)
                    || (raw_restore
                        && (!canonical_before
                            || readback["nativeAfter"]
                                .as_i64()
                                .is_none_or(|raw| raw % 5 == 0)))
                {
                    return Err(
                        "Personel sonucunun hassas değerleri işlem yoluyla eşleşmiyor.".into(),
                    );
                }
            }
        }
        if matches!(entry["state"].as_str(), Some("confirmed" | "undone"))
            && (readback["independentReadback"] != true
                || readback["outcome"] != "applied"
                || readback["before"] != request["expectedBefore"]
                || readback["after"] != request["requestedAfter"]
                || readback["beforePair"] != entry["beforePair"]
                || readback["afterPair"] != entry["afterPair"])
        {
            return Err("Personel değişikliğinin bağımsız doğrulaması eksik.".into());
        }
        if entry["state"] == "rejected"
            && (readback["independentReadback"] != true
                || readback["outcome"] != "rejectedBeforeWrite"
                || readback["before"] != request["expectedBefore"]
                || readback["after"] != request["expectedBefore"]
                || readback["beforePair"] != entry["beforePair"]
                || readback["afterPair"] != entry["beforePair"])
        {
            return Err("Personel isteğinin uygulanmadığı bağımsız okumayla doğrulanamadı.".into());
        }
    }
    Ok(())
}
fn validate_journal(value: &Value, person: &StaffPerson, policy: &Value) -> Result<()> {
    if !keys(value, &["entries"]) {
        return Err("Personel geçmişi doğrulanamadı.".into());
    }
    let entries = value["entries"]
        .as_array()
        .filter(|entries| entries.len() <= 100)
        .ok_or("Personel geçmişi çok uzun veya eksik.")?;
    let mut ids = HashSet::new();
    for entry in entries {
        validate_entry(entry, person)?;
        if !ids.insert(entry["operationId"].as_str())
            || (!private_enabled(policy) && entry["redacted"] != true)
        {
            return Err("Personel geçmişinin bilgi kapsamı doğrulanamadı.".into());
        }
    }
    Ok(())
}
fn bound_outcome(
    value: &Value,
    pending: &PendingStaff,
    host: &str,
    current_host: Option<&str>,
) -> Result<()> {
    if host != pending.host || current_host != Some(host) {
        return Err("Personel işlemi önceki Asistan bağlantısına ait. Eski komutu tekrar gönderme; çözülemeyen işlem için FM27’yi tamamen yeniden başlat.".into());
    }
    if value["state"] == "absent" {
        if keys(value, &["state", "operationId", "sealed"])
            && value["operationId"] == pending.id
            && value["sealed"] == true
        {
            return Ok(());
        }
    } else if keys(value, &["entry"]) {
        let entry = &value["entry"];
        validate_entry(entry, &pending.person)?;
        if entry["operationId"] == pending.id
            && entry["direction"] == pending.direction
            && entry["undoOf"].as_str() == pending.undo_of.as_deref()
            && entry["request"]["field"] == pending.field
            && entry["request"]["context"]["captureRevision"]
                == pending.person.context["captureRevision"]
        {
            return Ok(());
        }
    }
    Err(
        "Personel yanıtı beklenen işlemle eşleşmiyor. Durumunu oku; aynı isteği tekrar gönderme."
            .into(),
    )
}
impl State {
    pub(super) fn staff_save_draft(&mut self) -> Result<()> {
        if let Some(input) = self.staff.input {
            if private_enabled(&self.policy) && !self.staff.inspection.is_null() {
                let digits = field_spec(
                    self.staff.inspection["inspection"]["field"]
                        .as_str()
                        .unwrap_or(""),
                )
                .ok_or("Personel alanı desteklenmiyor.")?
                .maximum
                .to_string()
                .len();
                self.staff.draft = self.input_text_limit(input, digits, digits)?;
            }
        }
        Ok(())
    }
    fn staff_inspection_current(&self) -> bool {
        private_enabled(&self.policy)
            && self.pending_staff.is_none()
            && response_allowed(&self.staff.inspection_policy, &self.policy)
            && self.staff.person.as_ref().is_some_and(|person| {
                self.local_revision().is_ok_and(|revision| {
                    validate_inspection(&self.staff.inspection, person, &revision).is_ok()
                })
            })
    }
    fn staff_read_editor(
        &mut self,
        config: &Config,
        kind: StaffReadKind,
        selected_field: &'static str,
    ) -> Result<()> {
        if self.pending_staff.is_some() {
            return Err(
                "Önce personel işleminin durumunu doğrula; istek tekrar gönderilmez.".into(),
            );
        }
        if matches!(kind, StaffReadKind::Inspect)
            && (!private_enabled(&self.policy)
                || self.pending_tactic.is_some()
                || self.batch_active)
        {
            return Err("Personel alanlarını incelemek için Editör ve Gizli bilgiler açık olmalı; devam eden işlem olmamalı.".into());
        }
        let revision = self.local_revision()?;
        let person = self
            .staff
            .person
            .clone()
            .ok_or("Önce personel listesinden bir kişi seç.")?;
        if person.context["workspaceScope"] != self.policy["scope"] {
            return Err("Personel başka bir kariyere ait; listeyi yenile.".into());
        }
        let path = config.bridge.clone();
        let params = match kind {
            StaffReadKind::Inspect => {
                json!({"action":"inspect","rosterRevision":revision,"personUid":person.uid,"field":selected_field})
            }
            StaffReadKind::Journal => {
                json!({"action":"journal","rosterRevision":revision,"personUid":person.uid})
            }
        };
        if matches!(kind, StaffReadKind::Inspect) {
            self.staff.inspection = Value::Null;
            self.staff.inspection_policy = Value::Null;
            self.staff.draft.clear();
            self.staff.input = None;
        }
        self.begin(move || {
            let data = guarded_read(&path, "staffEditAction", params)?;
            let ready = crate::overlay::bridge(&path, "observationStatus", json!({}))?;
            if !observation_ready(&ready, &json!(revision))
                || workspace_policy(&path)? != data.policy
            {
                return Err("Personel okunurken kadro veya bilgi tercihleri değişti.".into());
            }
            match kind {
                StaffReadKind::Inspect => {
                    validate_inspection(&data.value, &person, &revision)?;
                    if data.value["inspection"]["field"] != selected_field {
                        return Err("Personel incelemesi başka bir alana ait.".into());
                    }
                }
                StaffReadKind::Journal => validate_journal(&data.value, &person, &data.policy)?,
            }
            Ok(Response::StaffRead {
                data,
                kind,
                revision,
                person_uid: person.uid,
            })
        })
    }
    pub(super) fn staff_accept_read(
        &mut self,
        data: Guarded,
        kind: StaffReadKind,
        revision: String,
        person_uid: u64,
    ) -> Result<()> {
        if response_allowed(&data.policy, &self.policy)
            && visibility_can_publish(data.observed, self.visibility_barrier)
            && self.context_verified
            && !self.refresh_required
            && self.pending_staff.is_none()
            && self.local_revision().ok().as_deref() == Some(revision.as_str())
            && self
                .staff
                .person
                .as_ref()
                .is_some_and(|person| person.uid == person_uid)
        {
            match kind {
                StaffReadKind::Inspect if private_enabled(&self.policy) => {
                    validate_inspection(
                        &data.value,
                        self.staff
                            .person
                            .as_ref()
                            .ok_or("Personel seçimi değişti.")?,
                        &revision,
                    )?;
                    self.staff.inspection = data.value;
                    self.staff.inspection_policy = data.policy;
                    self.staff.draft = self.staff.inspection["inspection"]["value"].to_string();
                }
                StaffReadKind::Journal => {
                    validate_journal(
                        &data.value,
                        self.staff
                            .person
                            .as_ref()
                            .ok_or("Personel seçimi değişti.")?,
                        &self.policy,
                    )?;
                    self.staff.journal = data.value;
                    self.staff.journal_policy = data.policy;
                    self.staff.offset = 0;
                }
                _ => {}
            }
            self.staff.notice = None;
            self.render_screen()?;
        } else {
            self.observe_policy(data.policy, data.observed)?;
        }
        Ok(())
    }
    fn staff_mutation(&mut self, config: &Config, undo: Option<Value>) -> Result<()> {
        if self.pending_staff.is_some() || self.pending_tactic.is_some() || self.batch_active {
            return Err(
                "Önce devam eden işlemin durumunu doğrula; yeni değişiklik gönderilmedi.".into(),
            );
        }
        let revision = self.local_revision()?;
        let mut person = self
            .staff
            .person
            .clone()
            .ok_or("Önce personel listesinden bir kişi seç.")?;
        let host = self.policy_authority["hostInstance"]
            .as_str()
            .filter(|host| !host.is_empty())
            .ok_or("Asistan bağlantısı doğrulanamadı.")?
            .to_owned();
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| "Personel işlem kimliği hazırlanamadı.")?;
        let id = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let (params, selected_field, undo_of) = if let Some(entry) = undo {
            validate_entry(&entry, &person)?;
            let token = &entry["undo"];
            if token.is_null()
                || token["rosterRevision"] != revision
                || token["personUid"].as_u64() != Some(person.uid)
                || !response_allowed(&self.staff.journal_policy, &self.policy)
            {
                return Err(
                    "Bu işlem için güncel geri alma izni yok. Personel geçmişini yeniden oku."
                        .into(),
                );
            }
            person.context = entry["request"]["context"].clone();
            person.context["captureRevision"] = json!(revision);
            let original = entry["operationId"]
                .as_str()
                .ok_or("Geri alınacak işlem eksik.")?
                .to_owned();
            (
                json!({"action":"undo","operationId":id,"undoOf":original,"rosterRevision":revision,"personUid":person.uid}),
                entry["request"]["field"].as_str().unwrap_or("").to_owned(),
                Some(original),
            )
        } else {
            if !self.staff_inspection_current() {
                return Err("Önce bu personelin alanını güncel oyundan incele.".into());
            }
            let inspection = &self.staff.inspection["inspection"];
            let selected_field = inspection["field"]
                .as_str()
                .ok_or("Personel alanı eksik.")?
                .to_owned();
            let spec = field_spec(&selected_field).ok_or("Personel alanı desteklenmiyor.")?;
            let value = self
                .staff
                .draft
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|value| (1..=spec.maximum).contains(value))
                .ok_or_else(|| {
                    format!(
                        "Yeni {} değeri 1–{} arasında bir tam sayı olmalı.",
                        spec.label, spec.maximum
                    )
                })?;
            let ca = if selected_field == "currentAbility" {
                value as u64
            } else {
                inspection["currentAbility"].as_u64().unwrap_or(201)
            };
            let pa = if selected_field == "potentialAbility" {
                value as u64
            } else {
                inspection["potentialAbility"].as_u64().unwrap_or(0)
            };
            if (spec.unit == "ability" && ca > pa)
                || inspection["value"].as_u64() == Some(value as u64)
            {
                return Err("CA, PA’yı aşamaz; yeni değer mevcut değerden farklı olmalı.".into());
            }
            person.context = inspection["context"].clone();
            (
                json!({"action":"apply","operationId":id,"request":{"context":inspection["context"],"personUid":person.uid,"personName":person.name,"field":selected_field,"expectedBefore":inspection["value"],"requestedAfter":value},"guard":inspection["guard"]}),
                selected_field,
                None,
            )
        };
        let direction = if undo_of.is_some() { "undo" } else { "apply" }.to_owned();
        let path = config.bridge.clone();
        let sent_id = id.clone();
        self.begin_mutation(move || {
            Ok(Response::StaffOutcome {
                id: sent_id,
                result: crate::overlay::bridge_bound(&path, "staffEditAction", params),
            })
        })?;
        self.pending_staff = Some(PendingStaff {
            id,
            direction,
            undo_of,
            host,
            person,
            field: selected_field,
        });
        self.staff.notice = Some(
            "Personel isteği gönderildi. Sonuç doğrulanıyor; aynı komut tekrar gönderilmeyecek."
                .into(),
        );
        self.discard_projection();
        self.refresh_projection = false;
        self.refresh_required = true;
        self.render_screen()
    }
    fn staff_status(&mut self, config: &Config) -> Result<()> {
        let pending = self
            .pending_staff
            .as_ref()
            .ok_or("Sonucu beklenen personel işlemi yok.")?;
        if self.policy_authority["hostInstance"].as_str() != Some(pending.host.as_str()) {
            return Err("Personel işlemi önceki Asistan bağlantısına ait. Eski komutu tekrar gönderme; çözülemeyen işlem için FM27’yi tamamen yeniden başlat.".into());
        }
        let id = pending.id.clone();
        let path = config.bridge.clone();
        self.begin_mutation(move || {
            let result = crate::overlay::bridge_bound(
                &path,
                "staffEditAction",
                json!({"action":"status","operationId":id}),
            );
            Ok(Response::StaffOutcome { id, result })
        })
    }
    pub(super) fn staff_finish(
        &mut self,
        id: String,
        result: Result<(Value, String)>,
    ) -> Result<()> {
        let Some(pending) = self
            .pending_staff
            .as_ref()
            .filter(|pending| pending.id == id)
            .cloned()
        else {
            return Ok(());
        };
        let accepted = result.and_then(|(value, host)| {
            bound_outcome(
                &value,
                &pending,
                &host,
                self.policy_authority["hostInstance"].as_str(),
            )?;
            Ok(value)
        });
        let value = match accepted {
            Ok(value) => value,
            Err(error) => {
                self.staff.notice=Some("Sonuç henüz doğrulanamadı. Durumu oku; Uygula veya Geri al isteği tekrar gönderilmez.".into());
                self.message(&error)?;
                return self.render_screen();
            }
        };
        if matches!(
            value["entry"]["state"].as_str(),
            Some("pending" | "indeterminate")
        ) {
            self.staff.notice=Some(if value["entry"]["state"]=="indeterminate" {
                "Personel işleminin sonucu belirsiz. Aynı isteği tekrar gönderme. Durum okunabilir; çözülemeyen yerel işlem için FM27’yi tamamen kapatıp yeniden açmak gerekir. Load Game veya Asistan’ı yeniden açmak bu engeli kaldırmaz."
            } else { "Personel işlemi sürüyor. Durumu oku; sonuç çözülmeden yeni değişiklik veya Load Game başlatılmaz." }.into());
            self.refresh_required = true;
            self.refresh_projection = false;
            return self.render_screen();
        }
        self.pending_staff = None;
        self.staff.notice=Some(match value["entry"]["state"].as_str() {
            Some("confirmed") if pending.direction=="undo"=>"Personelin alan değişikliği bağımsız okumayla geri alındı. Oyunun denetim geçmişi geri sarılmaz.",
            Some("confirmed")=>"Personel değişikliği bağımsız okumayla doğrulandı. Kalıcı kayıt için FM27’den kaydet.",
            Some("rejected")=>"Personel isteği uygulanmadı. Yeni işlem için yeniden incele; önceki istek tekrar gönderilmez.",
            Some("undone")=>"Bu personel işlemi zaten geri alınmış. Önceki komut tekrar gönderilmez.",
            _=>"Bu işlem kimliği kabul edilmedi ve kapatıldı. Yeni işlem için güncel inceleme gerekir.",
        }.into());
        self.discard_projection();
        self.staff.publication = true;
        self.refresh_projection = true;
        self.refresh_required = false;
        self.render_screen()
    }
    pub(super) fn staff_pending_banner(&mut self, content: P) -> Result<()> {
        if let Some(pending) = self.pending_staff.clone() {
            let same_host =
                self.policy_authority["hostInstance"].as_str() == Some(pending.host.as_str());
            self.heading(content, "Personel işleminin sonucu bekleniyor")?;
            self.paragraph(
                content,
                &format!(
                    "{} · {}",
                    pending.person.name,
                    crate::workspace::field_label(&pending.field)
                ),
            )?;
            self.paragraph(content,self.staff.notice.clone().as_deref().unwrap_or("Aynı komut tekrar gönderilmez. Sonuç doğrulanana kadar yeni değişiklikler ve Load Game bekler."))?;
            if !same_host {
                self.paragraph(content,"İşlem önceki Asistan bağlantısına ait. Eski komut yeniden gönderilmez. Çözülemeyen işlem için FM27’yi tamamen kapatıp yeniden açmak gerekir.")?;
            }
            let row = self.row(content)?;
            let status = self.command_button(row, "İşlemin durumunu oku", 2324)?;
            self.ui.enabled(
                &mut self.runtime,
                status,
                self.receiver.is_none()
                    && self.policy_authority["hostInstance"].as_str()
                        == Some(pending.host.as_str()),
            )?;
            self.command_button(row, "Personel profiline dön", 2325)?;
        }
        Ok(())
    }
    pub(super) fn draw_staff_profile(&mut self, content: P) -> Result<()> {
        self.heading(content, "Personel profili")?;
        let Some(person) = self.staff.person.clone() else {
            return self.paragraph(
                content,
                "Bir personel profili açmak için Personel listesinden adını seç.",
            );
        };
        self.heading(content, &person.name)?;
        self.paragraph(
            content,
            &format!(
                "Kişi kimliği: {} · Kulübün personel listesinden gözlendi",
                person.uid
            ),
        )?;
        let row = self.row(content)?;
        self.command_button(row, "Personel listesine dön", 2300)?;
        if let Some(notice) = self.staff.notice.clone() {
            self.paragraph(content, &notice)?;
        }
        if self.pending_staff.is_some() {
            return Ok(());
        }
        if !self.context_verified
            || self.refresh_required
            || self.roster.is_none()
            || person.context["workspaceScope"] != self.policy["scope"]
        {
            return self.paragraph(content,"Bu son gözlenen kimliktir. Güncel alanları okumak için açık kariyerin doğrulanması gerekir.");
        }
        if private_enabled(&self.policy) {
            self.paragraph(content,"CA ve PA 1–200, ham itibar 1–10000, personel özellikleri 1–20 aralığındadır. Ham itibar görünür yıldızlardan üretilmez. Desteklenen personelin güncel kulüp bağları her işlemde yeniden doğrulanır; her personel türü düzenlenemez.")?;
            let row = self.row(content)?;
            self.command_button(row, "CA’yı oyundan incele", 2320)?;
            self.command_button(row, "PA’yı oyundan incele", 2321)?;
            self.heading(content, "Ham itibar")?;
            self.command_button(content, "Mevcut itibarı incele", 2328)?;
            self.command_button(content, "Ülke içi itibarı incele", 2329)?;
            self.command_button(content, "Dünya itibarını incele", 2330)?;
            self.heading(content, "Antrenörlük, değerlendirme ve zihinsel özellikler")?;
            self.paragraph(content,"Bu alanlar yalnız oyundan okunan değer kayıpsız geri yüklenebiliyorsa açılır. Desteklenmeyen personel veya oyun durumu için inceleme kullanılamaz.")?;
            // Fixed fifteen vertical buttons stay inside the existing scrolling
            //content. Server data cannot add callbacks or a horizontal row.
            for (key, event) in STAFF_ATTRIBUTE_BUTTONS {
                let spec = field_spec(key).ok_or("Personel alanı desteklenmiyor.")?;
                let button =
                    self.command_button(content, &format!("{} · incele", spec.label), event)?;
                self.ui
                    .number(&mut self.runtime, button, "width", 460.0, true)?;
            }
            if self.staff_inspection_current() {
                let inspection = self.staff.inspection["inspection"].clone();
                let spec = field_spec(inspection["field"].as_str().unwrap_or(""))
                    .ok_or("Personel alanı desteklenmiyor.")?;
                if spec.unit == "ability" {
                    self.paragraph(
                        content,
                        &format!(
                            "Mevcut yetenek (CA): {} · Potansiyel yetenek (PA): {}",
                            inspection["currentAbility"], inspection["potentialAbility"]
                        ),
                    )?;
                } else {
                    let range = if spec.unit == "rawReputation" {
                        "ham 1–10000"
                    } else {
                        "1–20"
                    };
                    self.paragraph(
                        content,
                        &format!("{}: {} · {range}", spec.label, inspection["value"]),
                    )?;
                }
                self.paragraph(content, spec.label)?;
                let input = self.input(
                    content,
                    &format!("Yeni personel değeri (1–{})", spec.maximum),
                )?;
                self.staff.input = Some(input);
                self.set_input(input, &self.staff.draft.clone())?;
                self.command_button(content, "Değişikliği oyuna uygula", 2322)?;
            }
        } else {
            self.paragraph(content,"CA, PA, ham itibar ve personel özellikleri gizli. Bu alanları inceleyip değiştirmek için Asistan tercihlerinden Editör ve Gizli bilgiler seçeneklerini aç.")?;
        }
        self.command_button(content, "Personel işlem geçmişini oku", 2323)?;
        let journal = self.staff.journal.clone();
        if !journal.is_null()
            && response_allowed(&self.staff.journal_policy, &self.policy)
            && validate_journal(&journal, &person, &self.policy).is_ok()
        {
            self.heading(content, "Personel değişiklik geçmişi")?;
            let rows = journal["entries"]
                .as_array()
                .ok_or("Personel geçmişi eksik.")?;
            self.staff.offset = self
                .staff
                .offset
                .min(rows.len().saturating_sub(1) / 10 * 10);
            if rows.is_empty() {
                self.paragraph(content, "Bu personel için bu kariyerde işlem yok.")?;
            }
            for (index, entry) in rows.iter().skip(self.staff.offset).take(10).enumerate() {
                let status = match entry["state"].as_str() {
                    Some("pending") => "Bekliyor",
                    Some("confirmed") => "Doğrulandı",
                    Some("rejected") => "Uygulanmadı",
                    Some("undone") => "Geri alındı",
                    _ => "Sonuç belirsiz",
                };
                let label = field_spec(entry["request"]["field"].as_str().unwrap_or(""))
                    .ok_or("Personel alanı desteklenmiyor.")?
                    .label;
                self.paragraph(
                    content,
                    &format!(
                        "{} · {label} · {status}",
                        if entry["direction"] == "undo" {
                            "Geri alma"
                        } else {
                            "Değişiklik"
                        }
                    ),
                )?;
                if private_enabled(&self.policy) && entry["redacted"] != true {
                    self.paragraph(
                        content,
                        &format!(
                            "{} → {}",
                            entry["request"]["expectedBefore"], entry["request"]["requestedAfter"]
                        ),
                    )?;
                }
                if !entry["undo"].is_null()
                    && entry["undo"]["rosterRevision"] == self.local_revision()?
                {
                    self.command_button(content, "Bu değişikliği geri al", 2430 + index)?;
                }
            }
            if rows.len() > 10 {
                let row = self.row(content)?;
                self.command_button(row, "Önceki işlemler", 2326)?;
                self.command_button(row, "Sonraki işlemler", 2327)?;
            }
            self.paragraph(content,"Geri alma yalnız değiştirilen personel alanını geri yükler. Oyunun olağan denetim geçmişi ve bildirimleri silinmez.")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy() -> Value {
        json!({"scope":"staff-fixture","revision":2,"editorEnabled":false,"hiddenInformation":false,"hostInstance":"bridge-fixture"})
    }
    fn observed() -> Value {
        let mut visible = policy();
        visible.as_object_mut().unwrap().remove("hostInstance");
        json!({
            "state":"observed",
            "capabilities":{
                "membershipRead":{"available":true,"reason":null},
                "details":{"available":false,"reason":"staffDetailsUnproven"},
                "hiddenInformation":{"available":false,"reason":"hiddenStaffDetailsUnavailable"},
                "editing":{"available":false,"reason":"readOnlyDomain"}
            },
            "page":{
                "source":"currentTeamStaffAllList","membershipScope":"ordinaryReturnedClubAggregate",
                "context":{"hostInstance":"staff-host-fixture","sessionId":"a".repeat(32),"contextFingerprint":"b".repeat(64),"captureRevision":"fixture:1","workspaceScope":"staff-fixture","managerUid":1,"teamUid":2,"clubUid":3},
                "workspacePolicy":visible,
                "members":[{"personUid":1001,"name":"Public fixture","membershipOrdinal":7}],
                "total":1,"offset":0,"limit":25
            }
        })
    }
    #[test]
    fn public_membership_and_actual_core_unavailable_are_distinct() {
        assert!(validate_staff_view(&observed(), "fixture:1", &policy()).is_ok());
        let unavailable = serde_json::to_value(fm27_core::staff::StaffView::unavailable()).unwrap();
        assert!(validate_staff_view(&unavailable, "fixture:1", &policy()).is_ok());
        let mut forged = unavailable;
        forged["page"] = observed()["page"].clone();
        assert!(validate_staff_view(&forged, "fixture:1", &policy()).is_err());
    }
    #[test]
    fn private_fields_editing_claims_and_stale_policy_never_render() {
        let original = observed();
        let mut extra = original.clone();
        extra["page"]["members"][0]["potentialAbility"] = json!(200);
        let mut editing = original.clone();
        editing["capabilities"]["editing"]["available"] = json!(true);
        let mut stale = original.clone();
        stale["page"]["workspacePolicy"]["revision"] = json!(1);
        let mut source = original.clone();
        source["page"]["membershipScope"] = json!("currentTeamEmployees");
        for value in [extra, editing, stale, source] {
            assert!(validate_staff_view(&value, "fixture:1", &policy()).is_err());
        }
        assert!(validate_staff_view(&original, "new-capture", &policy()).is_err());
    }
    #[test]
    fn uid_and_page_completeness_are_closed() {
        let mut number = observed();
        number["page"]["members"][0]["personUid"] = json!(1001.5);
        let mut missing = observed();
        missing["page"]["total"] = json!(2);
        let mut excess = observed();
        excess["page"]["total"] = json!(257);
        let mut duplicate = observed();
        duplicate["page"]["total"] = json!(2);
        let row = duplicate["page"]["members"][0].clone();
        duplicate["page"]["members"]
            .as_array_mut()
            .unwrap()
            .push(row);
        for value in [number, missing, excess, duplicate] {
            assert!(validate_staff_view(&value, "fixture:1", &policy()).is_err());
        }
    }
    fn person() -> StaffPerson {
        StaffPerson {
            uid: 1001,
            name: "Public fixture".into(),
            context: observed()["page"]["context"].clone(),
        }
    }
    fn inspection() -> Value {
        let person = person();
        json!({"state":"inspected","inspection":{"context":person.context,"personUid":person.uid,"personName":person.name,"field":"currentAbility","guard":"c".repeat(64),"unit":"ability","value":100,"currentAbility":100,"potentialAbility":150,"min":1,"max":200,"canEdit":true}})
    }
    fn entry() -> Value {
        let person = person();
        json!({"operationId":"d".repeat(32),"request":{"context":person.context,"personUid":person.uid,"personName":person.name,"field":"currentAbility","expectedBefore":100,"requestedAfter":101},"policy":{"scope":"staff-fixture","revision":2,"editorEnabled":true,"hiddenInformation":true},"guard":"c".repeat(64),"beforePair":{"currentAbility":100,"potentialAbility":150},"afterPair":{"currentAbility":101,"potentialAbility":150},"direction":"apply","undoOf":null,"state":"confirmed","indeterminateReason":null,"readback":{"guard":"c".repeat(64),"before":100,"after":101,"nativeBefore":100,"nativeAfter":101,"beforePair":{"currentAbility":100,"potentialAbility":150},"afterPair":{"currentAbility":101,"potentialAbility":150},"independentReadback":true,"undoScope":"staffAbilityFieldsOnly","outcome":"applied"},"unit":"ability","undoScope":"staffAbilityFieldsOnly","workflowNote":"Fixture ordinary audit is not rewound.","undo":{"operationId":"d".repeat(32),"personUid":1001,"rosterRevision":"fixture:2"}})
    }
    fn redacted_entry() -> Value {
        let original = entry();
        json!({"operationId":original["operationId"],"request":{"context":original["request"]["context"],"personUid":1001,"personName":"Public fixture","field":"currentAbility"},"state":"confirmed","direction":"apply","undoOf":null,"indeterminateReason":null,"redacted":true,"unit":"ability","undoScope":"staffAbilityFieldsOnly","workflowNote":original["workflowNote"],"undo":original["undo"]})
    }
    fn pending() -> PendingStaff {
        PendingStaff {
            id: "d".repeat(32),
            direction: "apply".into(),
            undo_of: None,
            host: "bridge-fixture".into(),
            person: person(),
            field: "currentAbility".into(),
        }
    }
    #[test]
    fn inspector_binds_person_world_current_revision_and_complete_positive_pair() {
        let original = inspection();
        assert!(validate_inspection(&original, &person(), "fixture:1").is_ok());
        for (key, value) in [
            ("personUid", json!(1002)),
            ("personName", json!("Different")),
            ("field", json!("conditionPercent")),
            ("potentialAbility", json!(99)),
            ("guard", json!("bad")),
            ("value", json!(100.0)),
        ] {
            let mut forged = original.clone();
            forged["inspection"][key] = value;
            assert!(validate_inspection(&forged, &person(), "fixture:1").is_err());
        }
        assert!(validate_inspection(&original, &person(), "fixture:2").is_err());
        let mut foreign = person();
        foreign.context["sessionId"] = json!("e".repeat(32));
        assert!(validate_inspection(&original, &foreign, "fixture:1").is_err());
    }
    #[test]
    fn journal_projection_retains_only_backend_advised_undo_when_private_off() {
        let full = entry();
        let public = redacted_entry();
        assert!(validate_entry(&full, &person()).is_ok());
        assert!(validate_journal(&json!({"entries":[full]}), &person(), &policy()).is_err());
        assert!(
            validate_journal(&json!({"entries":[public.clone()]}), &person(), &policy()).is_ok()
        );
        let mut leaked = public.clone();
        leaked["request"]["expectedBefore"] = json!(100);
        assert!(validate_entry(&leaked, &person()).is_err());
        let mut forged = public;
        forged["undo"]["personUid"] = json!(2002);
        assert!(validate_entry(&forged, &person()).is_err());
        let mut no_advice = entry();
        no_advice["undo"] = Value::Null;
        assert!(validate_entry(&no_advice, &person()).is_ok());
        assert!(no_advice["undo"].is_null());
    }
    #[test]
    fn terminal_binding_requires_exact_operation_original_context_and_authenticated_host() {
        let reply = json!({"entry":entry()});
        let pending = pending();
        assert!(bound_outcome(&reply, &pending, "bridge-fixture", Some("bridge-fixture")).is_ok());
        assert!(bound_outcome(&reply, &pending, "new-host", Some("new-host")).is_err());
        for (key, value) in [
            ("operationId", json!("e".repeat(32))),
            ("direction", json!("undo")),
            ("undoOf", json!("a".repeat(32))),
        ] {
            let mut forged = reply.clone();
            forged["entry"][key] = value;
            assert!(
                bound_outcome(&forged, &pending, "bridge-fixture", Some("bridge-fixture")).is_err()
            );
        }
        let mut later = reply;
        later["entry"]["request"]["context"]["captureRevision"] = json!("fixture:2");
        assert!(bound_outcome(&later, &pending, "bridge-fixture", Some("bridge-fixture")).is_err());
        let absent = json!({"state":"absent","operationId":pending.id,"sealed":true});
        assert!(bound_outcome(&absent, &pending, "bridge-fixture", Some("bridge-fixture")).is_ok());
        let mut unsealed = absent;
        unsealed["sealed"] = json!(false);
        assert!(bound_outcome(
            &unsealed,
            &pending,
            "bridge-fixture",
            Some("bridge-fixture")
        )
        .is_err());
    }
    #[test]
    fn numeric_match_without_independent_receipt_never_validates_confirmed() {
        let mut value = entry();
        value["readback"]["independentReadback"] = json!(false);
        assert!(validate_entry(&value, &person()).is_err());
        let mut wrong = entry();
        wrong["readback"]["afterPair"]["potentialAbility"] = json!(149);
        assert!(validate_entry(&wrong, &person()).is_err());
        let mut unknown = entry();
        unknown["state"] = json!("indeterminate");
        unknown["readback"] = Value::Null;
        unknown["undo"] = Value::Null;
        unknown["indeterminateReason"] = json!("unknownNativeOutcome");
        assert!(validate_entry(&unknown, &person()).is_ok());
        assert!(bound_outcome(
            &json!({"entry":unknown}),
            &pending(),
            "bridge-fixture",
            Some("bridge-fixture")
        )
        .is_ok());
    }
    #[test]
    fn private_projection_clear_preserves_public_person_but_not_editor_handles_or_draft() {
        let retained = pending();
        let mut workspace = StaffWorkspace {
            person: Some(person()),
            inspection: inspection(),
            inspection_policy: policy(),
            journal: json!({"entries":[entry()]}),
            journal_policy: policy(),
            draft: "101".into(),
            input: Some(17),
            ..Default::default()
        };
        workspace.clear_projection();
        assert_eq!(workspace.person.as_ref().unwrap().uid, 1001);
        assert!(workspace.inspection.is_null() && workspace.journal.is_null());
        assert!(workspace.input.is_none() && workspace.draft.is_empty());
        assert_eq!(retained.id, "d".repeat(32));
        assert_eq!(retained.person.uid, 1001);
    }
    #[test]
    fn callback_ranges_and_actual_core_intent_are_closed() {
        for event in (2300..=2305)
            .chain(2320..=2345)
            .chain(2400..=2424)
            .chain(2430..=2439)
        {
            assert!(callback(event).is_ok());
        }
        assert!(callback(2425).is_err());
        assert!(callback(2440).is_err());
        assert!(workspace_event_allowed(false, Screen::StaffProfile, 2324));
        assert!(!workspace_event_allowed(false, Screen::StaffProfile, 2322));
        assert_ne!(Screen::StaffProfile, Screen::Player);
        let value = entry();
        let command = json!({"action":"apply","operationId":value["operationId"],"request":value["request"],"guard":value["guard"]});
        let command: fm27_core::staff_bridge::StaffEditorCommand =
            serde_json::from_value(command).unwrap();
        assert!(command.validate().is_ok());
        let mut raw = value;
        for key in ["unit", "undo", "undoScope", "workflowNote"] {
            raw.as_object_mut().unwrap().remove(key);
        }
        let _: fm27_core::staff_edits::StaffJournalEntry = serde_json::from_value(raw).unwrap();
    }
    fn reputation_inspection(key: &str) -> Value {
        let mut value = inspection();
        let inspection = &mut value["inspection"];
        inspection["field"] = json!(key);
        inspection["unit"] = json!("rawReputation");
        inspection["max"] = json!(10000);
        inspection["value"] = json!(5000);
        value
    }
    fn reputation_entry(key: &str) -> Value {
        let mut value = entry();
        value["request"]["field"] = json!(key);
        value["request"]["expectedBefore"] = json!(5000);
        value["request"]["requestedAfter"] = json!(5500);
        value["afterPair"] = value["beforePair"].clone();
        value["unit"] = json!("rawReputation");
        value["undoScope"] = json!("staffReputationFieldsOnly");
        value["readback"]["before"] = json!(5000);
        value["readback"]["nativeBefore"] = json!(5000);
        value["readback"]["after"] = json!(5500);
        value["readback"]["nativeAfter"] = json!(5500);
        value["readback"]["afterPair"] = value["beforePair"].clone();
        value["readback"]["undoScope"] = json!("staffReputationFieldsOnly");
        value
    }
    #[test]
    fn twenty_staff_domains_match_actual_core_and_do_not_offer_unclosed_attributes() {
        assert_eq!(STAFF_FIELDS.len(), 20);
        let ui_keys: HashSet<_> = STAFF_FIELDS.iter().map(|field| field.key).collect();
        let core_keys: HashSet<_> = fm27_core::staff_fields::StaffScalarField::ALL
            .into_iter()
            .map(|field| field.key())
            .collect();
        assert_eq!(ui_keys.len(), STAFF_FIELDS.len());
        assert_eq!(ui_keys, core_keys);
        for spec in STAFF_FIELDS {
            let field: fm27_core::staff_fields::StaffScalarField =
                serde_json::from_value(json!(spec.key)).unwrap();
            assert_eq!(serde_json::to_value(field).unwrap(), spec.key);
            let inspection = if spec.unit == "ability" {
                let mut value = inspection();
                value["inspection"]["field"] = json!(spec.key);
                if spec.key == "potentialAbility" {
                    value["inspection"]["value"] = json!(150);
                }
                value
            } else if spec.unit == "rawReputation" {
                reputation_inspection(spec.key)
            } else {
                attribute_inspection(spec.key)
            };
            assert!(validate_inspection(&inspection, &person(), "fixture:1").is_ok());
        }
        for key in [
            "coaching",
            "judgingTeamData",
            "adaptability",
            "authority",
            "levelOfDiscipline",
            "workingWithYoungster",
            "workingWithYoungsters",
            "tacticalKnowledge",
            "physiotherapy",
            "sportsScience",
            "negotiating",
            "playerCurrentAbility",
            "arbitraryProperty",
        ] {
            assert!(field_spec(key).is_none());
        }
        for event in 2328..=2345 {
            assert!(callback(event).is_ok());
        }
        for key in [
            "authority",
            "workingWithYoungster",
            "adaptability",
            "tacticalKnowledge",
        ] {
            assert!(
                serde_json::from_value::<fm27_core::staff_fields::StaffScalarField>(json!(key))
                    .is_err()
            );
        }
    }
    #[test]
    fn raw_reputation_observation_has_its_own_unit_and_positive_inverse_range() {
        for key in ["currentReputation", "homeReputation", "worldReputation"] {
            let actual = reputation_inspection(key);
            assert!(validate_inspection(&actual, &person(), "fixture:1").is_ok());
            assert_eq!(actual["inspection"]["currentAbility"], 100);
            assert_eq!(actual["inspection"]["potentialAbility"], 150);
            for raw in [1, 10000] {
                let mut edge = actual.clone();
                edge["inspection"]["value"] = json!(raw);
                assert!(validate_inspection(&edge, &person(), "fixture:1").is_ok());
            }
            for (field, value) in [
                ("unit", json!("ability")),
                ("max", json!(200)),
                ("value", json!(0)),
                ("value", json!(-1)),
                ("value", json!(10001)),
                ("value", json!(5000.0)),
                ("currentAbility", json!(5000)),
                ("potentialAbility", json!(5000)),
            ] {
                let mut forged = actual.clone();
                forged["inspection"][field] = value;
                assert!(validate_inspection(&forged, &person(), "fixture:1").is_err());
            }
        }
    }
    #[test]
    fn reputation_receipts_preserve_real_ca_pa_and_field_specific_undo_scope() {
        for key in ["currentReputation", "homeReputation", "worldReputation"] {
            let actual = reputation_entry(key);
            assert!(validate_entry(&actual, &person()).is_ok());
            for changed in 0..6 {
                let mut wrong = actual.clone();
                match changed {
                    0 => wrong["unit"] = json!("ability"),
                    1 => wrong["undoScope"] = json!("staffAbilityFieldsOnly"),
                    2 => wrong["readback"]["undoScope"] = json!("staffAbilityFieldsOnly"),
                    3 => wrong["afterPair"]["potentialAbility"] = json!(151),
                    4 => wrong["readback"]["afterPair"]["potentialAbility"] = json!(151),
                    _ => wrong["readback"]["after"] = json!(150),
                }
                assert!(validate_entry(&wrong, &person()).is_err());
            }
            let command = json!({"action":"apply","operationId":actual["operationId"],"request":actual["request"],"guard":actual["guard"]});
            let command: fm27_core::staff_bridge::StaffEditorCommand =
                serde_json::from_value(command).unwrap();
            assert!(command.validate().is_ok());
            let mut stored = actual.clone();
            for key in ["unit", "undo", "undoScope", "workflowNote"] {
                stored.as_object_mut().unwrap().remove(key);
            }
            let _: fm27_core::staff_edits::StaffJournalEntry =
                serde_json::from_value(stored).unwrap();
            let mut redacted = redacted_entry();
            redacted["request"]["field"] = json!(key);
            redacted["unit"] = json!("rawReputation");
            redacted["undoScope"] = json!("staffReputationFieldsOnly");
            assert!(
                validate_journal(&json!({"entries":[redacted.clone()]}), &person(), &policy())
                    .is_ok()
            );
            redacted["request"]["requestedAfter"] = json!(5500);
            assert!(validate_entry(&redacted, &person()).is_err());
        }
    }
    fn attribute_inspection(key: &str) -> Value {
        let mut value = inspection();
        value["inspection"]["field"] = json!(key);
        value["inspection"]["unit"] = json!("attribute");
        value["inspection"]["max"] = json!(20);
        value["inspection"]["value"] = json!(16);
        value
    }
    fn attribute_entry(key: &str) -> Value {
        let mut value = reputation_entry(key);
        value["request"]["expectedBefore"] = json!(16);
        value["request"]["requestedAfter"] = json!(18);
        value["unit"] = json!("attribute");
        value["undoScope"] = json!("staffAttributeFieldsOnly");
        value["readback"]["before"] = json!(16);
        value["readback"]["after"] = json!(18);
        value["readback"]["nativeBefore"] = json!(80);
        value["readback"]["nativeAfter"] = json!(90);
        value["readback"]["undoScope"] = json!("staffAttributeFieldsOnly");
        value
    }
    #[test]
    fn journal_projects_precise_raw_values_without_a_raw_picker_or_pending_metadata() {
        let mut forward = attribute_entry("motivating");
        forward["request"]["expectedBefore"] = json!(18);
        forward["request"]["requestedAfter"] = json!(19);
        forward["readback"]["before"] = json!(18);
        forward["readback"]["after"] = json!(19);
        forward["readback"]["nativeBefore"] = json!(88);
        forward["readback"]["nativeAfter"] = json!(95);
        forward["readback"]["codec"] = json!("positiveStoredAttribute");
        assert!(validate_entry(&forward, &person()).is_ok());
        let mut legacy = forward.clone();
        legacy["readback"].as_object_mut().unwrap().remove("codec");
        assert!(validate_entry(&legacy, &person()).is_err());
        let mut inverse = forward.clone();
        inverse["operationId"] = json!("e".repeat(32));
        inverse["undoOf"] = forward["operationId"].clone();
        inverse["direction"] = json!("undo");
        inverse["undo"] = Value::Null;
        inverse["request"]["expectedBefore"] = json!(19);
        inverse["request"]["requestedAfter"] = json!(18);
        inverse["readback"]["before"] = json!(19);
        inverse["readback"]["after"] = json!(18);
        inverse["readback"]["nativeBefore"] = json!(95);
        inverse["readback"]["nativeAfter"] = json!(88);
        inverse["readback"]["writeKind"] = json!("originalAttributeByte");
        assert!(validate_entry(&inverse, &person()).is_ok());
        inverse["readback"]
            .as_object_mut()
            .unwrap()
            .remove("writeKind");
        assert!(validate_entry(&inverse, &person()).is_err());
        forward["nativeEndpoints"] =
            json!({"before":88,"after":95,"codec":"positiveStoredAttribute"});
        assert!(validate_entry(&forward, &person()).is_err());
    }
    #[test]
    fn fixed_attribute_buttons_and_native_codec_match_actual_core_without_raw_ui_inputs() {
        assert_eq!(STAFF_ATTRIBUTE_BUTTONS.len(), 15);
        let mut events = HashSet::new();
        let mut keys = HashSet::new();
        for (key, event) in STAFF_ATTRIBUTE_BUTTONS {
            assert!(events.insert(event) && keys.insert(key));
            assert!(callback(event).is_ok());
            let spec = field_spec(key).unwrap();
            assert_eq!(spec.unit, "attribute");
            assert_eq!(spec.maximum, 20);
            assert_eq!(spec.native_factor, 5);
            let core: fm27_core::staff_fields::StaffScalarField =
                serde_json::from_value(json!(key)).unwrap();
            assert_eq!(core.maximum(), spec.maximum);
            assert_eq!(serde_json::to_value(core.unit()).unwrap(), spec.unit);
            assert_eq!(
                serde_json::to_value(core.undo_scope()).unwrap(),
                spec.undo_scope
            );
            for value in [1, 16, 20] {
                assert_eq!(
                    i64::from(core.encode_native(value).unwrap()),
                    i64::from(value) * spec.native_factor
                );
            }
            assert!(core.decode_native(87).is_err());
            let inspection = attribute_inspection(key);
            assert!(validate_inspection(&inspection, &person(), "fixture:1").is_ok());
            assert!(inspection["inspection"].get("nativeValue").is_none());
            let mut injected = inspection;
            injected["inspection"]["nativeValue"] = json!(80);
            assert!(validate_inspection(&injected, &person(), "fixture:1").is_err());
            let journal = attribute_entry(key);
            let command = json!({"action":"apply","operationId":journal["operationId"],"request":journal["request"],"guard":journal["guard"]});
            let command: fm27_core::staff_bridge::StaffEditorCommand =
                serde_json::from_value(command).unwrap();
            assert!(command.validate().is_ok());
            let mut stored = journal;
            for key in ["unit", "undo", "undoScope", "workflowNote"] {
                stored.as_object_mut().unwrap().remove(key);
            }
            let _: fm27_core::staff_edits::StaffJournalEntry =
                serde_json::from_value(stored).unwrap();
        }
    }
    #[test]
    fn attribute_readback_requires_five_times_display_and_preserved_actual_ability_anchors() {
        for (key, _) in STAFF_ATTRIBUTE_BUTTONS {
            let actual = attribute_entry(key);
            assert!(validate_entry(&actual, &person()).is_ok());
            assert_eq!(actual["beforePair"], actual["afterPair"]);
            for variant in 0..7 {
                let mut wrong = actual.clone();
                match variant {
                    0 => wrong["readback"]["nativeBefore"] = json!(16),
                    1 => wrong["readback"]["nativeAfter"] = json!(18),
                    2 => wrong["readback"]["nativeBefore"] = json!(87),
                    3 => wrong["unit"] = json!("ability"),
                    4 => wrong["undoScope"] = json!("staffReputationFieldsOnly"),
                    5 => wrong["afterPair"]["potentialAbility"] = json!(18),
                    _ => wrong["readback"]["afterPair"]["currentAbility"] = json!(101),
                }
                assert!(validate_entry(&wrong, &person()).is_err());
            }
            let mut public = redacted_entry();
            public["request"]["field"] = json!(key);
            public["unit"] = json!("attribute");
            public["undoScope"] = json!("staffAttributeFieldsOnly");
            assert!(
                validate_journal(&json!({"entries":[public.clone()]}), &person(), &policy())
                    .is_ok()
            );
            public["readback"] = actual["readback"].clone();
            assert!(validate_entry(&public, &person()).is_err());
        }
    }
    #[test]
    fn attribute_inspector_bounds_are_display_units_not_raw_reputation_or_ability_values() {
        for (key, _) in STAFF_ATTRIBUTE_BUTTONS {
            let actual = attribute_inspection(key);
            for value in [1, 20] {
                let mut edge = actual.clone();
                edge["inspection"]["value"] = json!(value);
                assert!(validate_inspection(&edge, &person(), "fixture:1").is_ok());
            }
            for (field, value) in [
                ("value", json!(0)),
                ("value", json!(21)),
                ("value", json!(80)),
                ("value", json!(16.0)),
                ("unit", json!("ability")),
                ("max", json!(100)),
                ("currentAbility", json!(0)),
            ] {
                let mut wrong = actual.clone();
                wrong["inspection"][field] = value;
                assert!(validate_inspection(&wrong, &person(), "fixture:1").is_err());
            }
        }
        for spec in STAFF_FIELDS.iter().filter(|spec| spec.unit != "attribute") {
            assert_eq!(spec.native_factor, 1);
        }
    }
}
