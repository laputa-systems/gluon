use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-templates-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn setup(&self, build: &str) -> Output {
        self.write("src/meson.build", build);
        Command::new(env!("CARGO_BIN_EXE_meson"))
            .arg("setup")
            .arg(self.0.join("build"))
            .arg(self.0.join("src"))
            .output()
            .unwrap()
    }

    fn configure(&self, build: &str) -> String {
        let output = self.setup(build);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "{text}");
        text
    }

    fn built(&self, name: &str) -> String {
        fs::read_to_string(self.0.join("build").join(name)).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// The expected texts are what Meson 1.12.1 writes.

#[test]
fn a_meson_template_gets_every_name_once() {
    let project = Project::new("meson");
    project.write(
        "src/config.in",
        "#mesondefine FIRST\n@FIRST@ @SECOND@ @UNSET@|\n\\@FIRST\\@ \\\\@SECOND@ a@b.c @ @@ @FLAG@\n",
    );
    let output = project.configure(
        r#"project('meson')
data = configuration_data({'FIRST': '@SECOND@ x', 'SECOND': 'two', 'FLAG': true})
data.set_quoted('QUOTED', 'say "hi"')
assert(data.get('QUOTED') == '"say \\"hi\\""')
assert(data.get_unquoted('NONE', 'other') == 'other')
configure_file(input: 'config.in', output: 'config', configuration: data)
"#,
    );
    assert_eq!(
        project.built("config"),
        "#define FIRST two x\n@SECOND@ x two |\n@FIRST@ \\@SECOND@ a@b.c @ @@ True\n"
    );
    assert!(output.contains("'UNSET'"), "{output}");
}

#[test]
fn a_cmake_template_gets_its_defines_and_names() {
    let project = Project::new("cmake");
    let template = "#cmakedefine YES\n#cmakedefine NO\n#cmakedefine NONE\n#cmakedefine01 NO\n#cmakedefine01 YES\n# cmakedefine NAME \"${NAME}\" NUMBER\n@NAME@ ${NAME} ${${INNER}}|${NONE}|\n";
    project.write("src/config.in", template);
    project.configure(
        r#"project('cmake')
data = {'YES': true, 'NO': false, 'NAME': 'n', 'NUMBER': 3, 'INNER': 'NAME'}
configure_file(input: 'config.in', output: 'both', configuration: data, format: 'cmake')
configure_file(input: 'config.in', output: 'at', configuration: data, format: 'cmake@')
"#,
    );
    let defines = "#define YES\n/* #undef NO */\n/* #undef NONE */\n#define NO 0\n#define YES 1\n";
    assert_eq!(project.built("both"), format!("{defines}#define NAME \"n\" 3\nn n n||\n"));
    assert_eq!(project.built("at"), format!("{defines}#define NAME \"${{NAME}}\" 3\nn ${{NAME}} ${{${{INNER}}}}|${{NONE}}|\n"));
}

#[test]
fn a_template_in_the_other_format_is_an_error() {
    let project = Project::new("format");
    for (template, format, message) in [
        ("#cmakedefine A\n", "meson", "when format set to \"meson\""),
        ("#mesondefine A\n", "cmake", "when format set to \"cmake\""),
        ("${A\n", "cmake", "Found incomplete variable '${A'"),
        ("${A B}\n", "cmake", "Found invalid character ' ' in variable 'A'"),
    ] {
        project.write("src/config.in", template);
        let output = project.setup(&format!(
            "project('format')\nconfigure_file(input: 'config.in', output: 'o', configuration: {{'A': 1}}, format: '{format}')\n"
        ));
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success() && text.contains(message), "{template}: {text}");
    }
}

#[test]
fn a_configured_script_can_run() {
    let project = Project::new("mode");
    project.write("src/tool.in", "#!/bin/sh\necho @WORD@\n");
    fs::set_permissions(project.0.join("src/tool.in"), fs::Permissions::from_mode(0o755)).unwrap();
    project.configure(
        r#"project('mode')
tool = configure_file(input: 'tool.in', output: 'tool', configuration: {'WORD': 'hello'})
assert(run_command(tool, check: true).stdout().strip() == 'hello')
"#,
    );
}

