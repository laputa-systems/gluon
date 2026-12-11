#!/usr/bin/env python3
import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
MARKER = 'oracle-edge '


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def invoke(argv, cwd, env):
    result = subprocess.run([str(x) for x in argv], cwd=cwd, env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                            timeout=120)
    return result.returncode, result.stdout


def executable(path, name, version_args, expected):
    path = Path(path).resolve(strict=True)
    if not os.access(path, os.X_OK):
        raise ValueError(f'{name} is not executable: {path}')
    code, output = invoke([path, *version_args], ROOT, os.environ.copy())
    if code or not expected(output):
        raise ValueError(f'{name} version check failed: {output.strip()}')
    print(f'{name}: {path} sha256={digest(path)} version={output.splitlines()[0]}')
    return path


def setup(tool, kind, src, parent, options, env):
    parent.mkdir()
    if kind == 'gluon':
        build = parent / 'builddir'
        args = [tool, 'setup', src, *options]
    elif kind == 'muon':
        build = parent / 'build'
        args = [tool, 'setup', *options, build]
        parent = src
    else:
        build = parent / 'build'
        args = [tool, 'setup', build, src, *options]
    code, output = invoke(args, parent, env)
    return build, code, output


def build(ninja, build_dir, env):
    code, output = invoke([ninja, '-C', build_dir], build_dir.parent, env)
    return code, len(re.findall(r'^' + re.escape(MARKER), output, re.MULTILINE)), output


def observe(kind, tool, ninja, work, env):
    source = work / (kind + '-source')
    shutil.copytree(HERE / 'fixture', source)
    build_dir, code, output = setup(tool, kind, source, work / kind, ['-Danswer=41'], env)
    if code:
        raise ValueError(f'{kind} setup failed ({code}):\n{output}')
    code, initial_edges, output = build(ninja, build_dir, env)
    if code:
        raise ValueError(f'{kind} build failed ({code}):\n{output}')
    code, first, output = build(ninja, build_dir, env)
    if code or first:
        raise ValueError(f'{kind} no-op failed: exit={code} edges={first}\n{output}')
    code, before = invoke([build_dir / 'probe'], build_dir, env)
    if code:
        raise ValueError(f'{kind} executable failed ({code}): {before}')
    generated = (build_dir / 'generated.txt').read_text()
    header = source / 'value.h'
    header.write_text('#define DELTA 2\n')
    code, rebuild_edges, output = build(ninja, build_dir, env)
    if code or not rebuild_edges:
        raise ValueError(f'{kind} header rebuild failed: exit={code} edges={rebuild_edges}\n{output}')
    code, after = invoke([build_dir / 'probe'], build_dir, env)
    if code:
        raise ValueError(f'{kind} rebuilt executable failed ({code}): {after}')
    code, final_edges, output = build(ninja, build_dir, env)
    if code or final_edges:
        raise ValueError(f'{kind} final no-op failed: exit={code} edges={final_edges}\n{output}')
    print(f'{kind}: setup=0 build=0 initial_edges={initial_edges} noop={first} '
          f'header_rebuild_edges={rebuild_edges} final_noop={final_edges} '
          f'before={before.strip()!r} after={after.strip()!r} custom={generated.strip()!r}')
    return before, after, generated, rebuild_edges


