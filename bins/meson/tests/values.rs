use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-values-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn setup(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_meson"))
            .arg("setup")
            .arg(self.0.join("build"))
            .arg(self.0.join("src"))
            .output()
            .unwrap()
    }

    /// Set the project up. Its `assert` calls hold what Meson 1.12.1 answers.
    fn check(&self, build: &str) {
        self.write("src/meson.build", &format!("project('values')\n{build}"));
        let output = self.setup();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn refuses(&self, statement: &str, message: &str) {
        self.write("src/meson.build", &format!("project('values')\n{statement}\n"));
        let output = self.setup();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.status.success(), "{statement}: {text}");
        assert!(text.contains(message), "{statement}: {text}");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn joined_paths_have_one_separator() {
    Project::new("join").check(
        r#"
empty = ''
assert(empty / 'c' == 'c')
assert('/' / 'c' == '/c')
assert('a/' / 'b' == 'a/b')
assert('a' / '' == 'a/')
assert('a' / '/b' == '/b')
assert('a\\b' / 'c' == 'a/b/c')
assert(join_paths(empty, 'c') == 'c')
assert(join_paths(['a', '', 'b']) == 'a/b')
"#,
    );
}

#[test]
fn whole_numbers_round_down_and_do_not_wrap() {
    let project = Project::new("numbers");
    project.check(
        r#"
assert(-7 / 2 == -4 and 7 / -2 == -4 and -7 / -2 == 3 and -6 / 3 == -2)
assert((-9223372036854775807 - 1) % -1 == 0)
assert(-7 % 2 == 1 and 7 % -2 == -1 and -7 % -2 == -1 and -6 % 3 == 0)
assert((-5).to_string(fill: 4) == '-005')
assert(255.to_string(format: 'hex') == '0xff')
assert((-5).to_string(fill: 8, format: 'bin') == '-0b00101')
assert(8.to_string(format: 'oct') == '0o10')
"#,
    );
    for statement in ["x = 9223372036854775807 + 1", "x = 9223372036854775807 * 2", "x = -9223372036854775807 - 2", "x = (-9223372036854775807 - 1) / -1"] {
        project.refuses(statement, "does not fit in 64 bits");
    }
}

#[test]
fn text_keeps_its_characters() {
    let project = Project::new("text");
    project.check(
        r#"
name = 'x'
assert(f'a\tb\n@name@ @@' == 'a' + '\t' + 'b' + '\n' + 'x @@')
assert('\101\0601' == 'A01')
assert('@@0@@'.format('x') == '@x@')
assert('a@@b'.format() == 'a@@b')
assert('é\r\nb\rc\n'.splitlines() == ['é', 'b', 'c'])
assert('aé'[-1] == 'é')
assert('@0@'.format({'a': 'b', 'c': [1, 'd']}) == '{\'a\' : \'b\', \'c\' : [1, \'d\']}')
"#,
    );
    project.refuses("x = '@1@'.format('a')", "@1@ out of range");
    project.refuses("x = '\\N{BULLET}'", "by name are not supported");
    project.refuses("x = 'a'.split('')", "must not be an empty string");
}

#[test]
fn dictionaries_and_files_compare_by_what_they_hold() {
    let project = Project::new("compare");
    project.write("src/main.c", "");
    project.write("src/sub/main.c", "");
    project.check(
        r#"
entries = {'b': 1, 'a': 2}
assert(entries == {'a': 2, 'b': 1})
assert(entries.keys() == ['a', 'b'] and entries.values() == [2, 1])
order = []
foreach key, value : entries
  order += key
endforeach
assert(order == ['b', 'a'])
assert(files('main.c') != files('sub/main.c'))
"#,
    );
    project.refuses("x = {'a': 1, 'a': 2}", "Duplicate dictionary key: a");
}

#[test]
fn the_parts_of_a_path_are_those_of_its_text() {
    let project = Project::new("fs");
    project.write("src/VERSION", "1.2\r\n\n");
    project.write("src/sub/a.b.c", "");
    project.write(
        "src/sub/meson.build",
        "file = files('a.b.c')\nassert(fs.parent(file) == 'sub')\nassert(fs.replace_suffix(file, '.o') == 'sub/a.b.o')\nassert(fs.is_samepath(file, 'a.b.c') and fs.size(file) == 0)\n",
    );
    project.check(
        r#"
fs = import('fs')
subdir('sub')
assert(fs.parent('a/') == 'a' and fs.name('a/') == '')
assert(fs.parent('a//b') == 'a' and fs.parent('/b') == '/' and fs.parent('b') == '.')
assert(fs.suffix('.bashrc') == '' and fs.stem('.a.b') == '.a')
assert(fs.replace_suffix('x/.bashrc', '.o') == 'x/.bashrc.o')
assert(fs.read('VERSION') == '1.2\n\n')
assert(fs.relative_to('sub/../a', 'sub') == '../a')
assert(not fs.is_samepath('none', 'none'))
assert(fs.exists('~/'))
"#,
    );
    project.refuses("import('fs').replace_suffix('a.c', 'o')", "invalid suffix 'o'");
}
