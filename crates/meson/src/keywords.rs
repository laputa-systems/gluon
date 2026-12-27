//! The keyword arguments that each function takes, as Meson 1.12 names them.

use crate::objects::Object;
use crate::vm::CallArg;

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
    refuse(function, given.filter(|name| !takes(function, name)))
}

/// The same for the method of an object, or of a module as `module.method`.
pub(crate) fn check_method(object: &str, method: &str, args: &[CallArg]) -> Result<(), String> {
    let given = || args.iter().filter_map(|arg| arg.name.as_deref());
    refuse(method, given().filter(|name| !takes_in_method(object, method, name)))?;
    let has_effect = |arg: &&CallArg| match &arg.value {
        Object::Array(items) => !items.is_empty(),
        Object::String(text) => !text.is_empty(),
        _ => true,
    };
    let unsupported = unsupported_in_method(object, method);
    match args.iter().filter(has_effect).filter_map(|arg| arg.name.as_deref()).find(|name| unsupported.contains(name)) {
        Some(name) => Err(format!("Gluon does not support the keyword argument \"{name}\" of {method}() yet")),
        None => Ok(()),
    }
}

/// Those that Meson takes and Gluon would go on without.
fn unsupported_in_method(object: &str, method: &str) -> &'static [&'static str] {
    match (object, method) {
        ("module", "fs.copyfile") => &["build_subdir"],
        ("module", "hotdoc.generate_doc") => {
            &["depends", "extra_extension_paths", "gi_c_source_roots", "html_extra_theme", "subprojects"]
        }
        ("module", "pkgconfig.generate") => &["d_module_versions"],
        ("module", "rust.bindgen") => &["bindgen_version", "language", "output_inline_wrapper"],
        ("module", "rust.proc_macro") => &[
            "extra_files", "link_args", "link_depends", "link_with", "override_options", "rust_dependency_map",
            "sources",
        ],
        ("module", "rust.test") => &["dependencies", "link_whole", "link_with", "rust_args"],
        ("module", _) if method.starts_with("qt") => match method.rsplit('.').next() {
            Some("compile_moc") => &["output_json"],
            Some("compile_translations") => &["qresource"],
            Some("has_tools") => &["tools", "version"],
            Some("preprocess") => &["moc_output_json", "preserve_paths", "sources"],
            _ => &[],
        },
        _ => &[],
    }
}

fn refuse<'a>(function: &str, unknown: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let unknown: Vec<String> = unknown.map(|name| format!("\"{name}\"")).collect();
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

/// The arguments of the checks that compile something.
const PROBE: &[&str] = &["args", "dependencies", "include_directories", "no_builtin_args"];

