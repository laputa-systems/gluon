//! The options that hold for one target: those of its own project, under the
//! target's `override_options:`.

use std::collections::HashMap;

use crate::objects::{CompilerData, Object};
use crate::options::{self, version_compare};
use crate::vm::{BuildData, BuildTarget, TargetType};

pub(crate) struct TargetOptions<'a> {
    project: &'a HashMap<String, Object>,
    /// `name=value`; of two for one option, the later holds.
    overrides: &'a [String],
}

impl<'a> TargetOptions<'a> {
    pub(crate) fn new(project: &'a HashMap<String, Object>, overrides: &'a [String]) -> Self {
        Self { project, overrides }
    }

    pub(crate) fn of_target(build_data: &'a BuildData, target: &'a BuildTarget) -> Self {
        Self::of_project(build_data, &target.subproject, &target.override_options)
    }

    pub(crate) fn of_project(build_data: &'a BuildData, subproject: &str, overrides: &'a [String]) -> Self {
        Self::new(build_data.project_options.get(subproject).unwrap_or(&build_data.options), overrides)
    }

    fn overridden(&self, name: &str) -> Option<&'a str> {
        self.overrides.iter().rev().find_map(|entry| entry.strip_prefix(name)?.strip_prefix('='))
    }

    pub(crate) fn string(&self, name: &str, default: &str) -> String {
        match (self.overridden(name), self.project.get(name)) {
            (Some(value), _) => value.to_string(),
            (None, Some(value @ (Object::String(_) | Object::Int(_) | Object::Bool(_)))) => value.to_string_value(),
            _ => default.to_string(),
        }
    }

    pub(crate) fn bool(&self, name: &str, default: bool) -> bool {
        match (self.overridden(name), self.project.get(name)) {
            (Some(value), _) => value == "true",
            (None, Some(Object::Bool(value))) => *value,
            _ => default,
        }
    }

    pub(crate) fn strings(&self, name: &str) -> Vec<String> {
        crate::backend::option_string_array(self.project, name)
    }

    pub(crate) fn optimization(&self) -> String {
        self.overridden("optimization").map_or_else(|| options::effective_optimization(self.project), str::to_string)
    }

    pub(crate) fn debug(&self) -> bool {
        self.overridden("debug").map_or_else(|| options::effective_debug(self.project), |value| value == "true")
    }

    fn sanitizers(&self) -> Vec<String> {
        options::sanitizers(&match (self.overridden("b_sanitize"), self.project.get("b_sanitize")) {
            (Some(value), _) => Object::String(value.to_string()),
            (None, Some(value)) => value.clone(),
            _ => return Vec::new(),
        })
    }

    /// Whether the code of a target can stand at any address: in a shared library
    /// always, in a static library unless something says otherwise.
    pub(crate) fn has_pic(&self, target: &BuildTarget) -> bool {
        match target.target_type {
            TargetType::SharedLibrary | TargetType::SharedModule => true,
            TargetType::StaticLibrary => {
                cfg!(target_os = "macos")
                    || has_flag(target, ["-fpic", "-fPIC"])
                    || target.pic.unwrap_or_else(|| self.bool("b_staticpic", true))
            }
            _ => false,
        }
    }

    pub(crate) fn has_pie(&self, target: &BuildTarget) -> bool {
        match target.target_type {
            TargetType::Executable | TargetType::StaticLibrary => {
                has_flag(target, ["-fpie", "-fPIE"]) || target.pie.unwrap_or_else(|| self.bool("b_pie", false))
            }
            _ => false,
        }
    }

    /// The arguments of the `b_` options that a compiler takes for every source.
    pub(crate) fn compile_args(&self, compiler: Option<&CompilerData>) -> Vec<String> {
        let mut args = self.lto_args(compiler);
        let sanitizers = self.sanitizers();
        if !sanitizers.is_empty() {
            args.push(format!("-fsanitize={}", sanitizers.join(",")));
            if sanitizers.iter().any(|sanitizer| sanitizer == "address") {
                args.push("-fno-omit-frame-pointer".to_string());
            }
        }
        args.extend(self.profile_args(compiler));
        args
    }

    /// Those that it takes to link. An object file for link-time optimization goes
    /// to `private_dir` on macOS, where the debugger has to find it later.
    pub(crate) fn link_args(&self, compiler: Option<&CompilerData>, target_type: &TargetType, private_dir: &str) -> Vec<String> {
        let is_macos = cfg!(target_os = "macos");
        let mut args = Vec::new();
        let werror = self.bool("werror", false);
        if werror {
            args.push(if is_macos { "-Wl,-fatal_warnings" } else { "-Wl,--fatal-warnings" }.to_string());
        }
        let lto_args = self.lto_args(compiler);
        if !lto_args.is_empty() {
            if werror {
                args.push("-Werror".to_string());
            }
            args.extend(lto_args);
            let threads = self.string("b_lto_threads", "0");
            if is_clang(compiler) && threads.parse::<i64>().is_ok_and(|threads| threads > 0) {
                args.push(format!("-flto-jobs={threads}"));
            }
            if is_macos {
                args.push(format!("-Wl,-object_path_lto,{private_dir}/lto.o"));
            }
        }
        let sanitizers = self.sanitizers();
        if !sanitizers.is_empty() {
            args.push(format!("-fsanitize={}", sanitizers.join(",")));
        }
        args.extend(self.profile_args(compiler));
        if self.bool("b_asneeded", true) {
            args.push(if is_macos { "-Wl,-dead_strip_dylibs" } else { "-Wl,--as-needed" }.to_string());
        }
        if is_macos && matches!(target_type, TargetType::SharedLibrary | TargetType::SharedModule) {
            args.push("-Wl,-headerpad_max_install_names".to_string());
        }
        let refuses_undefined = !matches!(target_type, TargetType::SharedModule) && self.bool("b_lundef", true);
        match (is_macos, refuses_undefined) {
            (false, true) => args.push("-Wl,--no-undefined".to_string()),
            (false, false) => args.push("-Wl,--allow-shlib-undefined".to_string()),
            (true, false) => args.push("-Wl,-undefined,dynamic_lookup".to_string()),
            (true, true) => {}
        }
        if !is_macos && self.optimization() == "3" {
            args.push("-Wl,-O1".to_string());
        }
        args
    }

    fn lto_args(&self, compiler: Option<&CompilerData>) -> Vec<String> {
        if !self.bool("b_lto", false) {
            return Vec::new();
        }
        if is_clang(compiler) {
            let thin = self.string("b_lto_mode", "default") == "thin";
            return vec![if thin { "-flto=thin" } else { "-flto" }.to_string()];
        }
        let knows_auto = compiler.is_none_or(|compiler| version_compare(&compiler.version, ">=10.0"));
        vec![match self.string("b_lto_threads", "0").parse::<i64>() {
            Ok(threads) if threads > 0 => format!("-flto={threads}"),
            Ok(threads) if threads < 0 => "-flto".to_string(),
            _ if knows_auto => "-flto=auto".to_string(),
            _ => format!("-flto={}", std::thread::available_parallelism().map_or(1, |count| count.get())),
        }]
    }

    fn profile_args(&self, compiler: Option<&CompilerData>) -> Vec<String> {
        let mut args: Vec<&str> = match self.string("b_pgo", "off").as_str() {
            "generate" => vec!["-fprofile-generate"],
            "use" if is_clang(compiler) => vec!["-fprofile-use"],
            "use" => vec!["-fprofile-use", "-fprofile-correction"],
            _ => Vec::new(),
        };
        if self.bool("b_coverage", false) {
            args.push("--coverage");
        }
        args.into_iter().map(str::to_string).collect()
    }
}

fn is_clang(compiler: Option<&CompilerData>) -> bool {
    compiler.is_some_and(|compiler| compiler.id == "clang")
}

fn has_flag(target: &BuildTarget, flags: [&str; 2]) -> bool {
    target.c_args.iter().chain(&target.cpp_args).any(|arg| flags.contains(&arg.as_str()))
}
