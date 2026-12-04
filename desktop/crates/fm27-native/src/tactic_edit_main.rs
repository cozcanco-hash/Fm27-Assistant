//! Single full/IP owned binding lease for the private normal Tempo worker.
//! Main owns all managed interests/handles; engine callbacks receive only
//! copied binding provenance, a private pinned read-only transition watch,
//!and the game's bounded serialized Record. No managed API runs on engine.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

pub(in super::super) struct PreparedBinding {
    pub(in super::super) binding: OwnedTempoBinding,
    pub(in super::super) encoded: super::super::tactic_event::EncodedTempoRecord,
    pub(in super::super) load_lease: crate::runtime::NativeLoadLease,
}
struct ReadyBinding {
    binding: OwnedTempoBinding,
    encoded: super::super::tactic_event::EncodedTempoRecord,
}
#[derive(Clone, Debug)]
pub(in super::super) enum MainCommand {
    Begin(super::super::tactic_tempo::TempoChoice),
    Poll(u64),
    Take(u64, mpsc::SyncSender<Result<PreparedBinding, String>>),
    Release(u64),
    Expire(u64),
}
struct LeaseState {
    id: u64,
    variant: VariantProbe,
    requested: super::super::tactic_tempo::TempoChoice,
    prepared: Option<ReadyBinding>,
    load_lease: Option<crate::runtime::NativeLoadLease>,
    handed_out: bool,
    cleanup_attempts: u8,
    deadline: Instant,
}
thread_local! { static OWNED: RefCell<Option<LeaseState>> = const { RefCell::new(None) }; }
static NEXT_LEASE: AtomicU64 = AtomicU64::new(1);
static DEFERRED_CLEANUP: AtomicU64 = AtomicU64::new(0);

pub(super) fn native_engine_became_idle() {
    let id = DEFERRED_CLEANUP.swap(0, Ordering::AcqRel);
    if id != 0 {
        // Thread-neutral scheduling only. The exact main-owned variant will
        //release its roots later; this notification never calls game APIs.
        queue::post(
            super::super::Command::Tactic(super::Command::Edit(MainCommand::Release(id))),
            Duration::ZERO,
        );
    }
}
#[derive(Debug, PartialEq, Eq)]
enum ExpiryAction {
    Retain,
    Stale,
    Release,
}
fn expiry_action(active: Option<(u64, Instant)>, id: u64, now: Instant) -> ExpiryAction {
    match active {
        Some((current, _)) if current != id => ExpiryAction::Stale,
        Some((_, deadline)) if now < deadline => ExpiryAction::Retain,
        _ => ExpiryAction::Release,
    }
}
pub(super) fn active() -> bool {
    OWNED.with(|state| state.borrow().is_some())
}

pub(super) fn cancel() -> Result<(), String> {
    if !queue::on_main() {
        return Err("Normal tactic cancellation must run on game main".into());
    }
    OWNED.with(|cell| {
        let mut state = cell
            .try_borrow_mut()
            .map_err(|_| "The normal tactic owner is already in use")?;
        let Some(id) = state.as_ref().map(|lease| lease.id) else {
            return Ok(());
        };
        let result = release(&mut state, id)?;
        if result["released"] != true {
            return Err("Normal tactic authority retired; pinned cleanup remains pending".into());
        }
        Ok(())
    })
}

