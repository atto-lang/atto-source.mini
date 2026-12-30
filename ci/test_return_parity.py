"""Run from Mini's repository root on Linux AMD64, optionally with Rust attoc."""
from pathlib import Path
import argparse
import subprocess
import tempfile

# First case from atto-spec/conformance/caret-return-sequences-v1.json
# paren-comparison-not-sequence. The rest exercise each nested leaf.
CASES = [
    ("pub fnc main(): int { if (7 > 4) then ^ 42; else ^ 0; fi }\n", 42),
    ("pub fnc main(): int { ^(40 + 2); }\n", 42),
]
for marker in ("elif", "elseif", "else if"):
    CASES.append((f"pub fnc main(): int {{ if 1 > 2 then ^ 11; {marker} 1 < 2 then ^ 12; else ^ 13; fi }}\n", 12))
for a, b, expected in [(-5, -2, 11), (-5, -5, 12), (9, 1, 13), (0, 0, 14)]:
    CASES.append(("fnc choose(int a, int b): int { "
                  "if a < 0 then if a < b then ^ 11; else ^ 12; fi "
                  "else\nif a > b then ^ 13; else ^ 14; fi fi } "
                  f"pub fnc main(): int {{ ^ choose({a}, {b}); }}\n", expected))

for n, expected in [(-1, 40), (0, 41), (1, 42)]:
    CASES.append(("fnc choose(int n): int { "
                  "if n < 0 then const int value = 40; ^ value; "
                  "elif n == 0 then const int value = 41; ^ value; "
                  "else const int value = 42; ^ value; fi } "
                  f"pub fnc main(): int {{ ^ choose({n}); }}\n", expected))

WASM = """
const bytes = require('node:fs').readFileSync(process.argv[1]);
const mod = new WebAssembly.Module(bytes);
if (WebAssembly.Module.imports(mod).length) throw Error('unexpected host imports');
const guest = new WebAssembly.Instance(mod, {}).exports;
if (guest.main() !== BigInt(process.argv[2])) throw Error('wrong guest result');
"""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--attoc", type=Path)
    parser.add_argument("--mini", default="target/debug/atto-mini")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        for i, (source, expected) in enumerate(CASES):
            path = Path(tmp) / f"case{i}.atto"
            path.write_bytes(source.encode())
            obj, exe, wasm = (path.with_suffix(ext) for ext in (".o", ".elf", ".wasm"))
            obj.write_bytes(subprocess.check_output([args.mini, "emit-object"],
                                                    input=path.read_bytes(), timeout=20))
            subprocess.run(["cc", "-nostdlib", "-static", "runtime/linux_x86_64_start.S",
                            obj, "-o", exe], check=True, timeout=20)
            if subprocess.run([exe], timeout=5).returncode != expected:
                raise RuntimeError(f"Mini case {i} expected {expected}")
            if args.attoc:
                subprocess.run([args.attoc.resolve(), path, "-o", wasm], check=True, timeout=30)
                subprocess.run(["node", "-e", WASM, wasm, str(expected)], check=True, timeout=10)
            print(i, expected, "Mini + Rust/Wasm" if args.attoc else "Mini only")


if __name__ == "__main__":
    main()
