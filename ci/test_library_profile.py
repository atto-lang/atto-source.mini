import json
from pathlib import Path
import tempfile
import unittest

from audit_library_profile import audit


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

    def test_variant_rejected(self):
        self.source()
        self.lock([{"source": "stdlib/core/cmp.atto", "output": "library/core/cmp.atto", "variant_reason": "fake"}])
        with self.assertRaisesRegex(ValueError, "separate admission"):
            audit(self.root)


if __name__ == "__main__":
    unittest.main()
