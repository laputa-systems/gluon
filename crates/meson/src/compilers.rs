use crate::objects::*;
use crate::vm::*;
use std::io::Write;
/// Compiler detection and compiler check functions.
use std::process::Command;

/// Detect a compiler for the given language and register it in the VM.
/// Returns true if found.
pub fn detect_compiler(vm: &mut VM, language: &str) -> bool {
    let candidates = match language {
        "c" => vec![
            ("cc", "gcc"),
            ("gcc", "gcc"),
            ("clang", "clang"),
            ("cc", "clang"),
            ("cl", "msvc"),
        ],
        "cpp" | "c++" => vec![
            ("c++", "gcc"),
            ("g++", "gcc"),
            ("clang++", "clang"),
            ("c++", "clang"),
            ("cl", "msvc"),
        ],
        "objc" => vec![("cc", "gcc"), ("clang", "clang")],
        "objcpp" => vec![("c++", "gcc"), ("clang++", "clang")],
        "rust" => vec![("rustc", "rustc")],
        "d" => vec![("ldc2", "llvm"), ("dmd", "dmd"), ("gdc", "gcc")],
        "fortran" => vec![("gfortran", "gcc"), ("flang", "flang")],
        "java" => vec![("javac", "javac")],
        "cs" | "csharp" => vec![("mcs", "mono"), ("csc", "csc")],
        "vala" => vec![("valac", "valac")],
        "swift" => vec![("swiftc", "swiftc")],
        "nasm" => vec![("nasm", "nasm")],
        "masm" => vec![("ml", "ml"), ("ml64", "ml")],
        "cython" => vec![("cython", "cython")],
        "cuda" => vec![("nvcc", "nvcc")],
        _ => return false,
    };

    let from_env = compiler_env_var(language)
        .and_then(|var| std::env::var(var).ok())
        .map(|value| crate::cli::split_command(&value))
        .filter(|words| !words.is_empty());
    let candidates: Vec<(Vec<String>, &str)> = match from_env {
        Some(words) => {
            let id = candidates.first().map(|(_, id)| *id).unwrap_or("gcc");
            vec![(words, id)]
        }
        None => candidates
            .into_iter()
            .map(|(cmd, id)| (vec![cmd.to_string()], id))
            .collect(),
    };

    for (cmd_words, guessed_id) in candidates {
        let cmd = cmd_words[0].as_str();
        let compiler_id = if matches!(language, "c" | "cpp" | "c++" | "objc" | "objcpp")
            && guessed_id == "gcc"
        {
            detect_c_family_id(cmd)
        } else {
            guessed_id
        };
        if let Some(version) = get_compiler_version(cmd, compiler_id) {
            let mut compiler = CompilerData {
                id: compiler_id.to_string(),
                language: language.to_string(),
                version: version.clone(),
                cmd: cmd_words.clone(),
                linker_id: detect_linker(cmd, compiler_id),
                full_version: version,
                defines: Default::default(),
                cpp_stdlib: None,
            };
            if matches!(language, "cpp" | "c++") && matches!(compiler_id, "gcc" | "clang") {
                let Some(defines) = compiler_defines(&compiler) else {
                    continue;
                };
                compiler.defines = defines;
                let header = if check_header(&compiler, "version") { "version" } else { "ciso646" };
                compiler.cpp_stdlib = Some(if check_header_symbol(&compiler, header, "_LIBCPP_VERSION", &[]) {
                    "c++".to_string()
                } else {
                    "stdc++".to_string()
                });
            }
            let key = format!("compiler_{}", language);
            vm.globals.insert(key, Object::Compiler(compiler.clone()));
            vm.build_data
                .compiler_ids
                .insert(language.to_string(), compiler_id.to_string());
            let canonical = match language {
                "c++" => "cpp",
                other => other,
            };
            vm.build_data
                .compiler_ids
                .insert(canonical.to_string(), compiler_id.to_string());
            vm.build_data.compilers.insert(canonical.to_string(), compiler);
            return true;
        }
    }
    false
}

fn compiler_defines(compiler: &CompilerData) -> Option<std::collections::HashMap<String, String>> {
    let mut args = if compiler.id == "gcc" { vec!["-cpp", "-x", "c++"] } else { vec!["-x", "c++"] };
    args.extend(["-E", "-dM", "-"]);
    let run = |args: &[&str]| compiler_command(compiler).args(args).stdin(std::process::Stdio::null()).output().ok().filter(|output| output.status.success());
    let output = run(&args).or_else(|| run(&["-E", "-dM", "-"]))?;
    Some(String::from_utf8_lossy(&output.stdout).lines().filter_map(|line| {
        let rest = line.strip_prefix("#define ")?;
        let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
        Some((name.to_string(), value.to_string()))
    }).collect())
}

fn compiler_env_var(language: &str) -> Option<&'static str> {
    match language {
        "c" => Some("CC"),
        "cpp" | "c++" => Some("CXX"),
        "objc" => Some("OBJC"),
        "objcpp" => Some("OBJCXX"),
        "rust" => Some("RUSTC"),
        "fortran" => Some("FC"),
        "d" => Some("DC"),
        "vala" => Some("VALAC"),
        _ => None,
    }
}

