use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Another processor of the same system, which has no compiler here.
fn foreign_host() -> String {
    let system = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    format!("[host_machine]\nsystem = '{system}'\ncpu_family = 's390x'\ncpu = 'z15'\nendian = 'big'\n")
}

struct Project(PathBuf);

impl Project {
    fn new(name: &str, build: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-machine-files-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project.write("src/meson.build", build);
        project.write("src/main.c", "int main(void) { return 0; }\n");
        project.write("src/meson.options", "option('text', type: 'string', value: 'default')\noption('number', type: 'integer', value: 1)\n");
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn script(&self, path: &str, content: &str) {
        self.write(path, content);
        fs::set_permissions(self.0.join(path), fs::Permissions::from_mode(0o755)).unwrap();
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

    fn ninja_file(&self) -> String {
        fs::read_to_string(self.0.join("build/build.ninja")).unwrap()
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
fn a_machine_file_must_be_there_and_be_right() {
    let p = Project::new("missing", "project('p')\n");
    assert!(p.fails(&["setup", "build", "src", "--native-file", "nope.ini"]).contains("Cannot find specified native file: nope.ini"));
    assert!(p.fails(&["setup", "build", "src", "--cross-file=nope.ini"]).contains("Cannot find specified cross file: nope.ini"));
    p.write("bad.ini", "[binaries]\nc = gcc\n");
    assert!(p.fails(&["setup", "build", "src", "--native-file", "bad.ini"]).contains("undefined constant 'gcc'"));

    // A wipe must not take away what the next setup needs.
    p.write("good.ini", "[project options]\ntext = 'x'\n");
    p.succeeds(&["setup", "build", "src", "--native-file", "good.ini"]);
    fs::rename(p.0.join("good.ini"), p.0.join("build/good.ini")).unwrap();
    assert!(p.fails(&["setup", "--wipe", "build", "src"]).contains("Cannot find specified native file"));
    assert!(p.fails(&["setup", "--wipe", "build", "src", "--native-file", "build/good.ini"]).contains("so a wipe would delete it"));
    assert!(p.0.join("build/good.ini").exists() && p.0.join("build/build.ninja").exists());
}

#[test]
fn values_are_typed_and_later_files_win() {
    let p = Project::new("values", "project('p')\nmessage('<', get_option('text'), get_option('number'), get_option('bindir'), get_option('warning_level'), '>')\nmessage('<', meson.get_external_property('list'), meson.get_external_property('text'), meson.get_external_property('none', 'fallback'), meson.has_external_property('flag'), '>')\n");
    p.write("one.ini", "[constants]\nroot = '/opt' / 'tools'\n[project options]\ntext = '007'\nnumber = 3\n[built-in options]\nbindir = root / 'bin'\nwarning_level = '2'\n[properties]\ntext = 'one'\nflag = true\nlist = ['a, b',\n  'c' + 'd']\n");
    p.write("two.ini", "[built-in options]\nwarning_level = '3'\n[properties]\ntext = root\n[constants]\nroot = '@DIRNAME@'\n");
    let expected = ["< 007 3 /opt/tools/bin 2 >", "< ['a, b', 'cd'] one fallback true >"];
    let one = p.succeeds(&["setup", "build", "src", "--native-file", "one.ini"]);
    assert!(expected.iter().all(|line| one.contains(line)), "{one}");
    assert!(p.succeeds(&["setup", "build", "src", "-Dtext=given"]).contains("< given 3 /opt/tools/bin 2 >"));

    // Both files stay in use, and their constants are common to them.
    let both = p.succeeds(&["setup", "other", "src", "--native-file", "one.ini", "--native-file", "two.ini"]);
    let here = fs::canonicalize(&p.0).unwrap();
    for text in [both, p.succeeds(&["configure", "other"]), p.succeeds(&["setup", "--wipe", "other", "src"])] {
        assert!(text.contains(&format!("< 007 3 {}/bin 3 >", here.display())) || text.contains(&format!("< 007 3 {}/bin 3 >", p.0.display())), "{text}");
    }
    p.write("bad.ini", "[project options]\ntxet = 'x'\n");
    assert!(p.fails(&["setup", "third", "src", "--native-file", "bad.ini"]).contains("Unknown option: \"txet\""));
}

#[test]
fn the_named_programs_are_used() {
    let p = Project::new(
        "programs",
        "project('p', 'c')\ncc = meson.get_compiler('c')\nmessage('<', cc.get_define('FROM_WRAPPER'), '>')\nfoo = find_program('foo')\nmessage('<', foo.version(), find_program('foo', version: '>4', required: false).found(), find_program('cat', required: false).found(), '>')\nstatic_library('l', 'main.c')\n",
    );
    p.script("tools/wrapper", "#!/bin/sh\nexec cc -DFROM_WRAPPER=yes \"$@\"\n");
    p.script("tools/foo-3", "#!/bin/sh\necho foo 3.4\n");
    p.script("tools/archiver", "#!/bin/sh\nexec ar \"$@\"\n");
    p.write("tools/native.ini", "[constants]\ntools = '@DIRNAME@'\n[binaries]\nc = [tools / 'wrapper', '-DSECOND_WORD']\nfoo = tools / 'foo-3'\ncat = 'no-such-program'\nar = tools / 'archiver'\n");
    let output = p.succeeds(&["setup", "build", "src", "--native-file", "tools/native.ini"]);
    assert!(output.contains("< yes >") && output.contains("< 3.4 false false >"), "{output}");
    let ninja = p.ninja_file();
    assert!(ninja.contains("tools/wrapper -DSECOND_WORD") && ninja.contains("tools/archiver"), "{ninja}");

    p.write("bad.ini", "[binaries]\nc = 'no-such-compiler'\n");
    assert!(p.fails(&["setup", "other", "src", "--native-file", "bad.ini"]).contains("does not run: no-such-compiler"));
}

#[test]
fn a_cross_file_describes_the_host() {
    let p = Project::new("cross", "project('p', 'c')\nmessage('<', meson.is_cross_build(), host_machine.cpu_family(), host_machine.endian(), build_machine.cpu_family() == host_machine.cpu_family(), meson.can_run_host_binaries(), meson.get_cross_property('p', 'none'), '>')\n");
    p.write("cross.ini", &foreign_host());
    assert!(p.fails(&["setup", "build", "src", "--cross-file", "cross.ini"]).contains("'c' compiler binary not defined in cross file"));

    p.write("cross.ini", &format!("{}[binaries]\nc = 'cc'\n[properties]\np = 'q'\n", foreign_host()));
    let output = p.succeeds(&["setup", "build", "src", "--cross-file", "cross.ini"]);
    assert!(output.contains("< true s390x big false false q >"), "{output}");
    assert!(p.succeeds(&["setup", "plain", "src"]).contains("true true none >"));

    // What would come out wrong is refused.
    for (code, message) in [
        ("executable('e', 'main.c', native: true)", "is for the build machine"),
        ("e = executable('e', 'main.c')\ncustom_target('t', output: 'o', command: [e])", "it is made for another machine"),
        ("e = executable('e', 'main.c')\ngenerator(e, output: 'o')", "it is made for another machine"),
        ("meson.get_compiler('c').run('int main(void) { return 0; }')", "Can not run test applications"),
    ] {
        p.write("src/meson.build", &format!("project('p', 'c')\n{code}\n"));
        assert!(p.fails(&["setup", "refused", "src", "--cross-file", "cross.ini"]).contains(message), "{code}");
    }
    p.write("other.ini", &foreign_host().replace("system = '", "system = 'other-"));
    assert!(p.fails(&["setup", "refused", "src", "--cross-file", "other.ini"]).contains("only another processor is supported"));
}

#[test]
fn a_size_is_found_without_running_a_program() {
    let p = Project::new("sizes", "project('p', 'c')\ncc = meson.get_compiler('c')\nmessage('<', cc.sizeof('short'), cc.sizeof('no_such_type'), cc.alignment('char'), cc.compute_int('5 - 5000'), cc.compute_int('3 * 5000'), '>')\n");
    // The linker's result can't be started, as with a compiler for another processor.
    p.script("tools/cc", "#!/bin/sh\nout=\nlast=\nfor word; do [ \"$last\" = -o ] && out=$word; last=$word; done\ncc \"$@\" || exit 1\ncase $out in *.exe) printf broken > \"$out\"; chmod -x \"$out\";; esac\n");
    p.write("cross.ini", &format!("{}[binaries]\nc = '@DIRNAME@/tools/cc'\n", foreign_host()));
    let output = p.succeeds(&["setup", "build", "src", "--cross-file", "cross.ini"]);
    assert!(output.contains("< 2 -1 1 -4995 15000 >"), "{output}");
}
