//! One fixed ordinary game operation, never an arbitrary address/property setter.
//! KeepHistoryAfterRetirement is handled by the game's own queued UI update;
//! permission and record identity are rechecked. A separate two-pass native
//! memory copy acknowledges the result, not Bindings.Set's optimistic cache.
//! Evidence: native-model/ordinary-write-20261107/. No editor licence path,
//! executable patch, task-port access to another process or raw memory write.
use super::*;
use std::sync::{Mutex, OnceLock};

const FIELD: &str = "keepHistoryAfterRetirement";
const PATHS: &[&str] = &[
    "UniqueId",
    "Name",
    "Condition",
    "KeepHistoryAfterRetirement",
    "CanSetKeepHistoryAfterRetirement",
];
const LIMIT: Duration = Duration::from_secs(15);
const ACK_LIMIT: Duration = Duration::from_secs(5);
const MAX_OPERATIONS: usize = 256;

#[derive(Clone, Debug)]
pub(super) enum Command {
    Begin(u32),
    Read(u64),
    Dispatch {
        id: u64,
        expected: bool,
        requested: bool,
        guard: String,
    },
    Cleanup(u64),
}

struct Active {
    probe: Probe,
    dispatched: bool,
}
thread_local! { static EDIT: RefCell<Option<Active>> = const { RefCell::new(None) }; }
static OPERATIONS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static PROCESS_NONCE: OnceLock<Result<String, String>> = OnceLock::new();

#[derive(Debug, PartialEq)]
enum Request {
    Inspect(u32),
    Apply {
        player_id: u32,
        operation_id: String,
        guard: String,
        expected: bool,
        requested: bool,
    },
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn parse(request: &Value) -> Result<Request, String> {
    let object = request
        .as_object()
        .ok_or("Invalid fixed game edit request")?;
    if object.get("method").and_then(Value::as_str) != Some("gameEdit") {
        return Err("Unsupported game edit request".into());
    }
    let phase = object
        .get("phase")
        .and_then(Value::as_str)
        .ok_or("Missing game edit phase")?;
    let allowed: &[&str] = match phase {
        "inspect" => &["method", "phase", "playerId", "id", "token"],
        "apply" => &[
            "method",
            "phase",
            "playerId",
            "operationId",
            "guard",
            "expected",
            "requested",
            "id",
            "token",
        ],
        _ => return Err("Unsupported game edit phase".into()),
    };
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err("Only the fixed history flag operation is supported".into());
    }
    let player_id = object
        .get("playerId")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0 && *v <= i32::MAX as u32)
        .ok_or("Invalid game edit player UID")?;
    if phase == "inspect" {
        return Ok(Request::Inspect(player_id));
    }
    let text = |key: &str, length| {
        object
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| hex(value, length))
            .map(str::to_owned)
            .ok_or_else(|| format!("Invalid game edit {key}"))
    };
    let expected = object
        .get("expected")
        .and_then(Value::as_bool)
        .ok_or("Expected Boolean required")?;
    let requested = object
        .get("requested")
        .and_then(Value::as_bool)
        .ok_or("Requested Boolean required")?;
    if expected == requested {
        return Err("A game edit must change the observed value".into());
    }
    Ok(Request::Apply {
        player_id,
        operation_id: text("operationId", 32)?,
        guard: text("guard", 64)?,
        expected,
        requested,
    })
}

pub(super) fn active() -> bool {
    history_active() || super::scalar_edits::active()
}
pub(super) fn history_active() -> bool {
    EDIT.with(|state| state.borrow().is_some())
}

fn fingerprint(probe: &Probe) -> Result<String, String> {
    let nonce = PROCESS_NONCE
        .get_or_init(|| {
            let mut bytes = [0u8; 32];
            getrandom::fill(&mut bytes)
                .map_err(|_| "Cannot create game edit process identity".to_owned())?;
            Ok(bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
        })
        .as_ref()
        .map_err(Clone::clone)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("{nonce}:{}", probe.anchor.fingerprint()?))
    ))
}

fn inspection_name(values: &Map<String, Value>) -> Result<Option<String>, String> {
    values
        .get("Name")
        .and_then(Value::as_str)
        .map(crate::runtime::capture::display_text)
        .transpose()
}

