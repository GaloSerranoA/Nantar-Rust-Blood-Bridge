# Nantar Rust–Blood Bridge · Structure

**Creator: NANTAR-AI** · [Getting started](README.md) · [Changelog](CHANGELOG.md) · [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)

## Follow a call

The direction of a call determines which language owns the implementation.
Both paths use [`abi/bridge_abi.h`](abi/bridge_abi.h). Rust and Blood never
need to agree on the internal representation of a string, vector or object.

```text
Blood application                           Rust application
  rust_bridge.call / Engine                   nantar_blood_host::encode / Encoder
             │                                             │
             ▼                                             ▼
        br_v1_*                                     br_blood_v1_*
             │                                             │
             ▼                                             ▼
  Rust registry → selected adapter            Blood provider → Base64 encoder
```

The CLI exercises both paths. For `blood-base64`, the Rust adapter calls
`nantar_blood_host::encode`, so the chain is **Blood → Rust → Blood**. For
`rust-ast` and `js-compat` the selected Rust adapter computes the answer itself.

Nantar-Blood-Anything's optional `rust-bridge` CLI and MCP integration is
different: it launches `rust-blood` from `PATH` and reads its JSON output.
Neither SDK needs Nantar-Blood-Anything to run.

## Source map

| Location | Responsibility |
| --- | --- |
| [`src/main.blood`](src/main.blood) · [`src/benchmark.blood`](src/benchmark.blood) | Parse CLI arguments, bound stdin, emit raw or JSON results and time repeatable queries on one engine. |
| [`blood-bridge/src/bridge.blood`](blood-bridge/src/bridge.blood) | Blood client: validate ABI information, discover adapters, manage a linear `Engine` and retry short writes. |
| [`rust-bridge/src/lib.rs`](rust-bridge/src/lib.rs) | Reusable Rust SDK: `Adapter`, `Engine`, typed errors and the `export_bridge!` entry point. No application adapters are selected here. |
| [`ffi_exports.rs`](rust-bridge/src/ffi_exports.rs) · [`registry.rs`](rust-bridge/src/registry.rs) | Validate raw ranges, contain panics, hold thread-local errors and manage sessions, concurrency and pending results. |
| [`rust-core/src/lib.rs`](rust-core/src/lib.rs) | Application-specific adapter table. [Rust AST search](rust-core/src/rust_ast.rs) uses AST-Grep and tree-sitter-rust. [JavaScript operations](rust-core/src/javascript.rs) use ICU4X case mapping, count UTF-16 units, trim ECMAScript whitespace and format numbers with Ryū JS. |
| [`rust-host/src/lib.rs`](rust-host/src/lib.rs) · [`ffi_imports.rs`](rust-host/src/ffi_imports.rs) | Safe Rust calls into Blood. Convert traps, status codes and returned lengths into Rust results. |
| [`rust-host/examples/label.rs`](rust-host/examples/label.rs) | The release demo. Rust formats the label; the optional `--base64` flag calls the Blood encoder. |
| [`blood-provider/src/exports.blood`](blood-provider/src/exports.blood) | Blood exports for one-shot and streaming Base64. Stream state holds the alphabet, partial input and completion flag. |
| [`tests/sdk/`](tests/sdk/) · [`tests/installed.py`](tests/installed.py) | A separate application registers `stream-url` without modifying the example CLI's adapter table. |

## Build and link

1. [`Cargo.toml`](Cargo.toml) defines the three Rust crates.
   [`workspace.blood`](workspace.blood) selects the application, client and
   provider packages. [`package.blood`](package.blood) supplies the application's
   native link settings and the explicit FFI grant.
2. The [Rust host build script](rust-host/build.rs) invokes Blood for
   `bridge_provider`. It produces `libnantar_blood_v1.a` and `provider.h` in
   Cargo's `OUT_DIR`, checks the header against the C ABI with Clang and links
   the archive. The runtime symbols use the prefix `brblood_v1`. This build
   requires the Cargo host and target to match.
3. `nantar-rust-core` combines the Rust SDK, selected adapters and Blood host.
   It emits a Rust `rlib`, a static archive and a shared library.
   `make native` links only `libnantar_rust_core.a` into `native/` so the Blood
   linker cannot accidentally select the shared library.
4. `make build` links the Blood application as `bin/rust-blood`.
   `make provider` separately produces `bin/libnantar_blood_v1.so` and
   `bin/provider.h` for native consumers. `make all` builds both.

The [Makefile](Makefile) follows `CARGO_TARGET_DIR` or queries Cargo metadata
for the effective target directory (normally `target/`). Only the three
workspace crates use local source. The remaining Rust dependencies come from
crates.io and are pinned in [Cargo.lock](Cargo.lock). The host and bridge SDKs
do not pull the CLI adapters into a consuming Rust application.

`bin/`, `native/` and `dist/` are generated. The installed SDK is a link to
the source directory, not a second tree. `make source-zip` archives the Git
tree rather than the commit, so no commit ID is embedded in the ZIP comment.

## ABI v1: ownership and retries

- **Memory.** Callers lend byte ranges for one call and own the output buffer.
  A null pointer with length zero is empty. Nonempty ranges must remain live.
  Writable outputs must be aligned and disjoint from each other and the input.
  Lengths are byte counts, not NUL-terminated strings.
