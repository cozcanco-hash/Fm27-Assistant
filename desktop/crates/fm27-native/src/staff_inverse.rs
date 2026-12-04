//! Process-lifetime Staff inverse admission. Only this native process's genuine
//! confirmed model receipts participate; a persisted or serialized row cannot
//! recreate a sealed original. Sequence order is internal, never random ID order.
use super::*;

pub(super) fn occupied(state: &Registry) -> usize {
    state.records.len()
        + state
            .records
            .values()
            .filter(|record| record.inverse_credit)
            .count()
}

pub(super) fn original(
    state: &Registry,
    action: &Action,
) -> Result<Option<model::SealedTransition>, String> {
    let Some(original_id) = action.undo_of() else {
        return Ok(None);
    };
    let id = action.mutation_id().ok_or("Not a Staff inverse")?;
    let record = state.records.get(original_id).ok_or(
        "The original Staff receipt is unavailable in this game process; no raw authority was reconstructed",
    )?;
    let Some(Action::Apply {
        codec: original_codec,
        undo_of: None,
        ..
    }) = &record.request
    else {
        return Err("Only a genuine forward Staff model operation can be undone".into());
    };
    if !matches!(record.reply, Reply::Confirmed { .. })
        || record.worker_running
        || record.undone_by.is_some()
    {
        return Err("The original Staff operation is not a current confirmed forward edit".into());
    }
    let sealed = record
        .sealed
        .as_ref()
        .ok_or("The native original has no sealed terminal readback")?;
    let latest = state
        .records
        .iter()
        .filter(|(_, candidate)| {
            matches!(candidate.request, Some(Action::Apply { undo_of: None, .. }))
                && matches!(candidate.reply, Reply::Confirmed { .. })
                && candidate.undone_by.is_none()
                && candidate
                    .sealed
                    .as_ref()
                    .is_some_and(|facts| facts.target.person_uid == sealed.target.person_uid)
        })
        .max_by_key(|(_, candidate)| candidate.sequence)
        .map(|(id, _)| id.as_str());
    if latest != Some(original_id) {
        return Err("Undo the latest Staff edit for this person first".into());
    }
    if state.records.iter().any(|(other_id, candidate)| {
        other_id != id
            && candidate
                .request
                .as_ref()
                .is_some_and(|request| request.undo_of() == Some(original_id))
            && !matches!(
                candidate.reply,
                Reply::RejectedBeforeWrite { .. } | Reply::Absent { .. }
            )
    }) {
        return Err(
            "This native Staff original already has a reserved or completed inverse".into(),
        );
    }
    match action {
        Action::Apply {
            person_uid,
            field,
            expected_native,
            requested_native,
            codec,
            ..
        } => {
            if *person_uid != sealed.target.person_uid
                || *field != sealed.field
                || *expected_native != sealed.after_value
                || *requested_native != sealed.before_value
                || !field.accepts(*requested_native)
                || (original_codec.is_some() && codec != original_codec)
            {
                return Err(
                    "The normal inverse does not exactly invert the native original".into(),
                );
            }
        }
        Action::RestoreOriginalAttribute { .. } => {
            if *original_codec != Some(EndpointCodec::PositiveStoredAttribute)
                || !sealed.field.is_attribute()
                || !sealed.field.accepts_observed(sealed.before_value)
                || sealed.before_value % 5 == 0
                || !sealed.field.accepts(sealed.after_value)
                || sealed.before_pair != sealed.after_pair
            {
                return Err(
                    "This original does not authorize an exact attribute-byte inverse".into(),
                );
            }
        }
        Action::Status {
            undo_of: Some(_), ..
        } => {}
        _ => return Err("Not a Staff inverse".into()),
    }
    Ok(Some(sealed.clone()))
}

/// A forward edit reserves one permanent ID plus one inverse-attempt credit.
/// Every Staff family participates, so a later CA/Rep edit cannot strand an
/// earlier raw attribute behind an inverse with no room. Credits protect one
/// admitted inverse attempt, never unlimited rejected attempts or replay.
pub(super) fn reserve_capacity(state: &mut Registry, action: &Action) -> Result<(), String> {
    let used = occupied(state);
    let original = action.undo_of();
    let has_credit =
        original.is_some_and(|id| state.records.get(id).is_some_and(|r| r.inverse_credit));
    let additional = if original.is_none() {
        2
    } else if has_credit {
        0
    } else {
        1
    };
    if used
        .checked_add(additional)
        .is_none_or(|count| count > MAX_IDS)
    {
        return Err("The Staff operation and inverse-attempt budget is full; no receipt or reserved credit is evicted".into());
    }
    if let Some(id) = original {
        if let Some(record) = state.records.get_mut(id) {
            record.inverse_credit = false;
        }
    }
    Ok(())
}

pub(super) fn retain_seal(id: &str, sealed: model::SealedTransition) -> Result<(), String> {
    let mut state = registry().lock().map_err(|_| UNKNOWN_RESTART)?;
    let record = state
        .records
        .get_mut(id)
        .ok_or("The Staff operation lost its native reservation")?;
    if !record.worker_running || !matches!(record.reply, Reply::Pending { .. }) {
        return Err("The Staff terminal proof has no matching live native reservation".into());
    }
    record.sealed = Some(sealed);
    Ok(())
}

pub(super) fn finish_bookkeeping(state: &mut Registry, id: &str, reply: &Reply) {
    let original = state
        .records
        .get(id)
        .and_then(|record| record.request.as_ref())
        .and_then(Action::undo_of)
        .map(str::to_owned);
    if matches!(
        reply,
        Reply::RejectedBeforeWrite { .. } | Reply::Absent { .. }
    ) {
        if let Some(record) = state.records.get_mut(id) {
            record.inverse_credit = false;
        }
        // Replenish a rejected inverse only from genuinely free capacity.
        // Its failed attempt's permanent ID is never erased or reused.
        if let Some(original) = original {
            if occupied(state) < MAX_IDS {
                if let Some(record) = state.records.get_mut(&original) {
                    record.inverse_credit = true;
                }
            }
        }
    } else if matches!(reply, Reply::Confirmed { .. }) {
        if let Some(original) = original {
            if let Some(record) = state.records.get_mut(&original) {
                record.undone_by = Some(id.into());
                record.inverse_credit = false;
            }
        }
    }
}
