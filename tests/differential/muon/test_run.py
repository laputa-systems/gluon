import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]


class AdmissionTests(unittest.TestCase):
    def test_missing_tools_cannot_pass(self):
        scratch = ROOT / '.work' / 'tmp'
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=scratch) as directory:
            missing = Path(directory) / 'absent'
            result = subprocess.run(
                [sys.executable, str(HERE / 'run.py'), '--meson', str(missing),
                 '--ninja', str(missing), '--muon', str(missing), '--muon-source', str(missing),
                 '--muon-sha256', '0' * 64, '--reference-only'],
                cwd=ROOT, capture_output=True, text=True, env=os.environ.copy(),
            )
            self.assertEqual(result.returncode, 2)
            self.assertIn('INCOMPLETE:', result.stderr)
            self.assertNotIn('MATCH fixture', result.stdout)


if __name__ == '__main__':
    unittest.main()
