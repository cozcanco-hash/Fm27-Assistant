//! Only fixed native tactic adapters may use these own-code ABI boundaries.
//! All entry addresses must originate in their pinned private code profiles;
//! no endpoint may accept or return these addresses, storage or native values.
use std::ffi::c_void;
unsafe extern "C" {
    pub(super) fn fm27_tactic_encode_slot(
        entry: usize,
        slot: *const c_void,
        output: *mut u8,
        capacity: usize,
        length: *mut usize,
        native_result: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_encode_model(
        entry: usize,
        model: *const c_void,
        output: *mut u8,
        capacity: usize,
        length: *mut usize,
        native_result: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_assign_model(
        entry: usize,
        destination: *mut c_void,
        source: *const c_void,
        entered: *mut u32,
    ) -> u32;
    // Private fixed model ABI only. These declarations supply no writer
    // authority; the legacy route remains held and the new owner/plan must
    // independently prove its current-world/source/codec/cleanup contract.
    pub(super) fn fm27_tactic_capture_model(
        entry: usize,
        model: *const c_void,
        output: *mut c_void,
        constructed: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_construct_model(
        entry: usize,
        storage: *mut c_void,
        constructed: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_make_model_reader(
        entry: usize,
        primary_handler: *mut c_void,
        input: *const c_void,
        output: *mut *mut c_void,
        constructed: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_read_model(
        entry: usize,
        storage: *mut c_void,
        owned_reader: *mut *mut c_void,
        native_success: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_apply_model(
        entry: usize,
        private_model: *mut c_void,
        human_root: *mut c_void,
        entered: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_encode_snapshot(
        entry: usize,
        snapshot: *const c_void,
        output: *mut u8,
        capacity: usize,
        length: *mut usize,
        native_result: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_construct_snapshot(
        entry: usize,
        storage: *mut c_void,
        constructed: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_copy_snapshot(
        entry: usize,
        constructed_storage: *mut c_void,
        source: *const c_void,
    ) -> u32;
    pub(super) fn fm27_tactic_destroy_value(entry: usize, value: *mut c_void) -> u32;
    pub(super) fn fm27_tactic_set_tempo(
        entry: usize,
        handler: *mut c_void,
        payload: *const c_void,
        attempted: *mut u32,
    ) -> u32;
    pub(super) fn fm27_tactic_parse_record(
        entry: usize,
        bytes: *const c_void,
        result: *mut c_void,
    ) -> u32;
    pub(super) fn fm27_tactic_record_map(
        entry: usize,
        value: *const c_void,
        result: *mut usize,
    ) -> u32;
    pub(super) fn fm27_tactic_record_selector(
        entry: usize,
        value: *const c_void,
        result: *mut i32,
    ) -> u32;
    pub(super) fn fm27_tactic_record_ordinal(
        entry: usize,
        value: *const c_void,
        result: *mut u32,
    ) -> u32;
}

#[cfg(test)]
mod tests {
    unsafe extern "C" {
        fn fm27_tactic_boundary_contract_fixture() -> u32;
    }
    #[test]
    fn own_cpp_boundary_contains_exceptions_preserves_result_abi_and_rejects_sink_overflow() {
        // Entirely own-code mocks. No loaded game, native event or game helper
        // is consulted. Fixture execution is deferred with the other tests.
        assert_eq!(unsafe { fm27_tactic_boundary_contract_fixture() }, 0);
    }
}
