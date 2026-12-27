use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str, build: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-modules-{}-{name}", std::process::id())));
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
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn has(text: &str, wanted: &[&str]) {
    for part in wanted {
        assert!(text.contains(part), "no {part} in {text}");
    }
}

/// The names that stand for files and directories in a command.
#[test]
fn commands_get_the_paths_that_they_name() {
    let project = Project::new(
        "names",
        "project('p')
write = ['sh', '-c', 'printf \"[%s]\" \"$@\" > here', 'sh']
custom_target('t', input: ['one.a.c', 'two.b'], output: 'here', build_by_default: true, command: write + [
  '@OUTDIR@', '-o@OUTDIR@/x', '@PLAINNAME0@', '@BASENAME0@', '@BASENAME1@', '@@INPUT1@@', '@INPUT@', '@OUTPUT0@', '@PRIVATE_DIR@', '@OTHER@'])
",
    );
    project.write("one.a.c", "");
    project.write("two.b", "");
    project.setup();
    project.passes(&["compile", "-C", "build"]);
    let wanted = "[.][-o./x][one.a.c][one.a][two][@../two.b@][../one.a.c][../two.b][here][here.p][@OTHER@]";
    assert_eq!(fs::read_to_string(project.0.join("build/here")).unwrap(), wanted);

    for (keywords, argument, message) in [
        ("output: 'o'", "@INPUT@", "since no input files were specified"),
        ("input: ['one.a.c', 'two.b'], output: 'o'", "@PLAINNAME@", "when there is more than one input file"),
        ("input: ['one.a.c', 'two.b'], output: 'o'", "x@INPUT@", "as part of a string and more than one input file"),
        ("output: ['o', 'p']", "@OUTPUT2@", "since there are only 2 outputs"),
        ("output: 'o'", "@DEPFILE@", "has @DEPFILE@ but no depfile keyword argument"),
    ] {
        project.write("meson.build", &format!("project('p')\ncustom_target('t', {keywords}, command: ['true', '{argument}'])\n"));
        assert!(project.refuses().contains(message), "{argument}");
    }
}

/// A project can name a module that Gluon leaves out where it isn't reached.
#[test]
fn modules_that_the_fleet_does_not_use_are_not_supported() {
    let project = Project::new("gnome", "project('p')\nif get_option('docs')\n  subdir('docs')\nendif\n");
    project.write("meson.options", "option('docs', type: 'boolean', value: false)\n");
    project.write("docs/meson.build", "gnome = import('gnome')\ngnome.gtkdoc('p', src_dir: '.', main_xml: 'p.xml')\n");
    project.setup();
    let output = project.meson(&["setup", "with-docs", ".", "-Ddocs=true"]);
    assert!(!output.status.success());
    assert!(text(&output).contains("Gluon does not support the module 'gnome'"), "{}", text(&output));
    project.write(
        "meson.build",
        "project('p')\nassert(not import('gnome', required: false).found())\nassert(is_disabler(import('gnome', required: false, disabler: true)))\n",
    );
    project.setup();
    for (name, message) in [
        ("unstable-simd", "Gluon does not support the module 'simd'"),
        ("qt6", "Gluon does not support the module 'qt6'"),
        ("no_such_module", "Module 'no_such_module' not found"),
    ] {
        project.write("meson.build", &format!("project('p')\nimport('{name}')\n"));
        let said = project.refuses();
        assert!(said.contains(message), "{said}");
    }
}

#[test]
fn keywords_of_methods_are_known_or_refused() {
    let project = Project::new("methods", "");
    for (call, message) in [
        ("meson.get_compiler('c').has_header('stdio.h', requird: true)", "has_header got unknown keyword arguments \"requird\""),
        ("import('fs').read('main.c', encodin: 'x')", "fs.read got unknown keyword arguments \"encodin\""),
        ("import('fs').copyfile('main.c', build_subdir: 'x')", "Gluon does not support the keyword argument \"build_subdir\" of fs.copyfile() yet"),
    ] {
        project.write("meson.build", &format!("project('p', 'c')\n{call}\n"));
        let said = project.refuses();
        assert!(said.contains(message), "{said}");
    }
    // Also where the tools for translations are missing.
    project.write("meson.build", "project('p')\nimport('i18n').gettext('p', preset: 'gtk')\n");
    let output = Command::new(env!("CARGO_BIN_EXE_meson")).current_dir(&project.0).args(["setup", "bare"]).env("PATH", "").output().unwrap();
    assert!(text(&output).contains("\"preset\" must be one of glib"), "{}", text(&output));
}

/// What other projects read to use a library.
#[test]
fn pkgconfig_files_hold_every_library_and_variable() {
    let project = Project::new(
        "pc",
        "project('p', 'c', version: '1.0', default_options: ['prefix=/usr', 'libdir=lib', 'default_library=both'])
lib = library('one', 'main.c', install: true)
extra = library('two', 'main.c', install: true, install_dir: 'lib/own')
pkg = import('pkgconfig')
pkg.generate(lib, libraries: extra, cflags_private: ['-DSTATIC', '-DA B'], variables: {'dir': '${prefix}/a b'},
  unescaped_variables: 'raw=a b', uninstalled_variables: 'dir=/built', unescaped_uninstalled_variables: 'raw=c d')
",
    );
    project.setup();
    let read = |path: &str| fs::read_to_string(project.0.join("build").join(path)).unwrap();
    let installed = read("meson-private/one.pc");
    has(&installed, &["Name: one\n", "Libs: -L${libdir} -lone -L${prefix}/lib/own -ltwo\n", "Cflags.private: -DSTATIC -DA\\ B\n"]);
    has(&installed, &["dir=${prefix}/a\\ b\n", "raw=a b\n"]);
    let uninstalled = read("meson-uninstalled/one-uninstalled.pc");
    has(&uninstalled, &["dir=/built\n", "raw=c d\n", "-lone", "-ltwo"]);
    project.write("meson.build", "project('p')\nimport('pkgconfig').generate(name: 'x', description: 'y', variables: 'libdir=z')\n");
    assert!(project.refuses().contains("Variable \"libdir\" is reserved"));
}

#[test]
fn a_merged_file_gets_its_translations() {
    let project = Project::new(
        "merge",
        "project('p')
meson.override_find_program('msgfmt', files('msgfmt'))
import('i18n').merge_file(input: 'a.in', output: 'a', type: 'desktop', po_dir: 'po', args: '--keyword=Name', data_dirs: 'its', build_by_default: true)
",
    );
    use std::os::unix::fs::PermissionsExt;
    project.write("msgfmt", "#!/bin/sh\necho \"$GETTEXTDATADIRS\" \"$@\" > a\n");
    fs::set_permissions(project.0.join("msgfmt"), fs::Permissions::from_mode(0o755)).unwrap();
    project.write("a.in", "");
    project.setup();
    project.passes(&["compile", "-C", "build"]);
    let ran = fs::read_to_string(project.0.join("build/a")).unwrap();
    assert!(ran.ends_with("/its --desktop -d ../po --template ../a.in -o a --keyword=Name\n"), "{ran}");
}