fn detect_c_family_id(cmd: &str) -> &'static str {
    if let Ok(output) = Command::new(cmd).arg("--version").output() {
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        if text.to_lowercase().contains("clang") {
            return "clang";
        }
    }
    "gcc"
}

fn get_compiler_version(cmd: &str, compiler_id: &str) -> Option<String> {
    let output = match compiler_id {
        "rustc" => Command::new(cmd).arg("--version").output().ok()?,
        "javac" => Command::new(cmd).arg("-version").output().ok()?,
        "valac" => Command::new(cmd).arg("--version").output().ok()?,
        _ => Command::new(cmd).arg("--version").output().ok()?,
    };

    if !output.status.success() && compiler_id != "javac" {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let text = if text.is_empty() {
        String::from_utf8_lossy(&output.stderr)
    } else {
        text
    };

    // Extract version number
    for word in text.split_whitespace() {
        if word.chars().next().map_or(false, |c| c.is_ascii_digit()) {
            // Strip trailing junk
            let version: String = word
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if !version.is_empty() {
                return Some(version);
            }
        }
    }
    // Fallback: return first line
    text.lines().next().map(|s| s.trim().to_string())
}

fn detect_linker(cmd: &str, compiler_id: &str) -> String {
    match compiler_id {
        "msvc" => "link".to_string(),
        "rustc" => if cfg!(target_os = "linux") {
            "ld"
        } else if cfg!(target_os = "macos") {
            "ld64"
        } else {
            "link"
        }
        .to_string(),
        _ => {
            // Try to detect from -Wl,--version
            if let Ok(output) = Command::new(cmd)
                .args(["-Wl,--version", "-x", "c", "/dev/null", "-o", "/dev/null"])
                .output()
            {
                // The linker prints its version on standard output; GCC adds its own on the other.
                let version = String::from_utf8_lossy(&output.stdout);
                let first = version.lines().next().unwrap_or_default();
                if first.contains("LLD") {
                    return "ld.lld".to_string();
                }
                if first.starts_with("mold") {
                    return "ld.mold".to_string();
                }
                if first.starts_with("GNU gold") {
                    return "ld.gold".to_string();
                }
                if first.contains("GNU") {
                    return "ld.bfd".to_string();
                }
            }
            if cfg!(target_os = "macos") {
                "ld64".to_string()
            } else {
                "ld".to_string()
            }
        }
    }
}

/// Check if a header exists
pub fn check_header(compiler: &CompilerData, header: &str) -> bool {
    let code = format!("#include <{}>", header);
    try_compile_code(compiler, &code, &[])
}

/// Existence and usability are distinct C/C++ DSL probes. Keep the internal
/// check_header above as the compile-only detection check.
pub(crate) fn probe_c_header(
    compiler: &CompilerData,
    header: &str,
    prefix: &str,
    extra: &[String],
    usable: bool,
) -> bool {
    if usable {
        let code = format!("{prefix}\n#include <{header}>");
        try_compile_code(compiler, &code, extra)
    } else {
        // The fallback for preprocessors without __has_include runs in the
        // same probe; a failed preprocessor is not retried as a compile check.
        let code = format!(
            "{prefix}\n#ifdef __has_include\n#if !__has_include(\"{header}\")\n#error \"Header '{header}' could not be found\"\n#endif\n#else\n#include <{header}>\n#endif"
        );
        try_preprocess_code(compiler, &code, extra).is_some()
    }
}

/// Check if a symbol exists in a header
pub fn check_header_symbol(
    compiler: &CompilerData,
    header: &str,
    symbol: &str,
    args: &[CallArg],
) -> bool {
    let prefix = VM::get_arg_str(args, "prefix", usize::MAX).unwrap_or("");
    let extra = extra_args_from_callargs(args);
    // First try: use the symbol directly (works for functions, variables, macros in C)
    let code1 = format!(
        "{}\n#include <{}>\nint main(void) {{\n  #ifndef {}\n    {};\n  #endif\n  return 0;\n}}",
        prefix, header, symbol, symbol
    );
    if try_compile_code(compiler, &code1, &extra) {
        return true;
    }
    // Second try: use sizeof (works for type names like int, FILE, etc.)
    let code2 = format!(
        "{}\n#include <{}>\nint main(void) {{\n  #ifndef {}\n    (void)sizeof({});\n  #endif\n  return 0;\n}}",
        prefix, header, symbol, symbol
    );
    if try_compile_code(compiler, &code2, &extra) {
        return true;
    }
    // Third try: for C++ templates like std::vector, try pointer instantiation
    if compiler.language == "cpp" || compiler.language == "c++" {
        let code3 = format!(
            "{}\n#include <{}>\nint main(void) {{\n  {}< int > *_meson_p = nullptr;\n  (void)_meson_p;\n  return 0;\n}}",
            prefix, header, symbol
        );
        if try_compile_code(compiler, &code3, &extra) {
            return true;
        }
    }
    false
}

pub fn first_supported_std(compiler: &CompilerData, list: &str) -> Result<String, String> {
    if !list.contains(',') {
        return Ok(list.to_string());
    }
    for candidate in list.split(',').map(str::trim).filter(|c| !c.is_empty()) {
        if candidate == "none"
            || try_compile_code(
                compiler,
                "int main(void) { return 0; }\n",
                &[format!("-std={candidate}")],
            )
        {
            return Ok(candidate.to_string());
        }
    }
    Err(format!(
        "None of values {list} are supported by the {} compiler",
        compiler.language.to_uppercase()
    ))
}

struct ProbeDir(std::path::PathBuf);

impl ProbeDir {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("gluon-probe-{}-{}", std::process::id(), n));
        std::fs::create_dir(&dir).unwrap_or_else(|e| {
            panic!(
                "cannot create compiler probe directory {}: {e}",
                dir.display()
            )
        });
        Self(dir)
    }

    fn path(&self, name: impl AsRef<std::path::Path>) -> std::path::PathBuf {
        self.0.join(name)
    }
}

