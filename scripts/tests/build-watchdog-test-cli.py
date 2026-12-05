#!/usr/bin/env python3
"""Exercise the Nextest setup boundary without a real build."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "build-watchdog-test-cli.py"


class CliSetup(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.cargo = self.root / "cargo"
        self.cargo.write_text(
            "#!/usr/bin/env python3\nimport os,sys,json\n"
            "open(os.environ['ARGUMENTS'],'w').write(json.dumps(sys.argv[1:]))\n"
            "print(os.environ['ARTIFACTS'])\n"
            "sys.exit(int(os.environ.get('BUILD_EXIT','0')))\n"
        )
        self.cargo.chmod(0o755)
        self.env = dict(os.environ, CARGO=str(self.cargo),
                        ARGUMENTS=str(self.root / "args"),
                        NEXTEST_ENV=str(self.root / "environment"))

    def run_setup(self, executable, exit_code=0):
        self.env["ARTIFACTS"] = json.dumps({
            "reason": "compiler-artifact", "target": {"name": "ariadne", "kind": ["bin"]},
            "executable": executable,
        })
        self.env["BUILD_EXIT"] = str(exit_code)
        return subprocess.run([sys.executable, str(SCRIPT)], env=self.env,
                              capture_output=True, text=True, timeout=10)

    def test_each_run_builds_and_exports_the_current_cargo_executable(self):
        for binary in ["/first target/debug/ariadne", "/changed target/debug/ariadne"]:
            result = self.run_setup(binary)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual((self.root / "environment").read_text().splitlines()[-1],
                             f"ARIADNE_TEST_CLI={binary}")
        self.assertEqual(json.loads((self.root / "args").read_text()),
                         ["build", "--locked", "-p", "ariadne-cli", "--bin", "ariadne",
                          "--message-format=json"])

    def test_a_failed_build_does_not_export_an_old_executable(self):
        result = self.run_setup("/old/ariadne", exit_code=1)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.root / "environment").exists())

    def test_a_missing_artifact_fails_setup(self):
        result = self.run_setup(None)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.root / "environment").exists())


if __name__ == "__main__":
    unittest.main()
