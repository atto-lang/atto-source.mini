"""Run after cargo build --locked --all-features on Linux AMD64."""
from pathlib import Path
import subprocess

MODES = [
    ("emit-object",),
    ("emit-object", "--target=x86_64-unknown-linux-gnu"),
    ("emit-object", "--target=aarch64-unknown-linux-gnu"),
    ("emit-object", "--target=aarch64-unknown-none"),
    ("emit-object", "--target=riscv64gc-unknown-none-elf"),
    ("emit-c32",),
    ("emit-c16",),
]
SERVICES = ("actor", "supervisor", "theatre", "tenant_vm", "proxy_actor", "mailbox")
MAIN = "pub fnc main():int{return 42;}"


def invoke(mode, source):
    return subprocess.run([Path("target/debug/atto-mini"), *mode], input=source.encode(),
                          capture_output=True, timeout=10)


def check(mode):
    # A disabled or broken emitter must never count as negative coverage.
    control = invoke(mode, "import fnc identity from core.identity; "
                     "fnc actor_count():int{int x=identity(42); Borrow<int> v=borrow! x; int y=copy! v; return y;} "
                     "pub fnc main():int{return actor_count();}")
    magic = {"emit-object": b"\x7fELF", "emit-c32": b"#define MINI_ABI_BYTES 4",
             "emit-c16": b"#define MINI_ABI_BYTES 2"}[mode[0]]
    if control.returncode or not control.stdout.startswith(magic):
        raise RuntimeError((mode, "control failed", control.stderr))
    if mode[0] == "emit-object":
        target = mode[-1]
        machine = 183 if "aarch64" in target else 243 if "riscv64" in target else 62
        if control.stdout[4:6] != bytes([2, 1]) or int.from_bytes(
                control.stdout[18:20], "little") != machine:
            raise RuntimeError((mode, "wrong ELF class, byte order or machine"))
    for selector in ("alloc.arena", "'alloc.box'", "std.io", '"std.assert"'):
        source = f"import namespace unit from {selector}; " + MAIN
        result = invoke(mode, source)
        if result.returncode != 1 or result.stdout or not result.stderr.startswith(b"E_MINI_PROFILE:"):
            raise RuntimeError((mode, source, result.returncode, result.stderr))
    cases = ["define actor Worker as end " + MAIN,
             "define supervisor Root as end " + MAIN,
             "fnc dead():int{return spawn Worker();} " + MAIN]
    for name in SERVICES:
        cases.append(f"import fnc identity from core.{name}; " + MAIN)
        cases.append("fnc dead():int{return " + name + "_start();} " + MAIN)
    for body in (
        "Borrow<int> r=borrow! x; r.write(2); return x;",
        "BorrowMut<int> r=borrow! mut x; r.write(x+1); return x;",
        "Borrow<int> r=borrow! x; drop! x; int y=copy! r; return y;",
        "BorrowMut<int> r=borrow! mut x; int t=x; int y=copy! r; return y;",
        "Borrow<int> r=borrow! x; int t=take! x; int y=copy! r; return y;",
    ):
        source = "fnc dead():int{int x=1;" + body + "} " + MAIN
        result = invoke(mode, source)
        if result.returncode != 1 or result.stdout or not result.stderr.startswith(b"E_MINI_OWNERSHIP:"):
            raise RuntimeError((mode, source, result.returncode, result.stderr))
    for source in cases:
        result = invoke(mode, source)
        if result.returncode != 1 or result.stdout or not result.stderr.startswith(
                (b"E_MINI_PARSE:", b"E_MINI_IMPORT:", b"E_MINI_HIR:", b"E_MINI_PROFILE:")):
            raise RuntimeError((mode, source, result.returncode, result.stderr))
    print(mode, len(cases), "profile rejections with zero artifact bytes")


if __name__ == "__main__":
    for command in MODES:
        check(command)
