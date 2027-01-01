// Generated from abi/bridge_abi.h by tools/bindings.py.
unsafe extern "C" {
    pub(super) fn brblood_v1_last_trap_code() -> i32;
    pub(super) fn brblood_v1_last_trap_msg() -> *const ::std::ffi::c_char;
    pub(super) fn br_blood_v1_abi_version() -> u32;
    pub(super) fn br_blood_v1_eval(
        input: *const u8,
        input_len: usize,
        out: *mut u8,
        out_cap: usize,
        written: *mut u64,
    ) -> i32;
    pub(super) fn br_blood_v1_engine_new(
        config: *const u8,
        config_len: usize,
        handle: *mut u64,
    ) -> i32;
    pub(super) fn br_blood_v1_engine_query(
        handle: u64,
        input: *const u8,
        input_len: usize,
        out: *mut u8,
        out_cap: usize,
        written: *mut u64,
    ) -> i32;
    pub(super) fn br_blood_v1_engine_finish(
        handle: u64,
        out: *mut u8,
        out_cap: usize,
        written: *mut u64,
    ) -> i32;
    pub(super) fn br_blood_v1_engine_free(handle: u64) -> i32;
}
