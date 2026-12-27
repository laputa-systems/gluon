#!/usr/bin/env python3
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys

build = Path(sys.argv[1])
ninja = os.environ.get('NINJA', 'ninja')

def run(*argv):
    return subprocess.run([str(x) for x in argv], capture_output=True, text=True)

for kind in ('preserve', 'system', 'non-system'):
    for suffix in ('first', 'system', 'normal', 'preserved', 'omitted', 'reset', 'default'):
        name = kind + '-' + suffix
        positive = suffix in ('system', 'default') or (kind == 'system' and suffix in ('first', 'preserved', 'omitted'))
        if positive:
            result = run(build / name)
            assert result.returncode == 1, (name, result.returncode, result.stdout, result.stderr)  # provider's first header wins
        else:
            result = run(ninja, '-C', build, name)
            assert result.returncode != 0 and 'unused_provider_function' in result.stdout + result.stderr, (name, result.returncode, result.stdout, result.stderr)
            assert not (build / name).exists(), name
    pcs = [(build / 'meson-private' / (kind + '-' + suffix + '.pc')).read_text().replace(kind + '-' + suffix, '<name>')
           for suffix in ('system', 'reset')]
    assert pcs[0] == pcs[1], pcs
    assert 'Requires: glu70-' + kind in pcs[0], pcs
    assert '/ordinary' not in pcs[0] and '/native' not in pcs[0], pcs

result = run(build / 'split-system')
assert result.returncode == 1, ('split-system', result.returncode, result.stdout, result.stderr)
result = run(ninja, '-C', build, 'split-normal')
assert result.returncode != 0 and 'unused_provider_function' in result.stdout + result.stderr, ('split-normal', result.returncode, result.stdout, result.stderr)
result = run(build / 'internal-system')
assert result.returncode == 0, ('internal-system', result.returncode, result.stdout, result.stderr)
result = run(build / 'internal-reset')
assert result.returncode == 0, ('internal-reset', result.returncode, result.stdout, result.stderr)
result = run(ninja, '-C', build, 'internal-normal')
assert result.returncode != 0 and 'unused_declared_function' in result.stdout + result.stderr, ('internal-normal', result.returncode, result.stdout, result.stderr)

# The wrapper changes its own declared includes, not its external child's
# ordinary provider include. Classify joined/paired flags independent of text.
for entry in json.loads((build / 'compile_commands.json').read_text()):
    if 'internal-system.p/' not in entry.get('output', ''):
        continue
    flags = shlex.split(entry['command'])
    includes = []
    i = 0
    while i < len(flags):
        word = flags[i]
        for prefix in ('-isystem', '-I'):
            if word == prefix:
                i += 1
                includes.append((prefix, flags[i]))
                break
            if word.startswith(prefix):
                includes.append((prefix, word[len(prefix):]))
                break
        i += 1
    assert any(kind == '-I' and '/ordinary' in path for kind, path in includes), includes
    assert any(kind == '-isystem' and '/internal' in path for kind, path in includes), includes
    break
else:
    raise AssertionError('missing internal-system compile command')
