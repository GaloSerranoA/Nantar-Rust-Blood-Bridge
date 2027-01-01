#!/usr/bin/env bash
# Rust ships Miri's source, but not its rustup component, for this release.
set -euo pipefail
export RUSTUP_AUTO_INSTALL=0
version=1.100.1
host=x86_64-unknown-linux-gnu
release="rustc-$version-src"
sha256=0478d9d8c0e462dfc51bc277c77dab80de8f93d83a39ad8f258bf92e6678a5ad
patch_file="$(realpath "$(dirname "$0")/miri-stable.patch")"
lane="${MIRI_BUILD_DIR:-${CARGO_HOME:-$HOME/.cargo}/miri-$version}"
archive="${MIRI_SOURCE_ARCHIVE:-$HOME/Downloads/$release.tar.xz}"
root="$(rustc "+$version" --print sysroot)"

miri_install_error() { echo "install-miri: $*" >&2; exit 1; }
compiler="$(rustc "+$version" -vV)"
if ! grep -Fxq "release: $version" <<<"$compiler" || ! grep -Fxq "host: $host" <<<"$compiler"; then
    miri_install_error "expected the pinned $version-$host toolchain"
fi
components="$(rustup component list --toolchain "$version" --installed)"
for component in rust-src "rustc-dev-$host"; do
    grep -Fxq "$component" <<<"$components" || miri_install_error "missing $component for Rust $version"
done

mkdir -p "$lane/tmp"
lane="$(realpath "$lane")"
stage="$(mktemp -d "$lane/tmp/install.XXXXXXXX")"
link_dir=
cleanup() {
    if [[ -n "$link_dir" ]]; then
        if [[ -L "$link_dir/stage" ]]; then unlink "$link_dir/stage"; fi
        rmdir "$link_dir"
    fi
    rm -r -- "$stage"
}
trap cleanup EXIT
# The bundled libffi makefiles require a path without spaces. Only the
# symlink is temporary outside the selected storage directory.
short_stage="$stage"
if [[ "$stage" =~ [[:space:]] ]]; then
    link_dir="$(mktemp -d /tmp/rust-blood-miri.XXXXXXXX)"
    short_stage="$link_dir/stage"
    ln -sT "$stage" "$short_stage"
fi
export TMPDIR="$short_stage/tmp"
mkdir -p "$TMPDIR"
# Only the installed binaries, verified source and Miri sysroot need to persist.
export CARGO_TARGET_DIR="$short_stage/build"

if [[ ! -f "$archive" ]]; then
    url="https://static.rust-lang.org/dist/2026-11-27/$release.tar.xz"
    [[ ${CARGO_NET_OFFLINE:-false} != true ]] || miri_install_error "missing $archive (source: $url)"
    mkdir -p "$(dirname "$archive")"
    curl --fail --location --show-error --silent --remove-on-error "$url" -o "$stage/$release.tar.xz"
    echo "$sha256  $stage/$release.tar.xz" | sha256sum --check --strict
    mv -nT "$stage/$release.tar.xz" "$archive"
fi
echo "$sha256  $archive" | sha256sum --check --strict
tar -xJf "$archive" --no-same-owner --no-same-permissions -C "$stage" \
    "$release"/{src/tools/miri,version,git-commit-hash,LICENSE-MIT,LICENSE-APACHE,COPYRIGHT,LICENSES,license-metadata.json}
[[ "$(rustc "+$version" -V)" == "rustc $(<"$stage/$release/version")" ]] ||
    miri_install_error "source version differs from rustc"
commit="$(sed -n 's/^commit-hash: //p' <<<"$compiler")"
[[ -n "$commit" && "$commit" == "$(<"$stage/$release/git-commit-hash")" ]] ||
    miri_install_error "source commit differs from rustc"
patch --batch --fuzz=0 --no-backup-if-mismatch -p1 -d "$stage/$release/src/tools/miri" -i "$patch_file"
if [[ -e "$lane/$release" ]]; then
    diff -qr "$stage/$release" "$lane/$release" || miri_install_error "existing $release source differs"
else
    mv -T "$stage/$release" "$lane/$release"
fi

# Use Miri's own install layout. Never change the rustup proxies or the
# compiler's flags for ordinary packages. Keep the interpreter unmodified.
(
    cd "$lane/$release/src/tools/miri"
    export NANTAR_MIRI_CACHE="$lane/sysroot" GIT_ALLOW_PROTOCOL=file
    export RUSTC_BOOTSTRAP=miri
    export CARGO_ENCODED_RUSTFLAGS="-Lnative=$root/lib"$'\x1f'"-Clink-arg=-Wl,-rpath,\$ORIGIN/../lib:\$ORIGIN/../lib/rustlib/$host/lib"
    for package in . cargo-miri; do
        cargo "+$version" install --locked --path "$package" --root "$root"
    done
)

cargo "+$version" miri --version
cargo "+$version" miri setup --print-sysroot

# Exercise upstream's build probes, proc macros, integration tests and doctests
# through the installed cargo subcommand, with no build-time flags inherited.
cd "$lane/$release/src/tools/miri/test-cargo-miri"
CARGO_TARGET_DIR="$short_stage/qualification" cargo "+$version" miri test --locked
