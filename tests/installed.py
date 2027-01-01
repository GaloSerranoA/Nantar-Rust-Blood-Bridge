"""Compile an independent application using the installed Rust and Blood SDKs."""
import base64
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SDK = Path(sys.argv[1]).absolute()
TARGET = Path(os.environ["CARGO_TARGET_DIR"])


def expect_refusal(project, env, args, reason):
    proc = subprocess.run(["blood", *args], cwd=project, env=env, text=True,
                          capture_output=True, timeout=30)
    log = proc.stdout + proc.stderr
    if proc.returncode != 1 or reason not in log:
        sys.exit(f"expected {reason}, got exit {proc.returncode}: {log[:500]}")
    print(f"Verified refusal: {reason}", flush=True)


def package_source(work):
    """Resolve a genuine external Blood package, even for a source archive."""
    git = ["git", "-C", SDK]
    if (SDK / ".git").exists():
        sha = subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip()
        subprocess.run([*git, "diff", "--exit-code", "HEAD", "--", "blood-bridge"], check=True)
        return SDK, sha

    # A .Path workspace member would bypass Blood's external FFI permission
    # check. Snapshot only the installed Blood package in a disposable bare
    # repository. Never initialize Git or write an index in the SDK itself.
    bare = work / "package.git"
    subprocess.run(["git", "init", "--quiet", "--bare", bare], check=True)
    git += [f"--git-dir={bare}", f"--work-tree={SDK}"]
    subprocess.run([*git, "add", "--", "blood-bridge/package.blood",
                    "blood-bridge/src"], check=True)
    tree = subprocess.check_output([*git, "write-tree"], text=True).strip()
    sha = subprocess.check_output(
        [*git, "commit-tree", tree, "-m", "Test the installed Blood bridge package"],
        text=True).strip()
    subprocess.run([*git, "update-ref", "HEAD", sha], check=True)
    return bare, sha


def main():
    if not SDK.samefile(HERE.parent):
        sys.exit(f"SDK {SDK} does not point to this checkout; run make install")
    with (tempfile.TemporaryDirectory(prefix="consumer-", dir=TARGET / "verify") as tmp,
          tempfile.TemporaryDirectory(prefix="rust-blood-", dir="/tmp") as external):
        work = Path(tmp)
        # Blood rejects caches inside either the SDK or the consumer checkout.
        outside = Path(external)
        origin, sha = package_source(outside)
        # Blood 0.0.28 rejects whitespace in Git addresses. This link also
        # covers prefixes and target directories containing spaces.
        url = outside / "sdk"
        url.symlink_to(origin, target_is_directory=True)
        project, cache, output = work / "project", outside / "packages", work / "build"
        env = dict(os.environ, GIT_ALLOW_PROTOCOL="file", CARGO_TARGET_DIR=str(output),
                   BLOOD_PKG_CACHE=str(cache), BLOOD_OFFLINE="1")
        (project / "src").mkdir(parents=True)
        native = project / "native"
        native.mkdir()
        shutil.copyfile(HERE / "sdk/bridge.rs", project / "src/lib.rs")
        shutil.copyfile(HERE / "sdk/main.blood", project / "src/main.blood")
        (project / "Cargo.toml").write_text(f"""
# Keep the consumer independent even when Cargo's target/ is inside the SDK.
[workspace]

[package]
name = "consumer"
version = "1.0.0"
edition = "2024"
publish = false

[lib]
crate-type = ["staticlib"]

[dependencies]
nantar-bridge = {{ path = {json.dumps(str(SDK / "rust-bridge"))} }}
nantar-blood-host = {{ path = {json.dumps(str(SDK / "rust-host"))} }}
""")
        manifest = project / "package.blood"
        spec = f"""
Package {{
    name: "sdk_consumer"
    entry: "sdk_consumer.main"
    src: "src"
    caps: [.Stdio]
    deps: [Dep {{
        name: "rust_bridge"
        source: .Git {{ url: {json.dumps(str(url))}, rev: "{sha}", path: "blood-bridge" }}
        allow_ffi: true
    }}]
    ffi: Ffi {{
        symbols: []
        linux: Link {{
            lib_dirs: ["native"]
            libs: ["consumer", "pthread", "dl", "m", "gcc_s", "util", "rt", "c"]
        }}
    }}
}}
"""
        # Resolve this one local Git revision with a fresh cache. No network
        # protocols are allowed. The subsequent build is frozen and offline.
        resolver = dict(env, BLOOD_OFFLINE="0")
        manifest.write_text(spec.replace("allow_ffi: true", "allow_ffi: false"))
        expect_refusal(project, resolver, ["pkg", "lock"], "ungranted allow_ffi for rust_bridge")
        manifest.write_text(spec)
        subprocess.run(["blood", "pkg", "lock"], cwd=project, check=True, env=resolver)
        source = project / "src/main.blood"
        valid = source.read_text()
        close = "rust_bridge.Engine.close(move e)?"
        source.write_text(valid.replace(close, "let _ = rust_bridge.Native.engine_free(1)\n        " + close))
        expect_refusal(project, env, ["--frozen", "check"], "engine_free is sealed")
        source.write_text(valid.replace(close, ""))
        expect_refusal(project, env, ["--frozen", "check"], "linear_not_consumed")
        source.write_text(valid)
        subprocess.run(["blood", "--frozen", "check"], cwd=project, check=True, env=env)
        subprocess.run(["cargo", "build", "--offline", "--release"],
                       cwd=project, check=True, env=env)
        (native / "libconsumer.a").symlink_to(output / "release/libconsumer.a")
        subprocess.run(["blood", "--frozen", "build", "-o", "consumer"],
                       cwd=project, check=True, env=env)
        for n in [0, 1, 2, 3, 1020, 1021, 1022, 8192, 1048577]:
            data = (bytes(range(256)) * (n // 256 + 1))[:n]
            result = subprocess.run([project / "consumer"], cwd=work, input=data, env=env,
                                    capture_output=True, timeout=20, check=True)
            if result.stderr or result.stdout != base64.urlsafe_b64encode(data).rstrip(b"="):
                sys.exit(f"external SDK mismatch at {n} bytes: {result.stderr[:200]!r}")
        print(f"External Rust + Blood consumer at {sha}: custom adapter and streaming retry passed")


if __name__ == "__main__":
    main()
