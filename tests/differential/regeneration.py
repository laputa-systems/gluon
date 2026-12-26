#!/usr/bin/env python3
"""Compare which edits regenerate the build under reference tools and gluon.

usage: regeneration.py REFERENCE_MESON REFERENCE_NINJA GLUON_MESON GLUON_NINJA

Every file of one project is touched in turn, then a definition file is
broken, repaired, deleted and dated in the future. Each change is followed by
two builds: both tool pairs must exit alike, rewrite build.ninja in the same
ones and be idle after the same ones.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

PROJECT = {
    "meson.build": """project('m', 'c', version: files('VERSION'))
subdir('sub')
subproject('sp')
message(import('fs').read('data.txt'))
message(import('keyval').load('conf.kv')['K'])
configure_file(input: 'in.h.in', output: 'in.h', configuration: {'A': 1})
configure_file(input: 'copy.in', output: 'copied', copy: true)
configure_file(input: 'cmd.in', output: 'cmd.out', depfile: 'cmd.d',
  command: [files('gen.sh'), '@INPUT@', '@OUTPUT@', '@DEPFILE@'])
run_command('sh', files('script.sh'), check: true)
run_command('tool.sh', 'arg.txt', check: true)
executable('app', 'app.c')
custom_target('ct', input: 'ct.in', output: 'ct.out', command: ['cp', '@INPUT@', '@OUTPUT@'],
  build_by_default: true)
""",
    "VERSION": "1.0\n",
    "meson.options": "option('o', type: 'string', value: 'x')\n",
    "sub/meson.build": "message('sub')\n",
    "subprojects/sp/meson.build": "project('sp')\nsubdir('deep')\n",
    "subprojects/sp/deep/meson.build": "message('deep')\n",
    "subprojects/sp/meson_options.txt": "option('p', type: 'boolean')\n",
    "data.txt": "data\n",
    "conf.kv": "K=v\n",
    "in.h.in": "#define A @A@\n",
    "copy.in": "copy\n",
    "cmd.in": "command\n",
    "gen.sh": '#!/bin/sh\ncp "$1" "$2"\necho "cmd.out: $(dirname "$0")/reported.txt" > "$3"\n',
    "reported.txt": "reported\n",
    "script.sh": "true\n",
    "tool.sh": "#!/bin/sh\n",
    "arg.txt": "argument\n",
    "native.ini": "[binaries]\nstrip = 'strip'\n",
    "app.c": "int main(void) { return 0; }\n",
    "ct.in": "input\n",
    "unused.txt": "unused\n",
}


def observe(meson, ninja):
    with tempfile.TemporaryDirectory() as root:
        source = os.path.join(os.path.realpath(root), "source dir")
        build_dir = os.path.join(source, "build")
        for name, content in PROJECT.items():
            path = os.path.join(source, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as file:
                file.write(content)
            if name.endswith(".sh"):
                os.chmod(path, 0o755)
        env = {**os.environ, "NINJA": ninja}
        native = os.path.join(source, "native.ini")
        setup = [meson, "setup", build_dir, source, "--native-file", native]
        subprocess.run(setup, env=env, check=True, capture_output=True)
        manifest = os.path.join(build_dir, "build.ninja")

        def build():
            before = os.stat(manifest).st_mtime_ns
            result = subprocess.run([ninja, "-C", build_dir], env=env, capture_output=True, text=True)
            regenerated = os.stat(manifest).st_mtime_ns != before
            return result.returncode, regenerated, "no work to do" in result.stdout

        def write(name, content):
            with open(os.path.join(source, name), "w") as file:
                file.write(content)

        observed = {"first build": (build(), build())}
        for name in PROJECT:
            time.sleep(0.02)
            os.utime(os.path.join(source, name))
            observed[f"touch {name}"] = (build(), build())
        write("sub/meson.build", "error('broken')\n")
        observed["break sub/meson.build"] = (build(), build())
        write("sub/meson.build", "message('repaired')\n")
        observed["repair sub/meson.build"] = (build(), build())
        write("meson.build", PROJECT["meson.build"].replace("subdir('sub')\n", ""))
        shutil.rmtree(os.path.join(source, "sub"))
        observed["delete sub/meson.build"] = (build(), build())
        ahead = time.time() + 3600
        os.utime(os.path.join(source, "meson.build"), (ahead, ahead))
        observed["date meson.build in the future"] = (build(), build())
        return observed


def main():
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    tools = list(map(os.path.abspath, sys.argv[1:]))
    with ThreadPoolExecutor(2) as pool:
        reference, candidate = (run.result() for run in [pool.submit(observe, *tools[:2]), pool.submit(observe, *tools[2:])])
    failed = [change for change in reference if reference[change] != candidate[change]]
    print("each build: (exit status, rewrote build.ninja, had no work)")
    for change in failed:
        print(f"FAIL regeneration after: {change}\n  ref  {reference[change]}\n  cand {candidate[change]}")
    print(f"regeneration: {len(reference) - len(failed)} of {len(reference)} changes match the reference tools")
    return len(failed) != 0


if __name__ == "__main__":
    sys.exit(main())
