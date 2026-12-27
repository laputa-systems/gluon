//! The keyword arguments that each function takes, as Meson 1.12 names them.

/// Those of every kind of target that is compiled, but for the arguments of the
/// languages.
const TARGET: &[&str] = &[
    "build_by_default", "build_rpath", "build_subdir", "c_pch", "cpp_pch", "d_debug", "d_import_dirs",
    "d_module_versions", "d_unittest", "dependencies", "extra_files", "gnu_symbol_visibility",
    "implicit_include_directories", "include_directories", "install", "install_dir", "install_mode", "install_rpath",
    "install_tag", "install_vala_gir", "install_vala_header", "install_vala_vapi", "link_args", "link_depends",
    "link_early_args", "link_language", "link_whole", "link_with", "name_prefix", "name_suffix", "native", "objects",
    "override_options", "resources", "rust_crate_type", "rust_dependency_map", "sources", "swift_interoperability_mode",
    "swift_module_name", "vala_gir", "vala_header", "vala_vapi",
];
const EXECUTABLE: &[&str] =
    &["android_exe_type", "export_dynamic", "gui_app", "implib", "pie", "vs_module_defs", "win_subsystem"];
const STATIC_LIBRARY: &[&str] = &["pic", "prelink", "rust_abi"];
const SHARED_LIBRARY: &[&str] =
    &["darwin_versions", "rust_abi", "shortname", "soversion", "version", "vs_module_defs", "win_subsystem"];
const SHARED_MODULE: &[&str] = &["rust_abi", "vs_module_defs", "win_subsystem"];
const JAR: &[&str] = &["java_resources", "main_class"];
const TEST: &[&str] = &[
    "args", "depends", "env", "expected_exitcode", "expected_fail", "priority", "protocol", "should_fail", "suite",
    "timeout", "verbose", "workdir",
];
const LANGUAGES: &[&str] = &[
    "c", "cpp", "cs", "cuda", "cython", "d", "fortran", "java", "linearasm", "masm", "nasm", "objc", "objcpp", "rust",
    "swift", "vala",
];

/// Refuse a keyword that `function` doesn't take, instead of going on without it.
pub(crate) fn check<'a>(function: &str, given: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let unknown: Vec<String> = given.filter(|name| !takes(function, name)).map(|name| format!("\"{name}\"")).collect();
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(format!("{function} got unknown keyword arguments {}", unknown.join(", ")))
    }
}

fn takes(function: &str, name: &str) -> bool {
    let of_target = |more: &[&[&str]]| {
        TARGET.contains(&name) || is_language_args(name, "_args") || more.iter().any(|names| names.contains(&name))
    };
    let of_one_kind = || is_language_args(name, "_static_args") || is_language_args(name, "_shared_args");
    let names: &[&str] = match function {
        "executable" => return of_target(&[EXECUTABLE]),
        "static_library" => return of_target(&[STATIC_LIBRARY]),
        "shared_library" => return of_target(&[SHARED_LIBRARY]),
        "shared_module" => return of_target(&[SHARED_MODULE]),
        "library" | "both_libraries" => return of_target(&[STATIC_LIBRARY, SHARED_LIBRARY]) || of_one_kind(),
        "build_target" => {
            return of_target(&[EXECUTABLE, STATIC_LIBRARY, SHARED_LIBRARY, JAR, &["target_type"]]) || of_one_kind();
        }
        "jar" => return of_target(&[JAR]),
        "test" => return TEST.contains(&name) || name == "is_parallel",
        "benchmark" => TEST,
        "add_global_arguments" | "add_global_link_arguments" | "add_project_arguments" | "add_project_dependencies"
        | "add_project_link_arguments" => &["language", "native"],
        "add_languages" => &["native", "required"],
        "add_test_setup" => &["env", "exclude_suites", "exe_wrapper", "gdb", "is_default", "timeout_multiplier"],
        "configure_file" => &[
            "build_subdir", "capture", "command", "configuration", "copy", "depfile", "encoding", "format", "input",
            "install", "install_dir", "install_mode", "install_tag", "macro_name", "output", "output_format",
        ],
        "custom_target" => &[
            "build_always", "build_always_stale", "build_by_default", "build_subdir", "capture", "command", "console",
            "depend_files", "depends", "depfile", "env", "feed", "input", "install", "install_dir", "install_mode",
            "install_tag", "output",
        ],
        "declare_dependency" => &[
            "compile_args", "d_import_dirs", "d_module_versions", "dependencies", "extra_files", "include_directories",
            "link_args", "link_whole", "link_with", "objects", "sources", "variables", "version",
        ],
        "dependency" => &[
            "allow_fallback", "cmake_args", "cmake_module_path", "cmake_package_version", "components",
            "default_options", "disabler", "fallback", "include_type", "language", "main", "method", "modules",
            "native", "not_found_message", "optional_modules", "private_headers", "required", "static", "version",
        ],
        "environment" => &["method", "separator"],
        "find_program" => {
            &["default_options", "dirs", "disabler", "native", "required", "version", "version_argument"]
        }
        "generator" => &["arguments", "capture", "depends", "depfile", "output"],
        "import" => &["disabler", "required"],
        "include_directories" => &["is_system"],
        "install_data" => {
            &["follow_symlinks", "install_dir", "install_mode", "install_tag", "preserve_path", "rename", "sources"]
        }
        "install_emptydir" => &["install_mode", "install_tag"],
        "install_headers" => &["follow_symlinks", "install_dir", "install_mode", "install_tag", "preserve_path", "subdir"],
        "install_man" => &["install_dir", "install_mode", "install_tag", "locale"],
        "install_subdir" => &[
            "exclude_directories", "exclude_files", "follow_symlinks", "install_dir", "install_mode", "install_tag",
            "strip_directory",
        ],
        "install_symlink" => &["install_dir", "install_tag", "pointing_to"],
        "project" => &["default_options", "license", "license_files", "meson_version", "subproject_dir", "version"],
        "run_command" => &["capture", "check", "console", "env"],
        "run_target" => &["command", "depends", "env"],
        "subdir" => &["if_found"],
        "subproject" => &["default_options", "native", "required", "version"],
        "summary" => &["bool_yn", "list_sep", "section"],
        "vcs_tag" => &[
            "command", "fallback", "input", "install", "install_dir", "install_mode", "install_tag", "output",
            "replace_string",
        ],
        "alias_target" | "assert" | "configuration_data" | "debug" | "disabler" | "error" | "files" | "get_option"
        | "get_variable" | "is_disabler" | "is_variable" | "join_paths" | "message" | "range" | "set_variable"
        | "structured_sources" | "subdir_done" | "unset_variable" | "warning" => &[],
        _ => return true,
    };
    names.contains(&name)
}

fn is_language_args(name: &str, suffix: &str) -> bool {
    name.strip_suffix(suffix).is_some_and(|language| LANGUAGES.contains(&language))
}
