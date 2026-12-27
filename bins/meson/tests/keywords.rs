use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str, build: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-keywords-{}-{name}", std::process::id())));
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
    fn setup(&self) -> String {
        let _ = fs::remove_dir_all(self.0.join("build"));
        self.passes(&["setup", "build", "."])
    }

    fn passes(&self, args: &[&str]) -> String {
        let output = self.meson(args);
        let text = text(&output);
        assert!(output.status.success(), "{args:?}: {text}");
        text
    }

    /// Set up in a new build directory, which must fail. Returns what it says.
    fn refuses(&self) -> String {
        let _ = fs::remove_dir_all(self.0.join("build"));
        let output = self.meson(&["setup", "build", "."]);
        assert!(!output.status.success(), "{}", text(&output));
        text(&output)
    }

    /// The build statement of an output.
    fn edge(&self, output: &str) -> String {
        let ninja = fs::read_to_string(self.0.join("build/build.ninja")).unwrap();
        let edge = ninja.split("\nbuild ").find(|edge| edge.starts_with(&format!("{output}:")));
        edge.unwrap_or_else(|| panic!("no {output} in {ninja}")).to_string()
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

/// A module finds the functions of the program that loads it only if the program exports them.
#[test]
fn programs_export_their_symbols_to_modules() {
    let project = Project::new(
        "export",
        "project('p', 'c')
exporting = executable('exporting', 'main.c', export_dynamic: true)
executable('implib', 'main.c', implib: true)
executable('plain', 'main.c')
shared_module('plugin', 'main.c', name_prefix: '', name_suffix: 'so', link_with: exporting)
",
    );
    project.setup();
    let argument = if cfg!(target_os = "macos") { "-Wl,-export_dynamic" } else { "-Wl,-export-dynamic" };
    assert!(project.edge("exporting").contains(argument));
    assert!(project.edge("implib").contains(argument));
    assert!(!project.edge("plain").contains(argument));
    let plugin = project.edge("plugin.so");
    let (inputs, args) = plugin.split_once("LINK_ARGS = ").unwrap();
    assert!(inputs.contains("| exporting"), "{plugin}");
    assert!(!args.contains("exporting"), "{plugin}");

    project.write("meson.build", "project('p', 'c')\nplain = executable('plain', 'main.c')\nshared_module('m', 'main.c', link_with: plain)\n");
    assert!(project.refuses().contains("Link target 'plain' is not linkable."));
}

/// A library without its header can't be used.
#[test]
fn a_library_is_found_only_with_its_headers() {
    let project = Project::new(
        "headers",
        "project('p', 'c')
cc = meson.get_compiler('c')
assert(cc.find_library('m', has_headers: ['math.h', 'stdio.h']).found())
assert(not cc.find_library('m', has_headers: ['math.h', 'no-such.h'], required: false).found())
assert(not cc.find_library('m', has_headers: 'own.h', required: false).found())
assert(cc.find_library('m', has_headers: 'own.h', header_include_directories: include_directories('include')).found())
",
    );
    project.write("include/own.h", "");
    project.setup();
    project.write("meson.build", "project('p', 'c')\nmeson.get_compiler('c').find_library('m', has_headers: 'no-such.h')\n");
    assert!(project.refuses().contains("C header 'no-such.h' not found"));
}

#[test]
fn keywords_change_how_a_target_is_linked() {
    let project = Project::new(
        "link",
        "project('p', 'c', 'cpp')
executable('through-cpp', 'main.c', link_language: 'cpp')
executable('early', 'main.c', link_early_args: ['-L/early'])
static_library('joined', 'one.c', 'two.c', prelink: true)
",
    );
    project.write("one.c", "int one(void) { return 1; }\n");
    project.write("two.c", "int two(void) { return 2; }\n");
    project.setup();
    assert!(project.edge("through-cpp").contains(": cpp_LINKER"));
    let early = project.edge("early");
    assert!(early.lines().any(|line| line.trim() == "ARGS = -L/early"), "{early}");
    let archive = project.edge("libjoined.a");
    assert!(archive.contains(" libjoined.a.p/joined-prelink.o\n"), "{archive}");
    let joined = project.edge("libjoined.a.p/joined-prelink.o");
    assert!(joined.contains("one.c.o") && joined.contains("two.c.o") && joined.contains("LINK_ARGS = -r"), "{joined}");
}

/// A source can use what the header has without an #include.
#[test]
fn a_precompiled_header_comes_first() {
    let project = Project::new("pch", "project('p', 'c')\nexecutable('program', 'uses.c', c_pch: 'pch/first.h')\n");
    project.write("pch/first.h", "#define STATUS 0\n");
    project.write("uses.c", "int main(void) { return STATUS; }\n");
    project.setup();
    project.passes(&["compile", "-C", "build"]);
}

/// The old name of build_by_default and build_always_stale together.
#[test]
fn a_target_that_is_always_built() {
    let project = Project::new(
        "always",
        "project('p')\ncustom_target('stamp', output: 'stamp', command: ['touch', '@OUTPUT@'], build_always: true)\n",
    );
    project.setup();
    let ninja = fs::read_to_string(project.0.join("build/build.ninja")).unwrap();
    let all = ninja.lines().find(|line| line.starts_with("build all:")).unwrap();
    assert!(all.contains(" stamp"), "{all}");
    assert!(project.edge("stamp").contains("PHONY"));
}

#[test]
fn unsupported_arguments_can_be_an_error() {
    let project = Project::new("checked", "");
    let build = |checked: &str| {
        format!("project('p', 'c')\nassert(meson.get_compiler('c').get_supported_arguments('-g', '--no-such'{checked}) == ['-g'])\n")
    };
    for checked in ["", ", checked: 'off'"] {
        project.write("meson.build", &build(checked));
        assert!(!project.setup().contains("does not support"));
    }
    project.write("meson.build", &build(", checked: 'warn'"));
    assert!(project.setup().contains("Compiler for C does not support \"--no-such\""));
    project.write("meson.build", &build(", checked: 'require'"));
    assert!(project.refuses().contains("Compiler for C does not support \"--no-such\""));
}

/// A misspelled keyword used to count as one that wasn't given.
#[test]
fn unknown_keywords_are_an_error() {
    let project = Project::new("unknown", "");
    for (call, function, name) in [
        ("executable('e', 'main.c', instal: true)", "executable", "instal"),
        ("dependency('d', requird: false)", "dependency", "requird"),
        ("custom_target('t', output: 'o', comand: 'true')", "custom_target", "comand"),
    ] {
        project.write("meson.build", &format!("project('p', 'c')\n{call}\n"));
        let said = project.refuses();
        assert!(said.contains(&format!("{function} got unknown keyword arguments \"{name}\"")), "{said}");
    }
}

/// Known, but the output would end up in the wrong directory.
#[test]
fn a_build_subdir_is_refused() {
    let project = Project::new("subdir", "");
    for call in [
        "executable('e', 'main.c', build_subdir: 'x')",
        "custom_target('t', output: 'o', command: ['touch', '@OUTPUT@'], build_subdir: 'x')",
        "configure_file(output: 'o', configuration: {}, build_subdir: 'x')",
    ] {
        project.write("meson.build", &format!("project('p', 'c')\n{call}\n"));
        assert!(project.refuses().contains("does not support the keyword argument \"build_subdir\""));
    }
}

#[test]
fn the_last_of_two_equal_keywords_counts() {
    let project = Project::new("twice", "project('p', 'c')\nexecutable('one', 'main.c', install: true, install: false)\n");
    assert!(project.setup().contains("Keyword argument \"install\" defined multiple times"));
    let plan = fs::read_to_string(project.0.join("build/meson-info/intro-targets.json")).unwrap();
    assert!(plan.replace(' ', "").contains("\"installed\":false"), "{plan}");
}

/// Headers of others don't stop a build with their warnings.
#[test]
fn dependencies_give_system_directories_when_asked() {
    let project = Project::new(
        "system",
        "project('p', 'c')
own = declare_dependency(include_directories: 'own', compile_args: '-I/args')
assert(own.include_type() == 'preserve')
assert(own.as_system().include_type() == 'system')
assert(own.as_system('non-system').include_type() == 'non-system')
meson.override_dependency('own', own)
executable('plain', 'main.c', dependencies: dependency('own'))
executable('system', 'main.c', dependencies: dependency('own', include_type: 'system'))
executable('back', 'main.c', dependencies: own.as_system().as_system('non-system'))
",
    );
    project.write("own/own.h", "");
    project.setup();
    for (target, wanted, unwanted) in [("plain", "-I", "-isystem"), ("system", "-isystem", "-I"), ("back", "-I", "-isystem")] {
        // Meson writes -isystem and the directory as one argument or as two.
        let edge = project.edge(&format!("{target}.p/main.c.o")).replace("-isystem ", "-isystem");
        for directory in ["../own", "/args"] {
            assert!(edge.contains(&format!(" {wanted}{directory}")), "{edge}");
            assert!(!edge.contains(&format!(" {unwanted}{directory}")), "{edge}");
        }
    }
}

/// All of a library goes in, also what nothing refers to.
#[test]
fn a_dependency_can_become_a_whole_library() {
    let project = Project::new(
        "whole",
        "project('p', 'c')
part = declare_dependency(link_with: static_library('part', 'part.c'))
whole = shared_library('whole', 'whole.c', dependencies: part.as_link_whole())
executable('user', 'user.c', link_with: whole)
",
    );
    project.write("part.c", "int part(void) { return 0; }\n");
    project.write("whole.c", "int whole(void) { return 0; }\n");
    project.write("user.c", "int part(void);\nint main(void) { return part(); }\n");
    project.setup();
    project.passes(&["compile", "-C", "build"]);

    project.write("meson.build", "project('p', 'c')\ndeclare_dependency(link_with: shared_library('s', 'part.c')).as_link_whole()\n");
    assert!(project.refuses().contains("Cannot convert a dependency to link_whole"));
}

/// They would take the place of targets that every build.ninja has.
#[test]
fn names_of_the_targets_of_every_project_are_refused() {
    let project = Project::new("names", "");
    for (target, name) in [
        ("executable('all', 'main.c')", "Target name 'all' is reserved"),
        ("static_library('test', 'main.c')", "Target name 'test' is reserved"),
        ("run_target('clean', command: ['true'])", "Target name 'clean' is reserved"),
        ("alias_target('install', executable('e', 'main.c'))", "Target name 'install' is reserved"),
        ("custom_target('x', output: 'all', command: ['touch', '@OUTPUT@'])", "Target name 'all' is reserved"),
        ("executable('meson-e', 'main.c')", "Target names starting with 'meson-' are reserved"),
    ] {
        project.write("meson.build", &format!("project('p', 'c')\n{target}\n"));
        assert!(project.refuses().contains(name), "{target}");
    }
    // Below the source directory only the file has the name.
    project.write("meson.build", "project('p', 'c')\nsubdir('sub')\n");
    project.write("sub/meson.build", "executable('all', '../main.c')\n");
    project.setup();
    project.passes(&["compile", "-C", "build"]);
}

/// Not in the directory where meson was started, which can be the source directory.
#[test]
fn scripts_after_the_setup_run_in_the_build_directory() {
    let project = Project::new("postconf", "project('p')\nmeson.add_postconf_script('sh', '-c', 'touch made')\n");
    project.setup();
    assert!(project.0.join("build/made").exists());
    assert!(!project.0.join("made").exists());
}
