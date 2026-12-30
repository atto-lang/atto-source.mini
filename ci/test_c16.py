"""Execute the C16 export on two simulated, little-endian data models."""
from pathlib import Path
import struct
import subprocess
import tempfile
from elftools.elf.elffile import ELFFile
from test_bare_arm64 import fixtures, SENTINEL

HERE = Path(__file__).resolve().parent
DRIVER = b"""
__attribute__((noinline,noreturn)) void finished(void) {
    for (;;) { __asm__ volatile (""); }
}
_Noreturn void start(void) {
    word *args = (word *)0x200;
    int status = atto_mini_eval(args, args+4);
    *(volatile unsigned char *)0x228 = (unsigned char)status;
    finished();
}
"""


def run(root, avr, cases):
    if avr:
        cmd = ["avr-gcc", "-mmcu=atmega328p"]
        machine = "EM_AVR"
    else:
        cmd = ["clang-19", "--target=msp430-none-elf"]
        machine = "EM_MSP430"
    subprocess.run([*cmd, "-Os", "-std=c11", "-ffreestanding", "-c", "guest.c",
                    "-o", "guest.o"], cwd=root, check=True)
    if avr:
        link = [*cmd, "-nostdlib", "-Wl,-Ttext=0x4000,-e,start", "guest.o", "-lgcc"]
    else:
        link = ["ld.lld-19", "--image-base=0", "-Ttext=0x4000", "-e", "start", "guest.o"]
    subprocess.run([*link, "-o", "guest.elf"], cwd=root, check=True)
    with (root / "guest.elf").open("rb") as stream:
        elf = ELFFile(stream)
        text = elf.get_section_by_name(".text")
        entry = elf["e_entry"]
        stop = elf.get_section_by_name(".symtab").get_symbol_by_name("finished")[0]["st_value"]
        if elf["e_machine"] != machine or not elf.little_endian or text["sh_addr"] != 0x4000:
            raise ValueError("wrong target or text placement")
        if any(s.name != ".text" and s["sh_flags"] & 2 and s.data_size for s in elf.iter_sections()):
            raise ValueError("unexpected static allocation")
        code = text.data()
        if not 0 < len(code) <= 0x4000 or any(not 0x4000 <= pc < 0x4000+len(code) for pc in (entry,stop)):
            raise ValueError("invalid program extent")
        (root / "code.bin").write_bytes(code)
    for args, status, value in cases:
        data = struct.pack("<5qB", *args, SENTINEL, 255)
        if avr:
            result = subprocess.check_output(["./runner", "code.bin", hex(entry), hex(stop)],
                                             cwd=root, input=data, timeout=5)
        else:
            (root / "input.bin").write_bytes(data)
            out = root / "output.bin"
            out.unlink(missing_ok=True)
            subprocess.run(["mspdebug", "-n", "sim", "load_raw code.bin 0x4000",
                            "load_raw input.bin 0x200", "set r1 0x3000", f"set r0 {entry:#x}",
                            f"setbreak {stop:#x}", "run", "save_raw 0x200 41 output.bin"],
                           cwd=root, capture_output=True, timeout=5, check=True)
            result = out.read_bytes()
        if result != struct.pack("<5qB", *args, value, status):
            raise ValueError((machine, args, value, status, result.hex()))
    print(machine, len(cases), "passed", len(code), "text bytes")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        subprocess.run(["cc", "-O2", HERE / "simavr_runner.c", "-lsimavr", "-o", root / "runner"], check=True)
        for source, cases in fixtures():
            code = subprocess.check_output(["target/debug/atto-mini", "emit-c16"], input=source)
            (root / "guest.c").write_bytes(code + DRIVER)
            for avr in (True, False):
                run(root, avr, cases)
