"""Cross-compile verified Mini scalar MIR and exercise the two-pointer ABI."""
import argparse
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from elftools.elf.elffile import ELFFile
import unicorn as uc
from unicorn import arm_const as arm, riscv_const as rv
from test_bare_arm64 import fixtures, SENTINEL

TARGETS = {
    "m4": ("arm-none-eabi-gcc", ["-mcpu=cortex-m4", "-mthumb"], "EM_ARM",
           uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS,
           arm.UC_ARM_REG_R0, arm.UC_ARM_REG_SP, arm.UC_ARM_REG_LR, arm.UC_ARM_REG_PC),
    "rv32im": ("riscv64-unknown-elf-gcc", ["-march=rv32im", "-mabi=ilp32"], "EM_RISCV",
             uc.UC_ARCH_RISCV, uc.UC_MODE_RISCV32,
             rv.UC_RISCV_REG_A0, rv.UC_RISCV_REG_SP, rv.UC_RISCV_REG_RA, rv.UC_RISCV_REG_PC),
}
TARGETS["rv32i"] = (TARGETS["rv32im"][0], ["-march=rv32i", "-mabi=ilp32"],
                    *TARGETS["rv32im"][2:])
BASE, TOP, IO, STOP = 0x10000, 0x81000, 0x90000, 0xa0000


def execute(target, code, entry, args, status, value):
    _, _, _, arch, mode, arg, sp, lr, pc = TARGETS[target]
    cpu = uc.Uc(arch, mode)
    if target == "m4":
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
    for page in (BASE, STOP):
        cpu.mem_map(page, 4096, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    for page in (TOP-4096, IO):
        cpu.mem_map(page, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.mem_write(BASE, code)
    cpu.mem_write(IO, struct.pack("<5q", *args, SENTINEL))
    cpu.reg_write(sp, TOP)
    cpu.reg_write(lr, STOP | int(target == "m4"))
    cpu.reg_write(arg, IO)
    cpu.reg_write(arg+1, IO+32)
    cpu.emu_start(entry, STOP, count=30000)
    if (cpu.reg_read(pc), cpu.reg_read(sp), cpu.reg_read(arg)) != (STOP, TOP, status):
        raise ValueError((target, args, "wrong return, stack or status"))
    if cpu.mem_read(IO, 40) != struct.pack("<5q", *args, value):
        raise ValueError((target, args, "argument or result mismatch"))


def budgets(code_bytes, reports, flash, stack):
    # The verified program is acyclic. Summing all static frames overestimates
    # any one call chain. The fixture has no external calls or writable sections.
    if not 0 < code_bytes <= flash <= 4096:
        raise ValueError("flash budget")
    total = 0
    if not reports:
        raise ValueError("missing stack report")
    for row in reports:
        _, size, kind = row.split("\t")
        if kind != "static" or not size.isdecimal():
            raise ValueError("unbounded frame")
        total += int(size)
    if not total <= stack <= 4096:
        raise ValueError("stack budget")
    return total


def run(root, target, cases, flash, stack):
    cc, flags, machine = TARGETS[target][:3]
    subprocess.run([cc, *flags, "-std=c11", "-ffreestanding", "-Os", "-fstack-usage",
                    "-fno-ipa-cp", "-nostdlib", "-c", "guest.c", "-o", "guest.o"],
                   cwd=root, check=True)
    subprocess.run([cc, *flags, "-nostdlib", "-static", "-Wl,-Ttext=0x10000,-e,atto_mini_eval",
                    "guest.o", "-o", "guest.elf"], cwd=root, check=True)
    with (root / "guest.elf").open("rb") as stream:
        elf = ELFFile(stream)
        if (elf["e_type"], elf["e_machine"], elf.elfclass, elf.little_endian) != ("ET_EXEC", machine, 32, True):
            raise ValueError("unexpected target")
        sections = [s for s in elf.iter_sections() if s["sh_flags"] & 2 and s.data_size]
        if len(sections) != 1 or sections[0].name != ".text" or sections[0]["sh_flags"] != 6 or sections[0]["sh_addr"] != BASE:
            raise ValueError("only static RX text allowed")
        entry = elf["e_entry"]
        funcs = set()
        for sym in elf.get_section_by_name(".symtab").iter_symbols():
            if sym.name and sym["st_shndx"] == "SHN_UNDEF":
                raise ValueError("unexpected import")
            if sym["st_info"]["type"] == "STT_FUNC":
                if sym.name == "atto_mini_eval":
                    if sym["st_value"] != entry or sym["st_info"]["bind"] != "STB_GLOBAL":
                        raise ValueError("entry mismatch")
                elif not re.fullmatch(r"atto_mini_fn_[0-9]+_scalar", sym.name) or sym["st_info"]["bind"] != "STB_LOCAL":
                    raise ValueError("unexpected function " + sym.name)
                funcs.add(sym.name)
        code = sections[0].data()
    rows = (root / "guest.su").read_text().splitlines()
    if "atto_mini_eval" not in funcs or funcs != {s.split("\t")[0].split(":")[-1] for s in rows}:
        raise ValueError("incomplete stack evidence")
    bound = budgets(len(code), rows, flash, stack)
    for case in cases:
        execute(target, code, entry, *case)
    print(target, len(cases), "passed, text", len(code), "stack bound", bound)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--flash", type=int, default=4096)
    parser.add_argument("--stack", type=int, default=512)
    args = parser.parse_args()
    for reports in ([], ["frame\t8\tdynamic"], ["frame\t-1\tstatic"]):
        try:
            budgets(4, reports, 4096, 512)
        except ValueError:
            continue
        raise ValueError("accepted unknown or invalid stack bound")
    compiler = ["target/debug/atto-mini", "emit-c32"]
    for bad in (b"define actor A as end", b"fnc main():int{int x=1;drop! x;return x;}"):
        result = subprocess.run(compiler, input=bad, capture_output=True)
        if not result.returncode or result.stdout or b"E_MINI_" not in result.stderr:
            raise ValueError("bad source did not fail closed")
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        for source, cases in fixtures():
            (root / "guest.c").write_bytes(subprocess.check_output(compiler, input=source))
            for target in TARGETS:
                run(root, target, cases, args.flash, args.stack)


if __name__ == "__main__":
    main()
