"""Direct ABI execution. No OS syscall emulation, reset handler or board model."""
from pathlib import Path
import subprocess
import tempfile

from elftools.elf.elffile import ELFFile
from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_PROT_READ, UC_PROT_WRITE, UC_PROT_EXEC
from unicorn import arm64_const as reg

from audit_guest import audit

SOURCE = b"""
fnc divide(int a,int b):int{return a/b;}
fnc main(int a,int b,int c,int d):int{
    int x=a+b;
    int y=divide(x,c);
    drop! x;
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


def execute(entry, address, code, args, status, value):
    cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
    cpu.mem_map(address & ~4095, 4096, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(address, code)
    cpu.mem_map(TOP - 4096, 4096, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_map(OUTPUT, 4096, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_write(OUTPUT, SENTINEL.to_bytes(8, "little"))
    for i, arg in enumerate((*args, OUTPUT)):
        cpu.reg_write(reg.UC_ARM64_REG_X0 + i, arg & MASK)
    cpu.reg_write(reg.UC_ARM64_REG_SP, TOP)
    cpu.reg_write(reg.UC_ARM64_REG_LR, STOP)
    cpu.emu_start(entry, STOP, count=10000)
    result = int.from_bytes(cpu.mem_read(OUTPUT, 8), "little", signed=True)
    actual = (cpu.reg_read(reg.UC_ARM64_REG_PC), cpu.reg_read(reg.UC_ARM64_REG_SP),
              cpu.reg_read(reg.UC_ARM64_REG_W0), result)
    if actual != (STOP, TOP, status, value):
        raise RuntimeError((args, actual))


def run(root):
    compiler = "target/debug/atto-mini"
    obj, image = root / "guest.o", root / "guest.elf"
    obj.write_bytes(subprocess.check_output(
        [compiler, "emit-object", "--target=aarch64-unknown-none"], input=SOURCE))
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    linker = Path(sysroot) / "lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"
    subprocess.run([linker, "-flavor", "gnu", "--image-base=0x10000", "-e",
                    "atto_mini_eval", "--no-undefined", "-static", obj, "-o", image], check=True)
    audit(image, direct=True)
    with image.open("rb") as stream:
        elf = ELFFile(stream)
        if elf["e_machine"] != "EM_AARCH64" or not elf.little_endian or elf.elfclass != 64:
            raise ValueError("wrong ELF ABI")
        allocated = [s for s in elf.iter_sections() if s["sh_flags"] & 2]
        if len(allocated) != 1 or allocated[0].name != ".text" or allocated[0]["sh_flags"] != 6:
            raise ValueError("expected only read-execute code")
        address, code = allocated[0]["sh_addr"], allocated[0].data()
        entry = elf["e_entry"]
        symbol, = elf.get_section_by_name(".symtab").get_symbol_by_name("atto_mini_eval")
        if entry != symbol["st_value"] or (address & 4095) + len(code) > 4096:
            raise ValueError("unexpected entry or oversized fixture")
        for case in CASES:
            execute(entry, address, code, *case)
        print("Freestanding ARM64:", len(CASES), "ABI cases passed,", len(code), "code bytes")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        run(Path(directory))
