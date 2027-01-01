<h1 align="center">
  <img src="assets/bridge.svg" width="100%" alt="Nantar Rust–Blood Bridge" />
</h1>

<p align="center">
  <strong>Call Blood from Rust or Rust from Blood without rewriting your application.</strong><br />
  <sub>By <strong>NANTAR-AI</strong> · Linux x86-64 · C ABI v1 · <a href="LICENSE-MIT">MIT</a> or <a href="LICENSE-APACHE">Apache-2.0</a></sub>
</p>

<p align="center">
  <a href="#quick-start">Quick&nbsp;start</a>&emsp;
  <a href="#call-blood-from-rust">Rust&nbsp;→&nbsp;Blood</a>&emsp;
  <a href="#call-rust-from-blood">Blood&nbsp;→&nbsp;Rust</a>&emsp;
  <a href="#cli">CLI</a>&emsp;
  <a href="STRUCTURE.md">Structure</a>&emsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

## Quick start

Cargo runs the Blood compiler at build time and links the resulting native
code into your Rust executable. **Both languages run in one process.** The
static build needs neither the compiler nor a CLI subprocess at runtime.

With [Rust 1.100.1](rust-toolchain.toml) and [Blood 0.0.28](workspace.blood)
on your `PATH`, run this from the project root:

```bash
make build
bin/rust-blood --list

printf 'hello' |
  bin/rust-blood blood-base64
```

The last command prints `aGVsbG8=`. It exercises both directions: the Blood
CLI calls a Rust adapter, which sends the bytes to the Blood Base64 encoder.

<details markdown="1">
<summary><strong>Build requirements and offline setup</strong></summary>

Build natively on **x86-64 Linux** with Cargo, rustfmt, GNU Make, Bash,
Python 3.10+, a C compiler, Clang, LLVM's `llvm-objcopy` and a native linker.

A fresh checkout or extracted source ZIP is enough. The Blood packages are
included. Cargo downloads public crates pinned in [Cargo.lock](Cargo.lock)
on the first build. No sibling checkouts or prefilled caches are required.

To prepare for offline builds, run `cargo fetch --locked` while connected,
then `CARGO_NET_OFFLINE=true make build`. Make follows Cargo's cache and
target directory settings. Set `CARGO_HOME` or `CARGO_TARGET_DIR` to override
them. Local `.cargo/config.toml` and `Makefile.local` files are optional and
excluded from the public export.

</details>

## Call Blood from Rust

The [host crate](rust-host/src/lib.rs) gives your existing Rust application
a safe API for the included Blood provider. It supports both one-shot and
streaming Base64.

**1. Install the SDK.** Run `make install` in the bridge repository. It links
the CLI to `~/.local/bin/rust-blood` and the SDK to
`~/.local/share/nantar-rust-blood-bridge`. Keep the checkout in place.

**2. Add the host crate.** From your existing Rust package:

```bash
cargo add --path "$HOME/.local/share/nantar-rust-blood-bridge/rust-host"
```

**3. Call the Blood encoder.** This is a complete Rust example:

```rust
fn main() {
    let encoded = nantar_blood_host::encode(b"hello").expect("Blood encoding failed");
    assert_eq!(encoded.as_slice(), b"aGVsbG8=");
}
```

For library-only use, skip installation and point `--path` directly at
`rust-host/`. Cargo uses your application's target directory. The CLI adapters
are not part of this dependency.

