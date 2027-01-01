"""Generate the two native bindings from the C11 interface, or check for drift."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
GENERATED = "// Generated from abi/bridge_abi.h by tools/bindings.py.\n"
SCALAR = {"uint32_t": "u32", "uint64_t": "u64", "int32_t": "i32"}
RUST = {
    **SCALAR, "const uint8_t *": "*const u8", "uint8_t *": "*mut u8",
    "uint64_t *": "*mut u64", "size_t": "usize",
    "const char *": "*const ::std::ffi::c_char", "BrV1Info *": "*mut $crate::BrV1Info",
}


def fields(node):
    return [(p["name"], p["type"]["qualType"]) for p in node.get("inner", [])]


def blood_args(params):
    args = []
    it = iter(params)
    for name, ty in it:
        if ty in ("const uint8_t *", "uint8_t *"):
            read = ty.startswith("const")
            pair = (name + ("_len" if read else "_cap"), "size_t")
            if next(it, None) != pair:
                raise ValueError(f"missing byte count {pair} for {name}")
            args.append(("" if read else "mut ") + f"{name}: [u8]")
        elif ty in ("uint64_t *", "BrV1Info *"):
            args.append(f"mut {name}: " + ("u64" if ty == "uint64_t *" else "BrV1Info"))
        else:
            args.append(f"{name}: {SCALAR[ty]}")
    return ", ".join(args)


def format_rs(source):
    return subprocess.run(["rustfmt", "--edition", "2024"], input=GENERATED + source,
                          text=True, stdout=subprocess.PIPE, check=True).stdout


def generate():
    ast = subprocess.run(
        ["clang", "-x", "c", "-std=c11", "-Wall", "-Werror", "-fsyntax-only",
         "-Xclang", "-ast-dump=json", str(ROOT / "abi/bridge_abi.h")],
        check=True, stdout=subprocess.PIPE,
    )
    constants, exports, imports, ops = [], [], [], []
    layout = None
    for node in json.loads(ast.stdout)["inner"]:
        name = node.get("name", "")
        if node["kind"] == "EnumDecl":
            for c in node["inner"]:
                key = c["name"]
                if key.startswith("BR_V1_"):
                    value = int(c["inner"][0]["value"])
                    ty = "u32" if key == "BR_V1_VERSION" else "u64" if value > 0 else "i32"
                    constants.append(f"pub const {key}: {ty} = {value}")
        elif node["kind"] == "RecordDecl" and name == "BrV1Info":
            layout = "".join(f"    pub {key}: {SCALAR[ty]},\n" for key, ty in fields(node))
        elif node["kind"] == "FunctionDecl" and name.startswith(("br_", "brblood_")):
            params = fields(node)
            result = RUST[node["type"]["qualType"].split("(")[0].strip()]
            sig = ", ".join(f"{k}: {RUST[t]}" for k, t in params)
            signature = f"fn {name}({sig}) -> {result}"
            if not name.startswith("br_v1_"):
                imports.append(f"pub(super) {signature};")
                continue
            op = name.removeprefix("br_v1_")
            ops.append(f'    priv fn {op}({blood_args(params)}) -> {result} = "{name}"')
            args = ", ".join(k for k, _ in params)
            call = f"$crate::ffi_exports::{op}(&BRIDGE, {args})"
            exports.append(f"""
        /// # Safety
        /// All ranges and outputs must satisfy the contract in bridge_abi.h.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" {signature} {{
            // SAFETY: forwards the caller's contract without changing any pointer or length.
            unsafe {{ {call} }}
        }}""")
    if not (constants and layout and exports and imports and ops):
        raise ValueError("incomplete bridge ABI")
    blood = "\n".join(constants) + "\n"
    yield "blood-provider/src/abi.blood", GENERATED + "namespace bridge_provider\n\n" + blood
    yield "blood-bridge/src/raw.blood", (
        GENERATED + "namespace rust_bridge\n\n" + blood +
        "\n@repr(C)\n@derive(Copy)\npub struct BrV1Info {\n" + layout +
        "}\n\npub shareable extern service Native {\n" + "\n".join(ops) + "\n}\n"
    )
    yield "rust-bridge/src/ffi_types.rs", format_rs(
        ";\n".join(constants) + ";\n\n#[repr(C)]\n#[derive(Debug, Default, Clone, Copy)]\n"
        "pub struct BrV1Info {\n" + layout + "}\n"
    )
    yield "rust-bridge/src/ffi_api.rs", format_rs("""
/// Export one versioned C interface for all adapters selected by the host.
#[macro_export]
macro_rules! export_bridge {
    ($adapters:expr) => {
        static BRIDGE: $crate::Registry = $crate::Registry::new($adapters);
""" + "\n".join(exports) + "\n    };\n}\n")
    yield "rust-host/src/ffi_raw.rs", format_rs(
        'unsafe extern "C" {\n' + "\n".join(imports) + "\n}\n"
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    check = parser.parse_args().check
    changed = []
    for path, data in generate():
        target = ROOT / path
        if not target.is_file() or target.read_text() != data:
            changed.append(path)
            if not check:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(data)
    if check and changed:
        sys.exit("stale ABI bindings: " + ", ".join(changed))


if __name__ == "__main__":
    main()
