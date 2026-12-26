#!/usr/bin/env python3
from pathlib import Path
import sys

source, output = map(Path, sys.argv[1:])
output.write_bytes(b'checked:' + source.read_bytes())
