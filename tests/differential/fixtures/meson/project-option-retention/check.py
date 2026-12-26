#!/usr/bin/env python3
import os
from pathlib import Path
import subprocess
import sys

build = Path(sys.argv[1])
ninja = os.environ.get('NINJA', 'ninja')
# The harness edits project defaults, option choices/bounds and child defaults
# after the first build. Real regeneration must retain the accepted values.
assert (build / 'values.txt').read_bytes() == b'project-x\nx\n5\n'
assert (build / 'subprojects/child/value.txt').read_bytes() == b'child-x\n'
result = subprocess.run([ninja, '-C', str(build)], capture_output=True, text=True)
assert result.returncode == 0, result
assert (build / 'values.txt').read_bytes() == b'project-x\ny\n7\n'
assert (build / 'subprojects/child/value.txt').read_bytes() == b'child-x\n'
idle = subprocess.run([ninja, '-C', str(build)], capture_output=True, text=True)
assert idle.returncode == 0 and 'no work to do' in idle.stdout, idle
