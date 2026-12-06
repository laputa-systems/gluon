Prefix: GLU
Next: 47

### GLU-44 · P2 · run registered tests through meson test

- **Area:** Meson parity
- **Where:** crates/meson/src/cli.rs (cmd_test), crates/meson/src/backend.rs, release-02d562437eca7cf3b6d353030ea2f846aad62f4f
- **Problem:** Configure a project with one C executable and test('run', executable). The new Gluon release compiles and runs the executable successfully but meson test and meson test --no-rebuild both try ninja test and fail because the generated graph has no test target.
- **Recommendation:** Exercise the registered executable through Meson's test command, respect --no-rebuild, and keep a fixture that verifies a passing test and nonzero status on test failure.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-46 · P2 · ninja lacks the query and targets subtools QEMU's make wrapper uses

- **Area:** Ninja parity
- **Where:** crates/ninja/src/tools/mod.rs; owned-tools image sha256:17b15658 (gluon ninja 1.13.2, gluon-build 1.12.1)
- **Problem:** `ninja -t query <target>` and `ninja -t targets [depth|rule|all]` exit 1 with `ninja: unknown tool: query` / `unknown tool: targets` (reproduced with a one-edge build.ninja in an alpine:3.22 container using /opt/laputa/gluon/ninja from owned-tools be78618c and 17b15658). QEMU 10.2.1's GNUmakefile builds Makefile.ninja from those subtools, so `./configure && make && make install` with gluon's ninja on PATH configures, builds nothing and stops with `No rule to make target 'install'`; laputa-systems/asterinas's osdk image qemu stage failed this way on linux/arm64 and now drives `ninja -C build` directly.
- **Recommendation:** Implement `-t query` and `-t targets` (depth, rule and all modes) with upstream Ninja's output format, add differential fixtures against the pinned Ninja, and check QEMU's make wrapper (configure, make, make install) as a consumer; then asterinas can return to QEMU's make wrapper.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-19 · P3 · shared libraries have no symbol-extractor edge

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs`, `tests/differential/fixtures/meson/shared-args/skip-edge-count`
- **Problem:** Meson 1.12.1 adds a `SHSYM` edge per shared library so relinks skip dependents whose exported symbols did not change; gluon emits none, so the `gnu-symbol-visibility` and `shared-args` fixtures skip the edge-count comparison.
- **Recommendation:** Emit the symbol-extractor edge and make dependents' links depend on the `.symbols` output, then delete the `skip-edge-count` markers.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-20 · P3 · install accepts options it does not apply

- **Area:** meson
- **Where:** `crates/meson/src/cli.rs`, `crates/meson/src/install.rs`
- **Problem:** `meson install --tags` and `--skip-subprojects` are parsed and silently ignored, and `configure_file`'s `install_mode` never reaches the install plan, so those installs get default modes.
- **Recommendation:** Apply each as Meson 1.12.1's `minstall.py` does, or reject it with an error until it is implemented.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-21 · P3 · shared-library aliases are missing from the build directory

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs`, `crates/meson/src/install.rs`
- **Problem:** Meson creates `libfoo.so`/`libfoo.dylib` and `libfoo.so.<soversion>` symlinks in the build directory at setup (`generate_shlib_aliases`). gluon creates them only in the install plan, so build-tree consumers that open the unversioned name fail and `intro-installed.json` and `build all` disagree with Meson about the build outputs.
- **Recommendation:** Create the same aliases next to the versioned build output at setup, matching `SharedLibrary.get_aliases()`.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-22 · P3 · install does not rewrite dependent load paths

- **Area:** meson
- **Where:** `crates/meson/src/install.rs`
- **Problem:** ELF RPATH/RUNPATH is rewritten in process and `install_name_tool -id` is applied to installed dylibs, but Meson also runs `install_name_tool -change` from `get_link_deps_mapping()` for build targets the library links. A macOS library that links another target of the same project keeps the build-tree install name after install.
- **Recommendation:** Pass the linked targets' install-name mappings to `install_name_tool`.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-23 · P3 · pkgconfig ignores library targets in requires

