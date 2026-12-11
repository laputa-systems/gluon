# Testing

The differential harness resolves Meson and Ninja from `PATH` once and
checks their versions against [`tests/upstream/PINS`](../tests/upstream/PINS).
It rejects executables that match the gluon candidates, and any reference that
is not the upstream implementation: Meson must be the Python script, and Ninja
must list its `-t` subtools. That keeps an installed gluon release earlier on
`PATH` from serving as its own reference. It stops if the reference setup
reports `oxidized-meson`. Put the pinned upstream tools
first on `PATH` before running the corpus.

For successful Ninja fixtures, the harness compares file contents. After
each successful Meson or Ninja build, the second Ninja invocation must
exit successfully without executing an edge. `make test-ci` exercises
the file and idle checks with injected failures.
For linked binaries and archives compared by symbols, the harness reads
defined global symbols in portable `nm` format. Archive member headings
are ignored, and an extraction error fails the fixture.

The expected-fail ledger (`tests/differential/expected-fail`) lists
fixtures known to diverge, one per line with a one-line cause. The harness
fails on any unlisted mismatch and on any listed fixture that now passes.
The ledger is empty. Setup and build must exit zero on both sides unless
the fixture declares the expected status in `setup-exit` or `build-exit`.
Intentional failure fixtures cover a missing install script, a missing
Ninja input and an absent dyndep file after its producer completes.

A Ninja fixture can name a target in `prepare-target`. Both engines build
it before the default build so the fixture can exercise incremental state.
A fixture with `tool-args.txt` instead compares stdout, stderr, and exit
status for each space-separated `-t` invocation, without building.

## Opt-in Muon diagnostic

`tests/differential/muon/run.xsh` is informational and is not a required gate.
It runs an independently authored C project with Meson 1.12.1, Muon 0.7.0,
and a caller-supplied Gluon Meson binary, using the same upstream Ninja 1.13.2
for all builds. It checks the selected option, custom output, transitive
library dependency, a header rebuild and idle builds. It also probes a
documented Muon difference: an empty-source executable is accepted by Meson
at setup and rejected by Muon. See [Muon differences](https://docs.muon.build/differences.html).
Output and rebuild differences are observations, not votes on correctness.

Supply executable paths, the Muon source archive, and the SHA-256 of the
Muon executable. The runner verifies the source archive against `PINS`, prints
each executable path and hash, and verifies tool version output. The caller
must establish that the Muon executable came from that archive and that the
Gluon executable came from the current checkout. `--gluon-revision` records
that assertion; it is not a cryptographic link from binary to source. An
optional `--meson-wheel` verifies the pinned wheel, but the caller likewise
establishes that the executable uses it. For example:

Run from the repository root with the XSH runtime pinned in `PINS`:

```sh
xsh tests/differential/muon/run.xsh -- \
  --meson "$MESON" --meson-wheel "$MESON_WHEEL" \
  --muon "$MUON" --muon-source "$MUON_SOURCE" --muon-sha256 "$MUON_SHA256" \
  --ninja "$NINJA" --gluon "$GLUON_MESON" --gluon-revision "$(git rev-parse HEAD)"
```

Use `--reference-only` in place of the Gluon arguments to diagnose just the
two reference tools; it reports the Gluon phase incomplete and exits 2. Missing
tools and failed positive setup or build also exit 2; a mismatch exits 1.
`--inject-mismatch` changes the observed Muon output to verify the mismatch
path. Run `xsh tests/differential/muon/test_run.xsh -- "$XSH"` followed by
the reference-only arguments above to check the successful reference run,
injected mismatch, missing-tool and invalid-checksum handling. `xsht check`
checks both XSH scripts without running them.
The pin file contains the Linux Ninja archive and Muon source archive checksums;
verify archives before extracting them. Muon is external test-only software;
neither its implementation nor fixtures are imported. The composite fixture
and documented-difference probe were exercised on Linux x86-64 glibc; musl
and macOS have not been exercised for this diagnostic.

On 2026-12-11 the pinned Linux XSH runner passed `xsht check` and full
`xsht lint` with zero findings (25 advisory notes). The reference-only
controls passed with Meson 1.12.1, Muon 0.7.0 and Ninja 1.13.2; the
three-way run remains pending a same-revision Gluon executable.

Meson fixtures with `requires-pkg-config` are reported as skipped when
their listed dependencies are unavailable. For a full run, provide zlib,
wayland-client, wayland-protocols and the Wayland scanner. The Alpine
3.24.2 run used `zlib-dev`, `wayland-dev` and `wayland-protocols`.
Check `.work/tmp/diff/results.log` for skips before recording full
coverage.

The macOS CI job builds both release binaries and runs
`bash tests/differential/run-macos.sh`. The script verifies the pinned
Meson wheel and upstream Ninja archive before using them. It accepts a
skip only for the two Wayland fixtures. For a local run, use Python 3.10
or newer and build the binaries with
`cargo build --release --locked -p gluon-meson -p gluon-ninja`.

Gates, narrowest first:

- `cargo test --workspace` — unit/integration suites for all crates.
- `tests/differential/run.sh` — the fixture corpus; exit 0 only with the
  ledger honored.
- `tests/install/run.sh` — focused install fixtures (versioned shared
  library, an executable linked against it, headers in a subdir, pkgconfig)
  installed with reference Meson and with gluon; installed trees and
  RPATH/RUNPATH must match, without rpath, with `install_rpath` and with a
  build-only `build_rpath`.
- Use the [release workflow](../.github/workflows/release.yml) build command
  to verify static Linux musl artifacts on either architecture.
  `tests/upstream/musl.sh` checks only x86-64 binary invocation.
- Rustybench harnesses in `crates/*/benches` measure parse and plan work.
  The CLI benchmark checks commands and artifacts, including paired libdrm
  builds. See [benchmarks](benchmarks.md) for its oracle, timing gates and
  anchor capture procedure.

## Consumer checks

- FFmpeg-build's `build_dav1d` builds and installs the locked archive through
  Meson and Ninja. Verify the installed library with a linked decoder check.
- Laputa's `packages/gluon/proof.xsh` covers shell-free setup, build and
  installation.
- Kache's `make cc-project-meson GLUON_BIN=<dir>` configures a C/C++ project
  with the candidate `meson` and builds it with the candidate `ninja`, using
  kache as a compiler launcher prefix in `CC`/`CXX`. Raw, cold, warm, edit,
  revert and relocated builds must produce byte-identical objects and the
  expected cache hits ([kache](https://github.com/joshuarli/kache),
  `scripts/cc-project-meson.py`).
- Build Play's pinned libplacebo and SPIRV-Cross against the candidate tools
  in an isolated checkout, then link the player crates against the dependency
  prefix. [Play's dependency build](https://github.com/joshuarli/play/blob/bae10f91b7003e208964eab030ba024d9b6c1a49/scripts/build-deps.sh)
