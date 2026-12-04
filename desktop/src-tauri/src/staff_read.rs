//! Authenticated fixed-source public staff browsing. Cached rows never grant
//!employment, subtype, hidden-information or editing authority.
use super::*;
use fm27_core::{
    policy::WorkspacePolicy,
    staff::{
        StaffContext, StaffMember, StaffMembership, StaffMembershipScope, StaffMembershipSource,
        StaffRequest, StaffView, VerifiedStaffMembership, MAX_STAFF_BYTES,
    },
    Source,
};

pub(super) struct Cache {
    captured: CapturedContext,
    context: StaffContext,
    policy: WorkspacePolicy,
    membership: Arc<VerifiedStaffMembership>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NativeMembership {
    context_fingerprint: String,
    manager_uid: u32,
    team_uid: u32,
    club_uid: u32,
    source: StaffMembershipSource,
    membership_scope: StaffMembershipScope,
    members: Vec<StaffMember>,
    root_removed: bool,
}

fn same_capture(a: &CapturedContext, b: &CapturedContext) -> bool {
    a.peer == b.peer
        && a.session_id == b.session_id
        && a.fingerprint == b.fingerprint
        && a.roster_revision == b.roster_revision
        && a.captured_at == b.captured_at
}

impl LiveGame {
    pub(super) fn clear_staff_for(&self, expected: &CapturedContext) -> Result<()> {
        let mut cache = self
            .staff_cache
            .lock()
            .map_err(|_| "Personel önbelleği kullanılamıyor.")?;
        if cache
            .as_ref()
            .is_some_and(|value| same_capture(&value.captured, expected))
        {
            *cache = None;
        }
        Ok(())
    }

