#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod ffi_imports;
#[allow(unsafe_code)]
mod ffi_raw;

use nantar_bridge::{BR_V1_ABI, BR_V1_MAX_OUTPUT, Error, Result};
use std::num::NonZeroU64;

#[derive(Debug, PartialEq, Eq)]
pub enum Write {
    Complete(usize),
    Required(usize),
}

fn collect(mut f: impl FnMut(&mut [u8]) -> Result<Write>) -> Result<Vec<u8>> {
    let mut out = vec![0; 256];
    match f(&mut out)? {
        Write::Complete(written) => out.truncate(written),
        Write::Required(needed) => {
            if needed > BR_V1_MAX_OUTPUT as usize {
                return Err(Error::limit());
            }
            out.resize(needed, 0);
            if f(&mut out)? != Write::Complete(needed) {
                return Err(Error::new(BR_V1_ABI, "unstable Blood output length"));
            }
        }
    }
    Ok(out)
}

/// Stateless Blood callback. The Rust host never owns a Blood allocation.
pub fn encode(input: &[u8]) -> Result<Vec<u8>> {
    ffi_imports::check_version()?;
    collect(|out| ffi_imports::evaluate(input, out))
}

#[derive(Debug, Clone, Copy)]
pub enum Alphabet {
    Standard,
    StandardNoPad,
    Url,
    UrlNoPad,
}

#[derive(Debug)]
pub struct Encoder {
    // The provider uses shared (not thread-pinned) boxes. Rust's &mut self
    // additionally serializes updates and close across the safe boundary.
    handle: Option<NonZeroU64>,
}

impl Encoder {
    pub fn new(alphabet: Alphabet) -> Result<Self> {
        ffi_imports::check_version()?;
        let config = match alphabet {
            Alphabet::Standard => "standard",
            Alphabet::StandardNoPad => "standard-no-pad",
            Alphabet::Url => "url",
            Alphabet::UrlNoPad => "url-no-pad",
        };
        Ok(Self {
            handle: Some(ffi_imports::open(config.as_bytes())?),
        })
    }

    pub fn update_into(&mut self, input: &[u8], out: &mut [u8]) -> Result<Write> {
        ffi_imports::query(self.handle.unwrap(), input, out)
    }

    pub fn update(&mut self, input: &[u8]) -> Result<Vec<u8>> {
        collect(|out| self.update_into(input, out))
    }

    pub fn finish_into(&mut self, out: &mut [u8]) -> Result<Write> {
        ffi_imports::finish(self.handle.unwrap(), out)
    }

    pub fn finish(&mut self) -> Result<Vec<u8>> {
        collect(|out| self.finish_into(out))
    }

    pub fn close(mut self) -> Result<()> {
        ffi_imports::close(self.handle.take().unwrap())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = ffi_imports::close(handle);
        }
    }
}
