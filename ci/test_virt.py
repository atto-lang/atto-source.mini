"""Boot RV32 and RV64 without a firmware runtime on QEMU virt."""
from pathlib import Path
import subprocess
import tempfile
from elftools.elf.elffile import ELFFile
from test_bare_arm64 import SOURCE

PREFIX = "riscv64-unknown-elf-"
BASE = 0x80000000


def boot(bits, binary, symbols, expected):
    cmd = [f"qemu-system-riscv{bits}", "-M", "virt", "-smp", "1", "-nodefaults",
           "-display", "none", "-bios", binary]
    for name in ("initial", "trap_count"):
        cmd += ["-device", f"loader,addr={symbols[name]:#x},data=0xffffffff,data-len=4"]
    rc = subprocess.run(cmd, timeout=8).returncode
    if rc != expected:
        raise RuntimeError((bits, "exit", rc, expected))


def run(root, bits):
    flags = ["-march=rv32im_zicsr", "-mabi=ilp32"] if bits == 32 else [
        "-march=rv64gc", "-mabi=lp64d"]
    cc = [PREFIX+"gcc", *flags, "-mcmodel=medany", "-Os", "-ffreestanding",
          "-nostdlib", "-fno-stack-protector", "-Wl,--build-id=none"]
    guest = root / ("guest.c" if bits == 32 else "guest.o")
    mode = ["emit-c32"] if bits == 32 else ["emit-object", "--target=riscv64gc-unknown-none-elf"]
    guest.write_bytes(subprocess.check_output(["target/debug/atto-mini", *mode], input=SOURCE))
    elf, binary = root / "mini.elf", root / "mini.bin"
    link = [*cc, "-T", "runtime/virt/mini.ld", "runtime/virt/start.S", "ci/virt_probe.c", guest]
    for bad in (False, True):
        subprocess.run([*link, *(["-DBAD_INSTRUCTION"] if bad else []), "-o", elf], check=True)
        with elf.open("rb") as stream:
            image = ELFFile(stream)
            symbols = {s.name: s["st_value"] for s in image.get_section_by_name(".symtab").iter_symbols()}
            if (image.elfclass != bits or image["e_entry"] != BASE or
                    image["e_machine"] != "EM_RISCV" or symbols["trap_entry"] % 4):
                raise RuntimeError("invalid machine or startup layout")
        subprocess.run([PREFIX+"objcopy", "-O", "binary", elf, binary], check=True)
        boot(bits, binary, symbols, 17 if bad else 0)
        if not bad:
            damaged = bytearray(binary.read_bytes())
            damaged[symbols["_data_load"] - BASE + symbols["initial"] - symbols["_data_start"]] ^= 1
            binary.write_bytes(damaged)
            boot(bits, binary, symbols, 11)
    print(f"RV{bits} reset, ECALL return, arithmetic, bad initializer and illegal trap passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        for width in (32, 64):
            run(Path(tmp), width)
