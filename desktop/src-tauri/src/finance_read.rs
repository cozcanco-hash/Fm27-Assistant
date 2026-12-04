//! Two authenticated, current-club financial tables. Only the game's nine
//! formatted String cells escape; row positions never become persistent IDs.
use super::*;
use fm27_core::{
    finance_tables::{
        FinanceContext, FinanceRequest, FinanceRow, FinanceTable, FinanceTableKind, FinanceView,
        VerifiedFinanceTable, MAX_FINANCE_BYTES,
    },
    policy::WorkspacePolicy,
    Source,
};

struct Entry {
    captured: CapturedContext,
    context: FinanceContext,
    policy: WorkspacePolicy,
    table: Arc<VerifiedFinanceTable>,
}
pub(super) struct Cache {
    epoch: Arc<()>,
    tables: [Option<Entry>; 2],
}
impl Default for Cache {
    fn default() -> Self {
        Self {
            epoch: Arc::new(()),
            tables: [None, None],
        }
    }
}
impl Cache {
    pub(super) fn clear(&mut self) {
        self.epoch = Arc::new(());
        self.tables = [None, None];
    }
    fn clear_if_epoch(&mut self, expected: &Arc<()>) -> bool {
        if Arc::ptr_eq(&self.epoch, expected) {
            self.clear();
            true
        } else {
            false
        }
    }
}
fn index(kind: FinanceTableKind) -> usize {
    match kind {
        FinanceTableKind::Sponsorships => 0,
        FinanceTableKind::DebtsAndLoans => 1,
    }
}
fn same_capture(a: &CapturedContext, b: &CapturedContext) -> bool {
    a.peer == b.peer
        && a.session_id == b.session_id
        && a.fingerprint == b.fingerprint
        && a.roster_revision == b.roster_revision
        && a.captured_at == b.captured_at
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeTable {
    kind: FinanceTableKind,
    context_fingerprint: String,
    manager_uid: u32,
    team_uid: u32,
    club_uid: u32,
    club_name: String,
    rows: Vec<FinanceRow>,
    root_removed: bool,
}
impl NativeTable {
    fn into_table(
        self,
        kind: FinanceTableKind,
        captured: &CapturedContext,
        host_instance: &str,
        policy: &WorkspacePolicy,
        known_club: Option<u32>,
    ) -> Result<FinanceTable> {
        if self.kind != kind
            || !self.root_removed
            || self.context_fingerprint != captured.fingerprint
            || known_club.is_some_and(|uid| uid != self.club_uid)
        {
            return Err("Mali tablonun kulübü, kaynağı veya okuma temizliği doğrulanamadı.".into());
        }
        let table = FinanceTable {
            kind,
            club_name: self.club_name,
            rows: self.rows,
            context: FinanceContext {
                host_instance: host_instance.into(),
                session_id: session_digest(&captured.session_id),
                context_fingerprint: captured.fingerprint.clone(),
                capture_revision: captured.roster_revision.clone(),
                workspace_scope: policy.scope.clone(),
                manager_uid: self.manager_uid,
                team_uid: self.team_uid,
                club_uid: self.club_uid,
            },
        };
        table.validate().map_err(|error| error.to_string())?;
        Ok(table)
    }
}

impl LiveGame {
    /// Cache-only synchronous invalidation. Never invokes the game or holds a
    /// cache lock while acquiring Store/admission/capture or an async mutex.
    pub(crate) fn clear_finance_cache(&self) -> Result<()> {
        self.finance_cache
            .lock()
            .map_err(|_| "Mali tablo önbelleği kullanılamıyor.")?
            .clear();
        Ok(())
    }
    pub(super) fn clear_finance_for(&self, expected: &CapturedContext) -> Result<()> {
        let mut cache = self
            .finance_cache
            .lock()
            .map_err(|_| "Mali tablo önbelleği kullanılamıyor.")?;
        if cache
            .tables
            .iter()
            .flatten()
            .any(|entry| same_capture(&entry.captured, expected))
        {
            cache.clear();
        }
        Ok(())
    }
    pub async fn finance_page(&self, request: FinanceRequest) -> Result<FinanceView> {
        request.validate().map_err(|error| error.to_string())?;
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let attempt_epoch = {
            // Remove both tables before even the first async refresh check.
            // A failed refresh never falls back to a prior observation.
            let mut cache = self
                .finance_cache
                .lock()
                .map_err(|_| "Mali tablo önbelleği kullanılamıyor.")?;
            if request.refresh {
                cache.clear();
            }
            cache.epoch.clone()
        };
        let result = self.finance_page_locked(request).await;
        if result.is_err() {
            // A late failure must not erase a newer policy/capture's cache.
            self.finance_cache
                .lock()
                .map_err(|_| "Mali tablo önbelleği kullanılamıyor.")?
                .clear_if_epoch(&attempt_epoch);
        }
        result
    }
    async fn finance_page_locked(&self, request: FinanceRequest) -> Result<FinanceView> {
        if self.status()?.state != LiveState::RuntimeReady {
            return Err("Mali tablolar için oyun bağlantısı hazır değil.".into());
        }
        let captured = self
            .shared
            .captured_context
            .lock()
            .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
            .clone()
            .ok_or("Önce Load Game ile güncel kariyeri oku.")?;
        if request.roster_revision != captured.roster_revision {
            return Err("Kadro yenilendi. Mali tabloları yeniden aç.".into());
        }
        let revision = captured.roster_revision.clone();
        let timestamp = captured.captured_at.clone();
        let (policy, known_club) = self
            .assistant
            .read(move |store| {
                store.require_current_observation()?;
                if store.snapshot().source != Source::Live
                    || store.roster_revision() != revision
                    || store.snapshot().captured_at != timestamp
                {
                    return Err(fm27_core::Error::Invalid(
                        "Mali tablolar için güncel canlı oyun kadrosu gerekli.".into(),
                    ));
                }
                Ok((
                    store.workspace_policy(),
                    store
                        .snapshot()
                        .finances
                        .as_ref()
                        .map(|value| value.club_id),
                ))
            })
            .await
            .map_err(|error| error.to_string())?;
        let before = self.probe_context().await?;
        if !captured.matches(&before) {
            self.invalidate_capture_for(&captured)?;
            return Err(
                "Mali tablo okunmadan önce kariyer veya takım değişti. Load Game ile yeniden oku."
                    .into(),
            );
        }
        let (epoch, cached) =
            {
                let mut cache = self
                    .finance_cache
                    .lock()
                    .map_err(|_| "Mali tablo önbelleği kullanılamıyor.")?;
                if cache.tables.iter().flatten().any(|entry| {
                    !same_capture(&entry.captured, &captured) || entry.policy != policy
                }) {
                    cache.clear();
                }
                (
                    cache.epoch.clone(),
                    cache.tables[index(request.kind)]
                        .as_ref()
                        .map(|entry| (entry.context.clone(), entry.table.clone())),
                )
            };
        let mut fresh = None;
        let (context, verified) = if let Some((context, table)) = cached {
            (context, Some(table))
        } else {
            let wire = json!({"method":"financeSnapshot","kind":request.kind});
            validate_request(&wire)?;
            let reply = self.enqueue_captured_request(wire, &captured).await?;
            if reply.peer != captured.peer || reply.session_id != captured.session_id {
                self.invalidate_capture_for(&captured)?;
                return Err("Mali tablo yanıtı farklı bir oyun bağlantısına ait.".into());
            }
            let bytes = self
                .unwrap_response(&reply)
                .map_err(|_| "Mali tablo bu oyun durumunda okunamadı.")?
                .ok_or("Mali tablo yanıtı bulunamadı.")?;
            if bytes.len() > MAX_FINANCE_BYTES {
                return Err("Mali tablo yanıtı boyut sınırını aşıyor.".into());
            }
            let native: NativeTable = serde_json::from_slice(bytes)
                .map_err(|_| "Mali tablo yanıtının biçimi desteklenmiyor.")?;
            let table = native.into_table(
                request.kind,
                &captured,
                &self.host_instance,
                &policy,
                known_club,
            )?;
            let context = table.context.clone();
            fresh = Some(table);
            (context, None)
        };
        let after = self.probe_context().await?;
        if !captured.matches(&after)
            || before.peer != after.peer
            || before.session_id != after.session_id
        {
            self.invalidate_capture_for(&captured)?;
            return Err("Mali tablo okunurken kariyer veya takım değişti.".into());
        }
        let shared = self.shared.clone();
        let cache = self.finance_cache.clone();
        self.assistant
            .read(move |store| {
                // Final publication order: Store -> admission -> capture -> cache.
                // No guard crosses await; ingress releases admission before Store.
                let admission = shared.admission.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Oyun oturumu kullanılamıyor.".into())
                })?;
                if admission.as_ref().is_none_or(|active| {
                    active.peer != captured.peer || active.session_id != captured.session_id
                }) {
                    return Err(fm27_core::Error::Invalid(
                        "Mali tablo yayımlanmadan önce oyun bağlantısı değişti.".into(),
                    ));
                }
                let current = shared.captured_context.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Kadro bağlamı kullanılamıyor.".into())
                })?;
                if current
                    .as_ref()
                    .is_none_or(|current| !same_capture(current, &captured))
                    || store.snapshot().captured_at != captured.captured_at
                    || store.workspace_policy() != policy
                {
                    return Err(fm27_core::Error::Invalid(
                        "Mali tablonun kadro veya bilgi tercihleri değişti.".into(),
                    ));
                }
                let mut cache = cache.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Mali tablo önbelleği kullanılamıyor.".into())
                })?;
                if !Arc::ptr_eq(&epoch, &cache.epoch)
                    || cache
                        .tables
                        .iter()
                        .flatten()
                        .any(|entry| entry.context != context)
                {
                    return Err(fm27_core::Error::Invalid(
                        "Mali tablo okunurken önbellek veya kulüp bağlamı değişti.".into(),
                    ));
                }
                let table = match (fresh, verified) {
                    (Some(table), None) => {
                        Arc::new(store.admit_finance_table(table, &context, |_| Ok(()))?)
                    }
                    (None, Some(table)) => table,
                    _ => {
                        return Err(fm27_core::Error::Invalid(
                            "Mali tablo kaynağı doğrulanamadı.".into(),
                        ))
                    }
                };
                let view = store.finance_table_page(&table, &context, &request)?;
                cache.tables[index(request.kind)] = Some(Entry {
                    captured,
                    context,
                    policy,
                    table,
                });
                Ok(view)
            })
            .await
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finite_wire_rejects_unknown_paths_missing_fields_numbers_and_raw_units() {
        let input = json!({"kind":"sponsorships","contextFingerprint":"b".repeat(64),
            "managerUid":11,"teamUid":22,"clubUid":33,"clubName":"Kurgusal Kulüp",
            "rows":[{"ordinal":0,"value":{"kind":"sponsorships","text":{"name":"Örnek",
                "sponsorshipValuePerSeason":"€ 1,2 milyon","duration":"3 sezon","dateString":"Haziran"}}}],"rootRemoved":true});
        assert!(serde_json::from_value::<NativeTable>(input.clone()).is_ok());
        for (path, value) in [
            ("recordKey", json!(1)),
            ("address", json!(1)),
            ("unit", json!("GBP")),
        ] {
            let mut invalid = input.clone();
            invalid[path] = value;
            assert!(serde_json::from_value::<NativeTable>(invalid).is_err());
        }
        let mut number = input.clone();
        number["rows"][0]["value"]["text"]["sponsorshipValuePerSeason"] = json!(100);
        assert!(serde_json::from_value::<NativeTable>(number).is_err());
        let mut missing = input;
        missing["rows"][0]["value"]["text"]
            .as_object_mut()
            .unwrap()
            .remove("duration");
        assert!(serde_json::from_value::<NativeTable>(missing).is_err());
        for kind in ["sponsorships", "debtsAndLoans"] {
            assert!(validate_request(&json!({"method":"financeSnapshot","kind":kind})).is_ok());
        }
        for invalid in [
            json!({"method":"financeSnapshot","kind":"all"}),
            json!({"method":"financeSnapshot","kind":"sponsorships","property":"Club.Cash"}),
            json!({"method":"financeSnapshot"}),
        ] {
            assert!(validate_request(&invalid).is_err());
        }
    }
    #[test]
    fn cache_is_bounded_to_two_kinds_and_clear_revokes_inflight_epoch() {
        assert_eq!(index(FinanceTableKind::Sponsorships), 0);
        assert_eq!(index(FinanceTableKind::DebtsAndLoans), 1);
        let mut cache = Cache::default();
        let before = cache.epoch.clone();
        assert_eq!(cache.tables.len(), 2);
        cache.clear();
        assert!(!Arc::ptr_eq(&before, &cache.epoch));
        let current = cache.epoch.clone();
        assert!(!cache.clear_if_epoch(&before));
        assert!(Arc::ptr_eq(&current, &cache.epoch));
        assert!(cache.clear_if_epoch(&current));
        assert!(cache.tables.iter().all(Option::is_none));
    }
    #[test]
    fn native_kind_cleanup_fingerprint_and_known_club_must_all_match() {
        let wire = json!({"kind":"debtsAndLoans","contextFingerprint":"b".repeat(64),
            "managerUid":11,"teamUid":22,"clubUid":33,"clubName":"Kurgusal kulüp","rows":[],"rootRemoved":true});
        let captured = CapturedContext {
            peer: ObservedPeer {
                process_id: 777,
                user_id: 501,
            },
            session_id: "a".repeat(32),
            fingerprint: "b".repeat(64),
            captured_at: "fixture-time".into(),
            roster_revision: "fixture:1".into(),
        };
        let policy = WorkspacePolicy {
            scope: "scope-fixture".into(),
            revision: 1,
            editor_enabled: false,
            hidden_information: false,
        };
        let native: NativeTable = serde_json::from_value(wire.clone()).unwrap();
        let table = native
            .into_table(
                FinanceTableKind::DebtsAndLoans,
                &captured,
                "host-fixture",
                &policy,
                Some(33),
            )
            .unwrap();
        assert_eq!(table.context.manager_uid, 11);
        assert_eq!(table.context.team_uid, 22);
        assert_eq!(
            table.context.session_id,
            session_digest(&captured.session_id)
        );
        for (field, value) in [
            ("kind", json!("sponsorships")),
            ("rootRemoved", json!(false)),
            ("contextFingerprint", json!("c".repeat(64))),
            ("clubUid", json!(44)),
            ("managerUid", json!(0)),
        ] {
            let mut wrong = wire.clone();
            wrong[field] = value;
            let native: NativeTable = serde_json::from_value(wrong).unwrap();
            assert!(native
                .into_table(
                    FinanceTableKind::DebtsAndLoans,
                    &captured,
                    "host-fixture",
                    &policy,
                    Some(33)
                )
                .is_err());
        }
    }
}
