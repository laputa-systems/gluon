#!/usr/bin/env python3
"""Verify actual compile argument order and runnable targets for each tool."""
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys

source, build = (Path(p).resolve() for p in sys.argv[1:])
commands = json.loads((build / 'compile_commands.json').read_text())


def paths(command):
    args = iter(command.get('arguments') or shlex.split(command['command']))
    observed = []
    for arg in args:
        if arg in ('-I', '-isystem'):
            flag, path = arg, next(args)
        elif arg.startswith('-isystem'):
            flag, path = '-isystem', arg[8:]
        elif arg.startswith('-I'):
            flag, path = '-I', arg[2:]
        else:
            continue
        resolved = Path(os.path.abspath(Path(command['directory']) / path))
        for root, label in [(source, 'source'), (build, 'build')]:
            for name in ('one', 'two', 'three', 'warn'):
                if resolved == root / name:
                    observed.append((flag, f'{label}:{name}'))
    return observed


def system(*dirs):
    return [('-isystem', p) for d in dirs for p in (f'source:{d}', f'build:{d}')]


def ordinary(*dirs):
    return [('-I', p) for d in dirs for p in (f'build:{d}', f'source:{d}')]


expected = {
    'direct-warning': [('-isystem', 'source:warn')],
    'cpp-warning': [('-isystem', 'source:warn')],
    'direct-order': system('two', 'one'),
    'ordinary-order': ordinary('one', 'two'),
    'mixed-order': ordinary('one') + system('two'),
    'repeated-system': system('two', 'one'),
    'repeated-mixed': ordinary('one', 'two') + system('one'),
    'subdir-declaration': system('one'),
    'nested-internal': system('one', 'two') + [('-isystem', 'source:three')],
    'kept-internal': system('one', 'two'),
    'dropped-internal': [],
    'internal-warning': [('-isystem', 'source:warn')],
}
for target, wanted in expected.items():
    rows = [row for row in commands if Path(row['output']).parts[0] == target + '.p']
    assert len(rows) == 1, (target, rows)
    assert paths(rows[0]) == wanted, (target, paths(rows[0]), wanted)
    subprocess.run([str(build / target)], check=True)
