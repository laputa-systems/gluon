use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const BUILD: &str = "project('q', default_options: ['werror=true'])
foreach name : ['text', 'number', 'flag', 'choice', 'list', 'new', 'warning_level', 'werror', 'bindir']
  message('<' + name, get_option(name), '>')
endforeach
message('<feature', get_option('feature').enabled(), get_option('feature').auto(), '>')
subproject('sub')
";
const OPTIONS: &str = "option('text', type: 'string', value: 'default')
option('number', type: 'integer', min: 0, max: 9, value: 3)
option('flag', type: 'boolean', value: false, deprecated: {'yes': 'true'})
option('choice', type: 'combo', choices: ['1', 'true', 'z'], value: '1', deprecated: {'old': 'z'})
option('list', type: 'array', value: ['p'], deprecated: {'q': 'r'})
option('feature', type: 'feature', value: 'auto', deprecated: {'true': 'enabled', 'false': 'disabled'})
option('new', type: 'string', value: 'default')
option('old', type: 'string', value: 'unused', deprecated: 'new')
";
const SUB: &str = "project('sub', default_options: ['text=mine', 'warning_level=3'])
message('<sub', get_option('text'), get_option('warning_level'), '>')
";

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-option-values-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project.write("meson.build", BUILD);
        project.write("meson.options", OPTIONS);
        project.write("subprojects/sub/meson.build", SUB);
        project.write("subprojects/sub/meson.options", "option('text', type: 'string', value: 'default')\n");
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Set up in a new build directory.
    fn setup(&self, options: &[&str]) -> Output {
        let _ = fs::remove_dir_all(self.0.join("build"));
        Command::new(env!("CARGO_BIN_EXE_meson"))
            .current_dir(&self.0)
            .args(["setup", "build", "."])
            .args(options)
            .output()
            .unwrap()
    }

    fn gives(&self, options: &[&str], expected: &[&str]) {
        let output = self.setup(options);
        let text = text(&output);
        assert!(output.status.success(), "{options:?}: {text}");
        for line in expected {
            assert!(text.contains(&format!("<{line} >")), "{options:?} without {line:?}: {text}");
        }
    }

    fn refuses(&self, option: &str, message: &str) {
        let output = self.setup(&[option]);
        let text = text(&output);
        assert_eq!(output.status.code(), Some(1), "{option}: {text}");
        assert!(text.contains(message), "{option} without {message:?}: {text}");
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

#[test]
fn the_declared_type_reads_the_value() {
    let p = Project::new("types");
    p.gives(&["-Dtext=007", "-Dnumber=7", "-Dflag=True", "-Dchoice=true"], &["text 007", "number 7", "flag true", "choice true"]);
    p.gives(&["-Dtext=[a,b]", "-Dlist=['a b', 'c']", "-Dfeature=enabled"], &["text [a,b]", "list ['a b', 'c']", "feature true false"]);
    p.gives(&["-Dtext=enabled", "-Dlist=1,x"], &["text enabled", "list ['1', 'x']"]);
}

#[test]
fn values_that_an_option_does_not_take_are_refused() {
    let p = Project::new("refused");
    p.refuses("-Dnumber=60", "more than maximum value 9");
    p.refuses("-Dnumber=-1", "less than minimum value 0");
    p.refuses("-Dnumber=x", "not convertible to an integer");
    p.refuses("-Dflag=on", "is not boolean");
    p.refuses("-Dchoice=2", "is not in allowed choices");
    p.refuses("-Dfeature=on", "is not one of the choices");
    p.refuses("-Dtxet=1", "Unknown option: \"txet\"");
    p.refuses("-Dsub:txet=1", "Unknown option: \"sub:txet\"");
}

#[test]
fn mesons_own_options_are_checked_too() {
    let p = Project::new("own");
    p.refuses("-Dbuildtype=fast", "is not in allowed choices");
    p.refuses("-Dwarning_level=9", "is not in allowed choices");
    p.refuses("-Ddefault_library=dynamic", "is not in allowed choices");
    p.refuses("-Dwerror=yes", "is not boolean");
    p.refuses("-Db_lto=yes", "is not boolean");
    p.refuses("-Dunity_size=1", "less than minimum value 2");
    p.refuses("-Dsub:werror=x", "is not boolean");
    p.refuses("-Dprefix=usr", "must be an absolute path");
    p.gives(&["-Dwerror=False", "-Dprefix=/opt/", "-Dbindir=/opt/tools"], &["werror false", "bindir tools"]);
}

#[test]
fn deprecated_values_and_names_are_translated() {
    let p = Project::new("deprecated");
    p.gives(&["-Dflag=yes", "-Dchoice=old", "-Dlist=q,s", "-Dfeature=true"], &["flag true", "choice z", "list ['r', 's']", "feature true false"]);
    p.gives(&[], &["new default"]);
    p.gives(&["-Dold=1"], &["new 1"]);
    p.gives(&["-Dold=1", "-Dnew=2"], &["new 2"]);
    p.gives(&["-Dnew=2", "-Dold=1"], &["new 1"]);
}

#[test]
fn the_command_line_wins_in_a_subproject() {
    let p = Project::new("sub");
    p.gives(&["-Dtext=top"], &["text top", "sub mine 3"]);
    p.gives(&["-Dsub:text=010", "-Dsub:warning_level=1"], &["text default", "sub 010 1"]);
    p.write("meson.build", &BUILD.replace("subproject('sub')", "subproject('sub', default_options: ['text=caller', 'warning_level=2'])"));
    p.gives(&[], &["sub caller 2"]);
    p.gives(&["-Dsub:text=given"], &["sub given 2"]);
}
