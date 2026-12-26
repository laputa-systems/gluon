Prefix: GLU
Next: 68

### GLU-59 · P1 · i18n.gettext() ignores the LINGUAS file

- **Area:** meson
- **Where:** `crates/meson/src/modules/i18n.rs` (`i18n_gettext`)
- **Problem:** Without `languages:`, Meson reads the languages from the LINGUAS file beside the `.po` files. gluon makes no translation and reports nothing, so Linux-PAM 1.7.3, xkeyboard-config 2.41 and fontconfig 2.15.0 install without any. `msgfmt_args`, the `localedir` option and the returned targets are missing too.
- **Recommendation:** Follow `gettext()` in `mesonbuild/modules/i18n.py`, including the `pot` and `update-po` targets and the warning when `msgfmt` is not found.
- **Acceptance:** The three projects install the same files as with Meson 1.12.1, and a differential fixture covers LINGUAS and `languages:`.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-60 · P1 · A C program that takes C++ objects links with the C linker

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs` (`link_language`, `extracted_objects`)
- **Problem:** Meson picks the linker from the languages of a target's sources and of the objects it takes with `objects:`. gluon looks at the sources only, so the tests of libplacebo 6.338.2 do not link.
- **Recommendation:** Count the languages of extracted objects when choosing the linker, as `process_compilers_late()` does.
- **Acceptance:** libplacebo builds with `-Dtests=true`, and a differential fixture links a C program with the objects of a C++ library.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-62 · P1 · add_languages() does not write the language's compile rule

- **Area:** meson
- **Where:** `crates/meson/src/builtins/functions.rs` (`builtin_add_languages`), `crates/meson/src/backend.rs` (`write_rules`)
- **Problem:** The backend writes rules for the languages in `project()` only. A project that adds C++ later stops at setup with `unknown build rule 'cpp_COMPILER'`, as wayland 1.22.0 does when its tests are on.
- **Recommendation:** Record the added language in the project.
- **Acceptance:** wayland builds with its tests, and a differential fixture adds a language after `project()`.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-58 · P2 · No check in this repository builds real projects

- **Area:** tests
- **Where:** `tests/consumers`, `docs/testing.md`
- **Problem:** The differential fixtures are small, so faults that only real projects reach are found after a release, in the consumers' repositories.
- **Recommendation:** Set up, build and install pinned releases of 13 projects with the pinned Meson and Ninja and with gluon, in new build directories, and compare the setup result, the installed paths, their modes and the contents of generated files.
- **Acceptance:** One command reports each project as passed, failed or not run. A missing archive or build dependency is reported as not run and never as a pass.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-61 · P2 · A partial dependency is left out of a generated pkg-config file

- **Area:** meson
- **Where:** `crates/meson/src/modules/pkgconfig.rs`, `crates/meson/src/builtins/methods.rs`
- **Problem:** `dependency('vulkan').partial_dependency(includes: true)` no longer counts as a pkg-config dependency, so `libplacebo.pc` has no `Requires.private: vulkan`.
- **Recommendation:** Keep the name and the pkg-config origin in the partial dependency, and list it as Meson does.
- **Acceptance:** The `.pc` files of libplacebo match Meson 1.12.1, and the `pkgconfig-generate` fixture has a partial dependency.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-65 · P2 · Linker argument checks use a GNU flag on macOS

- **Area:** meson
- **Where:** `crates/meson/src/compilers.rs` (`has_link_argument`, `has_multi_link_arguments`)
- **Problem:** The checks add `-Wl,--fatal-warnings`, which Apple's linker does not know, so on macOS every check should answer no. This is read from the code and was not run on macOS. Meson uses `-Wl,-fatal_warnings` there, and does not add `-Werror`.
- **Recommendation:** Use the flag of the detected linker, as `fatal_warnings()` in `mesonbuild/linkers/linkers.py` does.
- **Acceptance:** The `compiler-checks` fixture compares link argument checks, on Linux and on macOS.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-66 · P2 · The gettext targets for translators make nothing that runs

- **Area:** meson
- **Where:** `crates/meson/src/modules/i18n.rs`, `crates/meson/src/backend.rs` (`write_introspection`)
- **Problem:** `i18n.gettext()` writes custom targets with commands that cannot work for `NAME-pot` and `NAME-update-po`, no `NAME-gmo`, and returns nothing for the first two. `intro-targets.json` also lacks every `run_target()` and `alias_target()`.
- **Recommendation:** Make them with `run_target()` and `alias_target()`, on an internal `gettext` command as in `mesonbuild/scripts/gettext.py`, and list both kinds of target in the introspection.
- **Acceptance:** A differential fixture runs the three targets with both tools and compares the files that they write, and the names and types in `intro-targets.json` match.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-19 · P3 · shared libraries have no symbol-extractor edge

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs`, `tests/differential/fixtures/meson/shared-args/skip-edge-count`
- **Problem:** Meson 1.12.1 adds a `SHSYM` edge per shared library so relinks skip dependents whose exported symbols did not change; gluon emits none, so the `gnu-symbol-visibility` and `shared-args` fixtures skip the edge-count comparison.
- **Recommendation:** Emit the symbol-extractor edge and make dependents' links depend on the `.symbols` output, then delete the `skip-edge-count` markers.
- **Fix with:** reference-parity
- **Effort:** M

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

