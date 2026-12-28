use crate::check_args::CheckArgs;
use crate::compilers::Source;
use crate::objects::*;
use crate::vm::*;
/// Dependency detection: pkg-config, cmake, config-tool, system library.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;

/// How to ask pkg-config: the command and the variables that it gets.
pub(crate) struct PkgConfig {
    command: Vec<String>,
    environment: Vec<(&'static str, String)>,
}

impl PkgConfig {
    /// None if there is none for the machine that the result runs on.
    pub(crate) fn find(vm: &VM, native: bool) -> Option<Self> {
        let command = match vm.build_data.find_program_overrides.get("pkg-config") {
            Some(Object::ExternalProgram(p)) if p.found && !p.path.is_empty() => vec![p.path.clone()],
            _ => vm.machines.tool(native, "pkg-config", "PKG_CONFIG")?,
        };
        let mut environment = Vec::new();
        // The option starts out as the variable, and replaces it.
        if vm.options.contains_key("pkg_config_path") {
            environment.push(("PKG_CONFIG_PATH", crate::backend::option_string_array(&vm.options, "pkg_config_path").join(":")));
        }
        let property = |name: &str| match vm.machines.of(native).get("properties", name)? {
            Object::Array(items) => Some(items.iter().map(Object::to_string_value).collect::<Vec<_>>().join(":")),
            value => Some(value.to_string_value()),
        };
        environment.extend(property("sys_root").map(|dir| ("PKG_CONFIG_SYSROOT_DIR", dir)));
        environment.extend(property("pkg_config_libdir").map(|dirs| ("PKG_CONFIG_LIBDIR", dirs)));
        Some(Self { command, environment })
    }

