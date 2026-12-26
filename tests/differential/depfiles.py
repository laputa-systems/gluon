#!/usr/bin/env python3
"""Compare how reference Ninja and gluon act on the same depfiles.

usage: depfiles.py REFERENCE_NINJA CANDIDATE_NINJA

Each case is built, built again, then rebuilt after an edit of each header,
with and without `deps = gcc`. Both tools must exit alike, run the command
the same number of times and record the same paths.

Random graphs whose depfiles name other edges' outputs, some of them in a
cycle, must also run the same commands after the same edits.
"""

import concurrent.futures
import os
import random
import subprocess
import sys
import tempfile
import time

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


GRAPHS = 60
RULES = """rule copy
  command = echo $out >> runs && cat $reads > $out
rule logged
  command = echo $out >> runs && cat $reads > $out && echo '$out: $reports' > $out.d
  depfile = $out.d
  deps = gcc
rule kept
  command = echo $out >> runs && cat $reads > $out && echo '$out: $reports' > $out.d
  depfile = $out.d
rule restat
  command = echo $out >> runs && cat $reads > $out.new && (cmp -s $out.new $out || cp $out.new $out) && echo '$out: $reports' > $out.d
  depfile = $out.d
  deps = gcc
  restat = 1
"""


def graph(seed):
    """A manifest, its outputs in build order, and edits each with a target."""
    choose = random.Random(seed)
    sources = ["s0", "s1", "s2"]
    manifest, files = RULES, []
    count = choose.randint(3, 8)
    cyclic = choose.random() < 0.15
    for index in range(count):
        some = lambda most: choose.sample(sources + files, choose.randint(0, most))
        if files and choose.random() < 0.15:
            manifest += f"build n{index}: phony {choose.choice(['', '| ', '|| '])}{choose.choice(files)}\n"
            continue
        rule = choose.choice(["copy", "logged", "kept", "restat"])
        declared, order_only = some(2), some(1)
        reported = [] if rule == "copy" else some(3)
        reads = " ".join(dict.fromkeys(declared + reported)) or "/dev/null"
        if cyclic and rule != "copy" and choose.random() < 0.3:
            reported.append(f"n{choose.randrange(index, count)}")
        manifest += f"build n{index}: {rule} {' '.join(declared)} || {' '.join(order_only)}\n"
        manifest += f"  reads = {reads}\n  reports = {' '.join(reported)}\n"
        files.append(f"n{index}")
    edits = [
        (choose.sample(sources, choose.randint(0, 2)), choose.sample(files, choose.randint(0, min(1, len(files)))), f"n{choose.randrange(count)}")
        for _ in range(4)
    ]
    return manifest, [f"n{index}" for index in range(count)], sources, edits


def observe_graph(tool, seed):
    manifest, outputs, sources, edits = graph(seed)
    with tempfile.TemporaryDirectory() as root:
        path = lambda name: os.path.join(root, name)
        for name, content in [("build.ninja", manifest), *((source, source) for source in sources)]:
            with open(path(name), "w") as file:
                file.write(content)
            os.utime(path(name), (OLD, OLD))

        def build(target):
            with open(path("runs"), "w"):
                pass
            result = subprocess.run([tool, "-C", root, target], capture_output=True, text=True)
            with open(path("runs")) as runs:
                return result.returncode, sorted(runs.read().split()), "dependency cycle: " in result.stdout + result.stderr

        builds = [build(output) for output in outputs]
        for edited, deleted, target in edits:
            time.sleep(0.02)
            for source in edited:
                with open(path(source), "a") as file:
                    file.write("edited\n")
            for output in filter(os.path.exists, map(path, deleted)):
                os.remove(output)
            time.sleep(0.02)
            builds += [(edited, deleted, target), build(target), build(target)]
        return builds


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
        graphs = [
            (seed, *(pool.submit(observe_graph, tool, seed) for tool in (reference, candidate)))
            for seed in range(GRAPHS)
        ]
        failed_graphs = 0
        for seed, expected, actual in graphs:
            if expected.result() != actual.result():
                failed_graphs += 1
                print(f"FAIL depfile graph {seed}\n{graph(seed)[0].removeprefix(RULES)}")
                print(f"  ref  {expected.result()}\n  cand {actual.result()}")
    print(f"depfiles: {len(runs) - failed} of {len(runs)} cases match reference Ninja")
    print(f"depfile graphs: {GRAPHS - failed_graphs} of {GRAPHS} match reference Ninja")
    return failed + failed_graphs != 0


if __name__ == "__main__":
    sys.exit(main())