/// Root may write to a read-only file, so this looks at the old file too: a
/// second setup has to put a new one in its place, and leave that alone.
#[test]
fn a_read_only_template_can_be_configured_again() {
    let project = Project::new("read-only");
    project.write("src/config.in", "@WORD@\n");
    let template = project.0.join("src/config.in");
    fs::set_permissions(&template, fs::Permissions::from_mode(0o444)).unwrap();
    let build = |word: &str| {
        format!(
            "project('read-only')\nconfigure_file(input: 'config.in', output: 'made', configuration: {{'WORD': '{word}'}})\nconfigure_file(input: 'config.in', output: 'copied', copy: true)\n"
        )
    };
    project.configure(&build("first"));
    for name in ["made", "copied"] {
        fs::hard_link(project.0.join("build").join(name), project.0.join("build").join(format!("{name}.old"))).unwrap();
    }

    fs::set_permissions(&template, fs::Permissions::from_mode(0o644)).unwrap();
    project.write("src/config.in", "@WORD@ again\n");
    fs::set_permissions(&template, fs::Permissions::from_mode(0o444)).unwrap();
    project.write("src/meson.build", &build("second"));
    let output = Command::new(env!("CARGO_BIN_EXE_meson"))
        .args(["setup", "--reconfigure"])
        .arg(project.0.join("build"))
        .arg(project.0.join("src"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!((project.built("made"), project.built("made.old")), ("second again\n".into(), "first\n".into()));
    assert_eq!((project.built("copied"), project.built("copied.old")), ("@WORD@ again\n".into(), "@WORD@\n".into()));
    for name in ["made", "copied"] {
        let mode = fs::metadata(project.0.join("build").join(name)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o444, "{name}");
    }
}

#[test]
fn a_dumped_header_has_the_wanted_form() {
    let project = Project::new("dump");
    project.configure(
        r#"project('dump')
data = {'B': 'é "x"', 'A': 1, 'C': false}
configure_file(output: 'guarded.h', configuration: data, macro_name: 'CONFIG_H')
configure_file(output: 'config.json', configuration: data, output_format: 'json')
"#,
    );
    let note = "/*\n * Autogenerated by the Meson build system.\n * Do not edit, your changes will be lost.\n */\n\n";
    assert_eq!(
        project.built("guarded.h"),
        format!("{note}#ifndef CONFIG_H\n#define CONFIG_H\n\n#define A 1\n\n#define B é \"x\"\n\n#undef C\n\n#endif\n")
    );
    assert_eq!(project.built("config.json"), r#"{"A": 1, "B": "\u00e9 \"x\"", "C": false}"#);
}

#[test]
fn a_command_gets_each_of_its_inputs() {
    let project = Project::new("command");
    project.write("src/one.txt", "1\n");
    project.write("src/two.txt", "2\n");
    project.configure(
        r#"project('command')
configure_file(input: ['one.txt', 'two.txt'], output: 'joined', capture: true, command: ['cat', '@INPUT@', '@INPUT1@'])
configure_file(output: 'dir', capture: true, command: ['echo', '@OUTDIR@'])
one = meson.current_source_dir() / 'one.txt'
configure_file(input: one, output: 'absolute', capture: true, command: ['cat', '@INPUT@'])
configure_file(input: [files('one.txt')], output: 'file', capture: true, command: ['cat', '@INPUT@'])
configure_file(input: one, output: 'copied', copy: true)
"#,
    );
    assert_eq!(project.built("joined"), "1\n2\n2\n");
    for name in ["absolute", "file", "copied"] {
        assert_eq!(project.built(name), "1\n", "{name}");
    }
    assert_eq!(project.built("dir").trim_end(), project.0.join("build").to_str().unwrap());
}

#[test]
fn a_cmake_package_file_gets_its_values() {
    let project = Project::new("package");
    project.write("src/pkg.in", "@PACKAGE_INIT@\nset(VALUE \"@VALUE@\")\nset(OTHER \"${OTHER}\")\n");
    project.configure(
        r#"project('package', version: '2.1')
import('cmake').configure_package_config_file(
  input: 'pkg.in', name: 'Pkg', install_dir: 'share/one/two/cmake', configuration: {'VALUE': 'seven'})
"#,
    );
    let text = project.built("PkgConfig.cmake");
    assert!(text.contains("\"${CMAKE_CURRENT_LIST_DIR}/../../../..\" ABSOLUTE"), "{text}");
    assert!(text.ends_with("\nset(VALUE \"seven\")\nset(OTHER \"${OTHER}\")\n"), "{text}");

    // The version file asks a cmake, here a false one, where its templates are.
    // Nothing for it may go where other users can write.
    let tools = project.0.join("tools");
    project.write("tools/cmake", "#!/bin/sh\necho \"$2\" > \"${0%/*}/script\"\necho \"${0%/*}\" >&2\n");
    fs::set_permissions(tools.join("cmake"), fs::Permissions::from_mode(0o755)).unwrap();
    project.write("tools/Modules/BasicConfigVersion-ExactVersion.cmake.in", "@CVF_VERSION@ @CVF_ARCH_INDEPENDENT@\n");
    project.write(
        "src/meson.build",
        "project('package', 'c')\nimport('cmake').write_basic_package_version_file(name: 'Pkg', version: '2.1', compatibility: 'ExactVersion')\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_meson"))
        .arg("setup")
        .args([project.0.join("version"), project.0.join("src")])
        .env("PATH", format!("{}:{}", tools.display(), std::env::var("PATH").unwrap()))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read_to_string(project.0.join("version/PkgConfigVersion.cmake")).unwrap(), "2.1 False\n");
    let script = PathBuf::from(fs::read_to_string(tools.join("script")).unwrap().trim());
    assert!(script.parent().unwrap().ends_with("version/meson-private"), "{}", script.display());

    let output = project.setup(
        "project('package')\nimport('cmake').configure_package_config_file(input: 'none.in', name: 'Pkg', configuration: {})\n",
    );
    assert!(!output.status.success());
}
