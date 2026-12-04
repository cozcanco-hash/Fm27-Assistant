//! Trusted normal tactic orchestration. The public surface contains intent;
//! only this module creates the closed native requests. No uncertain dispatch
//! is repeated and a durable intent always precedes the one native Apply.
use super::tactic_protocol::{Action as NativeAction, Inspection, Reply as NativeReply};
use super::*;
use fm27_core::{
    edits::{EditRefresh, EditRefreshState, EditState, IndeterminateReason, OperationId},
    normal_instructions::NormalInstruction,
    policy::WorkspacePolicy,
    tactic_bridge::NormalTacticCommand,
    tactic_journal::{TacticAdmission, TacticJournalEntry, VerifiedTacticUndo},
    tactics::{
        TacticCatalogView, TacticClientRequest, TacticContext, TacticDraft,
        VerifiedTacticObservation, VerifiedTacticPlan,
    },
    Source,
};
struct Prepared {
    inspection: Inspection,
    plan: VerifiedTacticPlan,
    observation: VerifiedTacticObservation,
    captured: CapturedContext,
    policy: WorkspacePolicy,
}

fn one_choice(draft: &TacticDraft) -> Result<u32> {
    draft.validate().map_err(|e| e.to_string())?;
    NormalInstruction::from_single_change(&draft.changes).map_err(|error| error.to_string())?;
    let change = &draft.changes[0];
    let instruction = super::tactic_protocol::instruction_for_option_id(change.option_id)?;
    if change.instruction.instruction_id != instruction
        || change.instruction.phase != fm27_core::tactics::TacticPhase::InPossession
    {
        return Err("Bu normal taktik yolu yalnız saklı takım taktiğinin topa sahipken desteklenen takım talimatlarını değiştirir.".into());
    }
    NativeAction::Inspect {
        requested_option_id: change.option_id,
    }
    .validate()?;
    Ok(change.option_id)
}
impl LiveGame {
    async fn exchange_normal_tactic(
        &self,
        action: &NativeAction,
        captured: &CapturedContext,
    ) -> Result<NativeReply> {
        let reply = self
            .enqueue_captured_request(action.request()?, captured)
            .await?;
        let admission = self
            .shared
            .admission
            .lock()
            .map_err(|_| "Oyun kimliği kullanılamıyor.")?;
        if admission
            .as_ref()
            .is_none_or(|a| a.peer != reply.peer || a.session_id != reply.session_id)
        {
            return Err("Normal taktik isteği sırasında oyun bağlantısı değişti.".into());
        }
        drop(admission);
        let bytes = self
            .unwrap_response(&reply)?
            .ok_or("Normal taktik yanıtı bulunamadı.")?;
        if bytes.len() > 64 * 1024 {
            return Err("Normal taktik yanıtı boyut sınırını aşıyor.".into());
        }
        NativeReply::parse(
            serde_json::from_slice(bytes).map_err(|_| "Normal taktik yanıtı geçersiz.")?,
        )
    }
    async fn inspect_normal_pair(
        &self,
        option: u32,
        captured: &CapturedContext,
    ) -> Result<Inspection> {
        let before = self.probe_context().await?;
        if !captured.matches(&before) {
            self.invalidate_capture_for(captured)?;
            return Err(
                "Taktik okunmadan önce oyun bağlamı değişti. Load Game ile yeniden oku.".into(),
            );
        }
        let NativeReply::Inspected { inspection: first } = self
            .exchange_normal_tactic(
                &NativeAction::Inspect {
                    requested_option_id: option,
                },
                captured,
            )
            .await?
        else {
            return Err("Normal taktik uygunluğu bu oyun durumunda doğrulanamadı.".into());
        };
        let NativeReply::Inspected { inspection: second } = self
            .exchange_normal_tactic(
                &NativeAction::Inspect {
                    requested_option_id: option,
                },
                captured,
            )
            .await?
        else {
            return Err("İkinci bağımsız taktik okuması tamamlanamadı.".into());
        };
        let after = self.probe_context().await?;
        if !captured.matches(&after)
            || first != second
            || second.target.context_fingerprint != captured.fingerprint
        {
            return Err(
                "Taktik veya oyun kimliği bağımsız okumalar arasında değişti; işlem hazırlanmadı."
                    .into(),
            );
        }
        second.validate()?;
        if second.after.selection.option_id != option {
            return Err("Taktik incelemesi istenen gerçek seçenekle eşleşmiyor.".into());
        }
        Ok(second)
    }
    async fn prepare_normal_tactic(&self, revision: &str, draft: TacticDraft) -> Result<Prepared> {
        let option = one_choice(&draft)?;
        let captured = self.edit_capture_context()?;
        if captured.roster_revision != revision {
            return Err("Kadro değişti. Taktik isteğini güncel kadroda hazırla.".into());
        }
        let expected = captured.clone();
        let (career, club, policy) = self
            .assistant
            .read(move |store| {
                store.require_current_observation()?;
                if store.snapshot().source != Source::Live
                    || store.roster_revision() != expected.roster_revision
                    || store.snapshot().captured_at != expected.captured_at
                {
                    return Err(fm27_core::Error::Invalid(
                        "Normal taktik için doğrulanmış güncel oyun kadrosu gerekli.".into(),
                    ));
                }
                Ok((
                    store.snapshot().career_id.clone(),
                    store.snapshot().finances.as_ref().map(|f| f.club_id),
                    store.workspace_policy(),
                ))
            })
            .await
            .map_err(|e| e.to_string())?;
        let inspection = self.inspect_normal_pair(option, &captured).await?;
        if club.is_some_and(|id| id != inspection.workflow_before.club_id) {
            return Err("Taktik ve yüklü kulüp kimliği eşleşmiyor.".into());
        }
        let reply = self.request(json!({"method":"tacticCatalog"})).await?;
        if reply.peer != captured.peer || reply.session_id != captured.session_id {
            return Err("Taktik kataloğu farklı bir oyun bağlantısına ait.".into());
        }
        let catalog: TacticCatalogView = serde_json::from_slice(
            self.unwrap_response(&reply)?
                .ok_or("Taktik kataloğu bulunamadı.")?,
        )
        .map_err(|_| "Gerçek taktik kataloğu bu bağlayıcıyla eşleşmiyor.")?;
        let after = self.probe_context().await?;
        if !captured.matches(&after) {
            self.invalidate_capture_for(&captured)?;
            return Err("Taktik hazırlanırken kariyer veya takım değişti.".into());
        }
        let context = TacticContext {
            career_id: career,
            session_id: session_digest(&captured.session_id),
            native_context_id: captured.fingerprint.clone(),
            capture_revision: revision.into(),
            club_id: Some(inspection.workflow_before.club_id),
            team_id: inspection.target.team_id,
            tactic_id: inspection.target.tactic_id.clone(),
            slot: inspection.target.slot,
        };
        let manager = inspection.target.manager_id;
        // The two actual authenticated native preflights and matching managed
        // world above are the live admission. This is not a QA-pass claim.
        let (plan, observation) =
            inspection.build_plan(context, manager, draft, catalog, |value| {
                if value.target.context_fingerprint != captured.fingerprint
                    || value.target.manager_id != manager
                {
                    return Err("Canlı taktik hazırlama yetkisi değişti.".into());
                }
                Ok(())
            })?;
        Ok(Prepared {
            inspection,
            plan,
            observation,
            captured,
            policy,
        })
    }
    pub async fn normal_tactic_action(&self, command: NormalTacticCommand) -> Result<Value> {
        command.validate().map_err(|e| e.to_string())?;
        let _operation = self.operation.lock().await;
        let _busy = Busy::new(&self.shared.busy);
        let _roster = self
            .assistant
            .game_edit_permit()
            .map_err(|e| e.to_string())?;
        match command {
            NormalTacticCommand::Preview {
                roster_revision,
                draft,
            } => {
                let prepared = self.prepare_normal_tactic(&roster_revision, draft).await?;
                let guard = prepared.inspection.guard.clone();
                let value=self.assistant.read(move|store|{
                    if store.workspace_policy()!=prepared.policy {return Err(fm27_core::Error::Invalid("Bilgi tercihleri değişti; yeni taktik önizlemesi hazırla.".into()));}
                    let preview=store.preview_tactic(&prepared.plan.plan().proposal,&prepared.observation)?;
                    let mut value=serde_json::to_value(preview)?;
                    value["guard"]=json!(guard);
                    value["targetScope"]=json!("currentStoredTeamSlot");
                    value["supportedSubset"]=json!("noApplicableSetPieceHistory");
                    value["undoScope"]=json!("authoredTacticSettingsOnly");
                    value["workflowNote"]=json!("Geri alma taktik ayarlarını geri yükler; oyunun olağan yönetim yenilemeleri ve bildirimleri geri sarılmaz.");
                    Ok(value)
                }).await.map_err(|e|e.to_string())?;
                Ok(value)
            }
            NormalTacticCommand::Journal { roster_revision } => self
                .assistant
                .read(move |store| {
                    store.require_current_observation()?;
                    if store.roster_revision() != roster_revision {
                        return Err(fm27_core::Error::Invalid(
                            "Kadro değişti; güncel taktik günlüğünü oku.".into(),
                        ));
                    }
                    store
                        .current_tactic_actions(50)?
                        .iter()
                        .map(|entry| store.project_tactic_action(entry))
                        .collect::<fm27_core::Result<Vec<_>>>()
                        .and_then(|rows| serde_json::to_value(rows).map_err(Into::into))
                })
                .await
                .map_err(|e| e.to_string()),
            NormalTacticCommand::Commit { request } => self.commit_normal_tactic(*request).await,
            NormalTacticCommand::Status { operation_id } => {
                self.normal_tactic_status(operation_id).await
            }
        }
    }
    async fn commit_normal_tactic(&self, request: TacticClientRequest) -> Result<Value> {
        let duplicate = request.clone();
        if let Some(value) = self
            .assistant
            .read(move |store| {
                Ok(if store.existing_tactic_request(&duplicate)?.is_some() {
                    Some(store.tactic_request_status(duplicate.id())?)
                } else {
                    None
                })
            })
            .await
            .map_err(|e| e.to_string())?
        {
            return Ok(value);
        }
        let prepared = match &request {
            TacticClientRequest::Apply {
                proposal, guard, ..
            } => {
                let prepared = self
                    .prepare_normal_tactic(
                        &proposal.context.capture_revision,
                        TacticDraft {
                            changes: proposal.changes.clone(),
                            explanation: proposal.explanation.clone(),
                        },
                    )
                    .await?;
                if prepared.plan.plan().proposal != *proposal || prepared.inspection.guard != *guard
                {
                    return Err("Taktik önizlemesinden sonra hedef veya tam oyun durumu değişti. Yeni önizleme gerekli.".into());
                }
                prepared
            }
            TacticClientRequest::Undo {
                undo_of,
                capture_revision,
                ..
            } => {
                let id = undo_of.clone();
                let original = self
                    .assistant
                    .read(move |store| store.tactic_undo_candidate(&id))
                    .await
                    .map_err(|e| e.to_string())?;
                let choice = original
                    .before
                    .selections
                    .first()
                    .filter(|_| original.before.selections.len() == 1)
                    .ok_or("Bu taktik işlemi tek talimatlı geri alma yoluna ait değil.")?
                    .choice
                    .clone();
                let prepared = self
                    .prepare_normal_tactic(
                        capture_revision,
                        TacticDraft {
                            changes: vec![choice],
                            explanation: "Önceki taktik ayarını normal oyun işlemiyle geri yükle."
                                .into(),
                        },
                    )
                    .await?;
                if prepared.plan.plan().before != original.after
                    || prepared.plan.plan().after != original.before
                {
                    return Err("Taktiğin tam durumu özgün işlemin sonrasıyla eşleşmiyor; üzerine yazılmadı.".into());
                }
                prepared
            }
        };
        let inspection = prepared.inspection.clone();
        let captured = prepared.captured.clone();
        let native = match &request {
            TacticClientRequest::Apply { operation_id, .. } => NativeAction::Apply {
                operation_id: operation_id.as_str().into(),
                guard: inspection.guard.clone(),
                requested_option_id: inspection.after.selection.option_id,
            },
            TacticClientRequest::Undo {
                operation_id,
                undo_of,
                ..
            } => NativeAction::Undo {
                operation_id: operation_id.as_str().into(),
                undo_of: undo_of.as_str().into(),
                guard: inspection.guard.clone(),
                requested_option_id: inspection.after.selection.option_id,
            },
        };
        let admission = self
            .assistant
            .read(move |store| {
                if store.workspace_policy() != prepared.policy {
                    return Err(fm27_core::Error::Invalid(
                        "Bilgi tercihleri değişti; yeni taktik önizlemesi gerekli.".into(),
                    ));
                }
                match &request {
                    TacticClientRequest::Apply { .. } => {
                        store.prepare_tactic_action_once(request, &prepared.plan)
                    }
                    TacticClientRequest::Undo { undo_of, .. } => {
                        let undo = VerifiedTacticUndo::from_adapter(
                            undo_of.clone(),
                            &prepared.plan,
                            |_| Ok(()),
                        )?;
                        store.prepare_tactic_undo_once(request, &prepared.plan, &undo)
                    }
                }
            })
            .await
            .map_err(|e| e.to_string())?;
        let entry = match admission {
            TacticAdmission::Existing(entry) => {
                return self.public_tactic_status(entry.operation_id).await
            }
            TacticAdmission::Fresh(pending) => pending.entry().clone(),
        };
        // No error below permits another Apply. Status only recovers this ID.
        let result = self.exchange_normal_tactic(&native, &captured).await;
        self.finish_normal_tactic(entry, inspection, captured, result)
            .await
    }
    async fn public_tactic_status(&self, id: OperationId) -> Result<Value> {
        self.assistant
            .read(move |store| store.tactic_request_status(&id))
            .await
            .map_err(|e| e.to_string())
    }
    async fn finish_normal_tactic(
        &self,
        entry: TacticJournalEntry,
        inspection: Inspection,
        captured: CapturedContext,
        mut result: Result<NativeReply>,
    ) -> Result<Value> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while matches!(result, Ok(NativeReply::Pending { .. })) && Instant::now() < deadline {
            if let Ok(reply) = &result {
                if let Err(error) = reply.validate_for(&entry.operation_id) {
                    result = Err(error);
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            result = self
                .exchange_normal_tactic(
                    &NativeAction::Status {
                        operation_id: entry.operation_id.as_str().into(),
                    },
                    &captured,
                )
                .await;
        }
        if let Ok(
            reply @ (NativeReply::RejectedBeforeWrite { .. }
            | NativeReply::Absent { sealed: true, .. }),
        ) = &result
        {
            return self
                .recover_normal_rejection(entry, captured, reply.clone())
                .await;
        }
        let checked = (|| {
            let reply = result?;
            reply.validate_for(&entry.operation_id)?;
            reply.checked_readback(&entry, inspection.target.manager_id, Some(&inspection))
        })();
        let verified = match checked {
            Ok(value) => value,
            Err(error) => {
                self.record_error(&error);
                let id = entry.operation_id.clone();
                self.assistant
                    .read(move |store| {
                        store.mark_tactic_indeterminate(
                            &id,
                            IndeterminateReason::UnknownNativeOutcome,
                        )
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                let mut value = self.public_tactic_status(entry.operation_id).await?;
                value["message"]=json!("Normal taktik sonucu henüz tam doğrulanamadı. İstek tekrar gönderilmedi; durumunu oku. Oyun verisini güncel kabul etme.");
                return Ok(value);
            }
        };
        let after = self.probe_context().await;
        if !after.as_ref().is_ok_and(|probe| captured.matches(probe)) {
            let id = entry.operation_id.clone();
            self.assistant
                .read(move |store| {
                    store.mark_tactic_indeterminate(&id, IndeterminateReason::IdentityConflict)
                })
                .await
                .map_err(|e| e.to_string())?;
            self.invalidate_capture_for(&captured)?;
            return self.public_tactic_status(entry.operation_id).await;
        }
        let confirmed = self
            .assistant
            .read(move |store| store.record_tactic_readback(&verified))
            .await
            .map_err(|e| e.to_string())?;
        self.complete_normal_tactic(confirmed, captured).await
    }
    async fn complete_normal_tactic(
        &self,
        entry: TacticJournalEntry,
        captured: CapturedContext,
    ) -> Result<Value> {
        if !matches!(entry.state, EditState::Confirmed | EditState::Rejected) {
            return self.public_tactic_status(entry.operation_id).await;
        }
        self.shared
            .status
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .last_capture = None;
        let was_rejected = entry.state == EditState::Rejected;
        let refresh=match self.capture_locked(Some(captured),true).await {
            Ok(value)=>EditRefresh{state:EditRefreshState::Refreshed,same_workspace:value.same_workspace,captured_at:Some(value.captured_at),roster_revision:Some(value.roster_revision),message:"Taktik doğrulandı ve güncel kadro yeniden okundu. Kariyer dosyası için FM’den kaydet.".into()},
            Err(error)=>{self.record_error(&error);EditRefresh{state:EditRefreshState::Required,same_workspace:false,captured_at:None,roster_revision:None,message:"Taktik oyunda doğrulandı; kadro yenilenemedi. Load Game ile yeniden oku; işlemi tekrar gönderme.".into()}}
        };
        let id = entry.operation_id;
        let mut value = self.public_tactic_status(id).await?;
        value["refresh"] =
            serde_json::to_value(refresh).map_err(|_| "Taktik yenileme sonucu hazırlanamadı.")?;
        if was_rejected {
            value["message"]=json!("Normal taktik isteğinin yazmaya başlamadığı ve tam taktik durumunun aynı kaldığı bağımsız okumayla doğrulandı. İstek tekrar gönderilmedi.");
            value["refresh"]["message"] = json!(if value["refresh"]["state"] == "refreshed" {
                "İstek uygulanmadı; güncel kadro yeniden okundu."
            } else {
                "İstek uygulanmadı; kadro yenilenemedi. Load Game ile yeniden oku."
            });
        }
        Ok(value)
    }
    async fn recover_normal_rejection(
        &self,
        entry: TacticJournalEntry,
        captured: CapturedContext,
        reply: NativeReply,
    ) -> Result<Value> {
        let option = entry
            .before
            .selections
            .first()
            .filter(|_| entry.before.selections.len() == 1)
            .ok_or("Taktik ret kurtarması tek talimat kapsamını aşıyor.")?
            .choice
            .option_id;
        let post = self.inspect_normal_pair(option, &captured).await?;
        let verified = reply.checked_rejection(&entry, post.target.manager_id, &post)?;
        let after = self.probe_context().await?;
        if !captured.matches(&after) {
            return Err("Taktik ret sonucu okunurken kariyer veya takım değişti.".into());
        }
        let rejected = self
            .assistant
            .read(move |store| store.record_tactic_readback(&verified))
            .await
            .map_err(|e| e.to_string())?;
        self.complete_normal_tactic(rejected, captured).await
    }
    async fn normal_tactic_status(&self, id: OperationId) -> Result<Value> {
        let query = id.clone();
        let (public, entry) = self
            .assistant
            .read(move |store| {
                let public = store.tactic_request_status(&query)?;
                let entry = if matches!(public["state"].as_str(), Some("pending" | "indeterminate"))
                {
                    store.tactic_action(&query)?
                } else {
                    None
                };
                Ok((public, entry))
            })
            .await
            .map_err(|e| e.to_string())?;
        let Some(entry) = entry else {
            return Ok(public);
        };
        // A reconnect/restarted host creates a new authenticated session. A
        // missing old capture or matching world fingerprint cannot rebind the
        // durable operation to that new session or authorize another event.
        let previous_connection = "Bu taktik isteğinin önceki oyun bağlantısındaki sonucu bu oturuma güvenle bağlanamıyor. İstek yeniden gönderilmedi. FM27’yi tamamen kapatıp yeniden aç; ya da oyunun kendi menüsünden farklı bir kariyer yükle. Önceki işlem kaydı korunur.";
        let captured = self
            .edit_capture_context()
            .map_err(|_| previous_connection.to_owned())?;
        if session_digest(&captured.session_id) != entry.proposal.context.session_id {
            return Err(previous_connection.into());
        }
        let before = self.probe_context().await?;
        if session_digest(&before.session_id) != entry.proposal.context.session_id {
            return Err(previous_connection.into());
        }
        if !captured.matches(&before) {
            return Ok(public);
        }
        let reply = self
            .exchange_normal_tactic(
                &NativeAction::Status {
                    operation_id: id.as_str().into(),
                },
                &captured,
            )
            .await?;
        reply.validate_for(&id)?;
        if matches!(
            reply,
            NativeReply::RejectedBeforeWrite { .. } | NativeReply::Absent { sealed: true, .. }
        ) {
            return self.recover_normal_rejection(entry, captured, reply).await;
        }
        if !matches!(reply, NativeReply::Confirmed { .. }) {
            return Ok(public);
        }
        // A new independent post-inspection supplies actual membership/order
        // and manager identity, never a reconstructed historical native guard.
        let option = entry
            .after
            .selections
            .first()
            .filter(|_| entry.after.selections.len() == 1)
            .ok_or("Kayıtlı normal taktik kapsamı desteklenmiyor.")?
            .choice
            .option_id;
        let post = self.inspect_normal_pair(option, &captured).await?;
        post.validate_entry_mapping(&entry)?;
        if let NativeReply::Confirmed { receipt, .. } = &reply {
            if post.target != receipt.target || post.before != receipt.after {
                return Err("Taktik bağımsız son okumada alındıdaki tam durumdan farklı; eski işlem tekrar gönderilmedi.".into());
            }
        }
        let verified = reply.checked_readback(&entry, post.target.manager_id, None)?;
        let after = self.probe_context().await?;
        if !captured.matches(&after) {
            return Err("Taktik durumu okunurken oyun bağlamı değişti.".into());
        }
        let confirmed = self
            .assistant
            .read(move |store| store.record_tactic_readback(&verified))
            .await
            .map_err(|e| e.to_string())?;
        self.complete_normal_tactic(confirmed, captured).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fm27_core::tactics::{TacticChoice, TacticInstructionKey, TacticPhase};

    fn draft(instruction: i8, option_id: u32, option_key: &str, phase_id: u8) -> TacticDraft {
        TacticDraft {
            changes: vec![TacticChoice {
                instruction: TacticInstructionKey {
                    phase: TacticPhase::InPossession,
                    instruction_id: instruction,
                    phase_id,
                },
                option_id,
                option_key: option_key.into(),
            }],
            explanation: "Synthetic finite normal instruction".into(),
        }
    }

    #[test]
    fn one_instruction_derives_group_from_option_id_without_expanding_other_instructions() {
        let tempo = draft(21, 1_345_339_954, "HigherTempo", 4);
        let passing = draft(1, 2_019_653_698, "PassingStyleMoreDirect", 7);
        let width = draft(4, 1_244_744_824, "SetupWiderInPossession", 9);
        let creative = draft(5, 1_297_429_358, "BeMoreExpressive", 5);
        let time = draft(7, 1_733_973_351, "WasteTimeMoreOften", 11);
        let reception = draft(20, 1_987_666_283, "PassingReceptionIntoSpace", 2);
        let buildup = draft(24, 1_702_379_875, "BypassPress", 10);
        assert_eq!(one_choice(&tempo).unwrap(), 1_345_339_954);
        assert_eq!(one_choice(&passing).unwrap(), 2_019_653_698);
        assert_eq!(one_choice(&width).unwrap(), 1_244_744_824);
        assert_eq!(one_choice(&creative).unwrap(), 1_297_429_358);
        assert_eq!(one_choice(&time).unwrap(), 1_733_973_351);
        assert_eq!(one_choice(&reception).unwrap(), 1_987_666_283);
        assert_eq!(one_choice(&buildup).unwrap(), 1_702_379_875);
        for (source, alias) in [(reception, "PassIntoSpace"), (buildup, "PlayOutOfDefence")] {
            let mut invalid = source;
            invalid.changes[0].option_key = alias.into();
            assert!(one_choice(&invalid).is_err());
        }
        let mut wrong_group = time.clone();
        wrong_group.changes[0].instruction.instruction_id = 5;
        assert!(one_choice(&wrong_group).is_err());
        let mut both = creative;
        both.changes.push(time.changes[0].clone());
        assert!(one_choice(&both).is_err());
        let mut fake_width = width.clone();
        fake_width.changes[0].option_key = "HigherTempo".into();
        assert!(one_choice(&fake_width).is_err());
        for instruction in [0, 2, 4, 20, 21, 32] {
            let mut wrong = passing.clone();
            wrong.changes[0].instruction.instruction_id = instruction;
            assert!(one_choice(&wrong).is_err());
        }
        let mut wrong = passing.clone();
        wrong.changes[0].instruction.phase = TacticPhase::OutOfPossession;
        assert!(one_choice(&wrong).is_err());
        let mut many = passing.clone();
        many.changes.push(tempo.changes[0].clone());
        assert!(one_choice(&many).is_err());
        let mut empty = passing.clone();
        empty.changes.clear();
        assert!(one_choice(&empty).is_err());
        for unknown in [0, 1, 2, 3, 4, 5, 21, u32::MAX] {
            let mut wrong = passing.clone();
            wrong.changes[0].option_id = unknown;
            assert!(one_choice(&wrong).is_err());
        }
    }
    #[test]
    fn added_variable_arity_intents_derive_exact_group_and_never_combine() {
        for kind in [
            NormalInstruction::PlayForSetPieces,
            NormalInstruction::Patience,
            NormalInstruction::Dribbling,
            NormalInstruction::CrossingStyle,
            NormalInstruction::ShotsFromDistance,
            NormalInstruction::GoalKicks,
            NormalInstruction::GoalkeeperUpForAttackingSetPieces,
        ] {
            for (id, key) in kind.options() {
                let source = draft(kind.instruction_id(), *id, key, 6);
                assert_eq!(one_choice(&source).unwrap(), *id);
                let mut invalid = source.clone();
                invalid.changes[0].instruction.instruction_id = 21;
                assert!(one_choice(&invalid).is_err());
                invalid = source.clone();
                invalid.changes[0].option_key = "InventedAlias".into();
                assert!(one_choice(&invalid).is_err());
                invalid = source.clone();
                invalid.changes.push(source.changes[0].clone());
                assert!(one_choice(&invalid).is_err());
            }
        }
    }
}