impl Drop for ProbeDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compiler_command(compiler: &CompilerData) -> Command {
    let mut command = Command::new(&compiler.cmd[0]);
    command.args(&compiler.cmd[1..]);
    command
}

/// Check if a function exists: first whether something that is linked has the symbol, then
/// whether the compiler has a builtin of that name, with or without `__builtin_`.
pub fn check_function(compiler: &CompilerData, func: &str, args: &[CallArg]) -> bool {
    let prefix = get_prefix_from_args(args);
    let has_include = prefix.contains("#include");
    // glibc has stubs for functions that Linux lacks, which only fail when they are called.
    let stubs_fail = format!(
        "#if defined __stub_{func} || defined __stub___{func}\n\
         fail fail fail this function is not going to work\n\
         #endif\n"
    );
    let code = if has_include {
        // The headers have the prototype. An undeclared name doesn't compile.
        format!(
            "{prefix}\n#include <limits.h>\n{stubs_fail}\
             int main(void) {{\n\
             void *a = (void*) &{func};\n\
             long long b = (long long) a;\n\
             return (int) b;\n}}\n"
        )
    } else {
        // Any prototype does. The macro hides one that limits.h or the prefix brings along.
        format!(
            "#define {func} meson_disable_define_of_{func}\n{prefix}\n#include <limits.h>\n#undef {func}\n\
             #ifdef __cplusplus\nextern \"C\"\n#endif\nchar {func} (void);\n{stubs_fail}\
             int main(void) {{ return {func} (); }}\n"
        )
    };
    if try_link_code(compiler, &code, args) {
        return true;
    }
    if matches!(compiler.id.as_str(), "msvc" | "intel-cl") {
        return false;
    }
    let is_builtin = func.starts_with("__builtin_");
    let builtin = if is_builtin { func.to_string() } else { format!("__builtin_{func}") };
    let undefined = if has_include && !is_builtin {
        format!("#if !defined({func})\n#error \"No definition for {builtin} found in the prefix\"\n#endif\n")
    } else {
        String::new()
    };
    let code = format!(
        "{prefix}\nint main(void) {{\n{undefined}\
         #ifdef __has_builtin\n\
         #if !__has_builtin({builtin})\n\
         #error \"{builtin} not found\"\n\
         #endif\n\
         #elif ! defined({func})\n\
         {builtin};\n\
         #endif\n\
         return 0;\n}}\n"
    );
    try_link_code(compiler, &code, args)
}

/// Check if a type has a member
pub fn check_member(
    compiler: &CompilerData,
    typename: &str,
    member: &str,
    args: &[CallArg],
) -> bool {
    let prefix = get_prefix_from_args(args);
    let code = format!("{prefix}\nvoid bar(void) {{\n{typename} foo;\n(void) ( foo.{member} );\n(void) foo;\n}}\n");
    try_compile_code(compiler, &code, &extra_args_from_callargs(args))
}

/// Check if a type exists
pub fn check_type(compiler: &CompilerData, typename: &str, args: &[CallArg]) -> bool {
    let prefix = get_prefix_from_args(args);
    let code = format!("{prefix}\nvoid bar(void) {{\n(void) sizeof({typename});\n}}\n");
    try_compile_code(compiler, &code, &extra_args_from_callargs(args))
}

/// Get sizeof a type
pub fn get_sizeof(compiler: &CompilerData, typename: &str, args: &[CallArg]) -> i64 {
    let prefix = get_prefix_from_args(args);
    let code = format!(
        "{}\n#include <stddef.h>\n#include <stdio.h>\nint main(void) {{ printf(\"%ld\", (long)(sizeof({}))); return 0; }}",
        prefix, typename
    );
    match try_run_code(compiler, &code, args) {
        Some(output) => output.parse().unwrap_or(-1),
        None => -1,
    }
}

/// Get alignment of a type
pub fn get_alignment(compiler: &CompilerData, typename: &str, args: &[CallArg]) -> Result<i64, String> {
    let prefix = get_prefix_from_args(args);
    let code = format!(
        "{prefix}\n#include <stdio.h>\n#include <stddef.h>\nstruct tmp {{ char c; {typename} target; }};\n\
         int main(void) {{ printf(\"%d\", (int)offsetof(struct tmp, target)); return 0; }}\n"
    );
    try_run_code(compiler, &code, args)
        .and_then(|output| output.parse().ok())
        .ok_or_else(|| "Could not compile alignment test.".to_string())
}

