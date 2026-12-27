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


/// A stand-in for a tool of GLib: writes its name and arguments to the output that they name.
const TOOL: &str = r#"#!/bin/sh
output=
for argument; do
    case "$previous" in --output|--target) output=$argument ;; esac
    previous=$argument
done
{ echo "${0##*/}"; printf '[%s]\n' "$@"; } > "${output:-/dev/stdout}"
"#;

const TOOLS: &[&str] = &["gdbus-codegen", "glib-compile-resources", "glib-compile-schemas", "glib-genmarshal", "glib-mkenums"];

impl Project {
    /// A project that finds the stand-ins, and works on `input.xml`.
    fn with_tools(name: &str, build: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let overrides: String = TOOLS.iter().map(|tool| format!("meson.override_find_program('{tool}', files('tools/{tool}'))\n")).collect();
        let project = Self::new(name, &format!("project('p', 'c')\n{overrides}gnome = import('gnome')\n{build}"));
        for tool in TOOLS {
            project.write(&format!("tools/{tool}"), TOOL);
            fs::set_permissions(project.0.join("tools").join(tool), fs::Permissions::from_mode(0o755)).unwrap();
        }
        project.write("input.xml", "");
        project
    }

    /// What a stand-in wrote.
    fn arguments(&self, output: &str) -> String {
        fs::read_to_string(self.0.join("build").join(output)).unwrap().replace("]\n", "] ").replace('\n', " ")
    }
}

fn has(text: &str, wanted: &[&str]) {
    for part in wanted {
        assert!(text.contains(part), "no {part} in {text}");
    }
}

#[test]
fn gnome_gives_its_tools_what_they_need() {
    let project = Project::with_tools(
        "gnome",
        "made = custom_target('made', output: 'made.txt', command: ['touch', '@OUTPUT@'])
gnome.compile_resources('res', 'input.xml', source_dir: 'data', dependencies: made, c_name: 'other', extra_args: '--more')
gnome.gdbus_codegen('bus', 'input.xml', interface_prefix: 'org.p.', namespace: 'P', autocleanup: 'none', annotations: ['a', 'b', 'c'])
gnome.mkenums('enums.h', sources: 'input.xml', fhead: 'head', vprod: 'value', identifier_prefix: 'P', install_header: true)
simple = gnome.mkenums_simple('simple', sources: 'input.xml', function_prefix: '_', decorator: 'extern')
marshal = gnome.genmarshal('marshal', sources: 'input.xml', prefix: 'p_marshal', internal: true)
alias_target('code', simple, marshal)
",
    );
    project.setup();
    project.passes(&["compile", "-C", "build"]);
    project.passes(&["compile", "-C", "build", "code"]);
    let resources = project.arguments("res.c");
    has(&resources, &["[../input.xml]", "[--sourcedir] [../data] [--sourcedir] [.] [--sourcedir] [..]", "[--c-name] [other]"]);
    has(&resources, &["[--internal]", "[--target] [res.c] [--more]", "[--dependency-file] [res.c.d]"]);
    assert!(!project.arguments("res.h").contains("--dependency-file"));
    let common = "[--c-generate-autocleanup] [none] [--interface-prefix] [org.p.] [--c-namespace] [P] [--annotate] [a] [b] [c]";
    has(&project.arguments("bus.c"), &[common, "[--body] [--output] [bus.c] [../input.xml]"]);
    has(&project.arguments("bus.h"), &[common, "[--header] [--output] [bus.h] [../input.xml]"]);
    has(&project.arguments("enums.h"), &["[--fhead] [head] [--identifier-prefix] [P] [--vprod] [value]", "input.xml]"]);
    has(&project.arguments("simple.c"), &["#include \"simple.h\" #include \"input.xml\"", "_@enum_name@_get_type (void)", "[--vtail]"]);
    has(&project.arguments("simple.h"), &["#pragma once", "extern GType _@enum_name@_get_type (void);", "G_END_DECLS"]);
    has(&project.arguments("marshal.c"), &["[--prefix] [p_marshal] [--internal]", "[--body] [../input.xml] [--include-header] [marshal.h]"]);
    has(&project.arguments("marshal.h"), &["[--header] [../input.xml] [--pragma-once]"]);
    let plan = fs::read_to_string(project.0.join("build/meson-info/intro-installed.json")).unwrap();
    assert!(plan.contains("include/enums.h"), "{plan}");
}