fn ready(probe: &mut Probe) -> Result<Value, String> {
    let (values, _) = probe.read()?;
    let name = inspection_name(&values)?;
    let uid = values.get("UniqueId").and_then(Value::as_u64);
    let value = values
        .get("KeepHistoryAfterRetirement")
        .and_then(Value::as_bool);
    let permission = values
        .get("CanSetKeepHistoryAfterRetirement")
        .and_then(Value::as_bool);
    let condition = values
        .get("Condition")
        .and_then(Value::as_u64)
        .and_then(|v| u8::try_from(v).ok())
        .filter(|v| (1..=100).contains(v));
    if uid != Some(u64::from(probe.player_id))
        || value.is_none()
        || permission.is_none()
        || condition.is_none()
        || name.is_none()
    {
        return Ok(json!({"phase":"pending","editId":probe.id}));
    }
    Ok(
        json!({"phase":"ready","editId":probe.id,"field":FIELD,"playerId":probe.player_id,
        "playerName":name,
        "personIndex":probe.identity.1,"condition":condition,
        "value":value,"canEdit":permission,"guard":fingerprint(probe)?}),
    )
}

fn invoke_update(probe: &mut Probe, requested: bool) -> Result<(), String> {
    let runtime = &mut probe.runtime;
    let bindings = runtime.class("SI.Bindable.dll", "SI.Bindable.Bindings")?;
    let set = runtime.exact_method(
        bindings,
        "Set",
        &[
            "SI.Bindable.Bindings.Key&",
            "SI.Core.TypedValue",
            "SI.Bindable.Bindings.SetFlags",
        ],
        "System.Void",
        false,
    )?;
    let typed = runtime.class("SI.Core.dll", "SI.Core.TypedValue")?;
    let create = runtime.exact_method(
        typed,
        "Create",
        &["System.Boolean"],
        "SI.Core.TypedValue",
        true,
    )?;
    for (method, token) in [(set, 0x06000115), (create, 0x06000687)] {
        if unsafe { (runtime.runtime.api.method_token)(method) } != token {
            return Err("The verified ordinary game edit method token changed".into());
        }
    }
    let flags_type = unsafe { (runtime.runtime.api.method_param)(set, 2) };
    let flags_class = unsafe { (runtime.runtime.api.class_from_type)(flags_type) };
    if runtime.value_size(flags_class)? != 4 {
        return Err("The ordinary game update flags layout changed".into());
    }
    field_layout(runtime, flags_class, "value__", "System.Int32", 16)?;
    let mut requested = u8::from(requested);
    let value = runtime.invoke(
        create,
        ptr::null_mut(),
        &mut [(&mut requested as *mut u8).cast()],
    )?;
    let handle = runtime.retain(value)?;
    let result = (|| {
        if runtime.typed_value(value)?.as_bool() != Some(requested != 0) {
            return Err("Ordinary Boolean carrier did not preserve the requested value".into());
        }
        let mut key = *probe
            .leaves
            .get("KeepHistoryAfterRetirement")
            .ok_or("Missing owned history channel")?;
        let mut flags = 1i32; // SetFlags.UpdateHandler, verified Int32 default.
        let system = runtime.object(probe.system)?;
        runtime.invoke(
            set,
            system,
            &mut [
                (&mut key as *mut u64).cast(),
                value,
                (&mut flags as *mut i32).cast(),
            ],
        )?;
        Ok(())
    })();
    runtime.release(handle)?;
    result
}

pub(super) fn execute(command: Command) -> Result<Value, String> {
    EDIT.with(|cell| {
        let mut slot = cell
            .try_borrow_mut()
            .map_err(|_| "Another game edit callback is active")?;
        if let Command::Begin(uid) = command {
            if slot.is_some()
                || super::scalar_edits::active()
                || production::active()
                || STATE.with(|s| s.borrow().active.is_some())
            {
                return Err("Finish the active game read or edit first".into());
            }
            let probe = Probe::begin_paths(uid, PATHS)?;
            let id = probe.id;
            *slot = Some(Active {
                probe,
                dispatched: false,
            });
            // Expiry only cleans up the exact owned ID; it never writes.
            queue::post(super::Command::GameEdit(Command::Cleanup(id)), LIMIT);
            return Ok(json!({"editId":id}));
        }
        let id = match &command {
            Command::Read(id) | Command::Cleanup(id) => *id,
            Command::Dispatch { id, .. } => *id,
            _ => return Err("Invalid game edit callback".into()),
        };
        if !slot.as_ref().is_some_and(|active| active.probe.id == id) {
            return Err("The game edit has expired or was replaced".into());
        }
        if matches!(command, Command::Cleanup(_)) {
            let mut active = slot.take().ok_or("Missing game edit")?;
            active.probe.cleanup()?;
            return Ok(json!({"cleaned":true}));
        }
        let active = slot.as_mut().ok_or("Missing game edit")?;
        if Instant::now() >= active.probe.deadline {
            return Err("Game edit preflight expired".into());
        }
        match command {
            Command::Read(_) => ready(&mut active.probe),
            Command::Dispatch {
                expected,
                requested,
                guard,
                ..
            } => {
                if active.dispatched {
                    return Err("This game edit was already dispatched".into());
                }
                let current = ready(&mut active.probe)?;
                if current.get("phase").and_then(Value::as_str) != Some("ready")
                    || current.get("canEdit").and_then(Value::as_bool) != Some(true)
                    || current.get("value").and_then(Value::as_bool) != Some(expected)
                    || current.get("guard").and_then(Value::as_str) != Some(&guard)
                {
                    return Err("Game value, permission or identity changed before dispatch".into());
                }
                // Mark before invocation. Any exception/late receipt is an
                // unknown outcome and can never authorize another dispatch.
                active.dispatched = true;
                invoke_update(&mut active.probe, requested)?;
                Ok(json!({"dispatched":true}))
            }
            _ => Err("Unsupported game edit callback".into()),
        }
    })
}