/// Try to compile code
pub fn try_compile(compiler: &CompilerData, code: &str, args: &[CallArg]) -> bool {
    let mut extra = extra_args_from_callargs(args);
    if VM::get_arg_bool(args, "werror", false) {
        extra.push("-Werror".to_string());
    }

    try_compile_code(compiler, code, &extra)
}

/// Try to compile and link code
pub fn try_link(compiler: &CompilerData, code: &str, args: &[CallArg]) -> bool {
    let werror = VM::get_arg_bool(args, "werror", false);
    let extra = extra_args_from_callargs(args);
    let mut link_extra = link_args_from_callargs(args);
    if werror {
        link_extra.push("-Werror".to_string());
    }
    try_link_code_with_args(compiler, code, &extra, &link_extra)
}

/// Try to compile, link, and run code
pub fn try_run(compiler: &CompilerData, code: &str, args: &[CallArg]) -> RunResultData {
    let werror = VM::get_arg_bool(args, "werror", false);
    match run_code(compiler, code, args, werror) {
        Some(output) => RunResultData {
            returncode: exit_code(output.status),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        },
        None => RunResultData {
            returncode: 1,
            stdout: String::new(),
            stderr: "Failed to run".to_string(),
        },
    }
}

/// The exit status, or the negative number of the signal that ended the program.
fn exit_code(status: std::process::ExitStatus) -> i64 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return -i64::from(signal);
    }
    i64::from(status.code().unwrap_or(1))
}

/// Check if the compiler supports an argument
pub fn has_argument(compiler: &CompilerData, arg: &str) -> bool {
    let code = "int main(void) { return 0; }";
    // GCC silently ignores unknown -Wno-* flags, so convert to positive form for testing
    let test_arg = convert_wno_arg(compiler, arg);
    takes_arguments(compiler, code, &[test_arg, "-Werror".to_string()])
}

/// Convert -Wno-foo to -Wfoo for testing (GCC silently ignores unknown -Wno- flags)
fn convert_wno_arg(compiler: &CompilerData, arg: &str) -> String {
    if (compiler.id == "gcc" || compiler.id == "clang") && arg.starts_with("-Wno-") {
        let rest = &arg[5..]; // everything after "-Wno-"
        // Special cases where the positive form is different or requires a value
        // -Wno-attributes=foo -> not convertible (no -Wattributes=foo)
        if rest.starts_with("attributes=") {
            return arg.to_string();
        }
        // Some flags like -Wno-frame-larger-than don't have valid positive counterparts
        // (the positive form requires a value like -Wframe-larger-than=N)
        let special_negative_only = [
            "frame-larger-than",
            "stack-usage",
            "alloc-size-larger-than",
            "alloca-larger-than",
            "vla-larger-than",
        ];
        for s in &special_negative_only {
            if rest == *s {
                return arg.to_string();
            }
        }
        format!("-W{}", rest)
    } else {
        arg.to_string()
    }
}

/// Check if the compiler supports multiple arguments
pub fn has_multi_arguments(compiler: &CompilerData, args: &[String]) -> bool {
    let code = "int main(void) { return 0; }";
    let mut all_args: Vec<String> = args.iter().map(|a| convert_wno_arg(compiler, a)).collect();
    all_args.push("-Werror".to_string());
    takes_arguments(compiler, code, &all_args)
}

/// GCC only warns about an argument that is valid for another language, even with -Werror.
fn takes_arguments(compiler: &CompilerData, code: &str, args: &[String]) -> bool {
    let other = match (compiler.id.as_str(), compiler.language.as_str()) {
        ("gcc", "c" | "objc") => "is valid for C++/ObjC++",
        ("gcc", "cpp" | "c++" | "objcpp") => "is valid for C/ObjC",
        _ => return try_compile_code(compiler, code, args),
    };
    let result = compile_code(compiler, code, args);
    result.is_some_and(|output| output.status.success() && !String::from_utf8_lossy(&output.stderr).contains(other))
}

/// Check if the linker supports an argument
pub fn has_link_argument(compiler: &CompilerData, arg: &str) -> bool {
    let code = "int main(void) { return 0; }";
    let args = [
        arg.to_string(),
        "-Werror".to_string(),
        "-Wl,--fatal-warnings".to_string(),
    ];
    try_link_code_with_args(compiler, code, &[], &args)
}

/// Check if the linker supports multiple arguments
pub fn has_multi_link_arguments(compiler: &CompilerData, args: &[String]) -> bool {
    let code = "int main(void) { return 0; }";
    let mut all_args: Vec<String> = args.to_vec();
    all_args.push("-Werror".to_string());
    all_args.push("-Wl,--fatal-warnings".to_string());
    try_link_code_with_args(compiler, code, &[], &all_args)
}