def main():
    parser = argparse.ArgumentParser(description='Opt-in informational Muon/Meson/Gluon diagnostic')
    parser.add_argument('--meson', required=True)
    parser.add_argument('--muon', required=True)
    parser.add_argument('--muon-sha256', required=True)
    parser.add_argument('--muon-source', required=True)
    parser.add_argument('--meson-wheel')
    parser.add_argument('--ninja', required=True)
    parser.add_argument('--gluon')
    parser.add_argument('--gluon-revision')
    parser.add_argument('--reference-only', action='store_true')
    parser.add_argument('--inject-mismatch', action='store_true')
    args = parser.parse_args()
    if bool(args.gluon) == args.reference_only:
        parser.error('provide --gluon or explicitly request --reference-only')
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    if args.gluon and args.gluon_revision != revision:
        parser.error('--gluon-revision must assert the current checkout revision')
    meson = executable(args.meson, 'meson', ['--version'], lambda s: s.strip() == '1.12.1')
    ninja = executable(args.ninja, 'ninja', ['--version'], lambda s: s.strip() == '1.13.2')
    muon = executable(args.muon, 'muon', ['version'], lambda s: s.splitlines()[0] == 'muon 0.7.0')
    if digest(muon) != args.muon_sha256.lower():
        raise ValueError('muon executable checksum differs from --muon-sha256')
    source_archive = Path(args.muon_source).resolve(strict=True)
    source_hash = digest(source_archive)
    if source_hash != '573a3137e2a478e84e71dbbaf874623f7bc9848cf3367c948016ed284e8d637c':
        raise ValueError('muon source archive checksum does not match the pin')
    if args.meson_wheel:
        wheel = Path(args.meson_wheel).resolve(strict=True)
        if digest(wheel) != '930bc7542cbd9f57009e182fd014eba48cf1a0180a7b9006d2d32d8f168d8b02':
            raise ValueError('meson wheel checksum does not match the pin')
        print(f'meson wheel: {wheel} sha256={digest(wheel)} (caller asserts executable uses it)')
    gluon = Path(args.gluon).resolve(strict=True) if args.gluon else None
    if gluon:
        if not os.access(gluon, os.X_OK) or digest(gluon) in (digest(meson), digest(muon)):
            raise ValueError('gluon must be an executable distinct from both references')
        print(f'gluon: {gluon} sha256={digest(gluon)} asserted_checkout={args.gluon_revision}')
    print(f'muon source: {source_archive} sha256={source_hash} '
          '(caller asserts executable was built from this archive)')
    env = os.environ.copy()
    env.update(LC_ALL='C', TZ='UTC', NINJA=str(ninja), NINJA_STATUS=MARKER + '%f/%t ',
               PATH=str(ninja.parent) + os.pathsep + env.get('PATH', ''))
    scratch = ROOT / '.work' / 'tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='muon-oracle-', dir=scratch) as temp:
        work = Path(temp)
        reference = observe('meson', meson, ninja, work, env)
        candidate = observe('muon', muon, ninja, work, env)
        if reference[:3] != ('42\n', '43\n', 'generated\n'):
            raise ValueError(f'Meson fixture produced unexpected artifacts: {reference!r}')
        if args.inject_mismatch:
            candidate = ('injected mismatch', *candidate[1:])
        if reference != candidate:
            print(f'MISMATCH fixture: meson={reference!r} muon={candidate!r}')
            return 1
        print('MATCH fixture: option, custom output, dependency propagation and idle rebuild')
        difference = work / 'difference'
        shutil.copytree(HERE / 'difference', difference)
        _, ref_exit, ref_log = setup(meson, 'meson', difference, work / 'difference-meson', [], env)
        _, muon_exit, muon_log = setup(muon, 'muon', difference, work / 'difference-muon', [], env)
        if ref_exit or not muon_exit or 'target declared with no linkable sources' not in muon_log:
            raise ValueError(f'difference probe unexpected: meson={ref_exit} muon={muon_exit}\n{ref_log}\n{muon_log}')
        print('KNOWN DIFFERENCE empty target sources: Meson accepts, Muon rejects (documented)')
        if not gluon:
            print('INCOMPLETE gluon: no same-revision executable supplied')
            return 2
        observed = observe('gluon', gluon, ninja, work, env)
        if observed != reference:
            print(f'MISMATCH fixture: meson={reference!r} gluon={observed!r}')
            return 1
        print('MATCH gluon fixture (source revision asserted by caller)')
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f'INCOMPLETE: {error}', file=sys.stderr)
        sys.exit(2)
