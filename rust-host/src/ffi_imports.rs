use crate::{Write, ffi_raw::*};
use nantar_bridge::*;
use std::ffi::CStr;
use std::num::NonZeroU64;

// Call BEFORE inspecting any return value, even 0. A later Blood call can
// replace this thread's record. Never schedule or cross an await in between.
fn check_trap() -> Result<()> {
    // SAFETY: parameterless runtime hook of this exact prefixed library.
    let code = unsafe { brblood_v1_last_trap_code() };
    if code == 0 {
        return Ok(());
    }
    // SAFETY: the thread-local C string lives until the next provider call.
    let text = unsafe { CStr::from_ptr(brblood_v1_last_trap_msg()) }.to_string_lossy();
    Err(Error::new(BR_V1_TRAP, format!("Blood trap {code}: {text}")))
}

pub(super) fn check_version() -> Result<()> {
    // SAFETY: no arguments, linked against the compiler-generated provider header.
    let version = unsafe { br_blood_v1_abi_version() };
    check_trap()?;
    if version != BR_V1_VERSION {
        return Err(Error::new(BR_V1_ABI, "unsupported Blood provider ABI"));
    }
    Ok(())
}

fn status(code: i32) -> Result<()> {
    match code {
        BR_V1_OK => Ok(()),
        BR_V1_HANDLE => Err(Error::new(code, "unknown or closed Blood handle")),
        BR_V1_BUSY => Err(Error::new(code, "Blood handle in use")),
        BR_V1_CONFIG => Err(Error::config("unknown Blood encoding")),
        BR_V1_LIMIT => Err(Error::limit()),
        BR_V1_STATE => Err(Error::new(code, "encoding already finished")),
        _ => Err(Error::new(
            BR_V1_ABI,
            format!("unexpected Blood status {code}"),
        )),
    }
}

fn result(code: i32, written: u64, cap: usize) -> Result<Write> {
    if written > BR_V1_MAX_OUTPUT {
        return Err(Error::new(BR_V1_ABI, "Blood result exceeds ABI limit"));
    }
    let n = usize::try_from(written).map_err(|_| Error::limit())?;
    if code == BR_V1_SMALL && n > cap {
        return Ok(Write::Required(n));
    }
    status(code)?;
    if n > cap {
        return Err(Error::new(BR_V1_ABI, "Blood write exceeded buffer"));
    }
    Ok(Write::Complete(n))
}

pub(super) fn evaluate(input: &[u8], out: &mut [u8]) -> Result<Write> {
    let mut n = 0;
    // SAFETY: disjoint slices and a local length; no borrow survives the call.
    let code = unsafe {
        br_blood_v1_eval(
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            out.len(),
            &mut n,
        )
    };
    check_trap()?;
    result(code, n, out.len())
}

pub(super) fn open(config: &[u8]) -> Result<NonZeroU64> {
    let mut id = 0;
    // SAFETY: live config bytes and an independent, aligned destination.
    let code = unsafe { br_blood_v1_engine_new(config.as_ptr(), config.len(), &mut id) };
    check_trap()?;
    status(code)?;
    NonZeroU64::new(id).ok_or_else(|| Error::new(BR_V1_ABI, "Blood returned a null handle"))
}

pub(super) fn query(id: NonZeroU64, input: &[u8], out: &mut [u8]) -> Result<Write> {
    let mut n = 0;
    // SAFETY: disjoint slices and a local count; id is a checked integer, never a pointer.
    let code = unsafe {
        br_blood_v1_engine_query(
            id.get(),
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            out.len(),
            &mut n,
        )
    };
    check_trap()?;
    result(code, n, out.len())
}

pub(super) fn finish(id: NonZeroU64, out: &mut [u8]) -> Result<Write> {
    let mut n = 0;
    // SAFETY: exclusive output and a disjoint local count.
    let code = unsafe { br_blood_v1_engine_finish(id.get(), out.as_mut_ptr(), out.len(), &mut n) };
    check_trap()?;
    result(code, n, out.len())
}

pub(super) fn close(id: NonZeroU64) -> Result<()> {
    // SAFETY: the provider validates IDs; no raw addresses cross here.
    let code = unsafe { br_blood_v1_engine_free(id.get()) };
    check_trap()?;
    status(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trap_sentinel_is_not_success() {
        let mut n = 0;
        // SAFETY: the documented Blood entry wrapper rejects NULL with positive length
        // before creating a slice. This deliberately exercises its native trap boundary.
        let sentinel =
            unsafe { br_blood_v1_eval(std::ptr::null(), 1, std::ptr::null_mut(), 0, &mut n) };
        let error = check_trap().unwrap_err();
        assert_eq!(sentinel, 0);
        assert_eq!(error.code, BR_V1_TRAP);
        assert!(error.message.contains("Blood trap"));
        assert_eq!(crate::encode(b"123").unwrap(), b"MTIz");
    }

    #[test]
    fn foreign_ids_and_invalid_configuration_are_refused() {
        assert_eq!(open(b"wrong").unwrap_err().code, BR_V1_CONFIG);
        let handle = open(b"").unwrap();
        close(handle).unwrap();
        let replacement = open(b"").unwrap();
        assert_ne!(replacement, handle);
        assert_eq!(query(handle, b"", &mut []).unwrap_err().code, BR_V1_HANDLE);
        assert_eq!(close(handle).unwrap_err().code, BR_V1_HANDLE);
        close(replacement).unwrap();
    }
}