/// Get a preprocessor define value
pub fn get_define(compiler: &CompilerData, name: &str, args: &[CallArg]) -> String {
    let prefix = get_prefix_from_args(args);
    let extra = extra_args_from_callargs(args);
    let delim = "MESON_GET_DEFINE_DELIMITER";
    let code = format!(
        "{}\n#ifndef {}\n#define {}\n#endif\n{}\n{}\n",
        prefix, name, name, delim, name
    );
    if let Some(output) = try_preprocess_code(compiler, &code, &extra) {
        if let Some(pos) = output.find(delim) {
            let after = &output[pos + delim.len()..];
            let value = after.trim();
            // Post-process: concatenate adjacent C string literals
            return concatenate_string_literals(value);
        }
    }
    String::new()
}

/// Concatenate adjacent C string literals in preprocessor output.
/// e.g., \x22ab\x22 \x22cd\x22 → \x22abcd\x22
fn concatenate_string_literals(input: &str) -> String {
    if !input.contains('\x22') {
        return input.to_string();
    }
    let mut result = String::new();
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    let mut current_string = String::new();
    let mut pending_close = false;
    let mut pending_whitespace = String::new();

    while let Some(c) = chars.next() {
        if pending_close {
            if c == '\x20' || c == '\t' || c == '\n' {
                // Buffer whitespace — might be between adjacent strings
                pending_whitespace.push(c);
                continue;
            } else if c == '\x22' {
                // Another string literal follows — concatenate (discard whitespace)
                pending_whitespace.clear();
                pending_close = false;
                in_string = true;
                continue;
            } else {
                // Not an adjacent string — emit the string + buffered whitespace
                result.push('\x22');
                result.push_str(&current_string);
                result.push('\x22');
                result.push_str(&pending_whitespace);
                current_string.clear();
                pending_whitespace.clear();
                pending_close = false;
                result.push(c);
                continue;
            }
        }

        if !in_string && c == '\x22' {
            // Start of a string literal
            in_string = true;
            continue;
        }

        if in_string {
            if c == '\x5c' {
                // Backslash escape in string
                current_string.push(c);
                if let Some(next) = chars.next() {
                    current_string.push(next);
                }
            } else if c == '\x22' {
                // End of string literal — but might be followed by another
                pending_close = true;
                in_string = false;
            } else {
                current_string.push(c);
            }
        } else {
            result.push(c);
        }
    }

    if pending_close || in_string {
        // Flush remaining string
        result.push('\x22');
        result.push_str(&current_string);
        result.push('\x22');
    }

    result
}

/// Find a library, preferring a shared library unless explicitly specified.
pub fn find_library(compiler: &CompilerData, name: &str, dirs: &[String]) -> Option<Object> {
    find_library_with_mode(compiler, name, dirs, None)
}

pub(crate) fn find_library_with_mode(
    compiler: &CompilerData, name: &str, dirs: &[String], static_only: Option<bool>,
) -> Option<Object> {
    // The compiler driver owns lookup of its runtime libraries. For ordinary
    // libraries with no explicit search path, preserve the driver's usual
    // shared-first lookup unless the caller requested a specific kind.
    // These probes use C-family source and GCC-compatible driver flags.
    // Retain the previous explicit-directory behavior for other compilers;
    // do not reject their valid libraries based on an inapplicable C probe.
    let can_probe = matches!(compiler.language.as_str(), "c" | "cpp" | "c++" | "objc" | "objcpp")
        && matches!(compiler.id.as_str(), "gcc" | "clang");
    let driver_library = can_probe && matches!(name, "c" | "m" | "dl" | "pthread" | "rt" | "execinfo");
    let code = "int main(void) { return 0; }";
    if driver_library || (dirs.is_empty() && static_only.is_none()) {
        let link_args = vec![format!("-l{name}")];
        if try_link_code_with_args(compiler, code, &[], &link_args) {
            return Some(library_dependency(name, link_args));
        }
        if driver_library || !can_probe {
            return None;
        }
    }

    let mut patterns = Vec::new();
    if static_only != Some(true) {
        if cfg!(target_os = "macos") {
            patterns.extend(["lib{}.dylib", "lib{}.so", "{}.dylib", "{}.so"]);
        } else {
            patterns.extend(["lib{}.so", "{}.so"]);
        }
    }
    if static_only != Some(false) {
        patterns.extend(["lib{}.a", "{}.a"]);
    }
    let system_dirs = std::iter::once_with(|| {
        if can_probe { compiler_library_dirs(compiler) } else { Vec::new() }
    }).flatten();
    for dir in dirs.iter().cloned().chain(system_dirs) {
        for pattern in &patterns {
            let path = std::path::Path::new(&dir).join(pattern.replace("{}", name));
            if !path.is_file() {
                continue;
            }
            let path = path.to_string_lossy().into_owned();
            // A static-only request may intentionally select one part of a
            // toolchain's interdependent archives. Otherwise test a shared
            // link, which accepts underlinked ELF DSOs but rejects an invalid
            // object format or incompatible architecture.
            let link_args = vec![path];
            let shared = if cfg!(target_os = "macos") { "-dynamiclib" } else { "-shared" };
            let mut compile_args = vec!["-fPIC".to_string(), shared.to_string()];
            if cfg!(target_os = "macos") {
                compile_args.push("-Wl,-undefined,dynamic_lookup".to_string());
            }
            if !can_probe || static_only == Some(true) || try_link_code_with_args(compiler, code, &compile_args, &link_args) {
                return Some(library_dependency(name, link_args));
            }
        }
    }
    None
}

