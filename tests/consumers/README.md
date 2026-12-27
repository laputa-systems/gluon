# Consumer check

Sets up, builds and installs 13 real projects twice, with the pinned Meson and Ninja and with
Gluon's `meson` and `ninja`, and compares the results:

- whether setup, build and installation succeed;
- the installed paths, with their kinds, modes and symbolic link targets;
- the contents of installed text and data files, such as headers, `.pc` files and translations;
- for ELF files the soname, the needed libraries and the run paths;
- the result of each of the project's tests.

Every build starts in a new directory, so a fault that a second run of `ninja` hides still fails.

Run it from the repository's top directory with the XSH release that `tests/upstream/PINS` names:

```sh
cargo build --release --locked -p gluon-meson -p gluon-ninja
xsh tests/consumers/run.xsh -- MESON NINJA target/release --fetch
```

`MESON` and `NINJA` are the reference programs. They must be upstream's, with the versions in
`PINS`; an installed Gluon is refused.
`--only dav1d,mesa` checks some of the projects. `--fetch` downloads archives that are not in
`.work/consumers/archives` yet, and `--archives` and `--work` name other directories. The logs of
each step are in `.work/consumers/work/PROJECT/logs`.

| Result | Meaning |
| --- | --- |
| `PASS` | Both succeed, install the same and give the same test results. |
| `FAIL` | The results differ, or only one of the two succeeds. |
| `NOT RUN` | The archive is missing or has another checksum, or the reference tools fail at the same step, for example because a library is not installed here. |

The exit status is 0 only if every project passed, 1 if one failed, and 2 if none failed but one
was not run.

A full run takes about 7 minutes on 4 cores, and Mesa is more than half of it, so it isn't part of
the pull request checks. Run it before a change to what `meson` generates or `ninja` runs is merged.

`projects.json` pins each archive and its options. `edits` holds changes that a project needs
with either tool, and `overlay/` the build files of a project that has none of its own;
SPIRV-Cross uses those of [Play](https://github.com/joshuarli/play/tree/99fbbfd7dde5cc4df603bc1843d0c313ab9a3861/native/spirv-cross).

On Ubuntu 24.04 the projects need `bison byacc flex gettext glslang-tools gperf libaudit-dev
libdrm-dev libexpat1-dev libffi-dev libfreetype-dev libpciaccess-dev libudev-dev libvulkan-dev
libwayland-dev libwayland-egl-backend-dev libxml2-dev libzstd-dev nasm pkg-config python3-jinja2
python3-mako python3-packaging python3-yaml wayland-protocols xkb-data xsltproc zlib1g-dev`.

`test_run.xsh` checks the check with a small project and altered copies of the reference tools:

```sh
xsh tests/consumers/test_run.xsh -- XSH MESON NINJA
```