fn takes_in_method(object: &str, method: &str, name: &str) -> bool {
    let probe = |more: &[&str]| PROBE.contains(&name) || more.contains(&name);
    let of_module = || takes("shared_module", name) && !matches!(name, "name_prefix" | "name_suffix");
    let names: &[&str] = match (object, method) {
        ("build_tgt", "extract_all_objects") => &["recursive"],
        ("cfg_data", "set" | "set10" | "set_quoted") => &["description"],
        ("dep", "as_shared" | "as_static") => &["recursive"],
        ("dep", "get_pkgconfig_variable") => &["default", "define_variable"],
        ("dep", "get_variable") => {
            &["cmake", "configtool", "default_value", "internal", "pkgconfig", "pkgconfig_define", "system"]
        }
        ("dep", "partial_dependency") => &["compile_args", "includes", "link_args", "links", "sources"],
        ("env", "append" | "prepend" | "set") => &["separator"],
        ("feature", "disable_if" | "enable_if" | "require") => &["error_message"],
        ("generator", "process") => &["depends", "env", "extra_args", "preserve_path_from"],
        ("int", "to_string") => &["fill", "format"],
        ("list", "slice") => &["step"],
        ("source_set", "add") => &["if_false", "if_true", "when"],
        ("source_set", "add_all") => &["if_true", "when"],
        ("source_set", "apply") => &["strict"],

        ("compiler", "alignment") => &["args", "dependencies", "prefix"],
        ("compiler", "compiles" | "links" | "run") => return probe(&["name", "required", "werror"]),
        ("compiler", "compute_int") => return probe(&["guess", "high", "low", "prefix"]),
        ("compiler", "get_define" | "has_define" | "sizeof") => return probe(&["prefix"]),
        (
            "compiler",
            "check_header" | "has_function" | "has_header" | "has_header_symbol" | "has_member" | "has_members"
            | "has_type",
        ) => return probe(&["prefix", "required"]),
        ("compiler", "find_library") => &[
            "dirs", "disabler", "has_headers", "header_args", "header_dependencies", "header_include_directories",
            "header_no_builtin_args", "header_prefix", "header_required", "required", "static",
        ],
        (
            "compiler",
            "has_argument" | "has_function_attribute" | "has_link_argument" | "has_multi_arguments"
            | "has_multi_link_arguments",
        ) => &["required"],
        ("compiler", "get_supported_arguments") => &["checked"],
        ("compiler", "preprocess") => &["compile_args", "dependencies", "depends", "include_directories", "output"],

        ("meson", "add_devenv") => &["method", "separator"],
        ("meson", "add_install_script") => &["dry_run", "install_tag", "skip_if_destdir"],
        (
            "meson",
            "get_compiler" | "get_external_property" | "has_external_property" | "override_find_program",
        ) => &["native"],
        ("meson", "override_dependency") => &["native", "static"],

        ("module", "cmake.configure_package_config_file") => &["configuration", "input", "install_dir", "name"],
        ("module", "cmake.write_basic_package_version_file") => {
            &["arch_independent", "compatibility", "install_dir", "name", "version"]
        }
        ("module", "cuda.nvcc_arch_flags" | "cuda.nvcc_arch_readable") => &["detected"],
        // Each keyword goes into the file.
        ("module", "dlang.generate_dub_file") => return true,
        ("module", "fs.copyfile") => &["build_subdir", "install", "install_dir", "install_mode", "install_tag"],
        ("module", "fs.read") => &["encoding"],
        ("module", "gnome.compile_resources") => &[
            "build_by_default", "c_name", "dependencies", "export", "extra_args", "gresource_bundle", "install",
            "install_dir", "install_header", "source_dir",
        ],
        ("module", "gnome.compile_schemas") => &["build_by_default", "depend_files"],
        ("module", "gnome.gdbus_codegen") => &[
            "annotations", "autocleanup", "build_by_default", "docbook", "extra_args", "install_dir",
            "install_header", "interface_prefix", "markdown", "namespace", "object_manager", "rst", "sources",
        ],
        ("module", "gnome.genmarshal") => &[
            "depend_files", "depends", "extra_args", "install_dir", "install_header", "internal", "nostdinc",
            "prefix", "skip_source", "sources", "stdinc", "valist_marshallers",
        ],
        ("module", "gnome.mkenums") => &[
            "c_template", "comments", "depends", "eprod", "fhead", "fprod", "ftail", "h_template",
            "identifier_prefix", "install_dir", "install_header", "sources", "symbol_prefix", "vhead", "vprod",
            "vtail",
        ],
        ("module", "gnome.mkenums_simple") => &[
            "body_prefix", "decorator", "function_prefix", "header_prefix", "identifier_prefix", "install_dir",
            "install_header", "sources", "symbol_prefix",
        ],
        ("module", "gnome.post_install") => &[
            "gio_querymodules", "glib_compile_schemas", "gtk_update_icon_cache", "update_desktop_database",
            "update_mime_database",
        ],
        // The others become options of hotdoc.
        ("module", "hotdoc.generate_doc") => return true,
        ("module", "i18n.gettext") => {
            &["args", "data_dirs", "install", "install_dir", "languages", "msgfmt_args", "preset"]
        }
        ("module", "i18n.merge_file") => &[
            "args", "build_by_default", "data_dirs", "input", "install", "install_dir", "install_tag", "output",
            "po_dir", "type",
        ],
        ("module", "icestorm.project") => &["constraint_file", "sources"],
        ("module", "java.generate_native_headers" | "java.native_headers") => &["classes", "package"],
        ("module", "pkgconfig.generate") => &[
            "cflags_private", "conflicts", "d_module_versions", "dataonly", "description", "extra_cflags",
            "filebase", "install_dir", "libraries", "libraries_private", "license", "name", "requires",
            "requires_private", "subdirs", "unescaped_uninstalled_variables", "unescaped_variables",
            "uninstalled_variables", "url", "variables", "version",
        ],
        ("module", "python3.extension_module") => return of_module(),
        ("module", "python.find_installation" | "python.find_python") => {
            &["disabler", "modules", "pure", "required"]
        }
        ("module", "rust.bindgen") => &[
            "args", "bindgen_version", "c_args", "dependencies", "include_directories", "input", "language", "output",
            "output_inline_wrapper",
        ],
        ("module", "rust.proc_macro") => &[
            "dependencies", "extra_files", "link_args", "link_depends", "link_with", "override_options", "rust_args",
            "rust_dependency_map", "sources",
        ],
        ("module", "rust.test") => {
            return TEST.contains(&name)
                || matches!(name, "dependencies" | "is_parallel" | "link_whole" | "link_with" | "rust_args");
        }
        ("module", "simd.check") => {
            const SETS: &[&str] =
                &["avx", "avx2", "compiler", "mmx", "neon", "sse", "sse2", "sse3", "sse41", "sse42", "ssse3"];
            return SETS.contains(&name) || name != "sources" && takes("static_library", name);
        }
        ("module", "wayland.find_protocol") => &["state", "version"],
        ("module", "wayland.scan_xml") => &["client", "include_core_only", "public", "server"],
        ("module", _) if method.starts_with("qt") => return takes_in_qt(method, name),
        _ => &[],
    };
    names.contains(&name)
}