fn compiler_library_dirs(compiler: &CompilerData) -> Vec<String> {
    let Ok(result) = compiler_command(compiler).arg("-print-search-dirs").output() else {
        return Vec::new();
    };
    if !result.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&result.stdout);
    let Some(paths) = stdout.lines().find_map(|line| line.strip_prefix("libraries:")) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for path in std::env::split_paths(paths.trim().trim_start_matches('=')) {
        if let Ok(path) = path.canonicalize() && path.is_dir() {
            let path = path.to_string_lossy().into_owned();
            if !dirs.contains(&path) {
                dirs.push(path);
            }
        }
    }
    dirs
}

fn library_dependency(name: &str, link_args: Vec<String>) -> Object {
    Object::Dependency(DependencyData {
        name: name.to_string(),
        found: true,
        version: String::new(),
        compile_args: Vec::new(),
        link_args,
        sources: Vec::new(),
        include_dirs: Vec::new(),
        pkgconfig_include_dirs: None,
        dependencies: Vec::new(),
        variables: std::collections::HashMap::new(),
        version_reqs: Vec::new(),
        is_internal: false,
        kind: "library".to_string(),
        link_with: Vec::new(),
        link_whole: Vec::new(),
        config_tool: None,
    })
}

/// Check if a function attribute is supported
pub fn has_function_attribute(compiler: &CompilerData, attr: &str) -> bool {
    let code = match attr {
        "alias" => "int foo(void) { return 0; } int __attribute__((alias(\"foo\"))) bar(void);",
        "aligned" => "int __attribute__((aligned(16))) x;",
        "alloc_size" => "void *__attribute__((alloc_size(1))) func(int a);",
        "always_inline" => "inline __attribute__((always_inline)) int func(void) { return 0; }",
        "artificial" => "inline __attribute__((artificial)) int func(void) { return 0; }",
        "cold" => "int __attribute__((cold)) func(void) { return 0; }",
        "const" => "int __attribute__((const)) func(void);",
        "constructor" => "int __attribute__((constructor)) func(void) { return 0; }",
        "constructor_priority" => "int __attribute__((constructor(101))) func(void) { return 0; }",
        "deprecated" => "int __attribute__((deprecated)) func(void);",
        "destructor" => "void __attribute__((destructor)) func(void) {}",
        "dllexport" => "__declspec(dllexport) int func(void) { return 0; }",
        "dllimport" => "__declspec(dllimport) int func(void);",
        "error" => "int __attribute__((error(\"msg\"))) func(void);",
        "externally_visible" => "int __attribute__((externally_visible)) func(void) { return 0; }",
        "flatten" => "int __attribute__((flatten)) func(void) { return 0; }",
        "format" => "int __attribute__((format(printf, 1, 2))) func(const char *a, ...);",
        "format_arg" => "char *__attribute__((format_arg(1))) func(const char *a);",
        "force_align_arg_pointer" => "void __attribute__((force_align_arg_pointer)) func(void) {}",
        "gnu_inline" => "inline __attribute__((gnu_inline)) int func(void) { return 0; }",
        "hot" => "int __attribute__((hot)) func(void) { return 0; }",
        "ifunc" => {
            "static int my_foo(void) { return 0; } static int (*resolve_foo(void))(void) { return my_foo; } int foo(void) __attribute__((ifunc(\"resolve_foo\")));"
        }
        "malloc" => "void *__attribute__((malloc)) func(void);",
        "noclone" => "int __attribute__((noclone)) func(void) { return 0; }",
        "noinline" => "int __attribute__((noinline)) func(void) { return 0; }",
        "nonnull" => "int __attribute__((nonnull)) func(int *a);",
        "noreturn" => "void __attribute__((noreturn)) func(void) { while(1); }",
        "nothrow" => "int __attribute__((nothrow)) func(void);",
        "optimize" => "int __attribute__((optimize(\"O2\"))) func(void) { return 0; }",
        "packed" => "struct __attribute__((packed)) foo { int x; };",
        "pure" => "int __attribute__((pure)) func(void);",
        "returns_nonnull" => "int *__attribute__((returns_nonnull)) func(void);",
        "section" => "int __attribute__((section(\".mysection\"))) x;",
        "sentinel" => "int __attribute__((sentinel)) func(int a, ...);",
        "unused" => "int __attribute__((unused)) x;",
        "used" => "int __attribute__((used)) x;",
        "visibility" | "visibility:default" => {
            "int __attribute__((visibility(\"default\"))) func(void) { return 0; }"
        }
        "visibility:hidden" => {
            "int __attribute__((visibility(\"hidden\"))) func(void) { return 0; }"
        }
        "visibility:internal" => {
            "int __attribute__((visibility(\"internal\"))) func(void) { return 0; }"
        }
        "visibility:protected" => {
            "int __attribute__((visibility(\"protected\"))) func(void) { return 0; }"
        }
        "warn_unused_result" => "int __attribute__((warn_unused_result)) func(void);",
        "warning" => "int __attribute__((warning(\"msg\"))) func(void);",
        "weak" => "int __attribute__((weak)) func(void) { return 0; }",
        "weakref" => "static int __attribute__((weakref(\"foo\"))) func(void);",
        "vector_size" => "typedef int __attribute__((vector_size(16))) vec4;",
        "leaf" => "int __attribute__((leaf)) func(void) { return 0; }",
        "no_sanitize" | "no_sanitize_address" | "no_sanitize_thread" | "no_sanitize_undefined" => {
            "int __attribute__((no_sanitize(\"address\"))) func(void) { return 0; }"
        }
        "fallthrough" => {
            "int func(void) { switch(0) { case 0: __attribute__((fallthrough)); default: break; } return 0; }"
        }
        "null_terminated_string_arg" => {
            "void __attribute__((null_terminated_string_arg(1))) func(const char *s);"
        }
        "retain" => "int __attribute__((retain)) x;",
        _ => {
            // Generic fallback: try to compile with the attribute
            let generic = format!("int __attribute__(({})) func(void) {{ return 0; }}", attr);
            let generic = if compiler.language == "cpp" || compiler.language == "c++" {
                format!("extern \"C\" {{ {} }}", generic)
            } else {
                generic
            };
            return try_compile_code(compiler, &generic, &["-Werror".to_string()]);
        }
    };
    // For C++ compilers, wrap in extern "C" to avoid name mangling issues
    let code = if compiler.language == "cpp" || compiler.language == "c++" {
        format!("extern \"C\" {{ {} }}", code)
    } else {
        code.to_string()
    };
    try_compile_code(compiler, &code, &["-Werror".to_string()])
}

