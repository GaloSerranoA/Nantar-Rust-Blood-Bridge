//! Native boundary shared by every export_bridge! instantiation.
use crate::registry::Delivery;
use crate::*;
use std::cell::RefCell;
use std::mem::{forget, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::{ptr, slice};

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn remember(message: &str) {
    let end = message.floor_char_boundary(BR_V1_MAX_MESSAGE as usize);
    // Thread-local destruction can have already begun in foreign exit hooks.
    let _ = LAST_ERROR.try_with(|cell| {
        if let Ok(mut text) = cell.try_borrow_mut() {
            text.clear();
            text.push_str(&message[..end]);
        }
    });
}

fn catch_status(f: impl FnOnce() -> Result<i32>) -> i32 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(code)) => code,
        Ok(Err(e)) => {
            remember(&e.message);
            if e.code >= 0 || e.code == BR_V1_SMALL {
                BR_V1_INVALID
            } else {
                e.code
            }
        }
        Err(payload) => {
            // The caller cannot be allowed to unwind even on a custom payload whose Drop panics.
            if let Err(second) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
                forget(second);
            }
            remember("Rust adapter panicked");
            BR_V1_PANIC
        }
    }
}

fn guard(f: impl FnOnce() -> Result<i32>) -> i32 {
    let status = catch_status(f);
    if matches!(status, BR_V1_OK | BR_V1_SMALL) {
        remember("");
    }
    status
}

fn invalid() -> Error {
    Error::new(
        BR_V1_INVALID,
        "null, overflowing, misaligned or overlapping FFI range",
    )
}

#[derive(Clone, Copy)]
struct Range {
    start: usize,
    end: usize,
}

impl Range {
    fn bytes(data: *const u8, len: usize) -> Result<Self> {
        let start = data.addr();
        if (data.is_null() && len != 0) || len > isize::MAX as usize {
            return Err(invalid());
        }
        let end = start.checked_add(len).ok_or_else(invalid)?;
        Ok(Self { start, end })
    }

    fn scalar<T>(p: *mut T) -> Result<Self> {
        if !p.is_aligned() {
            return Err(invalid());
        }
        Self::bytes(p.cast(), size_of::<T>())
    }

    fn separate(self, other: Self) -> Result<()> {
        if self.start.max(other.start) < self.end.min(other.end) {
            return Err(invalid());
        }
        Ok(())
    }
}

// Only the foreign caller can guarantee actual allocation extent and lifetime.
// Never pass a null pointer to Rust's slice constructors, even at length 0.
unsafe fn read<'a>(p: *const u8, len: usize) -> Result<&'a [u8]> {
    if len == 0 {
        return Ok(&[]);
    }
    if len > BR_V1_MAX_INPUT as usize {
        return Err(Error::limit());
    }
    Range::bytes(p, len)?;
    // SAFETY: caller lends len initialized, readable bytes. Range and null checked above.
    Ok(unsafe { slice::from_raw_parts(p, len) })
}

struct Writer {
    buffer: *mut u8,
    cap: usize,
    written: *mut u64,
}

impl Writer {
    // SAFETY: the caller promises writable storage. Validate every alias before writing.
    unsafe fn new(buffer: *mut u8, cap: usize, written: *mut u64, input: Range) -> Result<Self> {
        let bytes = Range::bytes(buffer, cap)?;
        let count = Range::scalar(written)?;
        input.separate(bytes)?;
        input.separate(count)?;
        bytes.separate(count)?;
        // SAFETY: valid aligned exclusive output as checked above and promised by caller.
        unsafe { written.write(0) };
        Ok(Self {
            buffer,
            cap,
            written,
        })
    }

    fn required(&self, len: usize) -> i32 {
        // SAFETY: Writer only lives for the call which validated written.
        unsafe { self.written.write(len as u64) };
        BR_V1_SMALL
    }

    fn send(&self, data: &[u8]) -> Result<i32> {
        if data.len() > BR_V1_MAX_OUTPUT as usize {
            return Err(Error::limit());
        }
        if data.len() > self.cap {
            return Ok(self.required(data.len()));
        }
        if !data.is_empty() {
            // SAFETY: data belongs to this library, and fits the validated caller range.
            // The output may be uninitialized; no Rust reference to it is constructed.
            unsafe { ptr::copy_nonoverlapping(data.as_ptr(), self.buffer, data.len()) };
        }
        // SAFETY: written is disjoint, aligned and borrowed for this call.
        unsafe { self.written.write(data.len() as u64) };
        Ok(BR_V1_OK)
    }
}