fn release(state: &mut Option<LeaseState>, id: u64) -> Result<Value, String> {
    let Some(lease) = state.as_mut() else {
        return Ok(json!({"leaseId":id,"released":true}));
    };
    if lease.id != id {
        return Ok(json!({"leaseId":id,"released":true,"stale":true}));
    }
    if let Some(load_lease) = &lease.load_lease {
        // Synchronize retirement with callback admission before considering
        //unpinning. A paused worker can never revive this main-owned source.
        load_lease.retire();
    }
    if crate::engine_queue::busy() {
        match DEFERRED_CLEANUP.compare_exchange(0, id, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => {}
            Err(existing) if existing == id => {}
            Err(_) => return Err("Another normal tactic cleanup owner remains retained".into()),
        }
        if !crate::engine_queue::busy() {
            native_engine_became_idle();
        }
        return Ok(json!({"leaseId":id,"released":false,"retained":true}));
    }
    if let Err(error) = lease.variant.cleanup() {
        // The exact root remains owned until all interest/handle removal is
        // proved. Bounded cleanup retries carry the immutable lease identity.
        lease.cleanup_attempts = lease.cleanup_attempts.saturating_add(1);
        if lease.cleanup_attempts <= 3 {
            queue::post(
                super::super::Command::Tactic(super::Command::Edit(MainCommand::Release(id))),
                Duration::from_secs(1),
            );
        }
        return Err(error);
    }
    let _ = DEFERRED_CLEANUP.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire);
    *state = None;
    Ok(json!({"leaseId":id,"released":true}))
}
pub(super) fn execute(command: MainCommand) -> Result<Value, String> {
    if matches!(command, MainCommand::Begin(_))
        && (super::active()
            || STATE.with(|state| state.borrow().active.is_some())
            || production::active()
            || game_edits::active())
    {
        return Err("Another owned game read or edit is active".into());
    }
    OWNED.with(|cell| {
        let mut state = cell
            .try_borrow_mut()
            .map_err(|_| "A normal Tempo binding step is already running")?;
        if let MainCommand::Begin(requested) = command {
            if NEXT_LEASE.load(Ordering::Relaxed) > MAX_SAFE_ID {
                return Err("Normal Tempo lease limit reached".into());
            }
            let variant = VariantProbe::new(ContextVariant {
                boolean: true,
                in_possession: true,
                selection_index: None,
            })?;
            let id = NEXT_LEASE.fetch_add(1, Ordering::Relaxed);
            *state = Some(LeaseState {
                id,
                variant,
                requested,
                prepared: None,
                load_lease: None,
                handed_out: false,
                cleanup_attempts: 0,
                deadline: Instant::now() + DEADLINE,
            });
            // Publish ownership before setup; failed setup is still reachable
            //by the fixed expiry/release path rather than leaking a new root.
            queue::post(
                super::super::Command::Tactic(super::Command::Edit(MainCommand::Expire(id))),
                DEADLINE,
            );
            let opened = state
                .as_mut()
                .ok_or("Normal Tempo lease is unavailable")?
                .variant
                .open();
            if let Err(error) = opened {
                let _ = release(&mut state, id);
                return Err(error);
            }
            return Ok(json!({"leaseId":id,"state":"pending"}));
        }
        let id = match &command {
            MainCommand::Poll(id)
            | MainCommand::Take(id, _)
            | MainCommand::Release(id)
            | MainCommand::Expire(id) => *id,
            MainCommand::Begin(_) => unreachable!(),
        };
        if matches!(command, MainCommand::Release(_)) {
            return release(&mut state, id);
        }
        if matches!(command, MainCommand::Expire(_)) {
            return match expiry_action(
                state.as_ref().map(|lease| (lease.id, lease.deadline)),
                id,
                Instant::now(),
            ) {
                ExpiryAction::Retain => Ok(json!({"leaseId":id,"state":"retained"})),
                ExpiryAction::Stale => Ok(json!({"leaseId":id,"released":true})),
                ExpiryAction::Release => release(&mut state, id),
            };
        }
        let lease = state
            .as_mut()
            .ok_or("Normal Tempo lease is no longer owned")?;
        if lease.id != id {
            return Err("Stale normal Tempo lease identity".into());
        }
        if Instant::now() >= lease.deadline {
            return Err("Normal Tempo binding preparation expired".into());
        }
        if let MainCommand::Take(_, reply) = command {
            if lease.handed_out {
                return Err("Normal Tempo binding handoff is once-only".into());
            }
            let prepared = lease
                .prepared
                .take()
                .ok_or("Normal Tempo binding is not ready")?;
            // Engine queue start is bounded by5s and NativeAccess by125ms.
            //Keep the pinned transition watch beyond both even if setup used
            //most of its10s allowance. Explicit worker release remains prompt.
            lease.deadline = Instant::now() + Duration::from_secs(60);
            let load_lease = lease
                .variant
                .runtime
                .pinned_load_lease(prepared.binding.load_watch.clone(), lease.deadline)?;
            lease.load_lease = Some(load_lease.clone());
            lease.handed_out = true;
            queue::post(
                super::super::Command::Tactic(super::Command::Edit(MainCommand::Expire(id))),
                Duration::from_secs(60),
            );
            reply
                .send(Ok(PreparedBinding {
                    binding: prepared.binding,
                    encoded: prepared.encoded,
                    load_lease,
                }))
                .map_err(|_| "Normal Tempo worker no longer owns its handoff")?;
            return Ok(json!({"leaseId":id,"state":"handedOut"}));
        }
        if !lease.handed_out && lease.prepared.is_none() {
            let (_, owner, complete) = lease.variant.read()?;
            if owner && complete {
                let (binding, encoded) = lease.variant.prepare_tempo(lease.requested)?;
                lease.prepared = Some(ReadyBinding { binding, encoded });
            }
        }
        Ok(json!({"leaseId":id,"state":if lease.prepared.is_some() {"ready"} else {"pending"}}))
    })
}

