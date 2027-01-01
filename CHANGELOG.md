# Changelog

**Nantar Rust–Blood Bridge** · Created by **NANTAR-AI** · [README](README.md) · [Structure](STRUCTURE.md)

## Unreleased

The Rust crates and the Blood client and provider packages declare `1.0.0`.
The native interface is **ABI v1**. These are local development milestones,
not a published release or a Git tag.

### 2027-01-01 · Standalone builds and source exports

- Switched the Rust parser to the published AST-Grep 0.51.2 crates. The
  JavaScript adapter now implements all five operations in this workspace.
  Neither adapter needs another project checkout.
- Enabled first builds with an empty Cargo cache. Make follows Cargo's
  configuration, and the Miri installer no longer assumes a storage layout.
- Added `make source-zip` for a history-free source archive with a checksum.
  The external SDK test also runs from an extracted archive.

### 2027-01-01 · Documentation and licensing

- Added Rust-to-Blood and Blood-to-Rust examples, a guide to the installed
  SDK, a source map and instructions for extending the bridge.
- Credited **NANTAR-AI** as creator. The original project code and documentation
  are dual-licensed under [MIT](LICENSE-MIT) **or** [Apache-2.0](LICENSE-APACHE),
  at the user's option. All three Rust crates inherit `MIT OR Apache-2.0`,
  the author and the workspace README.

### 2027-01-01 · Miri on the pinned compiler

- Added `make install-miri` to build Miri from the Rust 1.100.1 release source.
  The installer verifies the archive and compiler revision before building.
- Updated the Miri launcher to pass its private compiler options on stable
  Rust. Host and target feature probes now agree without enabling nightly
  features globally.
- Added `make miri` for the pure Rust SDK and included it in `make sanitize`.
  Linked Rust, Blood and C code remains covered by native sanitizers.

### 2027-01-01 · Measurements and stress tests

- Added `rust-blood --bench` and JSON benchmark reports for repeated queries
  on a single handle. `make bench` also compares direct Rust calls with the
  C ABI using the same adapter and input.
- Extended threaded tests and instrumentation to the production Rust parser,
  JavaScript compatibility adapter and Blood callback.

### 2027-01-01 · Reusable local SDK

- Added a stable SDK link alongside the installed executable, avoiding spaces
  in local Blood dependency addresses without duplicating the source tree.
- Added `make test-installed`. A separate consumer registers a streaming
  URL-safe Base64 adapter and tests output retries, FFI permissions and
  linear handle ownership.

### 2027-01-01 · Bidirectional bridge

- Introduced the [versioned C ABI](abi/bridge_abi.h), generated bindings,
  Rust adapter registry and Blood client. Handles are opaque IDs. Retrying
  a short output buffer does not repeat a completed mutation.
- Added the Rust host and native Blood provider for one-shot and streaming
  Base64, with checked trap and error handling.
- Added `rust-blood` with `rust-ast`, `js-compat` and `blood-base64` adapters,
  raw byte output and versioned JSON responses.