- **Area:** meson
- **Where:** `crates/meson/src/modules/pkgconfig.rs`
- **Problem:** Meson maps a library target passed to `requires`/`requires_private` to the `filebase` of the `.pc` generated for it (and errors otherwise). gluon only handles strings and dependency objects, silently dropping library objects.
- **Recommendation:** Track generated `.pc` metadata per target id so `DependenciesHelper` can recurse as Meson does.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-24 · P3 · uninstalled pkgconfig file is approximate

- **Area:** meson
- **Where:** `crates/meson/src/modules/pkgconfig.rs`
- **Problem:** the `meson-uninstalled/*-uninstalled.pc` Cflags are derived from each target's `include_directories` plus subdir. Meson builds them from `IncludeDirs.incdirs` plus `extra_build_dirs` for every processed library and nested link target, so paths that come from implicit or dependency include directories can be missing.
- **Recommendation:** Record the uninstalled include directories while processing the dependency graph, as `DependenciesHelper._add_uninstalled_incdirs` does.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-26 · P3 · find_library with dirs skips the link check and system directories

- **Area:** meson
- **Where:** `crates/meson/src/compilers.rs` (`find_library`)
- **Problem:** with `dirs:` Meson tries each naming pattern in the given directories and then in the compiler's system library directories, and link-checks each candidate (except static-only requests). gluon only checks whether the file exists in `dirs` and returns the first match, so a library present only in a system directory is reported missing, and a file that does not link is accepted.
- **Recommendation:** Mirror `_find_library_real`: search `extra_dirs` followed by `get_library_dirs()` and probe candidates by linking a shared library.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-31 · P3 · differential no-op check counts the original build's edges

- **Area:** tests
- **Where:** `tests/differential/run.sh:213-227`
- **Problem:** After the no-op rebuild, the harness compares edge counts from `build.log` and `cand_build.log` (the first builds) instead of `noop.log` and `cand_noop.log`, so a candidate that reruns every edge on every invocation passes the no-op contract.
- **Recommendation:** Count edges in the no-op logs and require zero for both, as Meson's no-op contract states. Acceptance: a candidate that rebuilds one edge on a no-op run fails the fixture.
- **Fix with:** test-audit
- **Effort:** S

### GLU-32 · P3 · differential harness passes fixtures where both builds fail

- **Area:** tests
- **Where:** `tests/differential/run.sh:118-128`, `tests/differential/run.sh:139-144`
- **Problem:** Matching nonzero setup or build exits are reported as `PASS ... both-fail`, including for positive fixtures such as a trivial executable, so a missing compiler or another shared environmental failure makes the parity gate pass without comparing any output.
- **Recommendation:** Allow a both-fail pass only for fixtures marked as expected to fail, and fail positive fixtures whose reference build does not succeed. Acceptance: removing the C compiler from PATH fails the positive fixtures instead of passing them.
- **Fix with:** test-audit
- **Effort:** S

### GLU-33 · P3 · musl build check pins a Docker image that does not exist

- **Area:** tests
- **Where:** `tests/upstream/PINS` (`TOOLCHAIN_CHANNEL`, `RUST_DOCKER_IMAGE`), `tests/upstream/musl.sh`
- **Problem:** `musl.sh` runs `docker run rust:nightly-2026-09-15`, the `RUST_DOCKER_IMAGE` pin, but Docker Hub's `rust` repository has no dated nightly tags: `docker manifest inspect rust:nightly-2026-09-15` and `rust:nightly-2026-11-09` both fail with not found (2026-11-20), so the static-musl check cannot start. `TOOLCHAIN_CHANNEL`, `CARGO_VERSION` and `RUSTC_VERSION` have no reader and already disagree with `rust-toolchain.toml` (`nightly-2026-11-09`). Laputa's vendored copy patched these lines locally, which its vendoring rule forbids.
- **Recommendation:** Pin an image that exists by digest (for example a `rust` stable slim image) and let rustup install the channel from `rust-toolchain.toml` inside it, then delete the unread toolchain fields from PINS so `rust-toolchain.toml` is the only toolchain pin. Acceptance: `tests/upstream/musl.sh` pulls its image, builds both static binaries and runs their `--version` on a clean host.
- **Fix with:** single-source-of-truth
- **Effort:** S