fn takes_in_qt(method: &str, name: &str) -> bool {
    let names: &[&str] = match method.rsplit('.').next().unwrap_or(method) {
        "compile_moc" => {
            &["dependencies", "extra_args", "headers", "include_directories", "output_json", "preserve_paths", "sources"]
        }
        "compile_resources" => &["extra_args", "name", "sources"],
        "compile_translations" => {
            &["build_by_default", "install", "install_dir", "qresource", "rcc_extra_arguments", "ts_files"]
        }
        "compile_ui" => &["extra_args", "preserve_paths", "sources"],
        "has_tools" => &["required", "tools", "version"],
        "preprocess" => &[
            "dependencies", "include_directories", "moc_extra_arguments", "moc_headers", "moc_output_json",
            "moc_sources", "preserve_paths", "qresources", "rcc_extra_arguments", "sources", "ui_files",
            "uic_extra_arguments",
        ],
        "qml_module" => &[
            "cachegen", "default_imports", "dependencies", "depends_imports", "designer_supported",
            "generate_qmldir", "generate_qmltype", "imports", "include_directories", "install", "install_dir",
            "moc_extra_arguments", "moc_headers", "namespace", "optional_imports", "preserve_paths", "qml_internals",
            "qml_singletons", "qml_sources", "qmlcachegen_extra_arguments", "qmltyperegistrar_extra_arguments",
            "rcc_extra_arguments", "resources_prefix", "typeinfo", "version",
        ],
        _ => return false,
    };
    name == "method" || names.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// What Meson does not have, or has under another name.
    const NOT_IN_MESON: &[&str] = &[
        "compiler runs", "custom_tgt found", "dict add", "dict length", "external_program language_version",
        "file found", "function install_tag", "module found", "module python.find_python",
        "module python3.find_installation", "str length",
    ];

    #[test]
    fn functions_and_methods_take_the_keywords_of_meson() {
        let reference: BTreeMap<&str, BTreeSet<&str>> = include_str!("../tests/data/keywords.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.split_once(':').unwrap())
            .map(|(method, names)| (method, names.split_whitespace().collect()))
            .collect();
        let all: BTreeSet<&str> = reference.values().flatten().copied().chain(["no_such_keyword"]).collect();
        let mut vm = crate::vm::VM::new();
        crate::builtins::methods::register(&mut vm);
        crate::modules::register_methods(&mut vm);
        crate::builtins::functions::register(&mut vm);
        let functions = vm.builtins.keys().map(|name| ("function", name.as_str()));
        let methods = vm.method_registry.keys().map(|(object, method)| (object.as_str(), method.as_str()));
        let mut wrong = Vec::new();
        for (object, name) in functions.chain(methods) {
            let key = format!("{object} {name}");
            let Some(wanted) = reference.get(key.as_str()) else {
                assert!(NOT_IN_MESON.contains(&key.as_str()), "{key} is not in the reference");
                continue;
            };
            for keyword in all.iter().filter(|keyword| **keyword != "*") {
                let is_wanted = wanted.contains("*") || wanted.contains(keyword);
                let is_taken = if object == "function" { takes(name, keyword) } else { takes_in_method(object, name, keyword) };
                if is_taken != is_wanted {
                    wrong.push(format!("{key}: {keyword} should be {}", if is_wanted { "taken" } else { "refused" }));
                }
            }
        }
        wrong.sort();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