/// Compute an integer expression
pub fn compute_int(compiler: &CompilerData, expr: &str, args: &[CallArg]) -> i64 {
    let prefix = get_prefix_from_args(args);
    let code = format!(
        "{}\n#include <stddef.h>\n#include <stdio.h>\nint main(void) {{ printf(\"%ld\", (long)({})); return 0; }}",
        prefix, expr
    );
    try_run_code(compiler, &code, args)
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(-1)
}

// ---- Internal helpers ----

pub fn extra_args_from_callargs(args: &[CallArg]) -> Vec<String> {
    strings_from_callargs(args, "args")
}

/// What the dependencies of a check link to, which goes behind the code.
fn link_args_from_callargs(args: &[CallArg]) -> Vec<String> {
    strings_from_callargs(args, "link_args")
}

fn strings_from_callargs(args: &[CallArg], name: &str) -> Vec<String> {
    let mut extra = Vec::new();
    match VM::get_arg_value(args, name) {
        Some(Object::Array(arr)) => {
            for item in arr {
                extra.push(item.to_string_value());
            }
        }
        Some(Object::String(s)) => {
            extra.push(s.clone());
        }
        _ => {}
    }
    extra
}

/// Extract prefix from args, handling both string and array of strings.
pub fn get_prefix_from_args(args: &[CallArg]) -> String {
    if let Some(s) = VM::get_arg_str(args, "prefix", usize::MAX) {
        return s.to_string();
    }
    if let Some(Object::Array(arr)) = VM::get_arg_value(args, "prefix") {
        return arr
            .iter()
            .filter_map(|v| {
                if let Object::String(s) = v {
                    Some(s.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}

fn try_preprocess_code(
    compiler: &CompilerData,
    code: &str,
    extra_args: &[String],
) -> Option<String> {
    let tmpdir = ProbeDir::new();
    let suffix = get_source_suffix(compiler);
    let src_path = tmpdir.path(format!("meson_preprocess{}", suffix));

    std::fs::write(&src_path, code).ok()?;

    let mut cmd = compiler_command(compiler);
    cmd.arg("-E").arg("-P").arg("-w").arg(&src_path);
    for arg in extra_args {
        cmd.arg(arg);
    }

    let output = cmd.output().ok()?;
    let _ = std::fs::remove_file(&src_path);

    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        None
    }
}

/// Check if a preprocessor define exists using the actual compiler.
pub fn has_define(compiler: &CompilerData, name: &str, args: &[CallArg]) -> bool {
    let prefix = get_prefix_from_args(args);
    let extra = extra_args_from_callargs(args);
    let code = format!(
        "{}\n#ifndef {}\n#error \"not defined\"\n#endif\nint main(void) {{ return 0; }}\n",
        prefix, name
    );
    try_compile_code(compiler, &code, &extra)
}

fn get_source_suffix(compiler: &CompilerData) -> &str {
    match compiler.language.as_str() {
        "c" | "objc" => ".c",
        "cpp" | "c++" | "objcpp" => ".cpp",
        "fortran" => ".f90",
        "d" => ".d",
        "rust" => ".rs",
        "vala" => ".vala",
        "swift" => ".swift",
        "cuda" => ".cu",
        _ => ".c",
    }
}

fn try_compile_code(compiler: &CompilerData, code: &str, extra_args: &[String]) -> bool {
    compile_code(compiler, code, extra_args).is_some_and(|output| output.status.success())
}

fn compile_code(compiler: &CompilerData, code: &str, extra_args: &[String]) -> Option<std::process::Output> {
    let tmpdir = ProbeDir::new();
    let suffix = get_source_suffix(compiler);
    let src_path = tmpdir.path(format!("meson_test{}", suffix));
    let obj_path = tmpdir.path("meson_test.o");

    std::fs::write(&src_path, code).ok()?;

    let mut cmd = compiler_command(compiler);
    cmd.arg("-c").arg(&src_path).arg("-o").arg(&obj_path);
    let has_werror = extra_args.iter().any(|a| a == "-Werror");
    if !has_werror {
        cmd.arg("-w"); // suppress warnings (but not when -Werror is requested)
    }
    for arg in extra_args {
        cmd.arg(arg);
    }

    let result = cmd.output().ok();
    let _ = std::fs::remove_file(&src_path);
    let _ = std::fs::remove_file(&obj_path);
    result
}

fn try_link_code(compiler: &CompilerData, code: &str, args: &[CallArg]) -> bool {
    let extra = extra_args_from_callargs(args);
    try_link_code_with_args(compiler, code, &extra, &link_args_from_callargs(args))
}

fn try_link_code_with_args(
    compiler: &CompilerData,
    code: &str,
    compile_args: &[String],
    link_args: &[String],
) -> bool {
    let tmpdir = ProbeDir::new();
    let suffix = get_source_suffix(compiler);
    let src_path = tmpdir.path(format!("meson_test{}", suffix));
    let exe_path = tmpdir.path("meson_test_exe");

    if std::fs::write(&src_path, code).is_err() {
        return false;
    }

    let mut cmd = compiler_command(compiler);
    cmd.arg(&src_path).arg("-o").arg(&exe_path);
    let has_werror = compile_args
        .iter()
        .chain(link_args.iter())
        .any(|a| a == "-Werror");
    if !has_werror {
        cmd.arg("-w");
    }
    for arg in compile_args {
        cmd.arg(arg);
    }
    for arg in link_args {
        cmd.arg(arg);
    }

    let output = cmd.output();
    let result = output.as_ref().map(|o| o.status.success()).unwrap_or(false);
    if !result {
        if let Ok(ref o) = output {
            let stderr = String::from_utf8_lossy(&o.stderr);
            if !stderr.is_empty() && code.contains("statx") {}
        }
    }
    let _ = std::fs::remove_file(&src_path);
    let _ = std::fs::remove_file(&exe_path);
    result
}

fn try_run_code(compiler: &CompilerData, code: &str, args: &[CallArg]) -> Option<String> {
    let output = run_code(compiler, code, args, false)?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Compiles, links and runs `code`. None if it doesn't build.
fn run_code(
    compiler: &CompilerData,
    code: &str,
    args: &[CallArg],
    werror: bool,
) -> Option<std::process::Output> {
    let tmpdir = ProbeDir::new();
    let suffix = get_source_suffix(compiler);
    let src_path = tmpdir.path(format!("meson_test{}", suffix));
    let exe_path = tmpdir.path("meson_test_exe");

    std::fs::write(&src_path, code).ok()?;

    let extra = extra_args_from_callargs(args);
    let mut cmd = compiler_command(compiler);
    cmd.arg(&src_path).arg("-o").arg(&exe_path);
    let has_werror = werror || extra.iter().any(|a| a == "-Werror");
    if has_werror {
        cmd.arg("-Werror");
    } else {
        cmd.arg("-w");
    }
    cmd.args(&extra).args(link_args_from_callargs(args));

    let compile_ok = cmd.output().map(|o| o.status.success()).unwrap_or(false);
    if !compile_ok {
        let _ = std::fs::remove_file(&src_path);
        return None;
    }

    let run_output = Command::new(&exe_path).output().ok()?;
    let _ = std::fs::remove_file(&src_path);
    let _ = std::fs::remove_file(&exe_path);
    Some(run_output)
}

#[cfg(test)]
mod probe_tests {
    use super::*;

    fn host_cc() -> CompilerData {
        CompilerData {
            id: "gcc".into(),
            language: "c".into(),
            version: String::new(),
            cmd: vec!["cc".into()],
            linker_id: String::new(),
            full_version: String::new(),
            defines: Default::default(),
            cpp_stdlib: None,
        }
    }

    #[test]
    fn a_standard_fallback_list_picks_the_first_supported_entry() {
        let cc = host_cc();
        assert_eq!(first_supported_std(&cc, "c11").unwrap(), "c11");
        assert_eq!(
            first_supported_std(&cc, "gnu-no-such-std,c11,c99").unwrap(),
            "c11"
        );
        assert!(first_supported_std(&cc, "no-such-a,no-such-b").is_err());
    }

    #[test]
    fn concurrent_header_probes_answer_for_their_own_source() {
        let cc = host_cc();
        let threads: Vec<_> = (0..16)
            .map(|i| {
                let cc = cc.clone();
                std::thread::spawn(move || {
                    for _ in 0..10 {
                        if i % 2 == 0 {
                            assert!(check_header(&cc, "stdio.h"), "stdio.h must be found");
                        } else {
                            assert!(
                                !check_header(&cc, "gluon/no-such-header.h"),
                                "a missing header must not be found"
                            );
                        }
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
    }
}