pub(super) fn cancel() -> Result<(), String> {
    super::scalar_edits::cancel()?;
    EDIT.with(|slot| {
        if let Some(mut active) = slot.borrow_mut().take() {
            active.probe.cleanup()?;
        }
        Ok(())
    })
}

fn read_native(image: &VerifiedPassiveImage, report: &Value) -> Result<bool, String> {
    let uid = report
        .get("playerId")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("Missing native acknowledgement UID")?;
    let index = report
        .get("personIndex")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or("Missing native acknowledgement index")?;
    let condition = report
        .get("condition")
        .and_then(Value::as_u64)
        .and_then(|v| u8::try_from(v).ok())
        .ok_or("Missing native acknowledgement anchor")?;
    crate::record_resolver::read_keep_history(
        image,
        ObservedPlayer {
            uid,
            index,
            condition: Some(condition),
        },
    )
}

fn same_acknowledgement_scope(expected: &Value, fresh: &Value) -> bool {
    expected.get("phase").and_then(Value::as_str) == Some("ready")
        && fresh.get("phase").and_then(Value::as_str) == Some("ready")
        && ["guard", "playerId", "personIndex", "condition"]
            .iter()
            .all(|key| expected.get(*key).is_some() && expected.get(*key) == fresh.get(*key))
}

pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    if request.get("field").is_some() {
        return super::scalar_edits::dispatch(request);
    }
    let request = parse(request)?;
    if queue::on_main() {
        return Err("A game edit must be coordinated outside the main thread".into());
    }
    let uid = match &request {
        Request::Inspect(uid) => *uid,
        Request::Apply { player_id, .. } => *player_id,
    };
    if let Request::Apply { operation_id, .. } = &request {
        let mut seen = OPERATIONS
            .get_or_init(|| Mutex::new(HashSet::new()))
            .lock()
            .map_err(|_| "Game edit operation journal unavailable")?;
        if seen.len() >= MAX_OPERATIONS || !seen.insert(operation_id.clone()) {
            return Err(
                "Game edit ID already attempted or process operation limit reached; no retry"
                    .into(),
            );
        }
    }
    let started = Instant::now();
    let image = VerifiedPassiveImage::current()?;
    let begin = queue::call(super::Command::GameEdit(Command::Begin(uid)))?;
    let id = begin
        .get("editId")
        .and_then(Value::as_u64)
        .ok_or("Missing game edit ID")?;
    let operation = (|| {
        let ready = loop {
            if started.elapsed() >= DEADLINE {
                return Err("Game edit inspection deadline reached".into());
            }
            let value = queue::call(super::Command::GameEdit(Command::Read(id)))?;
            if value.get("phase").and_then(Value::as_str) == Some("ready") {
                break value;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let before = read_native(&image, &ready)?;
        if ready.get("value").and_then(Value::as_bool) != Some(before) {
            return Err("Ordinary game cache and independent native value disagree".into());
        }
        // Recheck after the passive read while the owned source is retained.
        let check = queue::call(super::Command::GameEdit(Command::Read(id)))?;
        if check != ready {
            return Err("Game identity or value changed during inspection".into());
        }
        match &request {
            Request::Inspect(_) => Ok(ready),
            Request::Apply {
                operation_id,
                guard,
                expected,
                requested,
                ..
            } => {
                if ready.get("canEdit").and_then(Value::as_bool) != Some(true)
                    || ready.get("guard").and_then(Value::as_str) != Some(guard)
                    || before != *expected
                    || started.elapsed() >= DEADLINE
                {
                    return Err(
                        "Game edit is unavailable, stale or conflicts with the current value"
                            .into(),
                    );
                }
                queue::call(super::Command::GameEdit(Command::Dispatch {
                    id,
                    expected: *expected,
                    requested: *requested,
                    guard: guard.clone(),
                }))?;
                let acknowledgement_started = Instant::now();
                loop {
                    if acknowledgement_started.elapsed() >= ACK_LIMIT || started.elapsed() >= LIMIT
                    {
                        return Err("Game update was dispatched; native acknowledgement is unknown; do not retry".into());
                    }
                    let current = queue::call(super::Command::GameEdit(Command::Read(id)))?;
                    if current.get("guard") != ready.get("guard")
                        || current.get("playerId") != ready.get("playerId")
                    {
                        return Err("Game context changed after update; outcome unknown".into());
                    }
                    let after = read_native(&image, &current)?;
                    // Bracket every detached native copy. A reload can occur
                    // during it even when the new record has the same UID,
                    // index, condition and Boolean value.
                    let fresh = queue::call(super::Command::GameEdit(Command::Read(id)))?;
                    if !same_acknowledgement_scope(&ready, &fresh)
                        || acknowledgement_started.elapsed() >= ACK_LIMIT
                        || started.elapsed() >= LIMIT
                    {
                        return Err("Game context changed or acknowledgement expired after native read; outcome unknown".into());
                    }
                    if after == *requested {
                        return Ok(json!({"phase":"verified","field":FIELD,"playerId":uid,
                            "operationId":operation_id,"guard":guard,"before":before,"after":after,
                            "nativeReadbackVerified":true,"ordinaryGameUpdate":true}));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    })();
    let cleanup = queue::call(super::Command::GameEdit(Command::Cleanup(id)));
    match (operation, cleanup) {
        (Ok(value), Ok(_)) => Ok(value),
        (Err(error), _) => Err(error),
        (_, Err(_)) => Err("Owned edit cleanup is incomplete; outcome must be reconciled".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_identity_uses_the_same_visible_name_as_roster_capture() {
        let linked = "\u{1}FM-profile-metadata\u{2}Victor Osimhen\u{1}";
        let values = json!({"Name": linked}).as_object().unwrap().clone();
        assert_eq!(
            inspection_name(&values).unwrap().as_deref(),
            Some("Victor Osimhen")
        );
        assert_eq!(inspection_name(&Map::new()).unwrap(), None);
        for invalid in ["\u{1}metadata\u{2}truncated", "Victor\nOsimhen"] {
            let values = json!({"Name": invalid}).as_object().unwrap().clone();
            assert!(inspection_name(&values).is_err());
        }
    }
    #[test]
    fn equal_player_values_do_not_acknowledge_a_different_loaded_world() {
        let before = json!({"phase":"ready","guard":"a".repeat(64),"playerId":42,"personIndex":7,"condition":87,"value":false});
        let mut after = before.clone();
        after["value"] = json!(true);
        assert!(same_acknowledgement_scope(&before, &after));
        after["guard"] = json!("b".repeat(64));
        assert!(!same_acknowledgement_scope(&before, &after));
        after["guard"] = before["guard"].clone();
        after["personIndex"] = json!(8);
        assert!(!same_acknowledgement_scope(&before, &after));
        assert!(!same_acknowledgement_scope(&json!({}), &json!({})));
    }
    #[test]
    fn stalled_main_queue_must_still_run_owned_edit_cleanup() {
        assert!(!needs_fresh_dispatch(&super::super::Command::GameEdit(
            Command::Cleanup(7)
        )));
        assert!(needs_fresh_dispatch(&super::super::Command::GameEdit(
            Command::Read(7)
        )));
        assert!(needs_fresh_dispatch(&super::super::Command::GameEdit(
            Command::Dispatch {
                id: 7,
                expected: false,
                requested: true,
                guard: "a".repeat(64),
            }
        )));
    }
    #[test]
    fn fixed_edit_requests_cannot_select_fields_addresses_or_game_methods() {
        assert_eq!(
            parse(&json!({"method":"gameEdit","phase":"inspect","playerId":42})).unwrap(),
            Request::Inspect(42)
        );
        for extra in ["address", "field", "property", "value", "methodName"] {
            let mut value = json!({"method":"gameEdit","phase":"inspect","playerId":42});
            value[extra] = json!(1);
            assert!(parse(&value).is_err());
        }
        for uid in [
            json!(0),
            json!(-1),
            json!(1u64 << 32),
            json!(1.5),
            json!("42"),
        ] {
            assert!(parse(&json!({"method":"gameEdit","phase":"inspect","playerId":uid})).is_err());
        }
        let mut request = json!({"method":"gameEdit","phase":"apply","playerId":42,"operationId":"a".repeat(32),"guard":"b".repeat(64),"expected":false,"requested":true});
        assert!(parse(&request).is_ok());
        request["requested"] = json!(false);
        assert!(parse(&request).is_err());
        request["requested"] = json!(1);
        assert!(parse(&request).is_err());
        request["requested"] = json!(true);
        request["guard"] = json!("../pointer");
        assert!(parse(&request).is_err());
    }
}
