#!/usr/bin/env python3
"""Print the results in a build directory's test logs for comparison.

Keeps the tests that ran, their results, exit statuses, commands and output.
Drops times, the environment and the order in which parallel tests finished.
"""
import json
import pathlib
import sys
import xml.etree.ElementTree as et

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


# The JUnit log: suites, cases and failure counts, without times or output,
# which the JSON comparison above already covers.
junit = build / 'meson-logs' / (sys.argv[2] + '.junit.xml')
if not junit.exists():
    print('no junit log')
else:
    root = et.parse(junit).getroot()
    print('junit', root.tag, root.get('tests'), root.get('errors'), root.get('failures'))
    for suite in sorted(root.iter('testsuite'), key=lambda suite: suite.get('name')):
        print('suite', suite.get('name'), suite.get('tests'), suite.get('errors'),
              suite.get('failures'), suite.get('skipped'))
        for case in sorted(suite.iter('testcase'), key=lambda case: (case.get('classname'), case.get('name'))):
            outcome = [child.tag for child in case if child.tag != 'system-out' and child.tag != 'system-err']
            print('case', case.get('classname'), case.get('name'), outcome)
