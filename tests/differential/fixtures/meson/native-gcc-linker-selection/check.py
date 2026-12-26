#!/usr/bin/env python3
"""Exercise actual native compiler/linker selection with each harness tool pair."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def run(args, env=None):
    return subprocess.run(args, env=env, capture_output=True, text=True)


gcc, gxx = shutil.which('gcc'), shutil.which('g++')
if not gcc or not gxx or any('Free Software Foundation' not in run([cc, '--version']).stdout for cc in [gcc, gxx]):
    print('UNSUPPORTED: native GCC/G++ not available')
    sys.exit(0)
probe = run([gcc, '-Wl,--version', '-fuse-ld=bfd'])
if probe.returncode != 0 or 'GNU ld' not in probe.stdout + probe.stderr:
    print('UNSUPPORTED: GNU BFD linker not available for native GCC')
    sys.exit(0)

meson = shutil.which('meson')
ninja = os.environ.get('NINJA', 'ninja')
assert meson
base_env = dict(os.environ)
for name in ('CC', 'CXX', 'CC_LD', 'CXX_LD', 'CFLAGS', 'CXXFLAGS', 'CPPFLAGS', 'LDFLAGS'):
    base_env.pop(name, None)
base_env['NINJA'] = ninja
base_env['LC_ALL'] = 'C'


def check_case(root, name, env, expected, native=None, fail=False, language='both', reconfigure=False):
    case = root / name
    source, build = case / 'src', case / 'build'
    source.mkdir(parents=True)
    log = case / 'compiler.jsonl'
    for prefix, compiler in [('c', gcc), ('cpp', gxx)]:
        wrapper = case / (prefix + '-compiler')
        wrapper.write_text(f'''#!{sys.executable}
import json, os, sys
with open({str(log)!r}, 'a') as out:
    out.write(json.dumps([{prefix!r}, *sys.argv[1:]]) + '\\n')
os.execv({compiler!r}, [{compiler!r}, *sys.argv[1:]])
''')
        wrapper.chmod(0o755)
    text = "project('linker', 'c', 'cpp')\n" if language == 'both' else "project('linker', 'c')\n"
    for lang, prefix, suffix in [('c', 'C', 'c'), ('cpp', 'CPP', 'cpp')]:
        if lang == 'cpp' and language != 'both':
            continue
        (source / f'main.{suffix}').write_text('int main(void) { return 0; }\n')
        text += f'''co = meson.get_compiler('{lang}')
assert(co.get_linker_id() == 'ld.bfd')
assert(co.has_link_argument('-Wl,--as-needed'))
assert(not co.has_link_argument('-Wl,--gluon-no-such-linker-option'))
assert(co.has_argument('-Wall'))
assert(co.links('int main(void) {{ return 0; }}'))
executable('{prefix.lower()}-app', 'main.{suffix}')
'''
    (source / 'meson.build').write_text(text)
    actual_env = {**base_env, **env, 'CC': str(case / 'c-compiler'), 'CXX': str(case / 'cpp-compiler')}
    if name == 'extra-compiler-arg':
        actual_env['CC'] += ' -pipe'
    args = [meson, 'setup', str(build), str(source)]
    if native is not None:
        machine = case / 'native.ini'
        machine.write_text('[binaries]\n' + native)
        args += ['--native-file', str(machine)]
    setup = run(args, actual_env)
    if fail:
        assert setup.returncode != 0, (name, setup.stdout, setup.stderr)
        return
    assert setup.returncode == 0, (name, setup.stdout, setup.stderr)
    before = [json.loads(line) for line in log.read_text().splitlines()]
    for lang in ('c', 'cpp') if language == 'both' else ('c',):
        calls = [row[1:] for row in before if row[0] == lang]
        selected = expected.get(lang, False)
        for argv in calls:
            if '-c' in argv or '-E' in argv:
                assert not any(arg.startswith('-fuse-ld=') for arg in argv), (name, argv)
        for flag in ('-Wl,--version', '-Wl,--gluon-no-such-linker-option'):
            relevant = [a for a in calls if flag in a]
            assert relevant, (name, lang, flag)
            assert all(('-fuse-ld=bfd' in a) == selected for a in relevant), (name, lang, flag, relevant)
        linked = [a for a in calls if any(str(x).endswith('testfile.c') or str(x).endswith('testfile.cpp') for x in a)
                  and '-c' not in a and '-E' not in a]
        assert linked and all(('-fuse-ld=bfd' in a) == selected for a in linked), (name, lang, linked)
    built = run([ninja, '-C', str(build)], actual_env)
    assert built.returncode == 0, (name, built.stdout, built.stderr)
    rows = [json.loads(line) for line in log.read_text().splitlines()][len(before):]
    for lang in ('c', 'cpp') if language == 'both' else ('c',):
        calls = [row[1:] for row in rows if row[0] == lang]
        compiles = [a for a in calls if '-c' in a]
        links = [a for a in calls if '-c' not in a]
        assert len(compiles) == len(links) == 1, (name, calls)
        assert not any(a.startswith('-fuse-ld=') for a in compiles[0])
        assert links[0].count('-fuse-ld=bfd') == int(expected.get(lang, False)), (name, links[0])
        if name == 'existing-env-flags':
            assert '--coverage' in compiles[0] and '--coverage' in links[0]
        if name == 'extra-compiler-arg' and lang == 'c':
            assert '-pipe' in compiles[0] and '-pipe' in links[0]
        subprocess.run([str(build / (lang + '-app'))], check=True)
    if reconfigure:
        changed = {**actual_env, 'CC_LD': 'not-a-linker'}
        rebuilt = run([meson, 'setup', '--reconfigure', str(build), str(source)], changed)
        assert rebuilt.returncode == 0, (name, rebuilt.stdout, rebuilt.stderr)
        assert '-fuse-ld=bfd' in (build / 'build.ninja').read_text(), name


def late(root, required):
    case = root / ('late-required' if required else 'late-optional')
    source = case / 'src'
    source.mkdir(parents=True)
    (source / 'meson.build').write_text("project('late')\nmessage('LATE=' + add_languages('c', native: false, required: " + str(required).lower() + ").to_string())\n")
    setup = run([meson, 'setup', str(case / 'build'), str(source)], {**base_env, 'CC': gcc, 'CC_LD': 'not-a-linker'})
    if required:
        assert setup.returncode != 0
    else:
        assert setup.returncode == 0 and 'LATE=false' in setup.stdout + setup.stderr


with tempfile.TemporaryDirectory(dir=sys.argv[1]) as temporary:
    root = Path(temporary)
    check_case(root, 'default', {}, {})
    check_case(root, 'cc-bfd', {'CC_LD': 'bfd'}, {'c': True}, reconfigure=True)
    check_case(root, 'cxx-bfd', {'CXX_LD': 'bfd'}, {'cpp': True})
    check_case(root, 'existing-env-flags', {'CC_LD': 'bfd', 'CXX_LD': 'bfd', 'CFLAGS': '--coverage', 'CXXFLAGS': '--coverage', 'LDFLAGS': '-Wl,--as-needed'}, {'c': True, 'cpp': True})
    check_case(root, 'extra-compiler-arg', {'CC_LD': 'bfd'}, {'c': True})
    check_case(root, 'multiword', {'CC_LD': 'bfd ignored'}, {'c': True})
    check_case(root, 'empty-env', {'CC_LD': ''}, {})
    check_case(root, 'native-wins-valid', {'CC_LD': 'not-a-linker'}, {'c': True}, native="c_ld = 'bfd'\n")
    check_case(root, 'native-cxx-list', {'CXX_LD': 'not-a-linker'}, {'cpp': True}, native="cpp_ld = ['bfd', 'ignored']\n")
    check_case(root, 'native-empty-list', {'CC_LD': 'bfd'}, {}, native='c_ld = []\n')
    check_case(root, 'invalid-c', {'CC_LD': 'not-a-linker'}, {}, fail=True)
    check_case(root, 'invalid-cxx', {'CXX_LD': 'not-a-linker'}, {}, fail=True)
    check_case(root, 'unused-invalid-cxx', {'CXX_LD': 'not-a-linker'}, {}, language='c')
    check_case(root, 'invalid-native', {'CC_LD': 'bfd'}, {}, native="c_ld = 'not-a-linker'\n", fail=True)
    check_case(root, 'invalid-type', {}, {}, native='c_ld = 42\n', fail=True)
    check_case(root, 'absolute-gcc', {'CC_LD': '/usr/bin/ld.bfd'}, {}, fail=True)
    if run([gcc, '-Wl,--version', '-fuse-ld=gold']).returncode != 0:
        check_case(root, 'unavailable-gold', {'CC_LD': 'gold'}, {}, fail=True)
    else:
        print('UNSUPPORTED: missing-gold negative (gold is available)')
    late(root, False)
    late(root, True)
