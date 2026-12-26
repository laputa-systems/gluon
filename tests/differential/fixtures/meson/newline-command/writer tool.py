#!/usr/bin/env python3
import json
import os
from pathlib import Path
import sys

mode, *args = sys.argv[1:]
if mode == 'capture':
    value = dict(args=args, mark=os.environ.get('GLU71_MARK'),
                 existing=os.environ.get('GLU71_EXISTING'), feed=sys.stdin.buffer.read().hex())
    print(json.dumps(value, sort_keys=True))
else:
    dest, *args = args
    if mode == 'fail':
        sys.exit(37)
    value = dict(args=args, mark=os.environ.get('GLU71_MARK'), existing=os.environ.get('GLU71_EXISTING'))
    Path(dest).write_text(json.dumps(value, sort_keys=True) + '\n')
