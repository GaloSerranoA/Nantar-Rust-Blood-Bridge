import base64
import json
from pathlib import Path
import random
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "bin/rust-blood"


def command(*args, data=b"", status=0):
    proc = subprocess.run([CLI, *args], input=data, capture_output=True, timeout=30)
    if proc.returncode != status:
        raise AssertionError((args, proc.returncode, proc.stdout[:256], proc.stderr[:512]))
    if status:
        if proc.stdout:
            raise AssertionError(f"partial failure output: {proc.stdout[:100]}")
        return proc.stderr
    if proc.stderr:
        raise AssertionError(proc.stderr[:512])
    return proc.stdout


class PublicInterface(unittest.TestCase):
    def test_adapter_inventory(self):
        output = command("--list")
        self.assertEqual(output, command())
        names = [line.split(b"\t")[0] for line in output.splitlines()]
        self.assertEqual(names, [b"rust-ast", b"js-compat", b"blood-base64"])
        inventory = json.loads(command("--json", "--list"))
        self.assertEqual(inventory, json.loads(command("--json")))
        self.assertEqual(inventory["schema"], "rust-blood/adapters@1")
        self.assertEqual(inventory["abi"], 1)
        self.assertEqual(inventory["max_input"], 64 * 1024 * 1024)
        self.assertEqual(inventory["max_output"], 128 * 1024 * 1024)
        self.assertEqual([item["name"].encode() for item in inventory["adapters"]], names)
        self.assertTrue(all(item["description"] for item in inventory["adapters"]))
        self.assertIn(output, command("--help"))

    def test_machine_output_preserves_exact_data(self):
        for args, data in [
            (["js-compat", "upper"], 'hëllo\x00" ß🌛\n'.encode()),
            (["rust-ast", "run($N)"], b"fn main() { run(10); }"),
            (["blood-base64"], bytes(range(256)) * 100),
            (["js-compat", "trim"], b" \n"),
        ]:
            raw = command(*args, data=data)
            self.assertEqual(json.loads(command("--json", *args, data=data)), {
                "schema": "rust-blood/query@1", "abi": 1, "adapter": args[0],
                "input_bytes": len(data), "output_bytes": len(raw),
                "encoding": "utf-8", "output": raw.decode()
            })

    def test_stdin_limit_distinguishes_exact_eof_from_truncation(self):
        limit = json.loads(command("--json", "--list"))["max_input"]
        data = b"a" * limit
        self.assertEqual(command("js-compat", "length", data=data), str(limit).encode())
        self.assertIn(f"stdin exceeds {limit} bytes".encode(),
                      command("js-compat", "length", data=data + b"x", status=2))

    def test_benchmark_times_actual_repeated_calls(self):
        for op, data in [("trim", b""), ("upper", b"Rust + Blood")]:
            expected = command("js-compat", op, data=data)
            report = json.loads(command("--json", "--bench", "js-compat", op, data=data))
            stats = report["stats"]
            self.assertEqual(report["name"], "js-compat")
            self.assertEqual(report["bytes_per_iter"], len(data))
            self.assertEqual(report["checksum"], len(expected) + (expected[0] if expected else 0))
            self.assertGreater(stats["samples"], 1)
            self.assertEqual(stats["samples"], len(report["batch_ns"]))
            self.assertGreater(stats["total_iters"], 0)
            self.assertGreater(stats["median_ns_per_iter"], 0)
        self.assertIn(b"Usage:", command("--bench", status=2))
        self.assertIn(b"UTF-8", command("--bench", "js-compat", "upper", data=b"\xff", status=2))

    def test_rust_ast_byte_offsets_and_patterns(self):
        source = '/*λ*/ fn first() { run(41); }\nfn second() { run(42); }\n'.encode()
        found = json.loads(command("rust-ast", data=source))
        self.assertEqual([x["name"] for x in found], ["first", "second"])
        self.assertEqual([x["line"] for x in found], [1, 2])
        self.assertEqual(found[0]["byte_column"], len("/*λ*/ ".encode()))
        patterns = json.loads(command("rust-ast", "run($N)", data=source))
        self.assertEqual([x["text"] for x in patterns], ["run(41)", "run(42)"])
        for match in found + patterns:
            self.assertEqual(match["text"].encode(), source[match["start"]:match["end"]])
        self.assertEqual(command("rust-ast", "kind:enum_item", data=source), b"[]")
        actual = (ROOT / "rust-bridge/src/registry.rs").read_bytes()
        live = json.loads(command("rust-ast", data=actual))
        self.assertTrue({"open", "query", "close"}.issubset({x["name"] for x in live}))

    def test_real_javascript_runtime_is_an_independent_oracle(self):
        oracle = """
const s = require('node:fs').readFileSync(0,'utf8');
const ops = {length:()=>String(s.length), upper:()=>s.toUpperCase(),
  lower:()=>s.toLowerCase(), trim:()=>s.trim(), number:()=>String(Number(s))};
process.stdout.write(ops[process.argv[1]]());
"""
        for mode, case in [
            ("upper", "Straße\x00Σς🙂" * 1024),
            ("lower", "ΟΣ ΑΣ İ"),
            ("lower", "ΟΣ\u0301 ΟΣ\u0301Α Σ\u00adΣ"),
            ("length", "🙂👩‍💻\x00"),
            ("trim", "\ufeff\u00a0 \nHello\x00 world\t\r"),
            ("trim", "\u2028\u0085not whitespace\u0085\u2029"),
            ("number", " \u00a00x10 "),
            ("number", "not an integer"),
            ("number", "-0"),
            ("number", "1e21"),
            ("number", "\ufeff \u3000"),
            ("number", "-2.e-10"),
            ("number", "5e-324"),
            ("number", "1.7976931348623157e308"),
            ("number", "+Infinity"),
            ("number", "-inf"),
            ("number", "0b111"),
            ("number", "0O127"),
            ("number", "-0x42"),
            ("number", "0x1_0"),
            ("number", "0x20000000000003"),
            ("number", "0x" + "f" * 256),
            ("number", "0x" + "f" * 2048 + "z"),
            ("length", ""),
        ]:
            data = case.encode()
            expected = subprocess.run(["node", "-e", oracle, mode], input=data, check=True,
                                      capture_output=True, timeout=10).stdout
            self.assertEqual(command("js-compat", mode, data=data), expected, (mode, case[:60]))

    def test_nested_callback_matches_python_on_arbitrary_bytes(self):
        rng = random.Random(84719)
        for n in [0, 1, 2, 3, 4, 191, 192, 193, 256, 4097, 1024 * 1024 + 1]:
            data = rng.randbytes(n)
            self.assertEqual(command("blood-base64", data=data), base64.b64encode(data))

    def test_errors_are_signaled_without_stdout(self):
        for args, data, message in [
                (["--json", "--unknown"], b"", b"Usage:"),
                (["--list", "extra"], b"", b"Usage:"),
                (["--json", "js-compat", "unknown"], b"", b"status -7"),
                (["unknown"], b"x", b"unknown adapter"),
                (["rust-ast", "kind:no_such_rust_kind"], b"fn foo() {}", b"invalid"),
                (["rust-ast"], b"\xff", b"UTF-8"),
                (["js-compat", "invalid"], b"", b"js-compat requires"),
                (["js-compat", "lower"], b"\xc2", b"UTF-8"),
                (["blood-base64", "bad"], b"abc", b"no configuration")]:
            self.assertIn(message, command(*args, data=data, status=2))


if __name__ == "__main__":
    unittest.main(verbosity=2)
