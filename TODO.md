Prefix: GLU
Next: 84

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

### GLU-77 · P2 · generator() can't run a built program, and its outputs can overwrite each other

- **Area:** meson
- **Where:** crates/meson/src/builtins/methods.rs (generator_process)
- **Problem:** Three differences from Meson 1.12.1. generator(exe, ...) with a program of the same project fails with "failed to spawn: <build target 'tool'>". The outputs of all targets of a directory go to one folder in place of the private directory of the target that uses them, so preserve_path_from does nothing, and two inputs of one name in different folders write one output with no error. @SOURCE_DIR@ and @BUILD_DIR@ in the arguments stay as they are.
- **Recommendation:** Write the edges of a generated list for the target that uses it, below its private directory, with the program resolved as custom_target() does.
- **Acceptance:** A differential fixture runs a built program with generator(), uses preserve_path_from with two inputs of one name, and gives one list to two targets.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-78 · P2 · Two build steps for one file are accepted

- **Area:** ninja
- **Where:** crates/ninja/src/manifest.rs, crates/meson/src/backend.rs
- **Problem:** Ninja 1.13.2 stops with "multiple rules generate a" when two build lines of build.ninja name the same output. Gluon's ninja runs only one of them and reports success. Only outputs that are added while building are checked. Meson 1.12.1 refuses such a project at setup: Multiple producers for Ninja target "libx.a". Please rename your targets. Gluon's meson writes both steps, for example for static_library('x', name_suffix: 'a') next to static_library('x').
- **Recommendation:** Refuse the second build line when the manifest is loaded, with Ninja's message and line, and refuse the second producer when build.ninja is written.
- **Acceptance:** A ninja fixture with two build lines for one output fails to build with both, and a meson fixture with the two libraries fails at setup with both.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-22 · P3 · install does not rewrite dependent load paths

- **Area:** meson
- **Where:** `crates/meson/src/install.rs`
- **Problem:** ELF RPATH/RUNPATH is rewritten in process and `install_name_tool -id` is applied to installed dylibs, but Meson also runs `install_name_tool -change` from `get_link_deps_mapping()` for build targets the library links. A macOS library that links another target of the same project keeps the build-tree install name after install. Installed programs and libraries also keep the `@loader_path` entries of the build directory, which Meson removes with `-delete_rpath`.
- **Recommendation:** Pass the linked targets' install-name mappings, and the load paths to add and delete, to `install_name_tool`.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-24 · P3 · uninstalled pkgconfig include graph parity is incomplete

- **Area:** meson
- **Where:** `crates/meson/src/modules/pkgconfig.rs` (`note_target_uninstalled_dirs`, `process_libs`, `add_dependency_graph`)
- **Problem:** Relative and absolute declarations, private build directory provenance, selected implicit and nested internal dependencies, and external pkg-config `Requires` no longer produce the previously observed missing or duplicate paths in the qualified fixtures. Gluon still flattens these declarations to path lists; full parity with Meson's `IncludeDirs.incdirs` and `extra_build_dirs` over every processed library, nested link target and provider is not established.
- **Recommendation:** Use pinned Meson comparisons to identify remaining implicit, extra-build-directory and dependency/provider graph cases, then preserve the needed declaration provenance while processing the graph without changing compiler flags or installed pkg-config metadata.
- **Acceptance:** Real differential fixtures cover the remaining graph/provider cases with exact ordered uninstalled `.pc` contents, unchanged installed contents and working compiled consumers.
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

### GLU-56 · P3 · install_mode owner and group are not supported

- **Area:** meson
- **Where:** `crates/meson/src/install.rs`, `crates/meson/src/builtins/functions.rs` (`get_install_mode`)
- **Problem:** Installed entries now refuse explicit owner or group values during setup instead of silently ignoring them; false placeholders leave the setting unchanged. The install plan still records permissions only. Meson can apply owner and group changes.
- **Recommendation:** If ownership support is needed, record the owner and group in the install plan and set them as `set_mode` in `minstall.py` does; retain explicit refusal unless supported.
- **Acceptance:** An install as root with an owner and a group gives the same ownership as Meson 1.12.1.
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

