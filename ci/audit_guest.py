"""Check unstripped static Linux scalar fixtures before execution."""
import os
import re
import subprocess
import sys


def inspect(path, *options):
    return subprocess.check_output(["readelf", "-W", *options, path],
                                   env=dict(os.environ, LC_ALL="C"), text=True)


def audit(path, harness=False, *, direct=False):
    headers = inspect(path, "-h", "-l")
    if not re.search(r"Type:\s+EXEC\b", headers) or re.search(
            r"^\s*(INTERP|DYNAMIC)\s", headers, re.M):
        raise ValueError("expected a static executable without a loader")
    symbols = inspect(path, "-s")
    if "Symbol table '.symtab'" not in symbols:
        raise ValueError("missing static symbol table")
    required = {"atto_mini_eval"} if direct else {"_start", "atto_mini_eval"}
    seen = set()
    for line in symbols.splitlines():
        cols = line.split(maxsplit=7)
        if not cols or not cols[0].endswith(":") or not cols[0][:-1].isdigit():
            continue
        if cols[0] == "0:":
            continue
        if len(cols) < 7 or cols[6] == "UND":
            raise ValueError("unresolved or malformed symbol")
        if cols[3] in ("FILE", "SECTION"):
            continue
        name = cols[7] if len(cols) == 8 else ""
        if name in required and cols[3] == "FUNC" and cols[4] == "GLOBAL":
            if name in seen:
                raise ValueError("duplicate entry symbol")
            seen.add(name)
            continue
        if cols[3] == "FUNC" and cols[4] == "LOCAL":
            if re.fullmatch(r"atto_mini_fn_[0-9]+_[a-zA-Z_][a-zA-Z_0-9]*", name):
                continue
            if harness and name == "check":
                continue
        # GNU ld section boundaries and AArch64 mapping symbols.
        if cols[3] == "NOTYPE" and (name in {
                "__bss_start", "__bss_start__", "__bss_end__", "__end__",
                "_bss_end__", "_end", "_edata", "__data_start", "__executable_start"
        } or (cols[4] == "LOCAL" and re.fullmatch(r"\$[xd](\..*)?", name))):
            continue
        raise ValueError("unexpected linked symbol " + name)
    if seen != required:
        raise ValueError("missing Mini entry symbols")


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[2] not in ("entry", "probe"):
        sys.exit("usage: audit_guest.py ELF entry|probe")
    try:
        audit(sys.argv[1], sys.argv[2] == "probe")
    except (ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"Mini guest rejected: {exc}")
