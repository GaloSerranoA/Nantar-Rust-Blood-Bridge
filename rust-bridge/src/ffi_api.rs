// Generated from abi/bridge_abi.h by tools/bindings.py.

/// Export one versioned C interface for all adapters selected by the host.
#[macro_export]
macro_rules! export_bridge {
    ($adapters:expr) => {
        static BRIDGE: $crate::Registry = $crate::Registry::new($adapters);

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_info(info: *mut $crate::BrV1Info) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe { $crate::ffi_exports::info(&BRIDGE, info) }
        }

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_adapters(
            out: *mut u8,
            out_cap: usize,
            written: *mut u64,
        ) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe { $crate::ffi_exports::adapters(&BRIDGE, out, out_cap, written) }
        }

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_engine_new(
            adapter: *const u8,
            adapter_len: usize,
            config: *const u8,
            config_len: usize,
            handle: *mut u64,
        ) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe {
                $crate::ffi_exports::engine_new(
                    &BRIDGE,
                    adapter,
                    adapter_len,
                    config,
                    config_len,
                    handle,
                )
            }
        }

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_engine_query(
            handle: u64,
            input: *const u8,
            input_len: usize,
            out: *mut u8,
            out_cap: usize,
            written: *mut u64,
        ) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe {
                $crate::ffi_exports::engine_query(
                    &BRIDGE, handle, input, input_len, out, out_cap, written,
                )
            }
        }

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_engine_discard(handle: u64) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe { $crate::ffi_exports::engine_discard(&BRIDGE, handle) }
        }

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_engine_free(handle: u64) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe { $crate::ffi_exports::engine_free(&BRIDGE, handle) }
        }

        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn br_v1_last_error(
            out: *mut u8,
            out_cap: usize,
            written: *mut u64,
        ) -> i32 {
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe { $crate::ffi_exports::last_error(&BRIDGE, out, out_cap, written) }
        }
    };
}
