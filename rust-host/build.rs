use std::env;
use std::path::PathBuf;
use std::process::Command;

fn checked(command: &mut Command) {
    let status = command
        .status()
        .expect("could not start the native build tool");
    assert!(status.success(), "{command:?} exited with {status}");
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let header = out.join("provider.h");
    let abi = root.join("abi/bridge_abi.h");
    assert_eq!(
        env::var("HOST"),
        env::var("TARGET"),
        "build the Blood provider for the native host"
    );
    for path in [
        "blood-provider",
        "workspace.blood",
        "package.blood",
        "abi/bridge_abi.h",
    ] {
        println!("cargo:rerun-if-changed=../{path}");
    }
    for key in ["BLOOD_CPU", "BLOOD_CC", "CARGO_CFG_SANITIZE"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let sanitizer = match env::var("CARGO_CFG_SANITIZE").as_deref() {
        Ok("thread") => Some("--tsan"),
        Ok("address") => Some("--asan"),
        Ok(other) if !other.is_empty() => panic!("unsupported Blood sanitizer: {other}"),
        _ => None,
    };
    checked(
        Command::new("blood")
            .current_dir(&root)
            .args([
                "--frozen",
                "build",
                "bridge_provider",
                "--emit",
                "staticlib",
                "--rt-prefix",
                "brblood_v1",
                "--emit-header",
            ])
            .arg(&header)
            .arg("-o")
            .arg(out.join("libnantar_blood_v1.a"))
            .args(sanitizer),
    );
    // Read both declarations in the same translation unit. Wrong constness, widths
    // or argument order are compile errors even if the symbol name would link.
    checked(
        Command::new("clang")
            .args([
                "-x",
                "c",
                "-std=c11",
                "-Werror",
                "-fsyntax-only",
                "-include",
            ])
            .arg(&abi)
            .arg(&header),
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=nantar_blood_v1");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // Blood 0.0.28's --rt-prefix prelink renumbers ELF symbols and leaves
        // .llvm_addrsig without its symbol-table link. Discard this stale
        // optional index so safe ICF treats every address as significant.
        let mut objcopy = Command::new("llvm-objcopy");
        objcopy.arg("--remove-section=.llvm_addrsig");
        if sanitizer == Some("--asan") {
            // --rt-prefix also localizes ASan's shared COMMON registration
            // flag. Restore LLVM's GLOBAL HIDDEN binding: all objects in this
            // image must register their globals with ASan exactly once.
            objcopy.arg("--globalize-symbol=___asan_globals_registered");
        }
        checked(objcopy.arg(out.join("libnantar_blood_v1.a")));
        for name in ["pthread", "dl", "m"] {
            println!("cargo:rustc-link-lib={name}");
        }
    }
}
