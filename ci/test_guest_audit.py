"""Link actual negative fixtures, including a dependency pulled from an archive."""
from pathlib import Path
import subprocess
import tempfile
import unittest

from audit_guest import audit


class GuestAudit(unittest.TestCase):
    def test_link_closure(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def run(*args):
                subprocess.run(args, cwd=root, check=True)

            def compile_unit(name, source):
                (root / (name + ".c")).write_text(source)
                run("cc", "-c", "-ffreestanding", "-fno-stack-protector",
                    name + ".c", "-o", name + ".o")

            compile_unit("base", "void atto_mini_eval(void){} void _start(void){}")
            run("ld", "-static", "base.o", "-o", "clean")
            audit(root / "clean")
            run("strip", "-o", "stripped", "clean")
            with self.assertRaisesRegex(ValueError, "symbol table"):
                audit(root / "stripped")
            for name in ("actor_spawn", "supervisor_restart", "atto_theatre",
                         "tenant_vm_start", "unreviewed_service"):
                with self.subTest(name=name):
                    compile_unit("service", f"void {name}(void){{}}")
                    compile_unit("caller", f"extern void {name}(void);"
                                 f"void atto_mini_eval(void){{{name}();}} void _start(void){{}}")
                    run("ar", "rcs", "service.a", "service.o")
                    run("ld", "-static", "caller.o", "service.a", "-o", "bad")
                    with self.assertRaisesRegex(ValueError, name):
                        audit(root / "bad")
