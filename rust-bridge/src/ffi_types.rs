// Generated from abi/bridge_abi.h by tools/bindings.py.
pub const BR_V1_OK: i32 = 0;
pub const BR_V1_INVALID: i32 = -1;
pub const BR_V1_SMALL: i32 = -2;
pub const BR_V1_HANDLE: i32 = -3;
pub const BR_V1_BUSY: i32 = -4;
pub const BR_V1_PANIC: i32 = -5;
pub const BR_V1_ADAPTER: i32 = -6;
pub const BR_V1_CONFIG: i32 = -7;
pub const BR_V1_INPUT: i32 = -8;
pub const BR_V1_LIMIT: i32 = -9;
pub const BR_V1_PENDING: i32 = -10;
pub const BR_V1_STATE: i32 = -11;
pub const BR_V1_ABI: i32 = -12;
pub const BR_V1_TRAP: i32 = -13;
pub const BR_V1_VERSION: u32 = 1;
pub const BR_V1_MAX_INPUT: u64 = 67108864;
pub const BR_V1_MAX_OUTPUT: u64 = 134217728;
pub const BR_V1_MAX_MESSAGE: u64 = 1024;

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct BrV1Info {
    pub version: u32,
    pub struct_size: u32,
    pub max_input: u64,
    pub max_output: u64,
}
