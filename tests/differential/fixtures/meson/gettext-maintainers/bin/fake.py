#!/usr/bin/env python3
# Synthetic marker producers: check actual tool arguments, not gettext output.
import os
from pathlib import Path
import sys

name, *args = sys.argv[1:]
if args == ['--version']:
    print(f'{name} (GNU gettext-tools) 0.26')
    sys.exit(0)

def arg(flag):
    return args[args.index(flag) + 1]

if name == 'msgfmt':
    output = Path(arg('-o'))
    source = Path(args[args.index('-o') + 2])
    assert '--check' in args
    output.write_bytes(b'mo:' + source.read_bytes())
elif name == 'xgettext':
    source = Path(arg('-p'))
    domain = 'dynamic' if source.name == 'dynamic' else 'probe'
    assert f'--package-name={domain}' in args and '-k_' in args and '--keyword=foo' in args
    files = Path(arg('-f'))
    assert files == source / ('POTFILES.in' if (source / 'POTFILES.in').exists() else 'POTFILES')
    assert files.read_text() == 'main.c\n'
    assert (Path(arg('-D')) / 'main.c').is_file()
    assert os.environ.get('GETTEXTDATADIRS') == str(source / 'data')
    if (source / 'fail-xgettext').exists():
        sys.exit(23)
    Path(arg('-o')).write_bytes(f'pot:{domain}\n'.encode())
elif name == 'msgmerge':
    assert args[0] == '-q' and len(args) == 3
    source, pot = map(Path, args[1:])
    print('merge:' + source.read_text().strip() + ':' + pot.read_text().strip())
    if (source.parent / 'fail-msgmerge').exists():
        sys.exit(24)
elif name == 'msginit':
    assert '--no-translator' in args
    Path(arg('--output-file')).write_bytes(b'init:' + arg('--locale').encode() + b':' + Path(arg('--input')).read_bytes())
else:
    raise AssertionError(name)
