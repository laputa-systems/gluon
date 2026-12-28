use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-nested-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// A loop that goes wrong may not end, so setup gets a time limit.
    fn setup(&self) -> Output {
        let log = self.0.join("log");
        let out = fs::File::create(&log).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_meson"))
            .arg("setup")
            .arg(self.0.join("build"))
            .arg(self.0.join("src"))
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if started.elapsed() > Duration::from_secs(20) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("setup did not end");
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        Output { status, stdout: fs::read(log).unwrap(), stderr: Vec::new() }
    }

    fn check(&self, build: &str) {
        self.write("src/meson.build", build);
        let output = self.setup();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{}", text.chars().take(4000).collect::<String>());
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_break_ends_only_the_inner_loop() {
    let project = Project::new("break");
    project.check(
        r#"project('break')
seen = []
foreach outer : ['x', 'y']
  foreach inner : [1, 2, 3]
    if inner == 2
      break
    endif
    seen += outer + inner.to_string()
  endforeach
  seen += outer
  assert(seen.length() < 9, 'the outer loop goes on')
endforeach
assert(seen == ['x1', 'x', 'y1', 'y'], ' '.join(seen))
"#,
    );
}

#[test]
fn a_file_that_ends_early_in_a_loop_leaves_the_loop_around_it_alone() {
    let project = Project::new("subdir-done");
    for dir in ["x", "y"] {
        project.write(
            &format!("src/{dir}/meson.build"),
            "foreach inner : [1, 2, 3]\n  seen += inner.to_string()\n  if inner == 2\n    subdir_done()\n  endif\nendforeach\n",
        );
    }
    project.write(
        "src/subprojects/early/meson.build",
        "project('early')\nvalue = 7\nforeach inner : [1, 2, 3]\n  subdir_done()\nendforeach\nvalue = 8\n",
    );
    project.check(
        r#"project('subdir-done')
seen = []
foreach dir : ['x', 'y']
  subdir(dir)
  seen += dir
  assert(seen.length() < 7, 'the outer loop goes on')
endforeach
assert(seen == ['1', '2', 'x', '1', '2', 'y'], ' '.join(seen))

seen = []
foreach name : ['early', 'none']
  seen += name
  if name == 'early'
    assert(subproject(name).get_variable('value') == 7)
  endif
endforeach
assert(seen == ['early', 'none'], ' '.join(seen))
"#,
    );
}

#[test]
fn a_subproject_runs_in_the_middle_of_an_expression() {
    let project = Project::new("expression");
    for name in ["one", "two"] {
        project.write(
            &format!("src/subprojects/{name}/meson.build"),
            &format!("project('{name}')\nvalue = '{name}'\n{name}_dep = declare_dependency(version: '1')\n"),
        );
    }
    project.check(
        r#"project('expression')
values = ['first', subproject('one').get_variable('value'), 'last']
assert(values == ['first', 'one', 'last'])
dependencies = [
  declare_dependency(version: '0'),
  dependency('gluon-two', fallback: ['two', 'two_dep'], required: true),
]
assert(dependencies.length() == 2)
assert(dependencies[0].version() == '0')
assert(dependencies[1].version() == '1')
"#,
    );
}

#[test]
fn an_expected_error_in_a_loop_ends_that_loop() {
    let project = Project::new("testcase");
    project.check(
        r#"project('testcase')
seen = []
foreach outer : ['x', 'y']
  testcase expect_error('no')
    foreach inner : [1, 2, 3]
      assert(false, 'no')
    endforeach
  endtestcase
  seen += outer
  assert(seen.length() < 3, 'the outer loop goes on')
endforeach
assert(seen == ['x', 'y'], ' '.join(seen))
"#,
    );
}

#[test]
fn a_break_outside_a_loop_is_an_error() {
    let project = Project::new("outside");
    for word in ["break", "continue"] {
        project.write("src/meson.build", &format!("project('outside')\n{word}\n"));
        let output = project.setup();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(!output.status.success(), "{text}");
        assert!(text.contains(&format!("{word} is not inside a foreach loop")), "{text}");
    }
}