### GLU-33 · P3 · musl build check pins a Docker image that does not exist

- **Area:** tests
- **Where:** `tests/upstream/PINS` (`TOOLCHAIN_CHANNEL`, `RUST_DOCKER_IMAGE`), `tests/upstream/musl.sh`
- **Problem:** `musl.sh` runs `docker run rust:nightly-2026-09-15`, the `RUST_DOCKER_IMAGE` pin, but Docker Hub's `rust` repository has no dated nightly tags: `docker manifest inspect rust:nightly-2026-09-15` and `rust:nightly-2026-11-09` both fail with not found (2026-11-20), so the static-musl check cannot start. `TOOLCHAIN_CHANNEL`, `CARGO_VERSION` and `RUSTC_VERSION` have no reader and already disagree with `rust-toolchain.toml` (`nightly-2026-11-09`). Laputa's vendored copy patched these lines locally, which its vendoring rule forbids.
- **Recommendation:** Pin an image that exists by digest (for example a `rust` stable slim image) and let rustup install the channel from `rust-toolchain.toml` inside it, then delete the unread toolchain fields from PINS so `rust-toolchain.toml` is the only toolchain pin. Acceptance: `tests/upstream/musl.sh` pulls its image, builds both static binaries and runs their `--version` on a clean host.
- **Fix with:** single-source-of-truth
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

### GLU-41 · P3 · Run Muon as an independent Meson oracle