### GLU-34 · P3 · Ninja depfile parsing corrupts UTF-8 and escaped hashes

- **Area:** Ninja dependency paths
- **Where:** crates/state/src/depfile.rs (`unfold`, `strip_comment`)
- **Problem:** Compile with cc -MMD and deps = gcc while including café.h or name#part.h. Both Gluon builds recompile on a warm invocation. Ninja 1.13.2 stays idle and recompiles after an actual edit. The parser converts UTF-8 a byte at a time and treats the escaped hash as a comment.
- **Recommendation:** Preserve path bytes and consume Make depfile escapes before interpreting comments. Check a warm no-op and a header edit.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-35 · P3 · Meson target introspection omits custom targets

- **Area:** Meson introspection
- **Where:** crates/meson/src/backend.rs (`write_introspection`, intro-targets.json)
- **Problem:** Declare custom_target('copy', output: 'data.out', command: [find_program('touch'), '@OUTPUT@']). Reference Meson includes copy in intro-targets.json. Gluon emits the Ninja target and returns an empty target array.
- **Recommendation:** Generate entries for supported custom targets using the owning build data. Compare ID, outputs and type to pinned Meson.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-36 · P3 · Meson setup silently accepts malformed option files

- **Area:** Meson option parsing
- **Where:** crates/meson/src/options.rs (`parse_options_file`), crates/meson/src/builtins/functions.rs (project option loading)
- **Problem:** Use project('m') in meson.build and an unterminated option( in meson.options. Gluon setup exits zero. Meson 1.12.1 exits one and reports the unexpected end at meson.options:1:8.
- **Recommendation:** Surface read and syntax failures with file and position. Preserve optional and valid option files.
- **Fix with:** error-model
- **Effort:** S

### GLU-37 · P3 · decide whether to retire unused deps log recompaction API

- **Area:** Needs owner · state public API
- **Where:** crates/state/src/deps_log.rs:46,248,256; crates/ninja/src/build/mod.rs:5
- **Problem:** The exported needs_recompaction field has no reader and remains false; recompact is called only by a unit test and close by that method and tests. Removing them changes the state crate API, also re-exported by ninja, and possible external consumers are unknown.
- **Recommendation:** Decide whether consumers may lose these members; if so remove them and the recompact-only test, preserving the supported on-disk format.
- **Fix with:** dead-code-archaeology
- **Effort:** S

### GLU-38 · P3 · measure verified end-to-end build journeys

- **Area:** benchmark coverage
- **Where:** tests/benchmarks/run.sh:57-79; crates/ninja/benches/ninja.rs:23
- **Problem:** Component benchmarks use synthetic data and the CLI corpus lacks equivalent-work witnesses; no trusted workload covers real setup, reconfigure, no-op, source and header rebuilds or consumer-scale throughput and resource usage. Regressions in these journeys can escape measurement.
- **Recommendation:** After DSLP-11, add pinned representative consumer journeys with output and completed-work checks, paired baselines and scoped CPU, memory and I/O measurements.
- **Fix with:** refactor-benchmarks
- **Effort:** L

### GLU-39 · P3 · add attribution for build performance regressions

- **Area:** benchmark observability
- **Where:** tests/benchmarks/run.sh:30-42; crates/engine/benches/engine.rs:2
- **Problem:** The suite reports elapsed time and limited process RSS or allocator counts but has no documented workload-tree CPU, allocation, I/O or trace attribution. A change in a benchmark cannot be localized reliably, and child peaks are not workload-tree peaks.
- **Recommendation:** Document separate diagnostic runs using platform CPU sampling, allocation profiling and syscall or I/O tracing with operation boundaries, including scope and overhead.
- **Fix with:** bench-pyramid
- **Effort:** M

### GLU-40 · P3 · meson.build changes do not regenerate build.ninja

- **Area:** meson · backend
- **Where:** crates/meson/src/backend.rs regeneration edge
- **Problem:** The regeneration edge depends only on command-based configure_file inputs, so editing meson.build does not rerun setup on the next ninja invocation. Meson regenerates when any build definition file changes.
- **Recommendation:** Add the processed meson.build and meson_options files to the regeneration edge inputs and test that editing meson.build regenerates once and then idles.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-41 · P3 · Run Muon as an independent Meson oracle

- **Area:** Tests · Meson semantics
- **Where:** `tests/upstream/PINS`, `tests/differential/run.sh`, `tests/differential/references.sh`, `docs/testing.md`, `docs/decisions.md` (P-3)
- **Problem:** `MUON_VERSION=0.7.0` is already pinned and P-3 calls for informational Muon comparisons, but the differential runner only invokes upstream Meson/Ninja and Gluon. There is no executable third-implementation comparison to investigate disagreements or ambiguous Meson behavior.
- **Recommendation:** Extend the existing harness with an explicitly invoked Muon diagnostic lane over a small shared C fixture subset (options, custom targets, dependency propagation and no-op builds). Reuse the current pin, record immutable source/checksum provenance and validate the reference executable; use Muon's native CLI adapter. Run all three configure frontends with the same pinned upstream Ninja to isolate frontend behavior, preserving the existing Gluon-Ninja parity lane. Set equivalent options explicitly and compare observable statuses, artifacts and rebuild behavior, not generated manifest text. Classify disagreements against the declared Meson compatibility contract and [Muon's documented differences](https://docs.muon.build/differences); agreement by two implementations is not a specification. Keep Muon divergences informational under P-3 and the tool external and test-only; import no GPL implementation or fixture code. Document a reproducible command and a bounded three-way report with tool provenance, per-case outcomes and explicit unsupported/incomplete reasons on Linux/musl and macOS. Positive reference-stage failures or missing tools in a requested run cannot count as clean coverage, and zero completed comparisons cannot pass. A known Muon difference exercises classification, and an injected changed output proves that comparisons detect a mismatch. Minimize actual disagreements into independently authored regressions with a recorded disposition; a bounded clean result is valid and finding a new defect is not required.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-45 · P3 · Meson setup omits generated-header include dirs and writes raw vcs_tag output

- **Area:** Meson parity
- **Where:** crates/meson (vcs_tag and generated-header include dirs); tests/differential
- **Problem:** Building laputa-systems/ffmpeg-build's tools profile on this host with the usr-installed meson 1.12.1 (oxidized-meson) fails in dav1d 1.5.4. `meson setup <builddir> <sourcedir>` prints the correct source and build dirs, but the emitted compile commands include only `-I<builddir>/src/libdav1d.a.p`, `-I<builddir>/src`, `-I<sourcedir>/src` and `-I<builddir>/include`; the generated `config.h` at the build root, the source root needed for `src/cpu.h`, and the source include dir needed for `dav1d/data.h` are absent, so compilation stops with `config.h file not found`. Separately, `vcs_tag(input: 'vcs_version.h.in', output: 'vcs_version.h', command: ['git', ... 'describe', '--long', '--always'])` writes the raw command output (`383e16abc-dirty`) into the output instead of substituting `@VCS_TAG@` into the template `#define DAV1D_VERSION "@VCS_TAG@"`, producing `expected identifier or '('` and `undeclared identifier DAV1D_VERSION`. Homebrew meson 1.12.1 reports the same versions and behavior. Workaround used to validate FFB-6 locally: a scratch `CPATH` with the three include dirs plus a scratch meson wrapper that overwrote `vcs_version.h` after setup; neither belongs in the producer.
- **Recommendation:** Add differential fixtures using a generated `config.h` consumed as `#include "config.h"` and a `vcs_tag` with a fake describe command, and compare the compile command include dirs and generated header against meson 1.12.1. Then emit the build dir as an include root for generated headers and substitute `@VCS_TAG@` from the command's stdout in `vcs_tag` outputs. Accept: an unmodified `meson setup` plus `ninja install` of dav1d 1.5.4 succeeds with no CPATH or wrapper, and the differential fixtures pass.
- **Fix with:** reference-parity
- **Effort:** M

