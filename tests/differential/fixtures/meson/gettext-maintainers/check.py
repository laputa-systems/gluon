#!/usr/bin/env python3
"""Verify bytes and metadata, restoring shared scratch source even on failure."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

source, build = map(Path, sys.argv[1:])
po = source / 'po'
dynamic = source / 'dynamic'
ninja = os.environ.get('NINJA', 'ninja')
# Reference update-po looks up xgettext at execution time. Keep the
# fixture tools available without changing which Ninja was selected.
env = dict(os.environ, PATH=str(source / 'bin') + os.pathsep + os.environ.get('PATH', ''))

def run(*targets, fails=False):
    result = subprocess.run([ninja, '-C', str(build), *targets], capture_output=True, text=True, env=env)
    assert (result.returncode != 0) == fails, (targets, result.returncode, result.stdout, result.stderr)

files = [po / name for name in ('de.po', 'fr.po', 'probe.pot', 'POTFILES.in', 'POTFILES', 'fail-xgettext', 'fail-msgmerge')]
files += [dynamic / name for name in ('LINGUAS', 'de.po', 'fr.po', 'dynamic.pot')]
originals = {file: file.read_bytes() if file.exists() else None for file in files}
mo = [build / 'po' / lang / 'LC_MESSAGES' / 'probe.mo' for lang in ('de', 'fr')]
try:
    assert not any(file.exists() for file in [*mo, po / 'probe.pot', dynamic / 'dynamic.pot',
                                               build / 'dynamic/de/LC_MESSAGES/dynamic.mo']), 'default build ran translator targets'
    records = json.loads((build / 'meson-info/intro-targets.json').read_text())
    # The identifier and paths are part of the observable projection, not
    # the complete Meson introspection schema. Test root and subdirectory rows.
    expected = [
        ('probe-pot', 'run', 'po', 'probe-pot'),
        ('probe-de.mo', 'custom', 'po/de/LC_MESSAGES', 'probe.mo'),
        ('probe-fr.mo', 'custom', 'po/fr/LC_MESSAGES', 'probe.mo'),
        ('probe-gmo', 'alias', 'po', 'probe-gmo'),
        ('probe-update-po', 'run', 'po', 'probe-update-po'),
        ('returned-pot', 'alias', 'po', 'returned-pot'),
        ('returned-update', 'alias', 'po', 'returned-update'),
        ('ordinary-run', 'run', '', 'ordinary-run'),
        ('ordinary-alias', 'alias', '', 'ordinary-alias'),
        ('dynamic-pot', 'run', 'dynamic', 'dynamic-pot'),
        ('dynamic-de.mo', 'custom', 'dynamic/de/LC_MESSAGES', 'dynamic.mo'),
        ('dynamic-gmo', 'alias', 'dynamic', 'dynamic-gmo'),
        ('dynamic-update-po', 'run', 'dynamic', 'dynamic-update-po'),
    ]
    def project(row):
        name, kind, subdir, filename = row
        prefix = hashlib.sha256(subdir.encode()).hexdigest()[:7] + '@@' if subdir else ''
        return (name, kind, prefix + name + ('@cus' if kind == 'custom' else '@run'),
                str(source / subdir / 'meson.build'), (str(build / subdir / filename),))
    actual = [(row['name'], row['type'], row['id'], row['defined_in'], tuple(row['filename'])) for row in records]
    assert sorted(actual) == sorted(map(project, expected)), actual
    run('probe-gmo')
    assert [file.read_bytes() for file in mo] == [b'mo:de-old\n', b'mo:fr-old\n']
    run('probe-pot')
    assert (po / 'probe.pot').read_bytes() == b'pot:probe\n'
    (po / 'probe.pot').unlink()
    (po / 'fr.po').unlink()
    run('probe-update-po')
    assert (po / 'de.po').read_bytes() == b'merge:de-old:pot:probe\n'
    assert (po / 'fr.po').read_bytes() == b'init:fr:pot:probe\n'
    # Failed captured output must leave the existing translation untouched.
    (po / 'fail-msgmerge').touch()
    run('probe-update-po', fails=True)
    assert (po / 'de.po').read_bytes() == b'merge:de-old:pot:probe\n'
    (po / 'fail-msgmerge').unlink()
    (po / 'fail-xgettext').touch()
    run('probe-update-po', fails=True)
    assert (po / 'de.po').read_bytes() == b'merge:de-old:pot:probe\n'
    (po / 'fail-xgettext').unlink()
    # Fallback POTFILES and returned groups must actually run again.
    (po / 'POTFILES.in').unlink()
    (po / 'POTFILES').write_text('main.c\n')
    (po / 'probe.pot').unlink()
    run('returned-pot')
    assert (po / 'probe.pot').read_bytes() == b'pot:probe\n'
    run('returned-update')
    assert (po / 'de.po').read_bytes() == b'merge:merge:de-old:pot:probe:pot:probe\n'
    assert (po / 'fr.po').read_bytes() == b'merge:init:fr:pot:probe:pot:probe\n'
    (po / 'POTFILES').unlink()
    run('probe-pot', fails=True)
    # An implicit LINGUAS list is read again by the update target at runtime,
    # independently of the .mo roster configured at setup.
    (dynamic / 'LINGUAS').write_text('# changed after setup\n\n  fr  \n')
    run('dynamic-update-po')
    assert (dynamic / 'de.po').read_bytes() == b'dynamic-de-old\n'
    assert (dynamic / 'fr.po').read_bytes() == b'init:fr:pot:dynamic\n'
    assert (dynamic / 'dynamic.pot').read_bytes() == b'pot:dynamic\n'
finally:
    for file, contents in originals.items():
        if contents is None:
            file.unlink(missing_ok=True)
        else:
            file.write_bytes(contents)
