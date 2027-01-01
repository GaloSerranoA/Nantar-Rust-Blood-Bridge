#![deny(unsafe_code)]

mod javascript;
mod rust_ast;

use nantar_bridge::{Adapter, Engine, Error, Result};

fn blood_callback(config: &[u8]) -> Result<Box<dyn Engine>> {
    if !config.is_empty() {
        return Err(Error::config("blood-base64 takes no configuration"));
    }
    Ok(Box::new(nantar_blood_host::encode))
}

// Choose the projects for one application here, not in the ABI runtime.
pub static ADAPTERS: &[Adapter] = &[
    Adapter {
        name: "rust-ast",
        description: "AST-Grep: Rust functions by default, kind:NAME or a Rust pattern",
        open: rust_ast::open,
    },
    Adapter {
        name: "js-compat",
        description: "JavaScript: upper, lower, trim, length (UTF-16) or number",
        open: javascript::open,
    },
    Adapter {
        name: "blood-base64",
        description: "Blood callback: encode binary input as RFC 4648 Base64",
        open: blood_callback,
    },
];

nantar_bridge::export_bridge!(ADAPTERS);
