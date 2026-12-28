use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-version-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn package(&self, name: &str, version: &str) {
        self.write(
            &format!("pc/{name}.pc"),
            &format!("Name: {name}\nDescription: test\nVersion: {version}\nCflags: -DHAVE\n"),
        );
    }

    fn program(&self, name: &str, script: &str) {
        self.write(name, &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(self.0.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn setup(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_meson"))
            .arg("setup")
            .arg(self.0.join("build"))
            .arg(self.0.join("src"))
            .env("PKG_CONFIG_PATH", self.0.join("pc"))
            .env("PATH", format!("{}:{}", self.0.join("bin").display(), std::env::var("PATH").unwrap()))
            .output()
            .unwrap()
    }

    /// Set the project up. Its `assert` calls hold what Meson 1.12.1 answers.
    fn check(&self, build: &str) {
        self.write("src/meson.build", build);
        let output = self.setup();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn versions_compare_by_their_numbers_and_letters() {
    let project = Project::new("compare");
    project.check(
        r#"project('compare')
foreach version, checks : {
  '1.2.3-4': {'>=1.2.3': true, '<1.2.3': false, '<=1.2.3': false, '>=1.2.3-5': false},
  '1.1.1k': {'>=1.1.1l': false, '>1.1.1': true, '==1.1.1': false, '>=1.1.1j': true},
  '2.0-rc1': {'<2.0': false, '>=2.0-rc2': false, '>=2.0.0': false},
  '1.2': {'==1.2.0': false, '>=1.2.0': false, '1.1': false, '1.2': true, '=1.2': true, '=1.1': false},
  '1.10.0': {'>=1.9': true, '<=1.10': false, '==1.10.00': true},
  '99999999999999999999.1': {'>99999999999999999998': true},
}
  foreach check, expected : checks
    assert(version.version_compare(check) == expected, f'@version@ @check@')
  endforeach
endforeach
"#,
    );
}

#[test]
fn a_dependency_must_meet_every_version_requirement() {
    let project = Project::new("dependency");
    project.package("newer", "1.2");
    project.package("release", "1.2.3-4");
    project.check(
        r#"project('dependency')
assert(dependency('release', version: '>=1.2.3').version() == '1.2.3-4')
foreach wanted, expected : {'>=1.0': true, '<1.1': false, '<2': true}
  assert(dependency('newer', version: ['>=0.9', wanted], required: false).found() == expected, wanted)
endforeach
# Found before, so this one comes from the cache.
assert(dependency('newer', version: '>=1.0').found())
refused = dependency('newer', version: ['>=1.0', '<1.1'], required: false)
assert(not refused.found())
assert(refused.version() == 'unknown')

meson.override_dependency('ours', declare_dependency(version: '1.0'))
assert(dependency('ours', version: ['>=0.5', '<1.1']).found())
assert(not dependency('ours', version: ['>=0.5', '<0.9'], required: false).found())
"#,
    );

    project.write("src/meson.build", "project('dependency')\ndependency('newer', version: ['>=1.0', '<1.1'])\n");
    assert!(!project.setup().status.success());
}

#[test]
fn a_fallback_must_meet_the_version_requirement() {
    let project = Project::new("fallback");
    project.write(
        "src/subprojects/old/meson.build",
        "project('old', version: '0.5')\nold_dep = declare_dependency(version: '0.5')\nplain_dep = declare_dependency(version: 'undefined')\n",
    );
    project.check(
        r#"project('fallback')
assert(not dependency('gluon-old', version: '>=1', fallback: ['old', 'old_dep'], required: false).found())
assert(dependency('gluon-old', version: ['>=0.1', '<1'], fallback: ['old', 'old_dep']).found())
assert(not dependency('gluon-plain', version: '<9', fallback: ['old', 'plain_dep'], required: false).found())
"#,
    );
}

#[test]
fn a_program_must_meet_every_version_requirement() {
    let project = Project::new("program");
    project.program("src/suffix", "echo 'suffix version 1.2.3-rc4 (2020.01.05)'");
    project.program("src/errors", "echo 'errors 4.5.6' >&2");
    project.program("src/plain", "echo 'plain version 12'");
    project.program("src/subprojects/tools/ours", "echo 9.9");
    project.write(
        "src/subprojects/tools/meson.build",
        "project('tools', version: '3.1')\nmeson.override_find_program('gluon-ours', files('ours'))\n",
    );
    project.check(
        r#"project('program')
foreach name, version : {'suffix': '1.2.3', 'errors': '4.5.6', 'plain': '12'}
  assert(find_program(name).version() == version, name)
endforeach
assert(find_program('suffix', version: ['>=1.0', '<2']).found())
assert(not find_program('suffix', version: ['>=1.0', '<1.2'], required: false).found())
subproject('tools')
assert(find_program('gluon-ours', version: '>=3').found())
assert(not find_program('gluon-ours', version: '>=9', required: false).found())
"#,
    );
}

#[test]
fn a_config_tool_is_tried_when_cmake_gives_no_version() {
    let project = Project::new("config-tool");
    project.program("bin/cmake", "exit 0");
    project.program(
        "bin/gluonpkg-config",
        "case $1 in --version) echo 1.5 ;; --libs) echo -lgluonpkg ;; esac",
    );
    project.check(
        r#"project('config-tool')
assert(dependency('gluonpkg', version: ['>=1.2', '<2']).version() == '1.5')
assert(not dependency('gluonpkg', version: '>=2', required: false).found())
assert(not dependency('gluoncmake', version: '>=1', method: 'cmake', required: false).found())
assert(dependency('gluoncmake', method: 'cmake').found())
"#,
    );
}