    pub async fn staff_page(&self, request: StaffRequest) -> Result<StaffView> {
        request.validate().map_err(|error| error.to_string())?;
        let _permit = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let captured = self
            .shared
            .captured_context
            .lock()
            .map_err(|_| "Kadro bağlamı kullanılamıyor.")?
            .clone()
            .ok_or("Önce Load Game ile güncel kariyeri oku.")?;
        if captured.roster_revision != request.roster_revision {
            self.clear_staff_for(&captured)?;
            return Err("Kadro yenilendi. Personel ekranını yeniden aç.".into());
        }
        if request.refresh {
            // Invalidate before the first asynchronous check: even an early
            //failed refresh cannot leave the old rows eligible for reuse.
            self.clear_staff_for(&captured)?;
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
                        "Personel listesi için güncel canlı oyun kadrosu gerekli.".into(),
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
                "Personel okunmadan önce kariyer veya takım değişti. Load Game ile yeniden oku."
                    .into(),
            );
        }
        let cached = {
            let mut slot = self
                .staff_cache
                .lock()
                .map_err(|_| "Personel önbelleği kullanılamıyor.")?;
            if slot.as_ref().is_some_and(|cache| {
                !same_capture(&cache.captured, &captured) || cache.policy != policy
            }) {
                *slot = None;
            }
            slot.as_ref()
                .map(|cache| (cache.context.clone(), cache.membership.clone()))
        };
        let (context, membership) = if let Some(cached) = cached {
            cached
        } else {
            let reply = self.request(json!({"method":"staffSnapshot"})).await?;
            if reply.peer != captured.peer || reply.session_id != captured.session_id {
                self.invalidate_capture_for(&captured)?;
                return Err("Personel yanıtı farklı bir oyun bağlantısına ait.".into());
            }
            let bytes = self
                .unwrap_response(&reply)
                .map_err(|error| {
                    self.record_error(&error);
                    if error.contains("complete256-person limit") {
                        "Bu personel listesi desteklenen 256 kayıt sınırını aşıyor.".to_owned()
                    } else {
                        "Personel listesi bu oyun durumunda okunamadı.".to_owned()
                    }
                })?
                .ok_or("Personel yanıtı bulunamadı.")?;
            if bytes.len() > MAX_STAFF_BYTES {
                return Err("Personel yanıtı boyut sınırını aşıyor.".into());
            }
            let native: NativeMembership = serde_json::from_slice(bytes)
                .map_err(|_| "Personel yanıtı desteklenen biçimle eşleşmiyor.")?;
            if !native.root_removed
                || native.context_fingerprint != captured.fingerprint
                || known_club.is_some_and(|club| club != native.club_uid)
            {
                return Err("Personel kaynağı, kulüp veya okuma temizliği doğrulanamadı.".into());
            }
            let context = StaffContext {
                host_instance: self.host_instance.clone(),
                session_id: session_digest(&captured.session_id),
                context_fingerprint: captured.fingerprint.clone(),
                capture_revision: captured.roster_revision.clone(),
                workspace_scope: policy.scope.clone(),
                manager_uid: native.manager_uid,
                team_uid: native.team_uid,
                club_uid: native.club_uid,
            };
            let observed = StaffMembership {
                source: native.source,
                membership_scope: native.membership_scope,
                context: context.clone(),
                members: native.members,
            };
            observed.validate().map_err(|error| error.to_string())?;
            // Fresh actual reply + independently probed same authenticated
            //peer/world above supply this private adapter's provenance. No
            //import, UI DTO or cached rows may invoke this admission path.
            let after = self.probe_context().await?;
            if !captured.matches(&after)
                || reply.peer != after.peer
                || reply.session_id != after.session_id
            {
                self.invalidate_capture_for(&captured)?;
                return Err("Personel okunurken kariyer veya takım değişti.".into());
            }
            let expected = context.clone();
            let original_policy = policy.clone();
            let timestamp = captured.captured_at.clone();
            let verified = self
                .assistant
                .read(move |store| {
                    if store.workspace_policy() != original_policy
                        || store.snapshot().captured_at != timestamp
                    {
                        return Err(fm27_core::Error::Invalid(
                            "Personel okunurken kadro veya bilgi tercihleri değişti.".into(),
                        ));
                    }
                    store.admit_staff_membership(observed, &expected, |_| Ok(()))
                })
                .await
                .map_err(|error| error.to_string())?;
            (context, Arc::new(verified))
        };
        let after = self.probe_context().await?;
        if !captured.matches(&after) {
            self.invalidate_capture_for(&captured)?;
            return Err("Personel sayfası açılırken oyun bağlamı değişti.".into());
        }
        let expected = context.clone();
        let view_membership = membership.clone();
        let query = request.query;
        let timestamp = captured.captured_at.clone();
        let shared = self.shared.clone();
        let cache = self.staff_cache.clone();
        let view = self
            .assistant
            .read(move |store| {
                // Store -> admission -> current capture -> staff cache. Ingress
                //revocation releases admission before waiting for Store policy;
                //it cannot cross this synchronous final publication boundary.
                let admission = shared.admission.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Oyun oturumu kullanılamıyor.".into())
                })?;
                if admission.as_ref().is_none_or(|active| {
                    active.peer != captured.peer || active.session_id != captured.session_id
                }) {
                    return Err(fm27_core::Error::Invalid(
                        "Personel sayfası yayımlanmadan önce oyun bağlantısı değişti.".into(),
                    ));
                }
                let current = shared.captured_context.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Kadro bağlamı kullanılamıyor.".into())
                })?;
                if current
                    .as_ref()
                    .is_none_or(|value| !same_capture(value, &captured))
                {
                    return Err(fm27_core::Error::Invalid(
                        "Personel sayfasının kadro bağlamı değişti.".into(),
                    ));
                }
                if store.snapshot().captured_at != timestamp {
                    return Err(fm27_core::Error::Invalid(
                        "Personel sayfası eski bir kadroya ait.".into(),
                    ));
                }
                let view = store.staff_membership_page(&view_membership, &expected, &query)?;
                // Publish only after the current Store projection succeeds while
                //the same actual peer and capture remain admitted. A failed
                //refresh never falls back to the prior rows.
                *cache.lock().map_err(|_| {
                    fm27_core::Error::Invalid("Personel önbelleği kullanılamıyor.".into())
                })? = Some(Cache {
                    captured,
                    context,
                    policy,
                    membership,
                });
                Ok(view)
            })
            .await
            .map_err(|error| error.to_string())?;
        Ok(view)
    }
}
