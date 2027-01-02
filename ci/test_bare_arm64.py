"""Direct ABI execution. No OS syscall emulation, reset handler or board model."""
from pathlib import Path
import argparse
import os
import random
import subprocess
import tempfile

from elftools.elf.elffile import ELFFile
from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_PROT_READ, UC_PROT_WRITE, UC_PROT_EXEC
from unicorn import arm64_const as reg, riscv_const as rv, UC_ARCH_RISCV, UC_MODE_RISCV64

from audit_guest import audit

SOURCE = b"""
fnc divide(int a,int b):int{return a/b;}
fnc main(int a,int b,int c,int d):int{
    int x=a+b;
    int original=copy! x;
    int moved=take! x;
    int input=move! moved;
    int y=divide(input,c);
    drop! original;
    return y*d;
}
"""
TOP, OUTPUT, STOP = 0x81000, 0x90000, 0xa0000
MAX = (1 << 63) - 1
MIN = -MAX - 1
MASK = (1 << 64) - 1
SENTINEL = 0x1122334455667788
CASES = [
    ((-23, 2, 2, 3), 0, -30),
    ((MAX, 0, 1, 1), 0, MAX),
    ((MIN, 0, 1, 1), 0, MIN),
    ((2**53+1, 0, 1, 3), 0, 3*(2**53+1)),
    ((MAX, 1, 1, 1), 1, SENTINEL),
    ((MIN, 0, -1, 1), 1, SENTINEL),
    ((MAX, 0, 1, 2), 1, SENTINEL),
    ((7, 0, 0, 1), 2, SENTINEL),
]


def differential_cases():
    # Python integers model each checked operation before evaluating the next.
    rng = random.Random(64)
    for _ in range(256):
        a, b = rng.randint(MIN, MAX), rng.randint(MIN, MAX)
        c = rng.choice([0, 1, -1, 3, -7, 2**32+1, MIN, MAX])
        d = rng.choice([0, 1, -1, 3, 2**32+1, MAX])
        args = (a, b, c, d)
        x = a + b
        if not MIN <= x <= MAX:
            yield args, 1, SENTINEL
        elif not c:
            yield args, 2, SENTINEL
        else:
            y = abs(x) // abs(c) * (-1 if (x < 0) != (c < 0) else 1)
            if not MIN <= y <= MAX or not MIN <= y*d <= MAX:
                yield args, 1, SENTINEL
            else:
                yield args, 0, y*d


ABIS = {
    "arm64": ("aarch64-unknown-none", "EM_AARCH64", UC_ARCH_ARM64, UC_MODE_ARM,
              reg.UC_ARM64_REG_X0, reg.UC_ARM64_REG_SP, reg.UC_ARM64_REG_LR,
              reg.UC_ARM64_REG_PC, reg.UC_ARM64_REG_W0),
    "rv64": ("riscv64gc-unknown-none-elf", "EM_RISCV", UC_ARCH_RISCV, UC_MODE_RISCV64,
             rv.UC_RISCV_REG_A0, rv.UC_RISCV_REG_SP, rv.UC_RISCV_REG_RA,
             rv.UC_RISCV_REG_PC, rv.UC_RISCV_REG_A0),
}


SAVED = {
    "arm64": [getattr(reg, f"UC_ARM64_REG_X{i}") for i in range(19, 30)],
    "rv64": [getattr(rv, f"UC_RISCV_REG_S{i}") for i in range(12)],
}


