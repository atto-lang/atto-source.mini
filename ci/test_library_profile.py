import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from audit_library_profile import audit, require_trusted_pin, require_reviewed_units


class InventoryTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        (self.root / "library/core").mkdir(parents=True)

    def source(self, name="cmp.atto"):
        (self.root / "library/core" / name).write_text("test\n", encoding="utf-8")

    def lock(self, units):
        path = self.root / "vendor/atto-stdlib/lock.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({"version": 1, "upstream": {}, "units": units}), encoding="utf-8")

    def test_empty_bootstrap(self):
        self.assertFalse(audit(self.root))

    def test_unlocked_source_rejected(self):
        self.source()
        with self.assertRaisesRegex(ValueError, "requires a verified"):
            audit(self.root)

    def test_legacy_source_rejected(self):
        self.source("actor.ores")
        with self.assertRaises(ValueError):
            audit(self.root)

    def test_symlink_rejected(self):
        (self.root / "library/core/hidden.atto").symlink_to("/etc/passwd")
        with self.assertRaisesRegex(ValueError, "symlink"):
            audit(self.root)

    def test_locked_inventory_and_extra_source(self):
        self.source()
        self.lock([{"source": "stdlib/core/cmp.atto", "output": "library/core/cmp.atto"}])
        self.assertTrue(audit(self.root))
        self.source("hidden.atto")
        with self.assertRaisesRegex(ValueError, "inventory differs"):
            audit(self.root)

    def test_lock_missing_source_rejected(self):
        self.lock([{"source": "stdlib/core/cmp.atto", "output": "library/core/cmp.atto"}])
        with self.assertRaisesRegex(ValueError, "inventory differs"):
            audit(self.root)

    def test_alias_rejected(self):
        self.source()
        self.lock([{"source": "stdlib/std/cmp.atto", "output": "library/core/cmp.atto"}])
        with self.assertRaisesRegex(ValueError, "noncanonical"):
            audit(self.root)

    def test_source_pin_is_independent_of_lock(self):
        self.source()
        self.lock([{"source": "stdlib/core/cmp.atto", "output": "library/core/cmp.atto"}])
        path = self.root / "vendor/atto-stdlib/lock.json"
        lock = json.loads(path.read_text(encoding="utf-8"))
        lock["upstream"] = {"commit": "a" * 40, "tree": "b" * 40}
        path.write_text(json.dumps(lock), encoding="utf-8")
        require_trusted_pin(self.root, "a" * 40)
        with self.assertRaisesRegex(ValueError, "separately approved"):
            require_trusted_pin(self.root, "c" * 40)

    def test_inventory_walk_error_fails_closed(self):
        def fail_walk(*args, **kwargs):
            kwargs["onerror"](PermissionError("unreadable subtree"))
        with patch("audit_library_profile.os.walk", side_effect=fail_walk):
            with self.assertRaisesRegex(PermissionError, "unreadable subtree"):
                audit(self.root)

    def test_literal_backslash_source_rejected(self):
        self.source()
        self.lock([{"source": "stdlib/core/a\\\\cmp.atto", "output": "library/core/a\\\\cmp.atto"}])
        with self.assertRaisesRegex(ValueError, "invalid shared-source input"):
            audit(self.root)

    def test_new_dependency_and_hidden_import_rejected(self):
        unit = self.root / "library/core/identity.atto"
        unit.write_bytes((Path(__file__).resolve().parents[1] / "library/core/identity.atto").read_bytes())
        require_reviewed_units(self.root)
        self.source("extra.atto")
        with self.assertRaisesRegex(ValueError, "unreviewed"):
            require_reviewed_units(self.root)
        (unit.parent / "extra.atto").unlink()
        unit.write_text("import fnc hidden from core.theatre;\n" + unit.read_text())
        with self.assertRaisesRegex(ValueError, "unreviewed"):
            require_reviewed_units(self.root)

    def test_variant_rejected(self):
        self.source()
        self.lock([{"source": "stdlib/core/cmp.atto", "output": "library/core/cmp.atto", "variant_reason": "fake"}])
        with self.assertRaisesRegex(ValueError, "separate admission"):
            audit(self.root)


if __name__ == "__main__":
    unittest.main()
