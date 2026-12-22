Prefix: GLU
Next: 48

### GLU-44 · P2 · run registered tests through meson test

- **Area:** Meson parity
- **Where:** crates/meson/src/cli.rs (cmd_test), crates/meson/src/backend.rs, release-02d562437eca7cf3b6d353030ea2f846aad62f4f
- **Problem:** Configure a project with one C executable and test('run', executable). The new Gluon release compiles and runs the executable successfully but meson test and meson test --no-rebuild both try ninja test and fail because the generated graph has no test target.
- **Recommendation:** Exercise the registered executable through Meson's test command, respect --no-rebuild, and keep a fixture that verifies a passing test and nonzero status on test failure.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-47 · P2 · an interrupted build leaves commands running and partial outputs

- **Area:** ninja
- **Where:** crates/ninja/src/build/runner.rs (`execute`, `execute_console`), crates/ninja/src/build/command.rs
- **Problem:** Send SIGTERM to `ninja` while a rule runs `printf partial > out && exec sleep 7`. Upstream Ninja 1.13.2 stops the command, deletes `out` and exits 130. gluon installs no signal handler, so it dies with 143, `sleep` keeps running and `out` stays. A SIGINT sent only to `ninja` does the same, and gluon ignores SIGINT when it inherits an ignored disposition, which upstream overrides. Ctrl-C in a terminal reaches the whole process group and hides the first half. bun-build's interrupt tests leaked a process per run this way.
- **Recommendation:** Handle SIGINT, SIGTERM and SIGHUP as upstream does: start no new edges, signal each running command's process group, wait for them, delete outputs that changed since the command started, and exit 130. Add a differential fixture for exit status, surviving processes and leftover outputs. Workspace code forbids `unsafe`, so pick a safe signal interface first.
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
- **Where:** `crates/meson/src/cli.rs` (`parse_install`, `cmd_install`), `crates/meson/src/install.rs` (`run_install_scripts`, install plan), `crates/meson/src/builtins/functions.rs` (`builtin_configure_file`)
- **Problem:** `meson install --tags` is parsed and now filters install scripts by `install_tag`, but it does not filter installed files (targets, headers, data, man pages, subdirectories or symlinks), and `--skip-subprojects` is still parsed and never read by `cmd_install`. `configure_file`'s `install_mode` is not recorded on `ConfigureFile` and its install plan entry always uses `mode: None`, so those installs get default modes.
- **Recommendation:** Apply each as Meson 1.12.1's `minstall.py` does, or reject it with an error until it is implemented.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-22 · P3 · install does not rewrite dependent load paths

- **Area:** meson
- **Where:** `crates/meson/src/install.rs`
- **Problem:** ELF RPATH/RUNPATH is rewritten in process and `install_name_tool -id` is applied to installed dylibs, but Meson also runs `install_name_tool -change` from `get_link_deps_mapping()` for build targets the library links. A macOS library that links another target of the same project keeps the build-tree install name after install.
- **Recommendation:** Pass the linked targets' install-name mappings to `install_name_tool`.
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
- **Where:** crates/state/src/deps_log.rs:48,259,266; crates/ninja/src/build/mod.rs:5
- **Problem:** The exported needs_recompaction field has no reader and remains false; recompact is called only by a unit test and close by that method and tests. Removing them changes the state crate API, also re-exported by ninja, and possible external consumers are unknown.
- **Recommendation:** Decide whether consumers may lose these members; if so remove them and the recompact-only test, preserving the supported on-disk format.
- **Fix with:** dead-code-archaeology
- **Effort:** S

### GLU-38 · P3 · measure verified end-to-end build journeys

- **Area:** benchmark coverage
- **Where:** `tests/benchmarks/run.sh`, `tests/benchmarks/libdrm.py`, `tests/benchmarks/driver.py`, `crates/ninja/benches/ninja.rs`
- **Problem:** Component benchmarks use synthetic data. The CLI corpus verifies synthetic setup, dry-run and source/header rebuild work, and the pinned libdrm workload verifies a real consumer's setup, full build, no-op and one-source incremental rebuild against paired reference output and command counts. Neither covers reconfigure or a real consumer header rebuild, and the libdrm workload records only wall time; no journey reports scoped CPU, memory or I/O. Regressions in those journeys can escape measurement.
- **Recommendation:** Keep the paired libdrm oracle; add pinned representative consumer journeys covering reconfigure and a header rebuild with output and completed-work checks, and record scoped CPU, memory and I/O measurements alongside the qualified wall-time anchor.
- **Fix with:** refactor-benchmarks
- **Effort:** L

### GLU-39 · P3 · add attribution for build performance regressions

- **Area:** benchmark observability
- **Where:** `docs/benchmarks.md`, `tests/benchmarks/run.sh`, `tests/benchmarks/libdrm.py`, `crates/engine/benches/engine.rs`
- **Problem:** `docs/benchmarks.md` only notes that CPU sampling, allocation profiling or syscall tracing must run separately from timed measurements with recorded overhead and process scope; it gives no concrete commands or operation boundaries, and no workload-tree CPU, allocation, I/O or trace attribution is produced. The suite reports elapsed time and process RSS or allocator counts, and child peaks are not workload-tree peaks. A change in a benchmark cannot be localized reliably.
- **Recommendation:** Document reproducible separate diagnostic runs using platform CPU sampling, allocation profiling and syscall or I/O tracing with operation boundaries, including scope and overhead.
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

