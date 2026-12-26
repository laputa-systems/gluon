#!/usr/bin/env python3
"""Compare how reference Ninja and gluon act on the same depfiles.

usage: depfiles.py REFERENCE_NINJA CANDIDATE_NINJA

Each case is built, built again, then rebuilt after an edit of each header,
with and without `deps = gcc`. Both tools must exit alike, run the command
the same number of times and record the same paths.
"""

import concurrent.futures
import os
import subprocess
import sys
import tempfile

# name: (depfile, headers that exist)
CASES = {
    "plain": (b"out: a.h b.h\n", [b"a.h", b"b.h"]),
    "utf-8": ("out: café.h\n".encode(), ["café.h".encode()]),
    "latin-1": (b"out: caf\xe9.h\n", [b"caf\xe9.h"]),
    "escaped-hash": (b"out: name\\#part.h\n", [b"name#part.h"]),
    "two-backslashes-hash": (b"out: x\\\\#p.h\n", [b"x\\#p.h"]),
    "raw-hash": (b"out: a.h#b.h\n", [b"a.h", b"b.h"]),
    "escaped-space": (b"out: a\\ b.h\n", [b"a b.h"]),
    "two-backslashes-space": (b"out: a\\\\ b.h\n", [b"a\\\\", b"b.h"]),
    "three-backslashes-space": (b"out: a\\\\\\ b.h c.h\n", [b"a\\ b.h", b"c.h"]),
    "dollars": (b"out: a$$b.h\n", [b"a$b.h"]),
    "backslash": (b"out: a\\b.h\n", [b"a\\b.h"]),
    "escaped-colon": (b"out: a\\:b.h\n", [b"a:b.h"]),
    "raw-colon": (b"out: a:b.h\n", [b"a:b.h"]),
    "percent": (b"out: a%b.h\n", [b"a%b.h"]),
    "quotes": (b"out: a'b.h c&d.h [x].h {y}.h\n", [b"a'b.h", b"c&d.h", b"[x].h", b"{y}.h"]),
    "star": (b"out: a*b.h\n", [b"a", b"b.h", b"a*b.h"]),
    "semicolon": (b"out: a;b.h\n", [b"a", b"b.h", b"a;b.h"]),
    "continuations": (b"out: a.h \\\n b.h\\\n c.h\n", [b"a.h", b"b.h", b"c.h"]),
    "crlf-continuations": (b"out: a.h \\\r\n b.h \\\r\n c.h\r\n", [b"a.h", b"b.h", b"c.h"]),
    "tabs": (b"out:\ta.h\tb.h\n", [b"a.h", b"b.h"]),
    "no-final-newline": (b"out: a.h", [b"a.h"]),
    "drive-letter": (b"out: c:/x.h c:\\y.h a.h\n", [b"c:\\y.h", b"a.h"]),
    "phony-headers": (b"out: a.h b\\#.h\n\na.h:\n\nb\\#.h:\n", [b"a.h", b"b#.h"]),
    "headers-with-inputs": (b"out: a.h b.h\na.h: b.h\n", [b"a.h", b"b.h"]),
    "headers-with-new-inputs": (b"out: a.h\na.h: b.h\n", [b"a.h", b"b.h"]),
    "repeated-target": (b"out: a.h\nout: b.h\n", [b"a.h", b"b.h"]),
    "space-before-colon": (b"out : a.h\n", [b"a.h"]),
    "no-space-after-colon": (b"out:a.h\n", [b"a.h"]),
    "no-colon": (b"out a.h\n", [b"a.h"]),
    "other-target": (b"other: a.h\n", [b"a.h"]),
    "undeclared-target": (b"out other: a.h\n", [b"a.h"]),
    "dot-target": (b"./out: a.h\n", [b"a.h"]),
    "dot-headers": (b"out: ./a.h d/../b.h\n", [b"a.h", b"b.h"]),
    "missing-header": (b"out: a.h gone.h\n", [b"a.h"]),
    "empty": (b"", []),
    "blank": (b"\n\n", []),
}
OLD = 1_700_000_000


def observe(reference, tool, case, logged):
    depfile, headers = CASES[case]
    with tempfile.TemporaryDirectory() as root:
        root = os.fsencode(root)
        path = lambda name: os.path.join(root, name)
        os.mkdir(path(b"d"))
        with open(path(b"build.ninja"), "w") as manifest:
            manifest.write(
                "rule report\n  command = echo run >> runs && cp report out.d && touch out\n  depfile = out.d\n"
                + ("  deps = gcc\n" if logged else "")
                + "build out: report\n"
            )
        for name, content in [(b"report", depfile), *((header, b"") for header in headers)]:
            with open(path(name), "wb") as source:
                source.write(content)
            os.utime(path(name), (OLD, OLD))

        def build():
            status = subprocess.run([tool, "-C", root], capture_output=True).returncode
            with open(path(b"runs")) as runs:
                return status, len(runs.readlines())

        builds = [build(), build()]
        for header in headers:
            edited = os.stat(path(b"out")).st_mtime + 1
            os.utime(path(header), (edited, edited))
            builds.append(build())
            os.utime(path(header), (OLD, OLD))
            builds.append(build())
        recorded = subprocess.run([reference, "-C", root, "-t", "deps"], capture_output=True).stdout
        return builds, [line for line in recorded.splitlines() if line.startswith(b"    ")]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    reference, candidate = map(os.path.abspath, sys.argv[1:])
    # APFS rejects names that are not UTF-8.
    cases = [case for case in CASES if case != "latin-1" or sys.platform == "linux"]
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        runs = [
            (case, logged, *(pool.submit(observe, reference, tool, case, logged) for tool in (reference, candidate)))
            for case in cases
            for logged in (False, True)
        ]
        for case, logged, expected, actual in runs:
            if expected.result() != actual.result():
                failed += 1
                print(f"FAIL depfile {case}{' (deps = gcc)' if logged else ''}")
                print(f"  ref  {expected.result()}\n  cand {actual.result()}")
    print(f"depfiles: {len(runs) - failed} of {len(runs)} cases match reference Ninja")
    return failed != 0


if __name__ == "__main__":
    sys.exit(main())
