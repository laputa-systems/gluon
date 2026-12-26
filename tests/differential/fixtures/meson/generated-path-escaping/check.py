#!/usr/bin/env python3
# The harness edits both source inputs after the first default/install build.
# Each side now builds exact path tokens by name, independently in its own tree.
import os
from pathlib import Path
import subprocess
import sys

build = Path(sys.argv[1])
ninja = os.environ.get('NINJA', 'ninja')


def run(*targets, idle=False):
    result = subprocess.run([ninja, '-C', str(build), *targets], capture_output=True, text=True)
    assert result.returncode == 0, (targets, result.stdout, result.stderr)
    if idle:
        assert 'no work to do' in result.stdout, (targets, result.stdout, result.stderr)


def contents(path, expected):
    assert (build / path).read_bytes() == expected, path

# The first default and install steps must have written actual output bytes.
contents('a b', b'root-initial\n')
contents('sub dir/a b', b'nested-initial\n')
contents('plain.txt', b'root-initial\n')
contents('cash$coin:note', b'root-initial\n')
# Named targets must be distinct from split words and rebuild from edited input.
for path in ('a b', 'sub dir/a b', 'plain.txt', 'cash$coin:note'):
    run(path)
    contents(path, b'nested-changed\n' if path.startswith('sub dir/') else b'root-changed\n')
    run(path, idle=True)
# Both explicit input and depends edges must refer to the same raw filename.
run('copy result', 'checked.txt', 'sub dir/copy result', 'sub dir/checked.txt')
contents('copy result', b'root-changed\n')
contents('checked.txt', b'checked:root-changed\n')
contents('sub dir/copy result', b'nested-changed\n')
contents('sub dir/checked.txt', b'checked:nested-changed\n')
run('alias group', 'nested-alias', idle=True)
run('run name')
contents('run-stamp', b'checked:root-changed\n')
run('special-alias')
contents('result$:file', b'root-changed\n')
run('special-alias', idle=True)
run(idle=True)
# Split phantom files must not appear as build outputs.
for path in ('a', 'b', 'copy', 'result', 'sub', 'dir/a'):
    assert not (build / path).exists(), path
