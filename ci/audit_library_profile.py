#!/usr/bin/env python3
"""Internal CI inventory guard, not an Atto guest or permission implementation."""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ROOTS = ("library", "stdlib", "core", "alloc")
LOCK = "vendor/atto-stdlib/lock.json"


def reject(message):
    raise ValueError(message)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            reject(f"duplicate lock field: {key}")
        result[key] = value
    return result


def inventory_error(error):
    raise error


def inventory(root):
    actual = set()
    for name in ROOTS:
        base = root / name
        if base.is_symlink():
            reject(f"symlink library root: {name}")
        if not base.exists():
            continue
        if not base.is_dir():
            reject(f"invalid library root: {name}")
        for folder, dirs, files in os.walk(base, followlinks=False, onerror=inventory_error):
            for entry in dirs + files:
                path = Path(folder) / entry
                if path.is_symlink():
                    reject(f"symlink in library inventory: {path}")
                if path.suffix in (".atto", ".ores"):
                    if not path.is_file():
                        reject(f"nonregular library source: {path}")
                    actual.add(path.relative_to(root).as_posix())
    return actual


def audit(root):
    actual = inventory(root)
    for part in ("vendor", "vendor/atto-stdlib", LOCK):
        if (root / part).is_symlink():
            reject(f"symlink lock path: {part}")
    path = root / LOCK
    if not path.exists():
        if actual:
            reject("Mini library source requires a verified shared-source lock")
        return False
    if not path.is_file():
        reject("invalid lock path")
    lock = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)
    if not isinstance(lock, dict) or set(lock) != {"version", "upstream", "units"} or type(lock["version"]) is not int or lock["version"] != 1:
        reject("invalid version 1 shared-source lock")
    if not isinstance(lock["units"], list) or not lock["units"]:
        reject("shared-source lock must name adopted units")
    outputs = set()
    sources = set()
    for unit in lock["units"]:
        if not isinstance(unit, dict) or "variant_reason" in unit or "extension" in unit:
            reject("Mini variants and extensions require separate admission")
        source, output = unit.get("source"), unit.get("output")
        if not isinstance(source, str) or not isinstance(output, str):
            reject("invalid shared-source lock unit")
        parts = PurePosixPath(source).parts
        if "\\" in source or not parts or parts[0] != "stdlib" or len(parts) not in (3, 4) or parts[1] not in ("core", "alloc", "std") or ".." in parts or PurePosixPath(source).as_posix() != source or not source.endswith(".atto"):
            reject(f"invalid shared-source input: {source}")
        if output != "library/" + source[len("stdlib/"):]:
            reject(f"noncanonical Mini library output: {output}")
        if output in outputs or source in sources:
            reject("duplicate shared-source lock unit")
        outputs.add(output)
        sources.add(source)
    if outputs != actual:
        reject(f"library inventory differs from lock: extra={sorted(actual - outputs)}, missing={sorted(outputs - actual)}")
    return True


# The complete reviewed Mini guest closure, independent of Cargo and the
# vendoring lock. Each added dependency needs its own reviewed content hash.
APPROVED_UNITS = {
    "library/core/budget_growth_v2.atto": "5d5d6baf82a03f6f46864f3bd461ed24a00b854d0f349606b817af7f3f86eba7",
    "library/core/html_text_width_v1.atto": "5269bef3fc9214df54da131d68ca681ec1f531f0aeb4c4d0eb56d4d1ee5d0459",
    "library/core/identity.atto": "bed9da0b8cc8c9bee0e6e7fe302df1a1b2734699fd220f59af8a52ac67c18688",
    "library/core/perf_ids.atto": "b5dc78d384ff747b35c38b512fba14a17ada610d85374ac0242797165c00ff8e",
    "library/core/u32_endian.atto": "68c318400ae3d94689ae81d0fd6bf0e29f54990def2ddd859732a2fd9825090c",
}


def require_reviewed_units(root):
    for path in inventory(root):
        if hashlib.sha256((root / path).read_bytes()).hexdigest() != APPROVED_UNITS.get(path):
            reject(f"unreviewed Mini unit or dependency: {path}")


def require_trusted_pin(root, expected):
    lock = json.loads((root / LOCK).read_text(encoding="utf-8"), object_pairs_hook=unique_object)
    upstream = lock["upstream"]
    if not isinstance(upstream, dict) or set(upstream) != {"commit", "tree"} or upstream["commit"] != expected or not isinstance(upstream["tree"], str) or not re.fullmatch(r"[0-9a-f]{40}", upstream["tree"]):
        reject("library source lock must use the separately approved profile revision")


def main():
    root = Path(__file__).resolve().parent.parent
    if not audit(root):
        print("MINI_LIBRARY_BOOTSTRAP_EMPTY (not library execution evidence)")
        return
    # Supplied by a trusted CI checkout pinned independently of the source lock.
    # No implicit network fetch and no execution of code selected by the lock.
    tool = os.environ.get("ATTO_COMMON_TOOL_ROOT")
    expected = os.environ.get("ATTO_COMMON_TOOL_COMMIT", "")
    if not tool or not re.fullmatch(r"[0-9a-f]{40}", expected):
        reject("adopted libraries require a separately pinned shared profile tool")
    require_reviewed_units(root)
    require_trusted_pin(root, expected)
    env = dict(os.environ, GIT_NO_REPLACE_OBJECTS="1")
    head = subprocess.check_output(["git", "-C", tool, "rev-parse", "HEAD"], env=env, text=True).strip()
    if head != expected:
        reject("shared profile tool checkout differs from trusted pin")
    if subprocess.check_output(["git", "-C", tool, "status", "--porcelain", "--untracked-files=all"], env=env, text=True).strip():
        reject("shared profile tool checkout is not clean")
    subprocess.run(["cargo", "run", "--locked", "--manifest-path",
                    str(Path(tool) / "tools/atto-stdlib/Cargo.toml"), "--",
                    "--compiler", str(root), "check-profile", "--backend", "mini",
                    "--upstream", tool], check=True, env=env)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        print(f"Mini library profile: {exc}", file=sys.stderr)
        sys.exit(1)
