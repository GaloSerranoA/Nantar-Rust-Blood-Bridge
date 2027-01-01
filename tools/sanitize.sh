#!/bin/bash
# A C-only sanitizer misses Rust's atomic mutex operations. Instrument the
# target stdlib, Rust, native parsers, Blood callback, and C caller together.
set -euo pipefail
case "$1" in
    thread)  lane=tsan; cc_san=thread ;;
    address) lane=asan; cc_san=address,undefined ;;
    *) echo "Expected address or thread" >&2; exit 2 ;;
esac
kind=$1
target=x86_64-unknown-linux-gnu
out="$CARGO_TARGET_DIR/$lane"
archive="$out/$target/release/libnantar_rust_core.a"
flags=(--locked --release --target-dir "$out" --target "$target" -Zbuild-std)
# Only these two sanitizer builds opt into rustc's unstable instrumentation
# switches. No other toolchain, user config, or release artifact is changed.
sanitizer_cargo() {
    env RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Zsanitizer=$kind" \
        CC_x86_64_unknown_linux_gnu=clang CFLAGS_x86_64_unknown_linux_gnu="-fsanitize=$kind" \
        cargo "$@"
}
sanitizer_cargo build "${flags[@]}" -p nantar-rust-core --lib
sanitizer_cargo test "${flags[@]}" --workspace --tests

# Verify that neither the Rust engine nor embedded Blood provider was
# silently linked from the production (uninstrumented) lane.
llvm-nm -A --undefined-only "$archive" | awk -v marker="__${lane}_" '
    index($0, marker) {
        if (/:nantar_bridge-/) engine=1
        if (/:std-/) stdlib=1
        if (/:prelink\.o:/) provider=1
        if (/:ast_grep_core-/) ast=1
        if (/:nantar_rust_core\./) adapters=1
        if (/:icu_casemap-/) casing=1
        if (/:ryu_js-/) numbers=1
        if (/-parser\.o:/) parser=1
    }
    END {
        if (!engine || !stdlib || !provider || !ast || !adapters || !casing || !numbers || !parser) {
            print "missing sanitizer instrumentation:", "engine=" engine, "std=" stdlib, \
                "provider=" provider, "ast=" ast, "adapters=" adapters, "casing=" casing, \
                "numbers=" numbers, "parser=" parser
            exit 1
        }
    }'
clang -std=c11 -Wall -Wextra -Wpedantic -Werror -Iabi -O1 -g -fno-omit-frame-pointer \
    "-fsanitize=$cc_san" tests/host.c "$archive" -lpthread -ldl -lm -lgcc_s -lutil -lrt -lc \
    -o "$out/host"
"$out/host"
