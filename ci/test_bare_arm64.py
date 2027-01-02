"""Direct ABI execution. No OS syscall emulation, reset handler or board model."""
from pathlib import Path
import argparse
from itertools import product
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


def expected_capacity(length, capacity, extra, limit, budget):
    # Independent unbounded-integer version of the documented growth policy.
    if length < 0 or capacity < length or extra < 0 or limit < capacity or budget < capacity:
        return -1
    need = length + extra
    if need > limit:
        return -1
    if need <= capacity:
        return capacity
    available = budget - capacity
    if available < need:
        return -1
    return min(max(capacity * 2, need), limit, available)


def capacity_cases(exhaustive):
    # Encode the two small independent bounds into the fourth entry parameter.
    # The actual shared helper receives all five separate scalar arguments.
    if exhaustive:
        bounds = product(range(-1, 6), range(-1, 6), range(-1, 5),
                         range(-1, 12, 2), range(-1, 17))
    else:
        bounds = [
            (-1, 0, 0, 5, 8), (2, 1, 0, 5, 8), (1, 1, -1, 5, 8),
            (1, 2, 0, 1, 8), (1, 2, 0, 5, 1), (1, 2, 0, 5, 2),
            (0, 0, 0, 0, 0), (0, 0, 1, 5, 1), (1, 2, 1, 5, 2),
            (2, 2, 1, 5, 4), (2, 2, 1, 5, 5), (2, 2, 1, 5, 6),
            (2, 2, 3, 5, 8), (4, 4, 1, 5, 8), (4, 4, 1, 5, 9),
            (4, 4, 2, 5, 16), (4, 4, 1, 7, 10), (4, 4, 1, 7, 16),
            (3, 5, 4, 11, 12), (5, 5, 4, 11, 14), (5, 5, 4, 11, 16),
        ]
    for length, capacity, extra, limit, budget in bounds:
        encoded = (limit+1)*32 + budget+1
        yield (length, capacity, extra, encoded), 0, expected_capacity(length, capacity, extra, limit, budget)


def endian_patterns(exhaustive):
    yield from [MIN, MAX, -1, 0, 1, 255, 256, 0x12345678, 0x80000000, 0xffffffff, 1 << 32]
    value = 1
    for _ in range(500 if exhaustive else 8):
        value = (value*1103515245 + 12345) & 0xffffffff
        yield value


def endian_lane_cases(exhaustive):
    for value in endian_patterns(exhaustive):
        for lane in range(4):
            yield (value, lane, 0, 0), 0, (value >> (8*lane)) & 255


def endian_pack_cases(exhaustive, little):
    inputs = [(120, 86, 52, 18), (18, 52, 86, 120), (255,255,255,255),
              (255,0,0,0), (0,0,0,128), (256,257,258,259), (-1,-1,-1,-1),
              (MIN, MAX, -256, 1 << 32)]
    inputs.extend(tuple((value >> (8*lane)) & 255 for lane in range(4)) for value in endian_patterns(exhaustive))
    for args in inputs:
        order = args if little else args[::-1]
        expected = sum((value & 255) << (8*lane) for lane,value in enumerate(order))
        yield args, 0, expected


def shift_cases():
    boundary = [(-0x123456789abcdef, count, direction)
                for count in (31, 32, 33) for direction in (0, 1)]
    for a,b,d in boundary + [(1,0,0),(1,63,0),(MIN,1,0),(MAX,1,0),(-1,1,1),(-1,0,1),
                  (-1,63,1),(MIN,63,1),(1,-1,0),(1,64,0),(1,MAX,1),(1,MIN,1),
                  (0,64,1),(-1,64,1),(-1,-1,1)]:
        if not 0 <= b < 64:
            yield (a,b,0,d),3,SENTINEL
        else:
            bits = ((a & MASK)<<b)&MASK if d==0 else (a & MASK)>>b
            value = bits-(1<<64) if bits >= 1<<63 else bits
            yield (a,b,0,d),0,value