/// Worker-only RAII lease. Expiry remains scheduled even if a transport caller
///disappears; Drop releases only owned interests, never a game tactic value.
pub(in super::super) struct Lease {
    id: u64,
    pub(in super::super) prepared: PreparedBinding,
    released: bool,
}
impl Lease {
    pub(in super::super) fn release(&mut self) -> Result<(), String> {
        if self.released {
            return Ok(());
        }
        let result = queue::call(super::super::Command::Tactic(super::Command::Edit(
            MainCommand::Release(self.id),
        )))?;
        if result["released"] != true {
            return Err("Normal Tempo binding cleanup is unverified".into());
        }
        self.released = true;
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if !self.released {
            queue::post(
                super::super::Command::Tactic(super::Command::Edit(MainCommand::Release(self.id))),
                Duration::ZERO,
            );
        }
    }
}
pub(super) fn acquire(requested: super::super::tactic_tempo::TempoChoice) -> Result<Lease, String> {
    if queue::on_main() {
        return Err("Normal Tempo coordinator cannot wait on game main".into());
    }
    let begin = queue::call(super::super::Command::Tactic(super::Command::Edit(
        MainCommand::Begin(requested),
    )))?;
    let id = begin["leaseId"]
        .as_u64()
        .ok_or("Normal Tempo lease identity is absent")?;
    let result = (|| {
        let started = Instant::now();
        loop {
            let value = queue::call(super::super::Command::Tactic(super::Command::Edit(
                MainCommand::Poll(id),
            )))?;
            if value["state"] == "ready" {
                let (reply, receiver) = mpsc::sync_channel(1);
                queue::call(super::super::Command::Tactic(super::Command::Edit(
                    MainCommand::Take(id, reply),
                )))?;
                let prepared = receiver
                    .recv_timeout(Duration::from_secs(1))
                    .map_err(|_| "Normal Tempo owned handoff timed out")??;
                return Ok(Lease {
                    id,
                    prepared,
                    released: false,
                });
            }
            if started.elapsed() >= DEADLINE {
                return Err("Normal Tempo owned preparation timed out".into());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    })();
    if result.is_err() {
        queue::post(
            super::super::Command::Tactic(super::Command::Edit(MainCommand::Release(id))),
            Duration::ZERO,
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_expiry_cannot_unpin_a_handed_out_or_replacement_watch() {
        let started = Instant::now();
        let handed_out_deadline = started + Duration::from_secs(60);
        assert_eq!(
            expiry_action(Some((1, handed_out_deadline)), 1, started + DEADLINE),
            ExpiryAction::Retain
        );
        assert_eq!(
            expiry_action(Some((2, started)), 1, handed_out_deadline),
            ExpiryAction::Stale
        );
        assert_eq!(
            expiry_action(Some((1, handed_out_deadline)), 1, handed_out_deadline),
            ExpiryAction::Release
        );
        assert_eq!(expiry_action(None, 1, started), ExpiryAction::Release);
    }
}