For streams, see [`Encoder::new`, `update`, `finish` and `close`](rust-host/tests/streaming.rs).
To call your own Blood function, [export it and add a Rust binding](STRUCTURE.md#adding-an-operation).
The bridge does not automatically expose every function in a `.blood` file.

## Call Rust from Blood

Register a Rust adapter with [`nantar-bridge`](rust-bridge/src/lib.rs).
The [Blood client](blood-bridge/src/bridge.blood) handles buffers and retries.
The [application manifest](package.blood) links the Rust archive and grants
`allow_ffi: true` to `rust_bridge`.

With that manifest, this alternative to [the CLI entry point](src/main.blood)
prints `RUST + BLOOD`:

```blood
namespace bridge_app

pub fn main() -> u8 fails { std.sys.IoError, rust_bridge.Error } {
    provide { std.sys.SystemStdio, rust_bridge.Native } {
        let result = rust_bridge.call("js-compat", "upper", "Rust + Blood")?
        std.sys.Stdio.write_out(result)?
        0
    }
}
```

For repeated calls, keep a `rust_bridge.Engine` and close it on both success
and failure. Keep Rust's `panic = "unwind"` so the bridge can contain adapter
panics.

See the standalone example: [Rust adapter](tests/sdk/bridge.rs) →
[Blood caller](tests/sdk/main.blood) → [build and link steps](tests/installed.py).

## CLI

`rust-blood [--json] [--list | [--bench] ADAPTER [CONFIG]]`

| Adapter | Configuration | Result |
| --- | --- | --- |
| [`rust-ast`](rust-core/src/rust_ast.rs) | Omit for functions, use `kind:NAME`, or pass a Rust pattern | JSON matches with byte ranges in Rust source |
| [`js-compat`](rust-core/src/javascript.rs) | `upper`, `lower`, `trim`, `length` or `number` | JavaScript semantics on UTF-8 text; length counts UTF-16 units |
| [`blood-base64`](blood-provider/src/exports.blood) | None | Standard padded Base64 of arbitrary bytes |

```bash
printf 'fn main() { run(42); }' | bin/rust-blood rust-ast 'run($N)'
printf 'Rust + Blood' | bin/rust-blood js-compat upper
printf 'Rust + Blood' | bin/rust-blood --json js-compat upper
```

The first query matches `run(42)`. Single quotes protect `$N` from shell
expansion. The second writes `RUST + BLOOD` without a trailing newline.

<details markdown="1">
<summary><strong>JSON example, byte limits and exit status</strong></summary>

The third command returns:

```json
{
  "schema": "rust-blood/query@1",
  "abi": 1,
  "adapter": "js-compat",
  "input_bytes": 12,
  "output_bytes": 12,
  "encoding": "utf-8",
  "output": "RUST + BLOOD"
}
```

- Queries read stdin and write the exact result bytes by default.
  With `--json`, valid UTF-8 output is text; other bytes are Base64.
- Use `--json --list` for the `rust-blood/adapters@1` inventory and limits:
  **64 MiB input** and **128 MiB output** per call.
- In AST matches, lines start at 1. Byte columns and offsets start at 0;
  the end offset is exclusive.
- Usage and bridge errors go to stderr with exit status `2`.
- `--bench` repeats a deterministic query on one handle. `--json --bench`
  returns a benchmark report instead of a query response.

</details>

## Verify and measure

| Command | What it checks |
| --- | --- |
| `make check` | Generated bindings, formatting, Clippy, Blood check and lint |
| `make test` | Native Rust and Blood tests, C hosts, 128 callback seeds and CLI comparisons with Python and Node.js |
| `make test-installed` | After installation, a separate consumer checks FFI permissions, handle ownership and streaming output |
| `make miri` | The pure Rust SDK under Miri |
| `make sanitize` | Miri plus native address, thread and undefined-behavior sanitizers |
| `make bench` | Direct Rust calls versus C ABI calls, then repeated linked queries from Blood |

<details markdown="1">
<summary><strong>Test tools and source exports</strong></summary>

`make test` also uses Clippy, a C++ compiler and Node.js. Node.js provides
independent reference results; the bridge does not need it at runtime.

`make test-installed` uses a local Git dependency so Blood enforces the
external package's FFI grant. From a source ZIP it uses your configured Git
identity to snapshot the Blood client in a disposable repository. It does
not initialize Git in the SDK.

Miri is built from the matching Rust release source rather than installed
as a stable rustup component. See the [toolchain notes](STRUCTURE.md#toolchain-and-verification)
for `make install-miri`. Native sanitizers cover the linked Blood provider
and require `rust-src`, `llvm-nm` and the Clang sanitizer runtimes.

From the Git repository, run `make source-zip` to write
`dist/Nantar-Rust-Blood-Bridge-source.zip` and its SHA-256 checksum.
Override `DIST_DIR` to choose another directory. The archive contains the
committed source tree, not Git history, local configuration or build products.

</details>

## License

Copyright © 2027 **NANTAR-AI**. Choose either the [MIT License](LICENSE-MIT)
or the [Apache License, Version 2.0](LICENSE-APACHE) for the original code and
documentation. The Apache option includes the express patent grant and
conditions in Section 3. Third-party dependencies and toolchains retain
their own licenses.

SPDX-License-Identifier: MIT OR Apache-2.0
