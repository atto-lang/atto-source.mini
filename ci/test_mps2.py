"""Boot the raw Mini image, including its own reset and exception vectors."""
from pathlib import Path
import selectors
import struct
import subprocess
import tempfile
from elftools.elf.elffile import ELFFile
from test_bare_arm64 import SOURCE

BOOT = Path("runtime/mps2")
CC = ["arm-none-eabi-gcc", "-mcpu=cortex-m4", "-mthumb", "-Os",
      "-ffreestanding", "-nostdlib", "-Wl,--build-id=none"]


def inspect(image, symbols):
    if not 192 < len(image) <= 16384:
        raise ValueError("invalid flash size")
    words = struct.unpack_from("<48I", image)
    if words[0] != 0x20002000:
        raise ValueError("initial stack")
    handlers = {1: "Reset_Handler", 11: "SVC_Handler", 16: "IRQ0_Handler"}
    for slot in range(1, 48):
        if slot in (7, 8, 9, 10, 13):
            expected = 0
        else:
            expected = symbols[handlers.get(slot, "Default_Handler")] | 1
            if not 192 <= expected < len(image):
                raise ValueError("handler outside flash")
        if words[slot] != expected:
            raise ValueError(f"invalid vector {slot}")


def boot(binary, symbols, expected):
    cmd = ["qemu-system-arm", "-M", "mps2-an386", "-display", "none",
           "-monitor", "none", "-serial", "stdio", "-kernel", str(binary)]
    # Start with dirty RAM, even on simulators that normally zero it.
    for name in ("initial", "svc_count", "irq_count"):
        cmd += ["-device", f"loader,addr={symbols[name]:#x},data=0xffffffff,data-len=4"]
    with subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as cpu:
        try:
            with selectors.DefaultSelector() as poll:
                poll.register(cpu.stdout, selectors.EVENT_READ)
                if not poll.select(5):
                    raise TimeoutError("no UART result after reset")
                actual = cpu.stdout.read(1)
                if actual != expected:
                    raise ValueError(("unexpected UART result", actual, expected))
        finally:
            cpu.terminate()
            try:
                cpu.wait(timeout=2)
            except subprocess.TimeoutExpired:
                cpu.kill()


def run(root):
    guest = root / "guest.c"
    guest.write_bytes(subprocess.check_output(
        ["target/debug/atto-mini", "emit-c32"], input=SOURCE))
    elf, binary = root / "mini.elf", root / "mini.bin"
    link = CC + ["-T", BOOT / "an386.ld", BOOT / "reset.S", "ci/mps2_probe.c", guest]
    subprocess.run([*link, "-o", elf], check=True)
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", elf, binary], check=True)
    with elf.open("rb") as stream:
        table = ELFFile(stream).get_section_by_name(".symtab")
        symbols = {s.name: s["st_value"] for s in table.iter_symbols()}
    image = binary.read_bytes()
    inspect(image, symbols)
    for slot in range(48):
        broken = bytearray(image)
        broken[4*slot] ^= 1
        try:
            inspect(broken, symbols)
        except ValueError:
            continue
        raise ValueError(f"accepted corrupt vector {slot}")
    boot(binary, symbols, b"0")
    # Corrupt just the flash initializer. The probe must detect it after reset.
    broken = bytearray(image)
    broken[symbols["_data_load"]] ^= 1
    binary.write_bytes(broken)
    boot(binary, symbols, b"1")
    oversized = root / "oversized.c"
    oversized.write_text("volatile unsigned char oversized[6144];")
    result = subprocess.run([*link, oversized, "-o", elf], capture_output=True)
    if not result.returncode or b"overlaps reserved stack" not in result.stderr:
        raise ValueError("RAM budget did not reject static allocation")
    print("MPS2 AN386 reset, SVC, IRQ0, guest ABI and negative checks passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        run(Path(directory))