    fn run(&self, args: &[&str]) -> Option<String> {
        let output = self.output(args)?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn words(&self, args: &[&str]) -> Option<Vec<String>> {
        self.run(args).map(|output| crate::options::split_shell_args(&output))
    }

    /// The value of a variable, with others defined as in `pkgconfig_define:`.
    pub(crate) fn variable(&self, package: &str, name: &str, define: &[String]) -> Option<String> {
        let define: Vec<String> = define.chunks_exact(2).map(|pair| format!("--define-variable={}={}", pair[0], pair[1])).collect();
        let variable = format!("--variable={name}");
        let args: Vec<&str> = define.iter().map(String::as_str).chain([variable.as_str(), package]).collect();
        let value = self.run(&args)?;
        // An empty one is as good as none, unless the package names it.
        let is_named = || self.run(&["--print-variables", package]).is_some_and(|names| names.lines().any(|line| line.trim() == name));
        (!value.is_empty() || is_named()).then_some(value)
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.envs(self.environment.iter().map(|(name, value)| (name, value)));
        command
    }

    /// Run it, working around missing shebang interpreters (e.g. in hermetic
    /// build sandboxes where `/usr/bin/env` is absent).
    fn output(&self, args: &[&str]) -> Option<std::process::Output> {
        let (cmd, first_args) = self.command.split_first()?;
        let args: Vec<&str> = first_args.iter().map(String::as_str).chain(args.iter().copied()).collect();
        match self.command(cmd).args(&args).output() {
            Ok(o) => Some(o),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Likely a script with a shebang we cannot resolve. Read the shebang
                // and re-exec via the named interpreter found on PATH.
                let mut buf = [0u8; 256];
                use std::io::Read;
                let mut f = std::fs::File::open(cmd).ok()?;
                let n = f.read(&mut buf).ok()?;
                let head = std::str::from_utf8(&buf[..n]).ok()?;
                if !head.starts_with("#!") {
                    return None;
                }
                let line = head.lines().next()?.trim_start_matches("#!").trim();
                // Examples:  /usr/bin/env python3   |   /usr/bin/python3   |   /bin/sh -e
                let mut parts = line.split_whitespace();
                let interp_path = parts.next()?;
                let mut argv: Vec<String> = Vec::new();
                // Strip /usr/bin/env wrapper - it's the most common reason this path fails.
                if interp_path.ends_with("/env") {
                    if let Some(real) = parts.next() {
                        argv.push(real.to_string());
                    }
                } else {
                    let basename = std::path::Path::new(interp_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(interp_path);
                    argv.push(basename.to_string());
                }
                for extra in parts {
                    argv.push(extra.to_string());
                }
                let interp = argv.remove(0);
                argv.push(cmd.to_string());
                for a in args {
                    argv.push(a.to_string());
                }
                self.command(&interp).args(&argv).output().ok()
            }
            Err(_) => None,
        }
    }
}

/// Try to find a dependency using various methods.
fn special_dependency(vm: &VM, name: &str, method: &str) -> Option<Object> {
    let compiler = match vm.globals.get("compiler_c") {
        Some(Object::Compiler(c)) => Some(c.clone()),
        _ => None,
    };
    let wants_builtin = method == "auto" || method == "builtin";
    let wants_system = method == "auto" || method == "system";
    let dependency = |compile_args: Vec<String>, link_args: Vec<String>| {
        Object::Dependency(DependencyData {
            name: name.to_string(),
            found: true,
            version: String::new(),
            compile_args,
            link_args,
            link_with: Vec::new(),
            link_whole: Vec::new(),
            sources: Vec::new(),
            include_dirs: Vec::new(),
            include_dir_system: None,
            include_type: DependencyIncludeType::Preserve,
            pkgconfig_compile_args: None,
            pkgconfig_include_dirs: None,
            dependencies: Vec::new(),
            variables: HashMap::new(),
            version_reqs: Vec::new(),
            is_internal: false,
            kind: "system".to_string(),
            config_tool: None,
        })
    };
    let including = |header: &str| CheckArgs::with_prefix(format!("#include <{header}>"));

    match name {
        "dl" => {
            if wants_builtin {
                if let Some(c) = &compiler {
                    if crate::compilers::check_function(c, "dlopen", &including("dlfcn.h")) {
                        return Some(dependency(Vec::new(), Vec::new()));
                    }
                }
            }
            if wants_system {
                if let Some(c) = &compiler {
                    if crate::compilers::check_header(c, "dlfcn.h", &CheckArgs::default()) {
                        if let Some(Object::Dependency(d)) =
                            crate::compilers::find_library(c, "dl", &[])
                        {
                            return Some(dependency(d.compile_args, d.link_args));
                        }
                    }
                }
            }
            None
        }
        "threads" if wants_system => {
            // The flag is for compiling too: it defines _REENTRANT.
            let args = match compiler.as_ref().map(|c| c.id.as_str()) {
                Some("gcc") | Some("clang") if !cfg!(target_os = "macos") => {
                    vec!["-pthread".to_string()]
                }
                _ => Vec::new(),
            };
            Some(dependency(args.clone(), args))
        }
        "iconv" => {
            if wants_builtin {
                if let Some(c) = &compiler {
                    let code =
                        "#include <iconv.h>\nint main(void) { iconv_open(\"\", \"\"); return 0; }";
                    if crate::compilers::try_link(c, None, Source::Code(code), &CheckArgs::default()) {
                        return Some(dependency(Vec::new(), Vec::new()));
                    }
                }
            }
            if wants_system {
                if let Some(c) = &compiler {
                    if crate::compilers::check_header(c, "iconv.h", &CheckArgs::default()) {
                        if let Some(Object::Dependency(d)) =
                            crate::compilers::find_library(c, "iconv", &[])
                        {
                            return Some(dependency(d.compile_args, d.link_args));
                        }
                    }
                }
            }
            None
        }
        "intl" => {
            if wants_builtin {
                if let Some(c) = &compiler {
                    let code = "#include <libintl.h>\nint main(void) { gettext(\"Hello world\"); return 0; }";
                    if crate::compilers::try_link(c, None, Source::Code(code), &CheckArgs::default()) {
                        return Some(dependency(Vec::new(), Vec::new()));
                    }
                }
            }
            if wants_system {
                if let Some(c) = &compiler {
                    if crate::compilers::check_header(c, "libintl.h", &CheckArgs::default()) {
                        if let Some(Object::Dependency(d)) =
                            crate::compilers::find_library(c, "intl", &[])
                        {
                            return Some(dependency(d.compile_args, d.link_args));
                        }
                    }
                }
            }
            None
        }
        "openmp" if wants_system => {
            let c = compiler.as_ref()?;
            let flags = match c.id.as_str() {
                "gcc" | "clang" => vec!["-fopenmp".to_string()],
                _ => return None,
            };
            let date = crate::compilers::get_define(c, "_OPENMP", &CheckArgs::with_args(flags.iter().cloned())).ok()??;
            let version = match date.trim() {
                "202411" => "6.0",
                "202111" => "5.2",
                "202011" => "5.1",
                "201811" | "201611" => "5.0",
                "201511" => "4.5",
                "201307" => "4.0",
                "201107" => "3.1",
                "200805" => "3.0",
                "200505" => "2.5",
                "200203" => "2.0",
                "199810" => "1.0",
                _ => return None,
            };
            if !crate::compilers::check_header(c, "omp.h", &CheckArgs::default()) {
                return None;
            }
            let mut dep = dependency(flags.clone(), flags);
            if let Object::Dependency(d) = &mut dep {
                d.version = version.to_string();
            }
            Some(dep)
        }
        "atomic" => {
            if wants_builtin {
                if let Some(c) = &compiler {
                    if crate::compilers::check_function(
                        c,
                        "atomic_flag_clear",
                        &including("stdatomic.h"),
                    ) {
                        return Some(dependency(Vec::new(), Vec::new()));
                    }
                }
            }
            if wants_system {
                if let Some(c) = &compiler {
                    if crate::compilers::check_header(c, "stdatomic.h", &CheckArgs::default()) {
                        if let Some(Object::Dependency(d)) =
                            crate::compilers::find_library(c, "atomic", &[])
                        {
                            return Some(dependency(d.compile_args, d.link_args));
                        }
                    }
                }
            }
            None
        }
        _ => None,
    }
}

pub fn find_dependency(vm: &mut VM, name: &str, args: &[CallArg]) -> Option<Object> {
    let method = VM::get_arg_str(args, "method", usize::MAX).unwrap_or("auto");
    let version_reqs = VM::get_arg_string_array(args, "version");
    let modules = VM::get_arg_string_array(args, "modules");
    let components = VM::get_arg_string_array(args, "components");

    if let Some(dep) = special_dependency(vm, name, method) {
        return Some(dep);
    }

    if name == "appleframeworks" && cfg!(target_os = "macos") {
        let mut link_args = Vec::new();
        for m in &modules {
            link_args.push("-framework".to_string());
            link_args.push(m.clone());
        }
        return Some(Object::Dependency(DependencyData {
            name: name.to_string(),
            found: true,
            version: String::new(),
            compile_args: Vec::new(),
            link_args,
            sources: Vec::new(),
            include_dirs: Vec::new(),
            include_dir_system: None,
            include_type: DependencyIncludeType::Preserve,
            pkgconfig_compile_args: None,
            pkgconfig_include_dirs: None,
            dependencies: Vec::new(),
            variables: HashMap::new(),
            version_reqs: Vec::new(),
            is_internal: false,
            kind: String::new(),

                link_with: Vec::new(),
                link_whole: Vec::new(),
                config_tool: None,
            }));
    }

    // Try subproject fallback
    if let Some(fallback) = VM::get_arg_value(args, "fallback") {
        if let Some(dep) = try_fallback(vm, name, fallback) {
            return Some(dep);
        }
    }

    if name == "llvm" && matches!(method, "auto" | "config-tool") {
        return find_llvm_config_tool(vm, args, &version_reqs);
    }

    let find_pkgconfig = |vm: &VM| {
        let is_static = match VM::get_arg_value(args, "static") {
            Some(Object::Bool(wanted)) => *wanted,
            _ => matches!(vm.options.get("prefer_static"), Some(Object::Bool(true))),
        };
        find_pkgconfig(vm, name, &version_reqs, is_static, VM::get_arg_bool(args, "native", false))
    };
    match method {
        "pkg-config" => find_pkgconfig(vm),
        "cmake" => find_cmake(vm, name, &version_reqs, &components),
        "config-tool" | "cups-config" | "libwmf-config" | "pcap-config" | "sdlconfig" => find_config_tool(name, &version_reqs),
        "auto" => {
            // Try methods in order
            find_pkgconfig(vm)
                .or_else(|| find_cmake(vm, name, &version_reqs, &components))
                .or_else(|| find_config_tool(name, &version_reqs))
        }
        // The dependencies that have other methods are special.
        _ => None,
    }
}

/// Give each `-l` the full path of its library, from the directories of the
/// package first. The path decides between a static and a shared library, and
/// the program can find it again when it runs. What isn't there stays as it is.
fn resolve_libraries(vm: &VM, all: &[String], own: &[String], prefer_static: bool) -> Vec<String> {
    let dirs_of = |args: &[String]| {
        let mut dirs: Vec<String> = Vec::new();
        for dir in args.iter().filter_map(|arg| arg.strip_prefix("-L")) {
            let dir = if dir.starts_with('/') { dir.to_string() } else { format!("{}/{dir}", vm.build_root) };
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        dirs
    };
    let own_dirs = sorted_like(dirs_of(own), &crate::backend::option_string_array(&vm.options, "pkg_config_path"));
    let mut dirs = own_dirs.clone();
    dirs.extend(dirs_of(all).into_iter().filter(|dir| !own_dirs.contains(dir)));

    let compiler = ["c", "cpp", "objc", "objcpp"].iter().find_map(|language| vm.build_data.compilers.get(*language));
    let mut missing: Vec<&String> = Vec::new();
    let mut seen: Vec<&String> = Vec::new();
    let mut link_args = Vec::new();
    for arg in all.iter().filter(|arg| !arg.starts_with("-L")) {
        let Some(library) = arg.strip_prefix("-l") else {
            link_args.push(arg.clone());
            continue;
        };
        if seen.contains(&arg) {
            continue;
        }
        seen.push(arg);
        let found = match library.strip_prefix(':') {
            Some(file) => dirs.iter().map(|dir| format!("{dir}/{file}")).find(|path| Path::new(path).exists()),
            None => compiler.and_then(|compiler| crate::compilers::locate_library(compiler, library, &dirs, prefer_static)),
        };
        if found.is_none() {
            missing.push(arg);
        }
        link_args.push(found.unwrap_or(arg.clone()));
    }
    if !missing.is_empty() {
        link_args.splice(0..0, own_dirs.iter().map(|dir| format!("-L{dir}")));
    }
    link_args
}

/// Library directories in the order of the `pkg_config_path` entries that they
/// share most with, because pkg-config gives them in any order.
fn sorted_like(mut dirs: Vec<String>, references: &[String]) -> Vec<String> {
    let shared = |dir: &str, reference: &str| {
        let common = Path::new(dir).components().zip(Path::new(reference).components()).take_while(|(a, b)| a == b);
        common.map(|(part, _)| part).collect::<std::path::PathBuf>().as_os_str().len()
    };
    dirs.sort_by_key(|dir| {
        let lengths: Vec<usize> = references.iter().map(|reference| shared(dir, reference)).collect();
        let longest = lengths.iter().max().copied().unwrap_or_default();
        let at = lengths.iter().position(|length| *length == longest).unwrap_or_default();
        (at, references.get(at).map_or(0, String::len) - longest)
    });
    dirs
}

fn find_pkgconfig(vm: &VM, name: &str, version_reqs: &[String], is_static: bool, native: bool) -> Option<Object> {
    let pkgconfig = PkgConfig::find(vm, native)?;
    let version = pkgconfig.run(&["--modversion", name])?;
    if !crate::options::version_compare_many(&version, version_reqs) {
        return None;
    }

    let flags = |flag: &str| {
        let args: Vec<&str> = is_static.then_some("--static").into_iter().chain([flag, name]).collect();
        pkgconfig.words(&args)
    };
    let mut compile_args = Vec::new();
    let mut include_dirs = Vec::new();
    let cflags = flags("--cflags")?;
    let pkgconfig_compile_args = cflags.clone();
    for flag in cflags {
        match flag.strip_prefix("-I") {
            Some(dir) => include_dirs.push(dir.to_string()),
            None => compile_args.push(flag),
        }
    }
    let own_libs = flags("--libs")?;
    let with_system_dirs = PkgConfig {
        command: pkgconfig.command.clone(),
        environment: [&pkgconfig.environment[..], &[("PKG_CONFIG_ALLOW_SYSTEM_LIBS", "1".to_string())]].concat(),
    };
    let args: Vec<&str> = is_static.then_some("--static").into_iter().chain(["--libs", name]).collect();
    let all_libs = with_system_dirs.words(&args)?;
    let mut link_args = resolve_libraries(vm, &all_libs, &own_libs, is_static);

    // Valgrind consumers only use its headers and compile arguments.
    // In particular, its static libraries cannot be linked into shared targets.
    if name == "valgrind" {
        link_args.clear();
    }

    // Get variables
    let mut variables = HashMap::new();
    for variable in pkgconfig.run(&["--print-variables", name]).unwrap_or_default().lines() {
        if let Some(value) = pkgconfig.run(&[&format!("--variable={}", variable.trim()), name]) {
            variables.insert(variable.trim().to_string(), value);
        }
    }

    Some(Object::Dependency(DependencyData {
        name: name.to_string(),
        found: true,
        version,
        compile_args,
        link_args,
        sources: Vec::new(),
        include_dirs,
        include_dir_system: None,
        include_type: DependencyIncludeType::Preserve,
        pkgconfig_compile_args: Some(pkgconfig_compile_args),
        pkgconfig_include_dirs: None,
        dependencies: Vec::new(),
        variables,
        version_reqs: version_reqs.to_vec(),
        is_internal: false,
        kind: "pkgconfig".to_string(),

            link_with: Vec::new(),
            link_whole: Vec::new(),
            config_tool: None,
        }))
}

fn find_cmake(
    vm: &VM,
    name: &str,
    version_reqs: &[String],
    components: &[String],
) -> Option<Object> {
    // This search gives no version, so it can meet no requirement. Another
    // method still can.
    if !version_reqs.is_empty() {
        return None;
    }
    let probe_dir = std::path::Path::new(&vm.build_root)
        .join("meson-private")
        .join(format!("cmake_{}", name));
    std::fs::create_dir_all(&probe_dir).ok()?;
    let mut args = vec![
        "--find-package".to_string(),
        format!("-DNAME={}", name),
        "-DCOMPILER_ID=GNU".to_string(),
        "-DLANGUAGE=C".to_string(),
        "-DMODE=EXIST".to_string(),
    ];

    if !components.is_empty() {
        args.push(format!("-DCOMPONENTS={}", components.join(";")));
    }

    let cmake = vm.machines.tool(false, "cmake", "CMAKE")?;
    let cmake = || {
        let mut command = Command::new(&cmake[0]);
        command.args(&cmake[1..]);
        command
    };
    let output = cmake()
        .args(&args)
        .current_dir(&probe_dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    // Get compile flags
    let compile_output = cmake()
        .args([
            "--find-package",
            &format!("-DNAME={}", name),
            "-DCOMPILER_ID=GNU",
            "-DLANGUAGE=C",
            "-DMODE=COMPILE",
        ])
        .current_dir(&probe_dir)
        .output()
        .ok()?;

    let compile_args: Vec<String> = if compile_output.status.success() {
        String::from_utf8_lossy(&compile_output.stdout)
            .split_whitespace()
            .map(String::from)
            .collect()
    } else {
        Vec::new()
    };

    // Get link flags
    let link_output = cmake()
        .args([
            "--find-package",
            &format!("-DNAME={}", name),
            "-DCOMPILER_ID=GNU",
            "-DLANGUAGE=C",
            "-DMODE=LINK",
        ])
        .current_dir(&probe_dir)
        .output()
        .ok()?;

    let link_args: Vec<String> = if link_output.status.success() {
        String::from_utf8_lossy(&link_output.stdout)
            .split_whitespace()
            .map(String::from)
            .collect()
    } else {
        Vec::new()
    };

    Some(Object::Dependency(DependencyData {
        name: name.to_string(),
        found: true,
        version: String::new(),
        compile_args,
        link_args,
        sources: Vec::new(),
        include_dirs: Vec::new(),
        include_dir_system: None,
        include_type: DependencyIncludeType::Preserve,
        pkgconfig_compile_args: None,
        pkgconfig_include_dirs: None,
        dependencies: Vec::new(),
        variables: HashMap::new(),
        version_reqs: Vec::new(),
        is_internal: false,
        kind: String::new(),

            link_with: Vec::new(),
            link_whole: Vec::new(),
            config_tool: None,
        }))
}

fn find_config_tool(name: &str, version_reqs: &[String]) -> Option<Object> {
    let config_tool = format!("{}-config", name);
    let output = Command::new(&config_tool).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }

    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !crate::options::version_compare_many(&version, version_reqs) {
        return None;
    }

    let compile_args: Vec<String> = Command::new(&config_tool)
        .arg("--cflags")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let link_args: Vec<String> = Command::new(&config_tool)
        .arg("--libs")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    Some(Object::Dependency(DependencyData {
        name: name.to_string(),
        found: true,
        version,
        compile_args,
        link_args,
        sources: Vec::new(),
        include_dirs: Vec::new(),
        include_dir_system: None,
        include_type: DependencyIncludeType::Preserve,
        pkgconfig_compile_args: None,
        pkgconfig_include_dirs: None,
        dependencies: Vec::new(),
        variables: HashMap::new(),
        version_reqs: Vec::new(),
        is_internal: false,
        kind: String::new(),
        link_with: Vec::new(),
        link_whole: Vec::new(),
        config_tool: Some(config_tool),
    }))
}

const LLVM_CONFIG_SUFFIXES: &[&str] = &[
    "", "-23.1", "23.1", "-23", "23", "-22.1", "22.1", "-22", "22", "-21.1", "21.1", "-21", "21",
    "-20.1", "20.1", "-20", "20", "-19.1", "19.1", "-19", "19", "-18.1", "18.1", "-18", "18",
    "-17", "17", "-16", "16", "-15", "15", "-14", "14", "-13", "13", "-12", "12", "-11", "11",
    "-10", "10", "-9", "90", "-8", "80", "-7", "70", "-6.0", "60", "-5.0", "50", "-4.0", "40",
    "-3.9", "39", "-3.8", "38", "-3.7", "37", "-3.6", "36", "-3.5", "35", "-devel", "-64",
];

fn find_on_path(program: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

fn llvm_config_words(tool: &str, args: &[&str]) -> Option<Vec<String>> {
    let output = Command::new(tool).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .map(String::from)
            .collect(),
    )
}

fn find_llvm_config_tool(vm: &VM, args: &[CallArg], version_reqs: &[String]) -> Option<Object> {
    let tool = LLVM_CONFIG_SUFFIXES
        .iter()
        .find_map(|suffix| find_on_path(&format!("llvm-config{suffix}")))?;
    let version = llvm_config_words(&tool, &["--version"])?.join(" ");
    if !crate::options::version_compare_many(&version, version_reqs) {
        return None;
    }

    let provided: HashSet<String> = llvm_config_words(&tool, &["--components"])?
        .into_iter()
        .collect();
    let sorted_unique = |modules: Vec<String>| -> Vec<String> {
        let mut modules = modules;
        modules.sort();
        modules.dedup();
        modules
    };
    let mut modules = Vec::new();
    for module in sorted_unique(VM::get_arg_string_array(args, "modules")) {
        if !provided.contains(&module) {
            return None;
        }
        modules.push(module);
    }
    for module in sorted_unique(VM::get_arg_string_array(args, "optional_modules")) {
        if provided.contains(&module) && !modules.contains(&module) {
            modules.push(module);
        }
    }

    let compile_args: Vec<String> = llvm_config_words(&tool, &["--cppflags"])?
        .into_iter()
        .filter(|arg| arg != "-DNDEBUG")
        .collect();

    let static_link = VM::get_arg_bool(args, "static", false);
    let shared_mode = llvm_config_words(&tool, &["--shared-mode"])?
        .into_iter()
        .next()?;
    let link_args = if !static_link
        && shared_mode == "static"
        && llvm_config_words(&tool, &["--libfiles", "--link-shared"]).is_none()
    {
        let libdir = llvm_config_words(&tool, &["--libdir"])?
            .into_iter()
            .next()?;
        let mut shared_libs: Vec<String> = std::fs::read_dir(&libdir)
            .ok()?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|file| file.starts_with("libLLVM") && file.ends_with(".so"))
            .collect();
        shared_libs.sort();
        let library = shared_libs.first()?;
        let mut link_args = llvm_config_words(&tool, &["--ldflags"])?;
        link_args.push(format!(
            "-l{}",
            &library["lib".len()..library.len() - ".so".len()]
        ));
        link_args
    } else {
        if static_link && shared_mode == "shared" {
            llvm_config_words(&tool, &["--libfiles", "--link-static"])?;
        }
        let mut query = vec!["--libs", "--ldflags"];
        if static_link {
            query.extend(["--link-static", "--system-libs"]);
        } else {
            query.push("--link-shared");
        }
        query.extend(modules.iter().map(String::as_str));
        llvm_config_words(&tool, &query)?
            .into_iter()
            .map(|arg| match arg.strip_prefix("-l") {
                Some(path) if arg.ends_with(".so") => path.to_string(),
                _ => arg,
            })
            .collect()
    };

    let dependencies: Vec<Object> = special_dependency(vm, "threads", "auto")
        .into_iter()
        .collect();

    Some(Object::Dependency(DependencyData {
        name: "llvm".to_string(),
        found: true,
        version,
        compile_args,
        link_args,
        link_with: Vec::new(),
        link_whole: Vec::new(),
        sources: Vec::new(),
        include_dirs: Vec::new(),
        include_dir_system: None,
        include_type: DependencyIncludeType::Preserve,
        pkgconfig_compile_args: None,
        pkgconfig_include_dirs: None,
        dependencies,
        variables: HashMap::new(),
        version_reqs: Vec::new(),
        is_internal: false,
        kind: "config-tool".to_string(),
        config_tool: Some(tool),
    }))
}

fn try_fallback(_vm: &mut VM, _name: &str, fallback: &Object) -> Option<Object> {
    match fallback {
        Object::Array(_arr) => {
            // Subproject fallback handling — deferred to subproject loading
            None
        }
        Object::String(_sp_name) => {
            // Auto-provided dependency from subproject
            None
        }
        _ => None,
    }
}