- **Area:** Tests · Meson semantics
- **Where:** `tests/upstream/PINS`, `tests/differential/run.sh`, `tests/differential/references.sh`, `docs/testing.md`, `docs/decisions.md` (P-3)
- **Problem:** `MUON_VERSION=0.7.0` is already pinned and P-3 calls for informational Muon comparisons, but the differential runner only invokes upstream Meson/Ninja and Gluon. There is no executable third-implementation comparison to investigate disagreements or ambiguous Meson behavior.
- **Recommendation:** Extend the existing harness with an explicitly invoked Muon diagnostic lane over a small shared C fixture subset (options, custom targets, dependency propagation and no-op builds). Reuse the current pin, record immutable source/checksum provenance and validate the reference executable; use Muon's native CLI adapter. Run all three configure frontends with the same pinned upstream Ninja to isolate frontend behavior, preserving the existing Gluon-Ninja parity lane. Set equivalent options explicitly and compare observable statuses, artifacts and rebuild behavior, not generated manifest text. Classify disagreements against the declared Meson compatibility contract and [Muon's documented differences](https://docs.muon.build/differences); agreement by two implementations is not a specification. Keep Muon divergences informational under P-3 and the tool external and test-only; import no GPL implementation or fixture code. Document a reproducible command and a bounded three-way report with tool provenance, per-case outcomes and explicit unsupported/incomplete reasons on Linux/musl and macOS. Positive reference-stage failures or missing tools in a requested run cannot count as clean coverage, and zero completed comparisons cannot pass. A known Muon difference exercises classification, and an injected changed output proves that comparisons detect a mismatch. Minimize actual disagreements into independently authored regressions with a recorded disposition; a bounded clean result is valid and finding a new defect is not required.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-48 · P3 · meson test lacks gdb, interactive runs and the JUnit log

- **Area:** meson
- **Where:** `crates/meson/src/mtest/options.rs` (`UNSUPPORTED`), `crates/meson/src/mtest/report.rs`
- **Problem:** `meson test` refuses `--gdb`, `--gdb-path` and `--interactive` by name, and a test setup with `gdb: true` fails. Meson 1.12.1 also writes `meson-logs/testlog.junit.xml`; gluon writes only the text and JSON logs, so a CI that collects the JUnit file finds nothing.
- **Recommendation:** Write the JUnit log first, compared with Meson's for exit-code, TAP and gtest tests. Add the interactive modes only when a consumer needs them.
- **Acceptance:** A differential fixture compares the JUnit suites, test cases and failure counts of both tools.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-51 · P3 · a generated header known only from a depfile is not built first

- **Area:** Ninja dependency discovery
- **Where:** crates/ninja/src/build/plan.rs (`build_plan_with_producers`), crates/ninja/src/build/runner.rs (`load_discovered`)
- **Problem:** Build `out` from an edge whose depfile names `gen.h`, generate `gen.h` from `src`, and declare no dependency between the two edges. After `out` and `gen.h` are built, edit `src` and build `out`. Ninja 1.13.2 adds recorded dependencies to the graph, so it runs both edges. Gluon plans from the manifest alone and reports no work, leaving `out` stale. An order-only input on `gen.h`, which Meson writes, avoids it.
- **Recommendation:** Load recorded dependencies before planning so that their producers join the plan and its ordering, and report a cycle as Ninja does.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-52 · P3 · reconfiguring takes a new option default that Meson ignores

- **Area:** Meson options
- **Where:** crates/meson/src/cli.rs (`reconfigure`), crates/meson/src/builtins/functions.rs (project option loading)
- **Problem:** Set up a project with `option('o', type: 'string', value: 'x')`, change the default to `'y'` and reconfigure, or build, which regenerates. Meson 1.12.1 stores option values and `get_option('o')` stays `x`. Gluon stores only the command line and evaluates the option files again, so it becomes `y`.
- **Recommendation:** Store the resolved project option values and reuse one while its definition still accepts it, as `OptionStore.update_project_options` does.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-56 · P3 · install_mode owner and group are ignored

- **Area:** meson
- **Where:** `crates/meson/src/install.rs`, `crates/meson/src/builtins/functions.rs` (`get_install_mode`)
- **Problem:** The second and third elements of `install_mode` name the owner and the group of the installed file. gluon reads only the permissions. Meson calls `chown` for them.
- **Recommendation:** Record the owner and the group in the install plan and set them as `set_mode` in `minstall.py` does, or refuse them.
- **Acceptance:** An install as root with an owner and a group gives the same ownership as Meson 1.12.1.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-64 · P3 · configure_file() writes other text than Meson and rewrites equal files

- **Area:** meson
- **Where:** `crates/meson/src/builtins/functions.rs` (`builtin_configure_file`)
- **Problem:** Without `input:`, Meson puts a blank line after each entry and the `description:` of a value above it as a comment; gluon writes neither. gluon also writes the output when nothing changed, so a regeneration compiles every reader of a config.h again. Meson keeps the old file.
- **Recommendation:** Follow `_dump_c_header()` and `replace_if_different()` in `mesonbuild/utils/universal.py`, for every form of configure_file().
- **Acceptance:** A differential fixture compares the bytes of a header with descriptions, and a regeneration that changes no value leaves the next build idle.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-67 · P3 · A generated file with a space in its name is written unescaped

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs` (`write_custom_command`, `order_only_paths`, `write_aliases`)
- **Problem:** `custom_target(output: 'a b')` writes `build a b:`, and everything that uses it writes `a b` too. The build works only because both sides are wrong in the same way, and `ninja 'a b'` fails.
- **Recommendation:** Escape every path on a build line with `escape_build_path`, at the places that write generated names together.
- **Acceptance:** A differential fixture builds such a file by name and uses it as an input, in `depends:` and in an install.
- **Fix with:** reference-parity
- **Effort:** S
