//! Durable observation freshness and narrowly admitted, session-local capture
//! continuity. Neither a UI request nor an imported snapshot is a proof.
use crate::{edits::OperationId, Error, Result, Snapshot, Source, Store};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const MAX_CONTINUED_REVISIONS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObservationState {
    Ready,
    RefreshRequired,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObservationStatus {
    pub state: ObservationState,
    pub capture_revision: String,
    pub operation_id: Option<OperationId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureContinuation {
    pub previous_revision: String,
    pub next_captured_at: String,
    /// Same one-way 32-hex session digest used by EditContext.
    pub session_id: String,
    /// Full managed contextProbe fingerprint, not a player scalar guard.
    pub context_id: String,
}

fn fixed_hex(value: &str, count: usize) -> bool {
    value.len() == count
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[derive(Debug)]
pub struct VerifiedCaptureContinuation(pub(crate) CaptureContinuation);

impl VerifiedCaptureContinuation {
    pub fn from_adapter(
        continuation: CaptureContinuation,
        verify: impl FnOnce(&CaptureContinuation) -> Result<()>,
    ) -> Result<Self> {
        if continuation.previous_revision.is_empty()
            || continuation.previous_revision.len() > 128
            || continuation.next_captured_at.is_empty()
            || continuation.next_captured_at.len() > 128
            || !fixed_hex(&continuation.session_id, 32)
            || !fixed_hex(&continuation.context_id, 64)
        {
            return Err(Error::Invalid("Kadro süreklilik kanıtı geçersiz.".into()));
        }
        verify(&continuation)?;
        Ok(Self(continuation))
    }
}

#[derive(Clone)]
pub(crate) struct CaptureLineage {
    pub session_id: String,
    pub context_id: String,
    pub revisions: VecDeque<String>,
}

pub(crate) fn persist_status(
    connection: &Connection,
    snapshot_id: i64,
    state: ObservationState,
    operation: Option<&OperationId>,
) -> Result<()> {
    let state = match state {
        ObservationState::Ready => "ready",
        ObservationState::RefreshRequired => "refreshRequired",
        ObservationState::Unavailable => "unavailable",
    };
    connection.execute(
        "INSERT INTO observation_status(singleton,snapshot_id,state,operation_id) VALUES(1,?,?,?)
         ON CONFLICT(singleton) DO UPDATE SET snapshot_id=excluded.snapshot_id,state=excluded.state,operation_id=excluded.operation_id",
        params![snapshot_id, state, operation.map(OperationId::as_str)],
    )?;
    Ok(())
}

impl Store {
    pub fn observation_status(&self) -> ObservationStatus {
        ObservationStatus {
            state: self.observation_state,
            capture_revision: self.roster_revision(),
            operation_id: self.observation_operation.clone(),
        }
    }

    pub fn require_current_observation(&self) -> Result<()> {
        if self.observation_state != ObservationState::Ready {
            return Err(Error::Invalid(
                "Oyun verileri güncel değil. Değişikliği tekrar gönderme; önce kadroyu yeniden oku."
                    .into(),
            ));
        }
        Ok(())
    }

    pub fn current_visible_snapshot(&self) -> Result<Snapshot> {
        self.require_current_observation()?;
        Ok(self.visible_snapshot())
    }

    pub fn current_dashboard(&self) -> Result<crate::store::Dashboard> {
        self.require_current_observation()?;
        Ok(self.dashboard())
    }

    /// A disconnect does not erase the last observation or resolve a journal.
    pub fn mark_observation_unavailable(&mut self) -> Result<()> {
        if self.snapshot().source != Source::Live {
            return Ok(());
        }
        let persisted = persist_status(
            &self.connection,
            self.snapshot_id,
            ObservationState::Unavailable,
            self.observation_operation.as_ref(),
        );
        self.observation_state = ObservationState::Unavailable;
        self.capture_lineage = None;
        self.report_load_scope = None;
        persisted
    }

    pub fn replace_continued(
        &mut self,
        snapshot: Snapshot,
        verified: &VerifiedCaptureContinuation,
    ) -> Result<()> {
        self.continue_snapshot(snapshot, verified, self.report_load_scope.clone())
    }

    /// The live adapter supplies the report identity after admitting the roster
    /// and confirming the same game load on both sides of the capture.
    pub fn replace_captured(
        &mut self,
        snapshot: Snapshot,
        continuation: Option<&VerifiedCaptureContinuation>,
        report_load_id: Option<&str>,
    ) -> Result<()> {
        if snapshot.source != Source::Live || report_load_id.is_some_and(|id| !fixed_hex(id, 64)) {
            return Err(Error::Invalid("Canlı rapor bağlamı doğrulanamadı.".into()));
        }
        let report_load_scope = report_load_id
            .filter(|_| snapshot.career_id.is_none())
            .map(|id| format!("report-load:{id}"));
        if let Some(proof) = continuation {
            self.continue_snapshot(snapshot, proof, report_load_scope)
        } else {
            self.replace_snapshot(snapshot, false, report_load_scope)
        }
    }

    fn continue_snapshot(
        &mut self,
        snapshot: Snapshot,
        verified: &VerifiedCaptureContinuation,
        report_load_scope: Option<String>,
    ) -> Result<()> {
        snapshot.validate()?;
        let proof = &verified.0;
        let previous = self.snapshot();
        let ids = |snapshot: &Snapshot| {
            snapshot
                .players
                .iter()
                .map(|player| player.id)
                .collect::<std::collections::BTreeSet<_>>()
        };
        if previous.source != Source::Live
            || snapshot.source != Source::Live
            || proof.previous_revision != self.roster_revision()
            || proof.next_captured_at != snapshot.captured_at
            || previous.club != snapshot.club
            || previous.career_id != snapshot.career_id
            || previous.game_date != snapshot.game_date
            || ids(previous) != ids(&snapshot)
            || previous.finances.as_ref().map(|f| f.club_id)
                != snapshot.finances.as_ref().map(|f| f.club_id)
            || self.capture_lineage.as_ref().is_some_and(|lineage| {
                lineage.session_id != proof.session_id || lineage.context_id != proof.context_id
            })
        {
            return Err(Error::Invalid(
                "Kadro aynı doğrulanmış oyun bağlamında değil.".into(),
            ));
        }
        let next_policy_revision = self
            .policy
            .revision
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("Mod değişikliği sınırına ulaşıldı.".into()))?;
        let mut lineage = self.capture_lineage.clone().unwrap_or(CaptureLineage {
            session_id: proof.session_id.clone(),
            context_id: proof.context_id.clone(),
            revisions: VecDeque::from([proof.previous_revision.clone()]),
        });
        // Persist first. The helper leaves the current capabilities and chat
        // identity alone, including OFF selected while native capture awaited.
        self.replace_snapshot(snapshot, true, report_load_scope)?;
        let revision = self.roster_revision();
        if lineage.revisions.back() != Some(&revision) {
            lineage.revisions.push_back(revision);
        }
        while lineage.revisions.len() > MAX_CONTINUED_REVISIONS {
            lineage.revisions.pop_front();
        }
        self.capture_lineage = Some(lineage);
        self.policy.revision = next_policy_revision;
        Ok(())
    }

    pub(crate) fn continued_edit_context(&self, context: &crate::edits::EditContext) -> bool {
        self.capture_lineage.as_ref().is_some_and(|lineage| {
            lineage.session_id == context.session_id
                && lineage.revisions.back() == Some(&self.roster_revision())
                && lineage.revisions.contains(&context.capture_revision)
        })
    }
}
