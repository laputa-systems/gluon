use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const PROJECT: &str = "project('q')\nmessage('s is', get_option('s'), 'and n is', get_option('n'))\n";
const OPTIONS: &str = "option('s', type: 'string', value: 'default')\noption('n', type: 'integer', value: 1)\n";

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let fixture = Self(std::env::temp_dir().join(format!("gluon-setup-again-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&fixture.0);
        fixture.write("src/meson.build", PROJECT);
        fixture.write("src/meson.options", OPTIONS);
        fixture.write("src/precious", "work");
        fixture
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn meson(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_meson")).current_dir(&self.0).args(args).output().unwrap()
    }

    fn succeeds(&self, args: &[&str]) -> String {
        let output = self.meson(args);
        let text = text(&output);
        assert!(output.status.success(), "{args:?}: {text}");
        text
    }

    fn fails(&self, args: &[&str]) -> String {
        let output = self.meson(args);
        let text = text(&output);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {text}");
        text
    }

    fn holds(&self, path: &str) -> bool {
        self.0.join(path).exists()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn wipe_never_removes_the_source() {
    let f = Fixture::new("source");
    assert!(f.fails(&["setup", "--wipe", "src", "src"]).contains("must not be the same"));
    assert!(f.holds("src/precious") && f.holds("src/meson.build"));

    f.write("all/src/meson.build", PROJECT);
    f.write("all/src/meson.options", OPTIONS);
    f.write("all/meson-private/cmd_line.txt", "{}");
    assert!(f.fails(&["setup", "--wipe", "all", "all/src"]).contains("cannot be a parent of source directory"));
    assert!(f.holds("all/src/meson.build"));

    // The same directory under another name.
    std::os::unix::fs::symlink("src", f.0.join("link")).unwrap();
    assert!(f.fails(&["setup", "--wipe", "link", "src"]).contains("must not be the same"));
    assert!(f.holds("src/precious"));
}

#[test]
fn wipe_leaves_a_directory_that_is_no_build() {
    let f = Fixture::new("other");
    f.write("notes/precious", "work");
    assert!(f.fails(&["setup", "--wipe", "notes", "src"]).contains("does not contain a previous build"));
    assert_eq!(fs::read_to_string(f.0.join("notes/precious")).unwrap(), "work");

    // An empty or a missing directory is as good as a new one.
    fs::create_dir(f.0.join("empty")).unwrap();
    assert!(f.succeeds(&["setup", "--wipe", "empty", "src"]).contains("s is default"));
    assert!(f.succeeds(&["setup", "--wipe", "missing", "src"]).contains("s is default"));
}

#[test]
fn wipe_keeps_the_options() {
    let f = Fixture::new("wipe");
    f.succeeds(&["setup", "build", "src", "-Ds=given", "-Dn=2"]);
    f.succeeds(&["configure", "build", "-Dn=3"]);
    f.write("build/left-over", "");
    f.write("outside/precious", "work");
    std::os::unix::fs::symlink("../outside", f.0.join("build/link")).unwrap();

    assert!(f.succeeds(&["setup", "--wipe", "build", "src"]).contains("s is given and n is 3"));
    assert!(!f.holds("build/left-over") && !f.holds("build/link"));
    assert!(f.holds("outside/precious"));

    // A setup that fails halfway can be wiped again.
    f.write("src/meson.build", "project('q')\nerror('broken')\n");
    assert!(f.fails(&["setup", "--wipe", "build", "src"]).contains("broken"));
    f.write("src/meson.build", PROJECT);
    assert!(f.succeeds(&["setup", "--wipe", "build", "src", "-Dn=4"]).contains("s is given and n is 4"));
    assert!(f.succeeds(&["setup", "--wipe", "build", "src"]).contains("s is given and n is 4"));
}

#[test]
fn setup_in_a_configured_directory_keeps_the_options() {
    let f = Fixture::new("again");
    f.succeeds(&["setup", "build", "src", "-Ds=given"]);
    assert!(f.succeeds(&["setup", "build", "src"]).contains("s is given and n is 1"));
    assert!(f.succeeds(&["setup", "build", "src", "-Dn=2"]).contains("s is given and n is 2"));

    f.write("two/meson.build", "project('two')\nmessage('the other one')\n");
    assert!(f.fails(&["setup", "build", "two"]).contains("is the build directory of"));
    assert!(f.succeeds(&["setup", "build", "src"]).contains("s is given and n is 2"));
}
