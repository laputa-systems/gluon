#!/usr/bin/env python3
"""Compare what reference Ninja and gluon do after an edit during a build.

usage: edits.py REFERENCE_NINJA CANDIDATE_NINJA

Each command reads its input and then waits until this script has edited the
input, so no clock decides when the edit happens. Both tools must exit alike,
run the same commands in the next three builds and leave the same outputs.
Then each edited file gets the time in the build log, and one nanosecond more,
to compare edits in the clock tick of the command's start.
"""

import concurrent.futures
import os
import pathlib
import subprocess
import sys
import tempfile
import time


def wait(path):
    return f"cp {path} read && while [ ! -e edited ]; do sleep 0.01; done"


COPY = "cp read out"
KEEP = "{ cmp -s read out || cp read out; }"
REPORT = "echo out: header > out.d"
DEPFILE = "  depfile = out.d\n"
# name: (edited file, command, bindings, build statements, outputs that exist)
CASES = {
    "input": ("source", COPY, "", "build out: slow source\n", []),
    "implicit": ("source", COPY, "", "build out: slow | source\n", []),
    "order-only": ("source", COPY, "", "build out: slow || source\n", []),
    "phony": ("source", COPY, "", "build name: phony source\nbuild out: slow name\n", []),
    "depfile": ("header", f"{COPY} && {REPORT}", DEPFILE, "build out: slow source\n", []),
    "deps-log": ("header", f"{COPY} && {REPORT}", DEPFILE + "  deps = gcc\n", "build out: slow source\n", []),
    "generator": ("source", COPY, "  generator = 1\n", "build out: slow source\n", []),
    "restat-written": ("source", COPY, "  restat = 1\n", "build out: slow source\n", []),
    "restat-kept": ("source", KEEP, "  restat = 1\n", "build out: slow source\n", ["out"]),
    "restat-deps-log": (
        "header", f"{KEEP} && {REPORT}", DEPFILE + "  deps = gcc\n  restat = 1\n", "build out: slow source\n", ["out"],
    ),
    "two-outputs": ("source", f"{COPY} && cp read other", "", "build out other: slow source\n", []),
    "restat-one-kept": (
        "source", f"{COPY} && {{ cmp -s read other || cp read other; }}", "  restat = 1\n",
        "build out other: slow source\n", ["other"],
    ),
    "failed": ("source", f"{COPY} && [ -e fixed ]", "", "build out: slow source\n", []),
    "dyndep": ("header", COPY, "  dyndep = dd\n", "build out: slow source || dd\n", []),
    "reader": ("source", COPY, "", "build out: slow source\nbuild last: copy out\n", []),
}


def observe(tool, name):
    edited, command, bindings, builds, existing = CASES[name]
    with tempfile.TemporaryDirectory() as directory:
        root = pathlib.Path(directory)
        (root / "build.ninja").write_text(
            "rule copy\n  command = cp $in $out\n"
            f"rule slow\n  command = echo run >> runs && {wait(edited)} && {command}\n{bindings}{builds}"
        )
        (root / "dd").write_text("ninja_dyndep_version = 1\nbuild out: dyndep | header\n")
        old = time.time() - 1000
        for file, age in [("source", 0), ("header", 0), *((output, 500) for output in existing)]:
            (root / file).write_text("old\n")
            os.utime(root / file, (old - age, old - age))

        def build():
            result = subprocess.run([tool], cwd=root, capture_output=True, text=True, timeout=60)
            runs = len((root / "runs").read_text().splitlines())
            idle = "no work to do" in result.stdout
            contents = [(root / file).read_text() for file in ("out", "other", "last") if (root / file).exists()]
            return result.returncode, runs, idle, contents

        with subprocess.Popen([tool], cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as first:
            limit = time.time() + 60
            while not (root / "read").exists() or (root / "read").read_text() != "old\n":
                if time.time() > limit:
                    first.kill()
                    sys.exit(f"{name}: the command did not start")
                time.sleep(0.002)
            time.sleep(0.02)
            (root / edited).write_text("new\n")
            time.sleep(0.02)
            (root / "edited").touch()
        (root / "fixed").touch()
        seen = [first.returncode, *(build() for _ in range(3))]

        logged = max(
            int(line.split("\t")[2]) for line in (root / ".ninja_log").read_text().splitlines()[1:]
            if line.split("\t")[3] == "out"
        )
        for step in (0, 1):
            os.utime(root / edited, ns=(logged + step, logged + step))
            seen.append(build())
        seen.append((root / ".ninja_lock").exists())
        return seen


def main():
    tools = [os.path.abspath(tool) for tool in sys.argv[1:3]]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        results = {name: [pool.submit(observe, tool, name) for tool in tools] for name in CASES}
    same = 0
    for name, futures in results.items():
        reference, candidate = (future.result() for future in futures)
        if reference == candidate:
            same += 1
        else:
            print(f"edits.py: {name}\n  reference {reference}\n  candidate {candidate}")
    print(f"edits.py: {same} of {len(CASES)} cases agree")
    sys.exit(same != len(CASES))


if __name__ == "__main__":
    main()
