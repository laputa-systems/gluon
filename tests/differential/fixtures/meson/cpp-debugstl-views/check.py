#!/usr/bin/env python3
import json
from pathlib import Path
import shlex
import subprocess
import sys

build = Path(sys.argv[1])
compiler, version = sys.argv[2:]
flags_by_target = {}
for entry in json.loads((build / 'compile_commands.json').read_text()):
    output = entry.get('output', '').split('.p/')[0].split('/')[-1]
    args = shlex.split(entry['command'])
    debug = '-D_GLIBCXX_DEBUG=1'
    if entry['file'].endswith('.c'):
        assert debug not in args and not any('_LIBCPP_HARDENING_MODE_DEBUG' in arg for arg in args), args
    elif entry['file'].endswith('probe.cpp'):
        flags_by_target[output] = args
        enabled = output in ('enabled', 'last-valid', 'undef')
        assert (debug in args) == enabled, args
        if enabled:
            assert args.count(debug) == 1, args
            if compiler == 'gcc':
                assert args.index('-fno-rtti') < args.index(debug), args
            elif compiler == 'clang':
                assert args.index(debug) < args.index('-fno-rtti'), args
                if int(version.split('.')[0]) >= 18:
                    clear = '-U_LIBCPP_HARDENING_MODE'
                    set_mode = '-D_LIBCPP_HARDENING_MODE=_LIBCPP_HARDENING_MODE_DEBUG'
                    assert args.index(debug) < args.index(clear) < args.index(set_mode) < args.index('-fno-rtti'), args
            if output == 'undef':
                assert args.index(debug) < args.index('-U_GLIBCXX_DEBUG'), args
assert set(flags_by_target) == {'enabled', 'disabled', 'last-valid', 'dict-off', 'undef'}
results = {}
for name in flags_by_target:
    result = subprocess.run([str(build / name)], check=True, capture_output=True, text=True)
    debug, size, library = result.stdout.split()
    assert int(debug) == int(name in ('enabled', 'last-valid')), (name, result.stdout)
    results[name] = (int(size), library)
if results['enabled'][1] == 'libstdc++':
    assert results['enabled'][0] != results['disabled'][0], results
    assert results['enabled'][0] == results['last-valid'][0], results
    assert results['disabled'][0] == results['dict-off'][0] == results['undef'][0], results
for name in ('c-only', 'subprojects/child/child-disabled', 'subprojects/inherit/child-inherited'):
    subprocess.run([str(build / name)], check=True)