#[test]
fn enums_come_from_a_template() {
    let project = Project::with_tools(
        "template",
        "both = gnome.mkenums('enums', sources: 'input.xml', h_template: 'enums.h.in', c_template: 'enums.c.in')
custom_target('use', input: both[0], output: 'use', command: ['cp', '@INPUT@', '@OUTPUT@'], build_by_default: true)
",
    );
    project.write("enums.h.in", "");
    project.write("enums.c.in", "");
    project.setup();
    project.passes(&["compile", "-C", "build"]);
    has(&project.arguments("use"), &["[--template] ", "enums.c.in] ", "input.xml]"]);
    // The code includes the header.
    assert!(project.0.join("build/enums.h").exists());
}

/// Databases that programs read are brought up to date, but not in a staged installation.
#[test]
fn an_installation_updates_the_databases_of_the_system() {
    let project = Project::with_tools("post-install", "gnome.compile_schemas()\ngnome.post_install(glib_compile_schemas: true)\ngnome.post_install(glib_compile_schemas: true)\n");
    let tool = "#!/bin/sh\necho \"$@\" >> \"$(dirname \"$0\")/../ran\"\n[ \"$1\" != --targetdir ] || touch \"$2/gschemas.compiled\"\n";
    project.write("tools/glib-compile-schemas", tool);
    let prefix = project.0.join("prefix");
    project.setup();
    project.passes(&["configure", "build", &format!("-Dprefix={}", prefix.display())]);
    project.passes(&["compile", "-C", "build"]);
    let ran = || fs::read_to_string(project.0.join("ran")).unwrap();
    assert_eq!(ran(), "--targetdir . ..\n");
    let staged = project.0.join("staged");
    project.passes(&["install", "-C", "build", "--destdir", staged.to_str().unwrap()]);
    assert_eq!(ran(), "--targetdir . ..\n");
    project.passes(&["install", "-C", "build"]);
    assert_eq!(ran(), format!("--targetdir . ..\n{}/share/glib-2.0/schemas\n", prefix.display()));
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

/// Code for the graphics cards that a version of the toolkit knows.
#[test]
fn cuda_architectures_become_flags() {
    let project = Project::new(
        "cuda",
        "project('p')
cuda = import('unstable-cuda')
message(cuda.nvcc_arch_flags('11.0', 'Volta', '8.0+PTX'))
message(cuda.nvcc_arch_readable('12.0', detected: ['4.0', '8.6 9.5', '10.0']))
message(cuda.nvcc_arch_readable('10.0', '2.1(2.0)', 'Kepler'))
message(cuda.min_driver_version('11.2.3'))
",
    );
    let said = project.setup();
    has(&said, &["'arch=compute_70,code=sm_70', '-gencode', 'arch=compute_80,code=sm_80', '-gencode', 'arch=compute_80,code=compute_80'"]);
    has(&said, &["['sm_86', 'sm_90', 'sm_95', 'compute_90']", "['sm_30', 'sm_35']", "460.32.03"]);
}

#[test]
fn keywords_of_methods_are_known_or_refused() {
    let project = Project::new("methods", "");
    for (call, message) in [
        ("meson.get_compiler('c').has_header('stdio.h', requird: true)", "has_header got unknown keyword arguments \"requird\""),
        ("import('fs').read('main.c', encodin: 'x')", "fs.read got unknown keyword arguments \"encodin\""),
        ("import('fs').copyfile('main.c', build_subdir: 'x')", "Gluon does not support the keyword argument \"build_subdir\" of fs.copyfile() yet"),
        ("import('gnome').generate_gir(executable('e', 'main.c'), namespace: 'E')", "Gluon does not support gnome.generate_gir() yet"),
        ("import('cmake').subproject('s')", "Gluon does not support cmake.subproject() yet"),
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

/// The library of each instruction set gets the other arguments too.
#[test]
#[cfg(target_arch = "x86_64")]
fn simd_libraries_get_their_arguments() {
    let project = Project::new(
        "simd",
        "project('p', 'c')
result = import('unstable-simd').check('mine', sse2: 'uses.c', c_args: '-DVALUE=0', include_directories: 'own', compiler: meson.get_compiler('c'))
executable('program', 'main.c', link_whole: result[0])
",
    );
    project.write("own/own.h", "");
    project.write("uses.c", "#include <own.h>\nint value(void) { return VALUE; }\n");
    project.setup();
    project.passes(&["compile", "-C", "build"]);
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
