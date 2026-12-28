use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str, build: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-target-options-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project.write("meson.build", build);
        project.write("main.c", "int main(void) { return 0; }\n");
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn meson(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_meson")).current_dir(&self.0).args(args).output().unwrap()
    }

    /// Set up in a new build directory. Returns what it says.
    fn setup(&self, options: &[&str]) -> String {
        let _ = fs::remove_dir_all(self.0.join("build"));
        self.passes(&[&["setup", "build", "."], options].concat())
    }

    fn passes(&self, args: &[&str]) -> String {
        let output = self.meson(args);
        let text = text(&output);
        assert!(output.status.success(), "{args:?}: {text}");
        text
    }

    fn compile_args(&self, object: &str) -> Vec<String> {
        let database = fs::read_to_string(self.0.join("build/compile_commands.json")).unwrap();
        let command = database
            .lines()
            .find(|line| line.contains("\"command\"") && line.contains(&format!("-o {object}")))
            .unwrap_or_else(|| panic!("no {object} in {database}"));
        command.split_whitespace().map(str::to_string).collect()
    }

    fn link_args(&self, output: &str) -> Vec<String> {
        let ninja = fs::read_to_string(self.0.join("build/build.ninja")).unwrap();
        let edge = ninja.split("\nbuild ").find(|edge| edge.starts_with(&format!("{output}:"))).unwrap();
        let args = edge.lines().find_map(|line| line.trim().strip_prefix("LINK_ARGS = "));
        args.unwrap_or("").split_whitespace().map(str::to_string).collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn has(args: &[String], wanted: &[&str], unwanted: &[&str]) {
    for arg in wanted {
        assert!(args.iter().any(|known| known == arg), "no {arg} in {args:?}");
    }
    for arg in unwanted {
        assert!(!args.iter().any(|known| known == arg), "{arg} in {args:?}");
    }
}

#[test]
fn sanitizers_coverage_and_profiles_reach_the_compiler_and_the_linker() {
    let project = Project::new(
        "base",
        "project('p', 'c')
message('<' + get_option('b_sanitize') + '>')
executable('every', 'main.c')
executable('own', 'main.c', override_options: ['b_coverage=false', 'b_pgo=off'])
",
    );
    let said = project.setup(&["-Db_sanitize=undefined,address", "-Db_coverage=true", "-Db_pgo=generate"]);
    assert!(said.contains("<address,undefined>"), "{said}");
    let sanitize = "-fsanitize=undefined,address";
    has(&project.compile_args("every.p/main.c.o"), &[sanitize, "-fno-omit-frame-pointer", "--coverage", "-fprofile-generate"], &[]);
    has(&project.link_args("every"), &[sanitize, "--coverage", "-fprofile-generate"], &[]);
    has(&project.compile_args("own.p/main.c.o"), &[sanitize], &["--coverage", "-fprofile-generate"]);
    has(&project.link_args("own"), &[sanitize], &["--coverage", "-fprofile-generate"]);

    project.setup(&[]);
    has(&project.compile_args("every.p/main.c.o"), &[], &[sanitize, "--coverage"]);
}

#[test]
fn link_time_optimization_and_the_checks_of_the_linker_follow_their_options() {
    let project = Project::new(
        "lto",
        "project('p', 'c')
executable('lto', 'main.c', override_options: {'b_lto': true, 'optimization': '3', 'warning_level': '0'})
executable('plain', 'main.c')
",
    );
    project.setup(&[]);
    let is_lto = |args: Vec<String>| args.iter().any(|arg| arg.starts_with("-flto"));
    assert!(is_lto(project.compile_args("lto.p/main.c.o")));
    assert!(is_lto(project.link_args("lto")));
    assert!(!is_lto(project.compile_args("plain.p/main.c.o")));
    has(&project.compile_args("lto.p/main.c.o"), &["-O3"], &["-O0", "-Wall"]);

    let (as_needed, undefined) = if cfg!(target_os = "macos") {
        ("-Wl,-dead_strip_dylibs", "-Wl,-undefined,dynamic_lookup")
    } else {
        ("-Wl,--as-needed", "-Wl,--allow-shlib-undefined")
    };
    has(&project.link_args("plain"), &[as_needed], &[undefined]);
    project.setup(&["-Db_asneeded=false", "-Db_lundef=false"]);
    has(&project.link_args("plain"), &[undefined], &[as_needed, "-Wl,--no-undefined"]);
}

#[test]
fn a_subproject_is_compiled_with_its_own_options() {
    let project = Project::new(
        "subprojects",
        "project('p', 'c', default_options: ['warning_level=2', 'inner:b_ndebug=true'])
executable('before', 'main.c')
subproject('outer', default_options: {'werror': true})
executable('after', 'main.c')
",
    );
    project.write(
        "subprojects/outer/meson.build",
        "project('outer', 'c', default_options: ['warning_level=0', 'optimization=2', 'c_std=c99', 'werror=false', 'b_coverage=true'])
executable('o', 'main.c')
subproject('inner')
",
    );
    project.write("subprojects/outer/main.c", "int main(void) { return 0; }\n");
    project.write("subprojects/inner/meson.build", "project('inner', 'c')\nexecutable('i', 'main.c')\n");
    project.write("subprojects/inner/main.c", "int main(void) { return 0; }\n");

    project.setup(&[]);
    for name in ["before", "after"] {
        has(&project.compile_args(&format!("{name}.p/main.c.o")), &["-Wextra", "-O0"], &["-std=c99", "-Werror", "--coverage", "-DNDEBUG"]);
    }
    let outer = "subprojects/outer/o.p/main.c.o";
    has(&project.compile_args(outer), &["-O2", "-std=c99", "-Werror", "--coverage"], &["-Wall", "-DNDEBUG"]);
    has(&project.link_args("subprojects/outer/o"), &["--coverage"], &[]);
    // What the outer subproject asks for is not for the inner one.
    let inner = "subprojects/inner/i.p/main.c.o";
    has(&project.compile_args(inner), &["-Wextra", "-O0", "-DNDEBUG"], &["-std=c99", "-Werror", "--coverage"]);

    project.setup(&["-Douter:optimization=1", "-Dinner:warning_level=0", "-Dc_std=c11"]);
    has(&project.compile_args(outer), &["-O1", "-std=c11"], &["-O2", "-std=c99"]);
    has(&project.compile_args(inner), &["-std=c11"], &["-Wall"]);
}

#[test]
fn a_build_type_brings_its_optimization_and_debug_information() {
    let project = Project::new(
        "buildtype",
        "project('p', 'c', default_options: ['optimization=1'])
message('<', get_option('buildtype'), get_option('optimization'), get_option('debug'), '>')
subproject('sub')
",
    );
    project.write(
        "subprojects/sub/meson.build",
        "project('sub', default_options: ['optimization=2'])
message('<sub', get_option('buildtype'), get_option('optimization'), get_option('debug'), '>')
",
    );
    for (options, expected) in [
        (vec![], ["< debug 1 true >", "<sub debug 2 true >"]),
        (vec!["-Dbuildtype=release"], ["< release 3 false >", "<sub release 2 false >"]),
        (vec!["-Doptimization=g", "--buildtype=release"], ["< release g false >", "<sub release g false >"]),
        (vec!["-Dsub:buildtype=release"], ["< debug 1 true >", "<sub release 3 false >"]),
    ] {
        let said = project.setup(&options);
        for line in expected {
            assert!(said.contains(line), "{options:?} without {line}: {said}");
        }
    }

    // A later command changes what an earlier one set.
    project.setup(&["-Doptimization=2"]);
    let said = project.passes(&["configure", "build", "-Dbuildtype=release"]);
    assert!(said.contains("< release 3 false >"), "{said}");
    let said = project.passes(&["configure", "build", "-Doptimization=1"]);
    assert!(said.contains("< release 1 false >"), "{said}");
}

#[test]
fn code_for_a_shared_library_stands_at_any_address() {
    let project = Project::new(
        "pic",
        "project('p', 'c')
both_libraries('both', 'lib.c', pic: false)
static_library('pie', 'lib.c', override_options: ['b_staticpic=false', 'b_pie=true'])
executable('program', 'main.c', override_options: ['b_pie=true'])
",
    );
    project.write("lib.c", "int value = 1;\nint lib(void) { return value; }\n");
    project.setup(&[]);
    let shared = if cfg!(target_os = "macos") { "libboth.dylib" } else { "libboth.so" };
    has(&project.compile_args(&format!("{shared}.p/lib.c.o")), &["-fPIC"], &[]);
    has(&project.compile_args("program.p/main.c.o"), &["-fPIE"], &[]);
    has(&project.link_args("program"), &["-pie"], &[]);
    // macOS has no other code.
    if cfg!(target_os = "macos") {
        return;
    }
    has(&project.compile_args("libboth.a.p/lib.c.o"), &[], &["-fPIC"]);
    has(&project.compile_args("libpie.a.p/lib.c.o"), &["-fPIE"], &["-fPIC"]);

    project.write(
        "meson.build",
        "project('p', 'c')
fixed = static_library('fixed', 'lib.c')
shared_library('shared', 'lib.c', link_with: fixed)
",
    );
    project.setup(&[]);
    let output = project.meson(&["setup", "other", ".", "-Db_staticpic=false"]);
    assert!(!output.status.success());
    let said = text(&output);
    assert!(said.contains("Can't link non-PIC static library 'fixed' into shared library 'shared'"), "{said}");
}

#[test]
fn installed_targets_are_built_and_lose_the_paths_of_the_build() {
    let project = Project::new(
        "install",
        "project('p', 'c')
subdir('lib')
subdir('bin')
install_emptydir('.')
",
    );
    project.write("lib/meson.build", "shared = shared_library('inner', 'inner.c', install: true)\nstatic = static_library('middle', 'middle.c', link_with: shared)\n");
    project.write("lib/inner.c", "int inner(void) { return 7; }\n");
    project.write("lib/middle.c", "int inner(void);\nint middle(void) { return inner(); }\n");
    project.write("bin/meson.build", "executable('main', 'main.c', link_with: static, install: true, build_by_default: false)\n");
    project.write("bin/main.c", "int middle(void);\nint main(void) { return middle(); }\n");
    project.setup(&["--libdir", "lib"]);
    let output = Command::new("ninja").arg("-C").arg(project.0.join("build")).output().unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let built = project.0.join("build/bin/main");
    assert_eq!(Command::new(&built).status().unwrap().code(), Some(7));

    let destination = project.0.join("destination");
    let output = Command::new(env!("CARGO_BIN_EXE_meson"))
        .args(["install", "--no-rebuild", "-C"])
        .arg(project.0.join("build"))
        .env("DESTDIR", &destination)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let origin = |path: PathBuf| fs::read(path).unwrap().windows(10).any(|bytes| bytes == b"$ORIGIN/..");
    let installed = destination.join("usr/local/bin/main");
    // Meson takes these paths out on macOS too; Gluon doesn't yet.
    if cfg!(target_os = "linux") {
        assert!(origin(built));
        assert!(!origin(installed));
    }
}

/// Meson lets the linker optimize at the highest level only.
#[test]
#[cfg(not(target_os = "macos"))]
fn the_highest_optimization_reaches_the_linker() {
    let project = Project::new(
        "linker-level",
        "project('p', 'c')\nexecutable('main', 'main.c')\nexecutable('own', 'main.c', override_options: ['optimization=2'])\n",
    );
    for (level, wanted) in [("0", false), ("2", false), ("s", false), ("3", true)] {
        project.setup(&[&format!("-Doptimization={level}")]);
        assert_eq!(project.link_args("main").contains(&"-Wl,-O1".to_string()), wanted, "level {level}");
        assert!(!project.link_args("own").contains(&"-Wl,-O1".to_string()));
    }
}
