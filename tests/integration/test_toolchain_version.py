"""A release tag stamps a temporary checkout, not the registry or the branch."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[2]
LOCKS = ('Cargo.lock', 'tests/integration/headless/Cargo.lock', 'tests/integration/ui-host/Cargo.lock')
PINS = ('embedts-toolchain.json', 'packages/builder/package.json', 'packages/sdk/package.json')


class ToolchainVersion(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for path in ('scripts/stamp_toolchain.py', 'Cargo.toml', 'crates/builder/Cargo.toml', *LOCKS, *PINS):
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, self.root / path)

    def stamp(self, tag):
        return subprocess.run([sys.executable, 'scripts/stamp_toolchain.py', tag],
                              cwd=self.root, capture_output=True, text=True)

    def test_only_matching_pins_change(self):
        version = '1.2.3-dev.42'
        for _ in range(2):
            result = self.stamp('embedts-v' + version)
            self.assertEqual(result.returncode, 0, result.stderr)
        workspace = tomllib.loads((self.root / 'Cargo.toml').read_text())
        builder = tomllib.loads((self.root / 'crates/builder/Cargo.toml').read_text())
        self.assertEqual(workspace['workspace']['package']['version'], version)
        self.assertEqual(builder['dependencies']['embedts-runtime']['version'], '=' + version)
        for path in PINS:
            self.assertEqual(json.loads((self.root / path).read_text())['version'], version)
        for path in LOCKS:
            expected = tomllib.loads((ROOT / path).read_text())
            for package in expected['package']:
                if package['name'] in ('embedts-builder', 'embedts-runtime') and 'source' not in package:
                    package['version'] = version
            self.assertEqual(tomllib.loads((self.root / path).read_text()), expected)

    def test_bad_tag_or_drift_rejected_before_writes(self):
        for tag in ('sdk-v1.2.3', 'embedts-v1.02.3', 'embedts-v1.2.3-dev.01', 'embedts-v1.2.3/other'):
            self.assertNotEqual(self.stamp(tag).returncode, 0, tag)
        (self.root / PINS[-1]).write_text('{"version":"different"}')
        self.assertNotEqual(self.stamp('embedts-v1.2.3').returncode, 0)
        for path in ('Cargo.toml', 'crates/builder/Cargo.toml', *LOCKS, *PINS[:-1]):
            self.assertEqual((self.root / path).read_bytes(), (ROOT / path).read_bytes())