### GLU-73 · P3 · both_libraries compiles each source twice

- **Area:** meson
- **Where:** crates/meson/src/builtins/functions.rs (builtin_both_libraries)
- **Problem:** Meson 1.12.1 compiles the sources of both_libraries() once and makes the static library from the shared library's objects, unless the static one isn't position-independent, uses Rust or has arguments of its own kind. Gluon compiles them for each.
- **Recommendation:** Give the static library the extracted objects of the shared one under the same conditions, and link it with the compiler that those objects need.
- **Acceptance:** A fixture with both_libraries() has as many compile commands as with Meson.
- **Fix with:** reference-parity
- **Effort:** S

### GLU-79 · P2 · gnome.generate_gir and three others are not supported

- **Area:** meson
- **Where:** crates/meson/src/modules/gnome.rs
- **Problem:** generate_gir(), generate_vapi(), gtkdoc() and yelp() stop the setup with an error that names them. Most libraries of GNOME call generate_gir() unless an option turns introspection off.
- **Recommendation:** Build the scanner and compiler targets as Meson 1.12 does, with generate_gir() first.
- **Acceptance:** A differential fixture with a small GObject library installs the same .gir and .typelib as with Meson.
- **Fix with:** reference-parity
- **Effort:** L

### GLU-80 · P2 · Python extension modules are not supported

- **Area:** meson
- **Where:** crates/meson/src/modules/python.rs
- **Problem:** The object of find_installation() has no extension_module(), dependency(), install_sources() or get_install_dir(). The setup stops at the first of them.
- **Recommendation:** Ask the interpreter for its paths and suffix, and give the object a type of its own.
- **Acceptance:** A differential fixture with a C extension and pure sources installs the same files as with Meson, also with limited_api and subdir.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-81 · P3 · meson introspect leaves most of its output out

- **Area:** meson
- **Where:** crates/meson/src/cli.rs (cmd_introspect)
- **Problem:** --buildoptions prints an empty list. --install-plan, --machines, --compilers, --scan-dependencies, --ast and --buildsystem-files print nothing and succeed. The files of the last ones are missing from meson-info too.
- **Recommendation:** Write these files at setup and print them. Until then fail for what is missing.
- **Acceptance:** A differential fixture compares each kind for a project with a program, a library and options.
- **Fix with:** reference-parity
- **Effort:** M

### GLU-82 · P3 · meson devenv sets no variables

- **Area:** meson
- **Where:** crates/meson/src/cli.rs (cmd_devenv)
- **Problem:** The command runs with the environment of the caller. Those of add_devenv() and the paths of the build (PATH, LD_LIBRARY_PATH, PKG_CONFIG_PATH and others) are not set, and nothing says so.
- **Recommendation:** Keep the changes in the build directory and apply them, with --dump and --workdir.
- **Acceptance:** `meson devenv env` prints the same variables as Meson for a project with a program, a library and add_devenv().
- **Fix with:** reference-parity
- **Effort:** M

### GLU-83 · P3 · include_type leaves the directories in compile_args as they are

- **Area:** meson
- **Where:** crates/meson/src/objects.rs (`converted_pkgconfig_args`)
- **Problem:** With `include_type: 'system'` or `as_system()`, Meson 1.12 also turns `-I` into `-isystem` in the compile_args of declare_dependency() and of dependencies from CMake or a config tool. Gluon does it for pkg-config and for include_directories.
- **Recommendation:** Convert the words of compile_args in the same way when there are no arguments of pkg-config.
- **Acceptance:** declare_dependency(compile_args: '-I/x').as_system() gives `-isystem/x`, as with Meson.
- **Fix with:** reference-parity
- **Effort:** S