def execute(target, entry, address, code, args, status, value):
    _, _, arch, mode, first, sp, lr, pc, result_reg = ABIS[target]
    cpu = Uc(arch, mode)
    cpu.mem_map(address & ~4095, 4096, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(address, code)
    # Unicorn RV64 fetches the return address before checking the stop PC.
    cpu.mem_map(STOP, 4096, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_map(TOP - 4096, 4096, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_map(OUTPUT, 4096, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_write(OUTPUT, SENTINEL.to_bytes(8, "little"))
    for i, arg in enumerate((*args, OUTPUT)):
        cpu.reg_write(first + i, arg & MASK)
    for index in SAVED[target]:
        cpu.reg_write(index, SENTINEL + index)
    cpu.reg_write(sp, TOP)
    cpu.reg_write(lr, STOP)
    cpu.emu_start(entry, STOP, count=10000)
    for index in SAVED[target]:
        if cpu.reg_read(index) != SENTINEL + index:
            raise RuntimeError((target, args, "callee-saved register clobbered", index))
    result = int.from_bytes(cpu.mem_read(OUTPUT, 8), "little", signed=True)
    actual = (cpu.reg_read(pc), cpu.reg_read(sp),
              cpu.reg_read(result_reg), result)
    if actual != (STOP, TOP, status, value):
        raise RuntimeError((args, actual))


def run(root, target, source, cases):
    triple, machine = ABIS[target][:2]
    compiler = "target/debug/atto-mini"
    obj, image = root / "guest.o", root / "guest.elf"
    obj.write_bytes(subprocess.check_output(
        [compiler, "emit-object", "--target=" + triple], input=source))
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    linker = os.environ.get("MINI_TEST_RUST_LLD", Path(sysroot) / "lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld")
    subprocess.run([linker, "-flavor", "gnu", "--image-base=0x10000", "-e",
                    "atto_mini_eval", "--no-undefined", "-static", obj, "-o", image], check=True)
    audit(image, direct=True)
    with image.open("rb") as stream:
        elf = ELFFile(stream)
        if elf["e_machine"] != machine or not elf.little_endian or elf.elfclass != 64:
            raise ValueError("wrong ELF ABI")
        allocated = [s for s in elf.iter_sections() if s["sh_flags"] & 2]
        if len(allocated) != 1 or allocated[0].name != ".text" or allocated[0]["sh_flags"] != 6:
            raise ValueError("expected only read-execute code")
        address, code = allocated[0]["sh_addr"], allocated[0].data()
        entry = elf["e_entry"]
        symbol, = elf.get_section_by_name(".symtab").get_symbol_by_name("atto_mini_eval")
        if entry != symbol["st_value"] or (address & 4095) + len(code) > 4096:
            raise ValueError("unexpected entry or oversized fixture")
        for case in cases:
            execute(target, entry, address, code, *case)
        print("Freestanding", target, len(cases), "ABI cases passed,", len(code), "code bytes")


def html_width_cases(exhaustive):
    # Same independently described widths and capacity matrix as the shared
    # source guest. Drive each case through the imported native guest ABI.
    octets = range(-2, 258) if exhaustive else [-2, -1, 0, 1, 34, 38, 39, 60, 62, 65, 127, 255, 256, 257]
    widths = {0: 3, 34: 6, 38: 5, 39: 5, 60: 4, 62: 4}
    for octet in octets:
        width = widths.get(octet, 1) if 0 <= octet <= 255 else -1
        yield (0, 0, octet, 1), 0, width
        capacities = range(-1, 8) if exhaustive else [-1, 0, 1, width + 1]
        for capacity in capacities:
            expected = 1 + width if width > 0 and capacity >= 1 + width else -1
            yield (1, capacity, octet, 0), 0, expected
    yield from [
        ((-1, 10, 65, 0), 0, -1), ((0, 6, 34, 0), 0, 6), ((0, 5, 34, 0), 0, -1),
        ((MAX - 1, MAX, 65, 0), 0, MAX), ((MAX - 1, MAX, 60, 0), 0, -1),
        ((MAX, MAX, 65, 0), 0, -1), ((MIN, MIN, 65, 0), 0, -1),
        ((MAX, MIN, 65, 0), 0, -1), ((0, MAX, 60, 0), 0, 4),
    ]


def fixtures(exhaustive_html=False):
    yield SOURCE, CASES + list(differential_cases())
    yield b"""import module PerfIds as probes from core.perf_ids;
        pub fnc main(int a,int b,int c,int d):int {
            return probes.future_waiter_notify()+probes.map_set()+probes.map_get_optional()+probes.map_delete()+a-b+c-d;
        }""", [((0,0,0,68),0,42), ((1,1,2,2),0,110)]
    yield b"""import ns identity as lib from 'core.identity';
        pub fnc main(int a,int b,int c,int d):int {
            if a < b then const int x=lib.identity(c); ^ x; fi
            ^ lib.identity(d);
        }""", [((MIN,MAX,MIN,0),0,MIN), ((0,0,1,MAX),0,MAX)]
    yield b"""import module html_text_width_v1 as widths from core.html_text_width_v1;
        pub fnc main(int a,int b,int c,int d):int {
            if d eq 1 do return widths.octet_width(c); fi
            return widths.checked_step(a,b,c);
        }""", list(html_width_cases(exhaustive_html))
    yield b"""fnc divide(int a,int b):int{return a/b;}
        fnc main(int a,int b,int c,int d):int {
            let x: int = a;
            if x eq 0 || b != 0 && divide(c,d) >= 1 do return 42; fi
            return 7;
        }""", [((0,0,1,0),0,42), ((1,0,1,0),0,7), ((1,1,1,0),2,SENTINEL),
                ((1,1,MIN,-1),1,SENTINEL), ((1,1,12,3),0,42), ((1,1,-4,2),0,7)]
    yield b"""fnc main(int a,int b,int c,int d):int {
            if (a <= b || a eq 0) && c/d > 0 do return 42; fi
            return 7;
        }""", [((2,1,1,0),0,7), ((0,-1,1,0),2,SENTINEL), ((MIN,MAX,2,1),0,42),
                ((MAX,MIN,1,0),0,7), ((0,-1,-2,1),0,7)]
    yield b"""fnc main(int a,int b,int c,int d):int {
        int x=a;
        BorrowMut<int> v=borrow! mut x;
        if b < 0 then
            v.write(c/d);
            int y=copy! v;
            if y > 0 then int z=move! x; ^ z; fi
            drop! x; ^ y;
        else
            int y=take! x; ^ y+b;
        fi
    }""", [
        ((17,-1,84,2),0,42), ((17,-1,-84,2),0,-42),
        ((42,0,84,0),0,42), ((41,1,MIN,-1),0,42),
        ((1,-1,1,0),2,SENTINEL), ((1,-1,MIN,-1),1,SENTINEL),
        ((MAX,1,42,0),1,SENTINEL),
    ]
    yield b"""fnc main(int a,int b,int c,int d):int {
        if a eq 0 then int y=b/c; ^ d; fi
        int y=b+d; ^ y;
    }""", [((0,1,0,0),2,SENTINEL), ((1,40,0,2),0,42),
            ((0,MAX,1,1),0,1)]
    yield b"""fnc main(int a,int b,int c,int d):int {
        if (a < b) then
            if c > d then ^ 11; else ^ 12; fi
        else
            if (a+0) > b then ^ 13; else ^ 14; fi
        fi
    }""", [((a,b,c,d), 0, (11 if c>d else 12) if a<b else (13 if a>b else 14))
           for a in [MIN,-1,0,2**32,MAX] for b in [MIN,-1,0,2**32,MAX]
           for c,d in [(MIN,MAX),(MAX,MIN)]]
    yield b"""fnc main(int a,int b,int c,int d):int {
        if a < 0 then if b eq 0 then ^ d; fi ^ c/b; fi
        ^ a;
    }""", [((-1,0,1,42),0,42),((-1,2,84,0),0,42),((7,0,1,2),0,7),
            ((-1,-1,MIN,0),1,SENTINEL)]
    yield b"""fnc main(int a,int b,int c,int d):int{
        int x=a; BorrowMut<int> view=borrow! mut x; view.write(b);
        if x eq 0 then return a; fi
        if x == c then return d+1; else return a/c; fi
    }""", [
        ((42, 0, 0, MAX), 0, 42),
        ((MIN, -1, -1, 41), 0, 42),
        ((84, 1, 2, MAX), 0, 42),
        ((1, 1, 1, MAX), 1, SENTINEL),
        ((1, 1, 0, 0), 2, SENTINEL),
        ((MIN, 1, -1, 0), 1, SENTINEL),
        ((31, 2**32, 0, 41), 2, SENTINEL),
    ]
    yield b"""fnc main(int a,int b,int c,int d):int{
        if a/b eq c then return d; fi return 0;
    }""", [((1, 0, 0, 42), 2, SENTINEL), ((MIN, -1, 1, 2), 1, SENTINEL),
            ((-13, 3, -4, 42), 0, 42), ((-13, 3, -5, 42), 0, 0)]
    # The first write can fail even if the second overwrites its result.
    yield b"""fnc main(int a,int b,int c,int d):int{
        int x=a; BorrowMut<int> v=borrow! mut x;
        int old=copy! v; v.write(b/c); int middle=copy! v;
        v.write(middle+d); int moved=take! x; return moved-old;
    }""", [
        ((5, 88, 2, 3), 0, 42),
        ((-7, -13, 3, -1), 0, 2),
        ((0, MAX, 1, 0), 0, MAX),
        ((0, MIN, -1, 1), 1, SENTINEL),
        ((0, MAX, 1, 1), 1, SENTINEL),
        ((1, MIN, 1, 0), 1, SENTINEL),
        ((0, 1, 0, 1), 2, SENTINEL),
    ]
    yield b"""fnc main(int a,int b,int c,int d):int{
        int x=a; BorrowMut<int> v=borrow! mut x;
        v.write(b/c); v.write(d); return x;
    }""", [((2, 3, 0, 42), 2, SENTINEL), ((2, 3, 1, 42), 0, 42)]
    # Probe values around a 32-bit limb boundary. Check copies after owner release.
    source = b"""fnc main(int a,int b,int c,int d):int{
        int x=a; int y=b;
        Borrow<int> r=borrow! x; BorrowMut<int> s=borrow! mut y;
        int left=copy! r; int right=copy! s; drop! x; drop! y;
        return left*right;
    }"""
    edges = [MIN, -(2**32+1), -2**32, -1, 0, 1, 2**31-1, 2**31, 2**32-1, 2**32, 2**32+1, MAX]
    yield source, [((a,b,0,0), 0, a*b) if MIN <= a*b <= MAX
                   else ((a,b,0,0), 1, SENTINEL) for a in edges for b in edges]
    for expression, op in [(b"a-b", lambda a,b: a-b), (b"-a", lambda a,b: -a)]:
        source = b"fnc main(int a,int b,int c,int d):int{return " + expression + b";}"
        tests = []
        edges = (MIN, MIN+1, -1, 0, 1, MAX-1, MAX)
        for a in edges:
            for b in (edges if expression == b"a-b" else [0]):
                result = op(a,b)
                expected = (0,result) if MIN <= result <= MAX else (1,SENTINEL)
                tests.append(((a,b,0,0), *expected))
        yield source, tests


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", choices=ABIS, default="arm64")
    with tempfile.TemporaryDirectory() as directory:
        target = parser.parse_args().target
        for source, tests in fixtures(exhaustive_html=True):
            run(Path(directory), target, source, tests)