/// # Safety
/// info must point to one exclusively writable BrV1Info.
pub unsafe fn info(_: &Registry, info: *mut BrV1Info) -> i32 {
    guard(|| {
        Range::scalar(info)?;
        // SAFETY: caller provides one writable BrV1Info; alignment checked above.
        unsafe {
            info.write(BrV1Info {
                version: BR_V1_VERSION,
                struct_size: size_of::<BrV1Info>() as u32,
                max_input: BR_V1_MAX_INPUT,
                max_output: BR_V1_MAX_OUTPUT,
            })
        };
        Ok(BR_V1_OK)
    })
}

/// # Safety
/// All pointers must follow the range and exclusivity rules in bridge_abi.h.
pub unsafe fn engine_new(
    registry: &Registry,
    adapter: *const u8,
    adapter_len: usize,
    config: *const u8,
    config_len: usize,
    handle: *mut u64,
) -> i32 {
    guard(|| {
        let dest = Range::scalar(handle)?;
        dest.separate(Range::bytes(adapter, adapter_len)?)?;
        dest.separate(Range::bytes(config, config_len)?)?;
        // SAFETY: checked disjoint and aligned; caller lends two readable ranges and one output.
        let (name, cfg) = unsafe {
            handle.write(0);
            (read(adapter, adapter_len)?, read(config, config_len)?)
        };
        let id = registry.open(name, cfg)?;
        // SAFETY: the same exclusive u64 remains writable for the duration of this call.
        unsafe { handle.write(id) };
        Ok(BR_V1_OK)
    })
}

/// # Safety
/// The input and outputs must be valid for the duration of the call, as in bridge_abi.h.
pub unsafe fn engine_query(
    registry: &Registry,
    handle: u64,
    input: *const u8,
    input_len: usize,
    out: *mut u8,
    out_cap: usize,
    written: *mut u64,
) -> i32 {
    guard(|| {
        let range = Range::bytes(input, input_len)?;
        // SAFETY: borrowed storage from the caller. Writer rejects aliases before any access.
        let writer = unsafe { Writer::new(out, out_cap, written, range)? };
        // SAFETY: caller lends a readable input and Writer validated its disjointness.
        let data = unsafe { read(input, input_len)? };
        match registry.query(handle, data, writer.cap)? {
            Delivery::Complete(result) => writer.send(&result),
            Delivery::Required(len) => Ok(writer.required(len)),
        }
    })
}

/// # Safety
/// A handle must belong to this instance. Stale and unknown IDs are rejected.
pub unsafe fn engine_discard(registry: &Registry, handle: u64) -> i32 {
    guard(|| registry.discard(handle).map(|()| BR_V1_OK))
}

/// # Safety
/// A handle must belong to this instance. No pointer is derived from it.
pub unsafe fn engine_free(registry: &Registry, handle: u64) -> i32 {
    guard(|| registry.close(handle).map(|()| BR_V1_OK))
}

/// # Safety
/// Both outputs must be writable and exclusive for this call.
pub unsafe fn adapters(registry: &Registry, out: *mut u8, cap: usize, written: *mut u64) -> i32 {
    guard(|| {
        // SAFETY: caller lends the two output ranges; there is no input buffer.
        let writer = unsafe { Writer::new(out, cap, written, Range::bytes(ptr::null(), 0)?)? };
        writer.send(&registry.catalog()?)
    })
}

/// # Safety
/// Both outputs must be writable and exclusive for this call.
pub unsafe fn last_error(_: &Registry, out: *mut u8, cap: usize, written: *mut u64) -> i32 {
    // A size probe (or a successful read) must not consume the error.
    catch_status(|| {
        // SAFETY: caller lends the two output ranges; there is no input buffer.
        let writer = unsafe { Writer::new(out, cap, written, Range::bytes(ptr::null(), 0)?)? };
        LAST_ERROR.with(|cell| writer.send(cell.borrow().as_bytes()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_preflight_rejects_misalignment_and_wrap_before_access() {
        let mut data = [0u64; 2];
        let start = data.as_mut_ptr().cast::<u8>();
        assert!(Range::scalar(start.cast::<u64>()).is_ok());
        assert!(Range::scalar(start.wrapping_add(1).cast::<u64>()).is_err());
        assert!(Range::bytes(ptr::without_provenance(usize::MAX - 1), 2).is_err());
        assert!(Range::bytes(start, usize::MAX).is_err());
        assert!(Range::bytes(ptr::null(), 1).is_err());
        assert!(Range::bytes(ptr::null(), 0).is_ok());
        let first = Range::bytes(start, 8).unwrap();
        for (offset, len, separate) in [(7, 1, false), (8, 8, true), (3, 0, true)] {
            let range = Range::bytes(start.wrapping_add(offset), len).unwrap();
            assert_eq!(first.separate(range).is_ok(), separate);
            assert_eq!(range.separate(first).is_ok(), separate);
        }
    }
}
