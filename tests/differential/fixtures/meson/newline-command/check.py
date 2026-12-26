#!/usr/bin/env python3
import json
import os
from pathlib import Path
import subprocess
import sys

build = Path(sys.argv[1])
ninja = os.environ.get('NINJA', 'ninja')
tail = ['', 'dollar$coin:note', 'quote\'and"tab\t', '--help']

def run(*targets, idle=False, fail=False):
    result = subprocess.run([ninja, '-C', str(build), *targets], capture_output=True, text=True)
    assert (result.returncode != 0) == fail, (targets, result.stdout, result.stderr)
    if idle:
        assert 'no work to do' in result.stdout, (targets, result.stdout, result.stderr)

def check(name, args, env=False, feed=False):
    expected = dict(args=args, mark='mark\nline' if env else os.environ.get('GLU71_MARK'),
                    existing='prefix:base' if env else os.environ.get('GLU71_EXISTING'))
    if feed:
        expected['feed'] = b'feed\nbytes\n'.hex()
    assert json.loads((build / name).read_text()) == expected, name

# The harness edits meson.build after the first build. Verify bytes before and
# after regeneration and the subsequent idle edge, independently on each side.
check('line.json', ['first\nsecond', *tail])
check('plain.json', ['first second', *tail])
check('crlf.json', ['a\r\nb\n', 'safe'])
check('env.json', ['first second', *tail], env=True)
check('capture.json', ['first\nsecond', *tail], env=True, feed=True)
run('line.json', 'capture.json')
check('line.json', ['first\nchanged', *tail])
check('capture.json', ['first\nchanged', *tail], env=True, feed=True)
run('line.json', 'capture.json', idle=True)
run('plain.json', 'crlf.json', 'env.json', idle=True)
run('run-newline')
check('run.json', ['first\nchanged', *tail])
run('failed.json', fail=True)
assert not (build / 'failed.json').exists()