def fixtures(exhaustive_html=False, exhaustive_capacity=False, exhaustive_endian=False, *, direct_abi=False):
    # The native result pointer follows the two actual parameters. C16/C32
    # drivers use a fixed four-word input array and a separate result pointer.
    pad = () if direct_abi else (0, 0)
    yield b"""fnc main(int a, int b):int {
    if b eq 0 do
        return 0;
    fi

    if b == 1 do
        return a;
    else do
        return a/b;
    fi
}""", [
        ((MIN, 0, *pad), 0, 0),
        ((MAX, 1, *pad), 0, MAX),
        ((85, 2, *pad), 0, 42),
        ((-85, 2, *pad), 0, -42),
        ((85, -2, *pad), 0, -42),
        ((MIN, -1, *pad), 1, SENTINEL),
    ]
    yield SOURCE, CASES + list(differential_cases())
    yield b"""import module PerfIds as probes from core.perf_ids;
        pub fnc main(int a,int b,int c,int d):int {
            return probes.future_waiter_notify()+probes.map_set()+probes.map_get_optional()+probes.map_delete()+a-b+c-d;
        }""", [((0,0,0,68),0,42), ((1,1,2,2),0,110)]
    yield b"""import ns identity as lib from 'core.identity';
        pub fnc main(int a,int b,int c,int d):int {
            if a < b do const int x=lib.identity(c); ^ x; fi
            ^ lib.identity(d);
        }""", [((MIN,MAX,MIN,0),0,MIN), ((0,0,1,MAX),0,MAX)]
    yield b"""import module html_text_width_v1 as widths from core.html_text_width_v1;
        pub fnc main(int a,int b,int c,int d):int {
            if d eq 1 do return widths.octet_width(c); fi
            return widths.checked_step(a,b,c);
        }""", list(html_width_cases(exhaustive_html))
    yield b"""import module budget_growth_v2 as growth from core.budget_growth_v2;
        pub fnc main(int a,int b,int c,int d):int {
            let limit: int = (d >>> 5) - 1;
            let budget: int = (d & 31) - 1;
            return growth.plan(a,b,c,limit,budget);
        }""", list(capacity_cases(exhaustive_capacity))
    yield b"""import module budget_growth_v2 as growth from core.budget_growth_v2;
        pub fnc main(int a,int b,int c,int d):int {
            return growth.plan(a,b,c,d,d);
        }""", [((a,b,c,d),0,expected_capacity(a,b,c,d,d)) for a,b,c,d in [
            (1<<62,1<<62,1,MAX),(1<<61,1<<61,1,MAX),(MAX,MAX,1,MAX),
            (MAX,MAX,0,MAX),(1,1,MAX,MAX),(0,0,MAX,MAX),
            (MIN,0,1,MAX),(0,0,0,MIN),(0,MAX,0,MAX),(0,0,0,0),
        ]]
    yield b"""import ns u32_endian as bytes from core.u32_endian;
        pub fnc main(int a,int b,int c,int d):int {
            if b eq 0 do return bytes.u32_low8(a); fi
            if b eq 1 do return bytes.u32_lane1(a); fi
            if b eq 2 do return bytes.u32_lane2(a); fi
            return bytes.u32_lane3(a);
        }""", list(endian_lane_cases(exhaustive_endian))
    for order in (b"le", b"be"):
        source = b"import ns u32_endian as bytes from core.u32_endian; pub fnc main(int a,int b,int c,int d):int{return bytes.u32_pack_" + order + b"(a,b,c,d);}"
        yield source, list(endian_pack_cases(exhaustive_endian, order == b"le"))
    yield b"""fnc main(int a,int b,int c,int d):int {
            if d eq 0 do return a <<< b; fi
            return a >>> b;
        }""", list(shift_cases())
    yield b"""fnc shift(int a,int b):int{return a <<< b;}
        fnc main(int a,int b,int c,int d):int {
            if c eq 0 || shift(a,b) eq 0 do return 42; fi
            return 7;
        }""", [((1,-1,0,0),0,42), ((1,-1,1,0),3,SENTINEL), ((1,64,1,0),3,SENTINEL),
                ((MIN,1,1,0),0,42), ((1,63,1,0),0,7)]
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
        if b < 0 do
            v.write(c/d);
            int y=copy! v;
            if y > 0 do int z=move! x; ^ z; fi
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
        if a eq 0 do int y=b/c; ^ d; fi
        int y=b+d; ^ y;
    }""", [((0,1,0,0),2,SENTINEL), ((1,40,0,2),0,42),
            ((0,MAX,1,1),0,1)]
    yield b"""fnc main(int a,int b,int c,int d):int {
        if (a < b) do
            if c > d do ^ 11; else do ^ 12; fi
        else
            if (a+0) > b do ^ 13; else do ^ 14; fi
        fi
    }""", [((a,b,c,d), 0, (11 if c>d else 12) if a<b else (13 if a>b else 14))
           for a in [MIN,-1,0,2**32,MAX] for b in [MIN,-1,0,2**32,MAX]
           for c,d in [(MIN,MAX),(MAX,MIN)]]
    yield b"""fnc main(int a,int b,int c,int d):int {
        if a < 0 do if b eq 0 do ^ d; fi ^ c/b; fi
        ^ a;
    }""", [((-1,0,1,42),0,42),((-1,2,84,0),0,42),((7,0,1,2),0,7),
            ((-1,-1,MIN,0),1,SENTINEL)]
    yield b"""fnc main(int a,int b,int c,int d):int{
        int x=a; BorrowMut<int> view=borrow! mut x; view.write(b);
        if x eq 0 do return a; fi
        if x == c do return d+1; else do return a/c; fi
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
        if a/b eq c do return d; fi return 0;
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
    parser.add_argument("--exhaustive-capacity", action="store_true")
    with tempfile.TemporaryDirectory() as directory:
        args = parser.parse_args()
        for source, tests in fixtures(exhaustive_html=True, exhaustive_capacity=args.exhaustive_capacity, exhaustive_endian=True, direct_abi=True):
            run(Path(directory), args.target, source, tests)
