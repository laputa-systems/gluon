Prefix: GLU
Next: 72

### GLU-54 · P2 · edges do not wait for what a dyndep file written in the same build adds

- **Area:** Ninja dyndep
- **Where:** crates/ninja/src/build/runner.rs (`schedule`, `merge_dyndep`)
- **Problem:** Generate `y` and the dyndep file `dd` in one build, where `dd` says that `a` reads `y`. Ninja 1.13.2 builds `dd`, `y`, then `a`. Gluon with `-j1` runs `a` before `y`, and a clean build fails because `y` is missing. After an edit that rewrites both, `a` keeps the old `y` until the next build. An output that `dd` adds has the same problem for readers that only name it in a depfile.
- **Recommendation:** When a dyndep file is loaded, add its inputs and outputs to the scheduler's ordering and check the readers of its new outputs again, as `Plan::DyndepsLoaded` does.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-58 · P2 · No check in this repository builds real projects

- **Area:** tests
- **Where:** `tests/consumers`, `docs/testing.md`
- **Problem:** The differential fixtures are small, so faults that only real projects reach are found after a release, in the consumers' repositories.
- **Recommendation:** Set up, build and install pinned releases of 13 projects with the pinned Meson and Ninja and with gluon, in new build directories, and compare the setup result, the installed paths, their modes and the contents of generated files.
- **Acceptance:** One command reports each project as passed, failed or not run. A missing archive or build dependency is reported as not run and never as a pass.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-66 · P2 · The gettext targets for translators make nothing that runs

- **Area:** meson
- **Where:** `crates/meson/src/modules/i18n.rs`, `crates/meson/src/backend.rs` (`write_introspection`)
- **Problem:** `i18n.gettext()` writes custom targets with commands that cannot work for `NAME-pot` and `NAME-update-po`, no `NAME-gmo`, and returns nothing for the first two. `intro-targets.json` also lacks every `run_target()` and `alias_target()`.
- **Recommendation:** Make them with `run_target()` and `alias_target()`, on an internal `gettext` command as in `mesonbuild/scripts/gettext.py`, and list both kinds of target in the introspection.
- **Acceptance:** A differential fixture runs the three targets with both tools and compares the files that they write, and the names and types in `intro-targets.json` match.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-68 · P2 · CC_LD and CXX_LD are ignored

- **Area:** meson
- **Where:** `crates/meson/src/compilers.rs` (`detect_linker`, `set_external_args`), `crates/meson/src/backend.rs`
- **Problem:** `CC_LD=gold meson setup` makes Meson add `-fuse-ld=gold` to every link and to the checks that link. gluon links with the default linker and says nothing. The `c_ld` entry of a machine file is ignored too.
- **Recommendation:** Read the variables and the machine file entry as `detect_c_or_cpp_compiler` and `use_linker_args` do, and find out `get_linker_id()` with the chosen linker.
- **Acceptance:** A differential fixture with `CC_LD` gives the same link arguments, `get_linker_id()` and link argument checks.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-69 · P2 · cpp_debugstl is ignored

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs`, `crates/meson/src/builtins/methods.rs` (`language_option_args`)
- **Problem:** `-Dcpp_debugstl=true` makes Meson compile and check C++ with `-D_GLIBCXX_DEBUG=1`. gluon takes the option and does nothing.
- **Recommendation:** Add the define next to `-fno-rtti`, for targets and for checks.
- **Acceptance:** The `cpp-builtin-options` fixture compares the arguments with the option set.
- **Fix with:** reference-parity
- **Effort:** S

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

### GLU-48 · P3 · meson test lacks gdb and interactive runs

- **Area:** meson
- **Where:** `crates/meson/src/mtest/options.rs` (`UNSUPPORTED`), `crates/meson/src/mtest/report.rs`
- **Problem:** `meson test` refuses `--gdb`, `--gdb-path` and `--interactive` by name, and a test setup with `gdb: true` fails. The JUnit log (`meson-logs/testlog.junit.xml`) is written and compared with Meson's in the differential fixture.
- **Recommendation:** Add the interactive modes only when a consumer needs them.
- **Acceptance:** A consumer that needs gdb or interactive runs gets them with Meson 1.12.1 behavior.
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

### GLU-70 · P3 · System include directories are searched as ordinary ones

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs`, `crates/meson/src/builtins/methods.rs` (`dependency_include_args`)
- **Problem:** `include_directories(is_system: true)` and `include_type: 'system'` give `-isystem` in Meson. gluon writes `-I`, so warnings in those headers show up, `-Werror` fails on them, and they come before other directories.
- **Recommendation:** Write `-isystem` for them, and leave out the compiler's default directories as `CLikeCompilerArgs.to_native` does.
- **Acceptance:** A differential fixture with a warning in a system header builds with `werror=true`.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-71 · P3 · A newline in the argument of a command breaks build.ninja

- **Area:** meson
- **Where:** `crates/meson/src/backend.rs` (`write_custom_target`, `ninja_command`)
- **Problem:** An argument of a custom target that holds a newline is written into `COMMAND =` as it is. The command is cut there and the build fails. Meson runs such a command through its wrapper.
- **Recommendation:** Keep the arguments in a file that `--internal exe` reads.
- **Acceptance:** A differential fixture runs a command with a newline in an argument.
- **Fix with:** reference-parity
- **Effort:** S
