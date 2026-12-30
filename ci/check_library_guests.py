"""Verify the compiler's actual library closure and execute pinned guest fixtures."""
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess as sp
import tempfile

from audit_guest import audit

COMMON = "62e56dff9f4d93e5fc30b145763f19939f8624b7"
PLATFORM = "f8501202bcfceed94b35e0586b3ebc69dd5bc239"
COMPILER = Path("target/release/atto-mini")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def snapshot(root, repo, sha):
    # Public data only. Never check out or execute a remote test harness.
    path = root / repo
    sp.run(["git", "init", "-q", path], check=True)
    git = ["git", "-C", path, "-c", "credential.helper="]
    sp.run([*git, "fetch", "--depth=1", "https://github.com/atto-lang/" + repo + ".git",
            sha], check=True, timeout=180)
    require(sp.check_output([*git, "rev-parse", "FETCH_HEAD"]).decode().strip() == sha, repo)
    print(repo, sha)
    return lambda name: sp.check_output([*git, "cat-file", "blob", sha + ":" + name])


def blob(data):
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def layers(common, pin):
    rows = json.loads(common("contracts/library-layers-v1.json"))["sources"]
    units = {r["path"]: r for r in rows}
    require(len(units) == len(rows), "duplicate layer entry")
    modules = list(csv.DictReader(common("contracts/stdlib-profiles-v1/modules.tsv")
                                  .decode().splitlines(), delimiter="\t"))
    profile = {m["path"]: m["layer"] for m in modules}
    require(len(modules) == len(profile) and profile.keys() == units.keys(), "catalog mismatch")
    rank = {"core": 0, "alloc": 1, "std": 2}
    for path, row in units.items():
        layer = row["layer"]
        require(profile[path] == layer and layer in rank, path)
        if layer == "core":
            require(row["capabilities"] == ["pure"], path)
        if layer == "alloc":
            require("allocator" in row["capabilities"], path)
        for dep in row["imports"]:
            require(rank[units[dep]["layer"]] <= rank[layer], (path, dep))
    lock = json.loads(Path("vendor/atto-stdlib/lock.json").read_bytes())
    require(lock["upstream"] == {"commit": pin["revision"], "tree": pin["tree"]}, "pin")
    require(len(lock["units"]) == 1, "unexpected bootstrap closure")
    unit = lock["units"][0]
    path = unit["source"]
    require(path == pin["path"] == "stdlib/core/identity.atto", path)
    require(units[path]["layer"] == "core" and not units[path]["imports"], path)
    data = common(path)
    require(data == Path(unit["output"]).read_bytes(), "canonical bytes")
    require(blob(data) == pin["gitBlob"], "canonical blob")
    require(hashlib.sha256(data).hexdigest() == pin["sha256"] == unit["source_sha256"]
            == unit["output_sha256"], "canonical digest")
    print("catalog entries", len(rows), "adopted", path, blob(data))


def run(root, name, data, accept, used):
    result = sp.run([COMPILER, "emit-object"], input=data, capture_output=True, timeout=20)
    if not accept:
        require(result.returncode == 1 and not result.stdout and
                result.stderr.startswith((b"E_MINI_PARSE:", b"E_MINI_IMPORT:",
                                          b"E_MINI_PROFILE:", b"E_MINI_HIR:")),
                (name, result.returncode, result.stderr))
        print(name, blob(data), "rejected without artifact")
        return
    require(result.returncode == 0, (name, result.stderr))
    obj, guest = root / "guest.o", root / "guest"
    obj.write_bytes(result.stdout)
    sp.run(["cc", "-nostdlib", "-static", "runtime/linux_x86_64_start.S", obj, "-o", guest],
           check=True, timeout=20)
    audit(guest)
    symbols = sp.check_output(["nm", "--defined-only", guest], text=True)
    found = re.findall(r"\batto_mini_fn_[0-9]+_identity$", symbols, re.M)
    require(len(found) == int(used), (name, symbols))
    require(sp.run([guest], timeout=5).returncode == 42, name)
    print(name, blob(data), "exit 42", hashlib.sha256(guest.read_bytes()).hexdigest())


def main():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        platform = snapshot(root, "atto-platform-conformance", PLATFORM)
        common = snapshot(root, "atto-common-source", COMMON)
        contract = json.loads(platform("contracts/atto-library-profile-import-candidates-v2.json"))
        layers(common, contract["canonicalSource"])
        expected = {"identity-typed", "identity-unused", "identity-unimported",
                    "identity-wrong-arity", "identity-duplicate", "identity-collision",
                    "mini-deploy-excluded", "mini-timeseries-excluded", "mini-actor-excluded"}
        for case in contract["cases"]:
            name = case["id"]
            expected.remove(name)
            data = platform(case["file"])
            require(blob(data) == case["gitBlob"], name)
            accept = name in ("identity-typed", "identity-unused")
            require(case["expected"] == ("EXECUTE_RETURN_42" if accept else "REJECT_NO_ARTIFACT"), name)
            run(root, name, data, accept, name == "identity-typed")
        require(not expected, expected)
        for kind, call in [("fnc identity as id", "id"), ("identity", "identity.identity"),
                           ("namespace identity as lib", "lib.identity"),
                           ("ns identity as lib", "lib.identity")]:
            for selector in ("core.identity", "'core.identity'", '"core.identity"'):
                src = f"import {kind} from {selector}; pub fnc main():int{{return {call}(42);}}"
                run(root, kind + " " + selector, src.encode(), True, True)


if __name__ == "__main__":
    main()
