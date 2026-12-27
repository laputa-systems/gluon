use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// `slow` runs beside the command that can't be started, and is only right at its end.
const SLOW: &str = "rule slow
  command = sh -c \"echo part > $out; sleep 0.5; echo whole > $out\"
build slow: slow
";

struct Project(PathBuf);

impl Project {
    fn new(name: &str, manifest: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-unstartable-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        fs::create_dir_all(&project.0).unwrap();
        fs::write(project.0.join("build.ninja"), format!("{SLOW}{manifest}")).unwrap();
        project
    }

    fn ninja(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ninja")).current_dir(&self.0).args(args).env_remove("NINJA_STATUS").output().unwrap()
    }

    /// The other command was waited for and recorded.
    fn slow_is_done(&self) {
        assert_eq!(fs::read_to_string(self.0.join("slow")).unwrap(), "whole\n");
        let output = self.ninja(&["slow"]);
        assert!(text(&output).contains("no work to do"), "{}", text(&output));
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
fn a_missing_program_fails_its_step_and_the_others_end() {
    let project = Project::new(
        "missing",
        "rule missing
  command = ./missing $out
rule touch
  command = touch $out
build bad: missing
build after: touch bad
build last: touch slow
",
    );
    let output = project.ninja(&["-j4"]);
    assert_eq!(output.status.code(), Some(127), "{}", text(&output));
    assert!(text(&output).contains("FAILED: [code=127] bad \n./missing bad\n"), "{}", text(&output));
    project.slow_is_done();
    assert!(!project.0.join("last").exists());

    // With -k 0 all goes on that doesn't need it.
    assert_eq!(project.ninja(&["-j4", "-k0"]).status.code(), Some(127));
    assert!(project.0.join("last").exists());
    assert!(!project.0.join("after").exists());
}

#[test]
fn a_program_without_permission_fails_with_the_code_of_a_shell() {
    let project = Project::new("permission", "rule r\n  command = ./data && touch $out\nbuild bad: r\nrule c\n  command = ./data\n  pool = console\nbuild console: c\n");
    fs::write(project.0.join("data"), "echo no\n").unwrap();
    let output = project.ninja(&["-j4", "bad", "slow"]);
    assert_eq!(output.status.code(), Some(126), "{}", text(&output));
    assert!(!project.0.join("bad").exists());
    project.slow_is_done();
    assert_eq!(project.ninja(&["console"]).status.code(), Some(126));
}

#[test]
fn a_script_without_an_interpreter_runs_in_the_shell() {
    let project = Project::new("script", "rule r\n  command = ./script $out 'a b' && cp $out copy\nbuild out: r\n");
    fs::write(project.0.join("script"), "echo \"$2\" > \"$1\"\n").unwrap();
    fs::set_permissions(project.0.join("script"), fs::Permissions::from_mode(0o755)).unwrap();
    let output = project.ninja(&["out"]);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(fs::read_to_string(project.0.join("copy")).unwrap(), "a b\n");
}

#[test]
fn a_response_file_that_cannot_be_written_fails_its_step() {
    let project = Project::new("response", "rule r\n  command = touch $out\n  rspfile = taken\n  rspfile_content = x\nbuild bad: r\n");
    fs::create_dir(project.0.join("taken")).unwrap();
    let output = project.ninja(&["-j4"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(text(&output).contains("rspfile 'taken'"), "{}", text(&output));
    assert!(!project.0.join("bad").exists());
    project.slow_is_done();
}
