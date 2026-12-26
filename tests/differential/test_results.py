#!/usr/bin/env python3
"""Print the results in a build directory's testlog.json for comparison.

Keeps the tests that ran, their results, exit statuses, commands and output.
Drops times, the environment and the order in which parallel tests finished.
"""
import json
import pathlib
import sys

build = pathlib.Path(sys.argv[1])
log = build / 'meson-logs' / (sys.argv[2] + '.json')
if not log.exists():
    print('no test log')
    sys.exit()


def normalize(text):
    for path in str(build), str(build.resolve()), '/'.join(build.parts[-2:]):
        text = text.replace(path, '@BUILD@')
    return text


entries = []
for line in log.read_text(encoding='utf-8').splitlines():
    entry = json.loads(line)
    # gluon also logs why a TAP stream was rejected; Meson only prints it.
    stderr = [
        text for text in entry.get('stderr', '').splitlines()
        if text and not text.startswith(('TAP parsing error: ', 'Bail out! '))
    ]
    entries.append(normalize(json.dumps({
        'name': entry['name'],
        'result': entry['result'],
        'is_fail': entry['is_fail'],
        'returncode': entry['returncode'],
        'command': entry['command'],
        'stdout': entry['stdout'].splitlines(),
        'stderr': stderr,
    }, indent=1)))
print('\n'.join(sorted(entries)))
