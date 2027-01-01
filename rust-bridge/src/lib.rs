#![deny(unsafe_code)]

#[cfg(not(panic = "unwind"))]
compile_error!("the Rust/Blood ABI requires panic=unwind to contain adapter panics");

#[allow(unsafe_code)]
mod ffi_api;
#[doc(hidden)]
#[allow(unsafe_code)]
pub mod ffi_exports;
mod ffi_types;
mod registry;

pub use ffi_types::*;
pub use registry::Registry;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    pub code: i32,
    pub message: String,
}

impl Error {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self::new(BR_V1_CONFIG, message)
    }

    pub fn input(message: impl Into<String>) -> Self {
        Self::new(BR_V1_INPUT, message)
    }

    pub fn limit() -> Self {
        Self::new(BR_V1_LIMIT, "bridge size limit exceeded")
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} (bridge status {})", self.message, self.code)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// One safe, mutable instance per handle. No FFI types enter adapter code.
pub trait Engine: Send {
    fn query(&mut self, input: &[u8]) -> Result<Vec<u8>>;
}

impl<F> Engine for F
where
    F: FnMut(&[u8]) -> Result<Vec<u8>> + Send,
{
    fn query(&mut self, input: &[u8]) -> Result<Vec<u8>> {
        self(input)
    }
}

pub struct Adapter {
    pub name: &'static str,
    pub description: &'static str,
    pub open: fn(config: &[u8]) -> Result<Box<dyn Engine>>,
}
