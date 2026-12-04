//! Pure normalization for public owner/context guards only.
//! These fixed closed cells are not an admission or readback mutation whitelist.
//! Full owner-thread Samples still protect every byte around each dispatch.
use crate::player_attribute_fields::{FIELDS, POSITIONS, REPUTATIONS};

const PLAYER_BYTES: usize = 0x400;
const CONTRACT_BYTES: usize = 0xc8;

fn clear(bytes: &mut [u8], offset: u64, width: usize) -> Result<(), String> {
    let at = usize::try_from(offset).map_err(|_| "Closed guard cell offset overflow")?;
    let end = at
        .checked_add(width)
        .ok_or("Closed guard cell width overflow")?;
    bytes
        .get_mut(at..end)
        .ok_or("Closed guard cell is outside its exact owner snapshot")?
        .fill(0);
    Ok(())
}

/// Only the exact complete Player snapshot may be normalized. Pointer/type,
/// source-mode, scale, ownership and all unknown bytes remain unchanged.
pub(crate) fn player(bytes: &mut [u8]) -> Result<(), String> {
    if bytes.len() != PLAYER_BYTES {
        return Err("Public player guard requires its complete fixed snapshot".into());
    }
    for spec in FIELDS {
        clear(bytes, spec.offset, 1)?;
    }
    for spec in POSITIONS {
        clear(bytes, spec.offset(), 1)?;
    }
    for spec in REPUTATIONS {
        clear(bytes, spec.offset, 2)?;
    }
    for (offset, width) in crate::player_edits::owner_guard_cells() {
        clear(bytes, offset, width)?;
    }
    clear(bytes, crate::match_sharpness::PLAYER_RAW, 2)?;
    clear(bytes, crate::morale_edits::PLAYER_RAW, 1)?;
    // Only the61 source-proven membership bits vary across an authored batch.
    // The other three bits remain exact owner/context bytes; immediate samples
    // and each dispatched receipt still compare the complete original record.
    crate::preferred_moves::normalize_known(bytes)?;
    Ok(())
}

/// Keep contract lifetime/type/backlinks/start/flags and unknown cells. Only
/// the two closed terms vary; EndDate's native time7 remains an owner guard.
pub(crate) fn contract(bytes: &mut [u8]) -> Result<(), String> {
    if bytes.len() != CONTRACT_BYTES {
        return Err("Public contract guard requires its complete fixed snapshot".into());
    }
    clear(bytes, 0x20, 4)?;
    let date = u32::from_le_bytes(
        bytes[0x48..0x4c]
            .try_into()
            .expect("fixed complete contract date"),
    );
    bytes[0x48..0x4c].copy_from_slice(&(date & 0xfe00).to_le_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_registry_and_closed_layout_cells_are_normalized() {
        let mut bytes = [0xff; PLAYER_BYTES];
        player(&mut bytes).unwrap();
        for spec in FIELDS {
            assert_eq!(bytes[spec.offset as usize], 0, "{}", spec.key);
        }
        for spec in POSITIONS {
            assert_eq!(bytes[spec.offset() as usize], 0, "{}", spec.key);
        }
        for spec in REPUTATIONS {
            assert_eq!(
                &bytes[spec.offset as usize..spec.offset as usize + 2],
                &[0, 0]
            );
        }
        for at in [
            0, 0x120, 0x128, 0x265, 0x270, 0x278, 0x2d0, 0x2f0, 0x2f8, 0x388, 0x390, 0x394,
        ] {
            assert_eq!(bytes[at], 0xff, "structural/unknown byte {at:x}");
        }
        assert!(player(&mut bytes[..PLAYER_BYTES - 1]).is_err());
    }

    #[test]
    fn contract_terms_are_normalized_but_time_lifetime_and_unknown_bytes_are_not() {
        let original = [0xff; CONTRACT_BYTES];
        let mut bytes = original;
        contract(&mut bytes).unwrap();
        assert_eq!(&bytes[0x20..0x24], &[0; 4]);
        assert_eq!(&bytes[0x48..0x4c], &0xfe00u32.to_le_bytes());
        for byte in 0..CONTRACT_BYTES {
            if (0x20..0x24).contains(&byte) || (0x48..0x4c).contains(&byte) {
                continue;
            }
            assert_eq!(bytes[byte], original[byte]);
        }
        assert!(contract(&mut bytes[..CONTRACT_BYTES - 1]).is_err());
    }
}