- **Limits.** `BrV1Info` is 24 bytes. The contract allows 64 MiB input and
  128 MiB output per call. The Rust error buffer holds at most 1,024 bytes
  and truncates only at a UTF-8 character boundary.
- **Handles.** A handle is a library-local integer ID, not a pointer. Different
  sessions can run concurrently. A conflicting operation on a busy session
  returns `BR_V1_BUSY`; a closed or unknown ID returns `BR_V1_HANDLE`.
- **Blood calling Rust.** On `BR_V1_SMALL` the output remains untouched and
  `written` reports the required capacity. The Rust registry retains the
  completed result. Retry the same input with enough space, or call
  `Engine.discard` before changing the input. A different request otherwise
  returns `BR_V1_PENDING`. Discard does not undo the original operation.
- **Rust calling Blood.** The streaming encoder checks capacity *before*
  advancing state. Retry `Write::Required` with a larger buffer. `finish`
  emits the last partial group; further updates return `BR_V1_STATE`. Use
  `close` to observe cleanup errors; `Drop` provides best-effort cleanup.
- **Failures.** Read `br_v1_last_error` on the same OS thread before the next
  bridge operation. In the other direction, check `brblood_v1_last_trap_code`
  immediately after every Blood export, even when it returned zero. The safe
  wrappers perform these checks. Rust adapter panics require unwinding and
  are translated to `BR_V1_PANIC` rather than crossing the C boundary.

## Adding an operation

**Expose Rust to Blood.** Implement `open(config: &[u8]) -> Result<Box<dyn Engine>>`
using the SDK's `Result`. A `Send` closure implementing `FnMut(&[u8]) -> Result<Vec<u8>>`
also works as an engine. Give the adapter a unique name and register it in
[`ADAPTERS`](rust-core/src/lib.rs), or export your own table once with
`export_bridge!` in a separate library. Adding a named adapter does not change
the C ABI. Update the [CLI inventory assertions](tests/integration.py) when
changing the example application's table.

**Expose Blood to Rust.** Add a `br_blood_v1_*` export to the
[Blood provider](blood-provider/src/exports.blood) and declare its native
signature in the [C header](abi/bridge_abi.h). Regenerate the bindings, check
traps and lengths in [`ffi_imports.rs`](rust-host/src/ffi_imports.rs), then
expose a safe function in [`lib.rs`](rust-host/src/lib.rs). Keep existing v1
signatures compatible. Test the export from Rust and from the
[C provider host](tests/provider.c).

After a header change, `make generate` uses [Clang and the generator](tools/bindings.py)
to rewrite these five files. `make bindings` checks for drift without rewriting them.

| Generated file | Contents |
| --- | --- |
| [`rust-bridge/src/ffi_types.rs`](rust-bridge/src/ffi_types.rs) | Status codes, limits and `BrV1Info` |
| [`rust-bridge/src/ffi_api.rs`](rust-bridge/src/ffi_api.rs) | Rust export macro for `br_v1_*` |
| [`rust-host/src/ffi_raw.rs`](rust-host/src/ffi_raw.rs) | Rust imports for provider exports and runtime traps |
| [`blood-bridge/src/raw.blood`](blood-bridge/src/raw.blood) | Blood constants, layout and sealed native operations |
| [`blood-provider/src/abi.blood`](blood-provider/src/abi.blood) | Constants for the Blood provider |

## Toolchain and verification

| Boundary | Checks |
| --- | --- |
| Rust registry and raw calls | [ABI contract tests](rust-bridge/tests/ffi_contract.rs), `make miri` |
| Provider state and retries | [Streaming tests](rust-host/tests/streaming.rs), [Blood round trips](src/roundtrip_tests.blood) |
| Native ABI and linked code | [C host](tests/host.c), [provider host](tests/provider.c), `make test-c` and [sanitizer builds](tools/sanitize.sh) |
| User-facing behavior | [CLI tests](tests/integration.py), `make test-installed` |
| Call costs | [Direct Rust vs C ABI](rust-core/examples/ffi_bench.rs) and `rust-blood --bench`; setup and CLI I/O are outside the timed loop |

`make miri` uses the installed `cargo miri` with the pinned Rust 1.100.1.
For recovery, `make install-miri` runs the [source installer](tools/install-miri.sh).
It requires rustup, matching `rust-src` and `rustc-dev` components, a writable
toolchain directory, native build tools, `patch`, `tar`, `xz` and `sha256sum`.
It reads `$HOME/Downloads/rustc-1.100.1-src.tar.xz` or downloads the official
archive with `curl` if missing. Override the archive with `MIRI_SOURCE_ARCHIVE`
and the build/cache location with `MIRI_BUILD_DIR` (default: `miri-1.100.1`
under Cargo home). Keep this directory after installation: it holds the Miri
sysroot. Offline installation needs both the archive and cached build crates.

The installer checks the archive hash and compiler commit, applies a
[launcher-only patch](tools/miri-stable.patch) and runs the upstream Cargo
integration tests. The interpreter is unmodified; no nightly installation or
global `RUSTC_BOOTSTRAP` is needed.
