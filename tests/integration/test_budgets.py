"""Build the same five S31 probes without board access. No runtime estimates."""
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CLI = os.environ.get('EMBEDTS_TEST_COMPILER', ROOT / 'rust/target/debug/embedts')


class BudgetTests(unittest.TestCase):
    def test_dynamic_image_budgets(self):
        cases = [('budgets/nano.ts', 32), ('budgets/micro.ts', 52),
                 ('ui-host/pulse/scripts/main.tsx', 66), ('budgets/ui.tsx', 68),
                 ('budgets/full.tsx', 82)]
        with tempfile.TemporaryDirectory() as tmp:
            for name, kib in cases:
                with self.subTest(name=name):
                    out = Path(tmp) / (Path(name).stem + '.etapp')
                    subprocess.run([CLI, 'build', HERE / name, '--out', out, '--offline', '--locked',
                                    '--sdk', ROOT / 'typescript/packages/sdk'], check=True)
                    image = out.read_bytes()
                    self.assertEqual(image[:8], b'DGTSAOT\0')
                    abi, _, init, loaded, _, _, fixups = struct.unpack_from('<7I', image, 8)
                    self.assertEqual(abi, 4)
                    self.assertEqual(len(image), 36 + init + 4 * fixups)
                    self.assertLessEqual(max(len(image), loaded), kib * 1024)
