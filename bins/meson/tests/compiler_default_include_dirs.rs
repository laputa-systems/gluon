// The GNU driver interface here is qualified on Linux GCC, not other compilers.
#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("gluon-default-include-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let project = Self(path);
        for (name, driver) in [("gcc", "gcc"), ("g++", "g++")] {
            let script = format!(r#"#!/bin/sh
case " $* " in
  *" -E -v - "*)
    printf '%s %s %s\n' "{driver}" "$LC_ALL" "$*" >> "$QUERY_LOG"
    case "$QUERY_MODE" in
      malformed)
        printf '#include "..." search starts here:\n#include <...> search starts here:\n %s\n' "$QUERY_DIR" >&2
        exit 0 ;;
      empty) exec {driver} -nostdinc "$@" ;;
      failure)
        printf '#include "..." search starts here:\n#include <...> search starts here:\n %s\nEnd of search list.\n' "$QUERY_DIR" >&2
        exit 1 ;;
    esac ;;
esac
exec {driver} "$@"
"#);
            project.write(name, &script);
            fs::set_permissions(project.0.join(name), fs::Permissions::from_mode(0o700)).unwrap();
        }
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn setup(&self, build: &str, cwd: &Path, mode: &str, prefix: bool) -> Output {
        let mut cc = self.0.join("gcc").display().to_string();
        if prefix {
            cc.push_str(&format!(" -I {}", self.0.join("include").display()));
        }
        Command::new(env!("CARGO_BIN_EXE_meson"))
            .arg("setup").arg(self.0.join(build)).arg(self.0.join("src"))
            .current_dir(cwd)
            .env("CC", cc)
            .env("CXX", self.0.join("g++"))
            .env_remove("CPATH").env_remove("C_INCLUDE_PATH")
            .env("CPLUS_INCLUDE_PATH", self.0.join("cpp-only"))
            .env("QUERY_LOG", self.0.join(format!("{build}.queries")))
            .env("QUERY_MODE", mode)
            .env("QUERY_DIR", self.0.join("include"))
            .output().unwrap()
    }

    fn query_log(&self, build: &str) -> String {
        fs::read_to_string(self.0.join(format!("{build}.queries"))).unwrap_or_default()
    }

    fn args(&self, build: &str, target: &str) -> String {
        let text = fs::read_to_string(self.0.join(build).join("build.ninja")).unwrap();
        let edge = text.lines().skip_while(|line| !line.starts_with(&format!("build {target}.p/")));
        edge.take_while(|line| !line.is_empty())
            .find_map(|line| line.trim().strip_prefix("ARGS = "))
            .unwrap_or_else(|| panic!("missing args for {target}")).to_string()
    }

    fn build(&self, build: &str) -> Output {
        Command::new("ninja").arg("-C").arg(self.0.join(build))
            .env_remove("CPATH").env_remove("C_INCLUDE_PATH")
            .env("CPLUS_INCLUDE_PATH", self.0.join("cpp-only"))
            .output().unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn system(args: &str, path: &str) -> bool {
    let words: Vec<_> = args.split_whitespace().collect();
    words.windows(2).any(|pair| pair == ["-isystem", path])
}

#[test]
fn declared_default_dirs_keep_ordinary_order_and_query_once_per_language() {
    let p = Project::new("parity");
    p.write("include/header.h", "\n");
    p.write("cpp-only/header.h", "\n");
    p.write("src/extra/meson.build", "");
    p.write("src/main.c", "int main(void){return 0;}\n");
    p.write("src/main.cpp", "int main(){return 0;}\n");
    let include = p.0.join("include");
    let cpp = p.0.join("cpp-only");
    let absolute = p.0.join("absolute");
    symlink(&include, &absolute).unwrap();
    symlink(&include, p.0.join("src/relative")).unwrap();
    p.write("src/meson.build", &format!(r#"project('defaults', 'c', 'cpp')
sys = include_directories('{include}', is_system: true)
ordinary = include_directories('{include}')
cpp = include_directories('{cpp}', is_system: true)
extra = include_directories('extra', is_system: true)
relative = include_directories('relative', is_system: true)
absolute = include_directories('{absolute}', is_system: true)
subdir('extra')
executable('sys', 'main.c', include_directories: [sys, extra, sys])
executable('ordinary', 'main.c', include_directories: ordinary)
executable('mixed', 'main.c', include_directories: [ordinary, sys])
executable('cpp-c', 'main.c', include_directories: cpp)
executable('cpp-cpp', 'main.cpp', include_directories: cpp)
executable('absolute', 'main.c', include_directories: absolute)
executable('relative', 'main.c', include_directories: relative)
dep = declare_dependency(include_directories: sys)
executable('internal', 'main.c', dependencies: dep)
"#, include=include.display(), cpp=cpp.display(), absolute=absolute.display()));
    let include = include.to_str().unwrap();
    let cpp = cpp.to_str().unwrap();
    let absolute = absolute.to_str().unwrap();
    let source_cwd = p.0.join("src");
    for (build, cwd, keep_relative) in [
        ("outside", p.0.as_path(), true),
        ("inside", source_cwd.as_path(), false),
    ] {
        success(p.setup(build, cwd, "", true));
        for target in ["sys", "ordinary", "mixed", "internal"] {
            assert!(!system(&p.args(build, target), include), "{target}");
        }
        for target in ["ordinary", "mixed"] {
            assert!(p.args(build, target).split_whitespace().any(|arg| arg == format!("-I{include}")), "{target}");
        }
        let flags = p.args(build, "sys");
        assert!(flags.contains("-isystem ../src/extra -isystem extra"), "{flags}");
        assert!(system(&p.args(build, "cpp-c"), cpp));
        assert!(!system(&p.args(build, "cpp-cpp"), cpp));
        assert!(!system(&p.args(build, "absolute"), absolute));
        assert_eq!(system(&p.args(build, "relative"), "../src/relative"), keep_relative);
        let log = p.query_log(build);
        assert_eq!(log.lines().count(), 2, "{log}");
        assert!(log.contains(&format!("gcc C -I {include} -xc -E -v -")), "{log}");
        assert!(log.contains("g++ C -xc++ -E -v -"), "{log}");
        success(p.build(build));
        assert!(success(p.build(build)).contains("no work to do"));
    }
}

#[test]
fn redundant_system_declaration_cannot_suppress_driver_prefix_werror() {
    let p = Project::new("warning");
    p.write("include/warning.h", "static int unused_warning;\n");
    p.write("src/main.c", "#include <warning.h>\nint main(void){return 0;}\n");
    p.write("src/meson.build", &format!(r#"project('warning', 'c', default_options: ['werror=true'])
sys = include_directories('{}', is_system: true)
executable('main', 'main.c', include_directories: sys)
"#, p.0.join("include").display()));
    success(p.setup("build", &p.0, "", true));
    let result = p.build("build");
    assert!(!result.status.success(), "{result:?}");
    let text = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    assert!(text.contains("unused-variable"), "{text}");
}

#[test]
fn failed_malformed_and_empty_queries_keep_declared_system_flags() {
    let p = Project::new("fallback");
    p.write("include/warning.h", "static int unused_warning;\n");
    p.write("src/main.c", "#include <warning.h>\nint main(void){return 0;}\n");
    p.write("src/meson.build", &format!(r#"project('warning', 'c', default_options: ['werror=true'])
sys = include_directories('{}', is_system: true)
executable('main', 'main.c', include_directories: sys)
executable('other', 'main.c', include_directories: sys)
"#, p.0.join("include").display()));
    for mode in ["malformed", "empty", "failure"] {
        success(p.setup(mode, &p.0, mode, false));
        assert_eq!(p.query_log(mode).lines().count(), 1, "{mode}");
        for target in ["main", "other"] {
            assert!(system(&p.args(mode, target), p.0.join("include").to_str().unwrap()), "{mode} {target}");
        }
        success(p.build(mode));
        assert!(success(p.build(mode)).contains("no work to do"));
    }
}

#[test]
fn ordinary_includes_do_not_query_defaults() {
    let p = Project::new("ordinary");
    p.write("include/header.h", "\n");
    p.write("src/main.c", "int main(void){return 0;}\n");
    p.write("src/meson.build", &format!("project('ordinary', 'c')\nexecutable('main', 'main.c', include_directories: include_directories('{}'))\n", p.0.join("include").display()));
    success(p.setup("build", &p.0, "", false));
    assert!(p.query_log("build").is_empty());
    success(p.build("build"));
}
