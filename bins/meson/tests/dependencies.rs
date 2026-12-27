use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Knows the package `foo` if PKG_CONFIG_PATH names its directory.
const PKG_CONFIG: &str = r#"#!/bin/sh
static= what= name= prefix='@PREFIX@'
for arg; do
  case $arg in
    --static) static=yes;;
    --define-variable=prefix=*) prefix=${arg#*=*=};;
    --*) what=$arg;;
    *) name=$arg;;
  esac
done
[ "$name" = foo ] && [ -f "$PKG_CONFIG_PATH/foo.pc" ] || exit 1
case $what in
  --modversion) echo 1.2;;
  --cflags) printf '%s\n' "-I'$prefix/include' -DNAME=\\\"a\\ b\\\"";;
  --libs) echo "-L'$prefix/lib' -lfoo${static:+ -lprivate}";;
  --print-variables) echo prefix; echo data;;
  --variable=prefix) echo "$prefix";;
  --variable=data) echo "$prefix/data";;
esac
"#;
const SUFFIX: &str = if cfg!(target_os = "macos") { "dylib" } else { "so" };

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let project = Self(std::env::temp_dir().join(format!("gluon-dependencies-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&project.0);
        project.write("src/main.c", "int foo(void);\nint main(void) { return foo(); }\n");
        project
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// A package in a directory with a blank in its name. Its shared library
    /// returns 11 and its static ones together 22.
    fn package(&self) -> PathBuf {
        let prefix = self.0.join("some prefix");
        self.write("some prefix/include/foo.h", "#define FROM_HEADER 1\n");
        self.write("some prefix/pc/foo.pc", "");
        self.write("some prefix/shared.c", "int foo(void) { return 11; }\n");
        self.write("some prefix/static.c", "int bar(void);\nint foo(void) { return bar(); }\n");
        self.write("some prefix/private.c", "int bar(void) { return 22; }\n");
        self.write("pkg-config", &PKG_CONFIG.replace("@PREFIX@", prefix.to_str().unwrap()));
        fs::set_permissions(self.0.join("pkg-config"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir_all(prefix.join("lib")).unwrap();
        let run = |program: &str, args: &[&str]| {
            assert!(Command::new(program).args(args).current_dir(&prefix).status().unwrap().success(), "{program} {args:?}");
        };
        let shared = format!("lib/libfoo.{SUFFIX}");
        let name = if cfg!(target_os = "macos") { "-Wl,-install_name,@rpath/libfoo.dylib" } else { "-Wl,-soname,libfoo.so" };
        run("cc", &["-shared", "-fPIC", name, "shared.c", "-o", &shared]);
        run("cc", &["-c", "static.c", "private.c"]);
        run("ar", &["rcs", "lib/libfoo.a", "static.o"]);
        run("ar", &["rcs", "lib/libprivate.a", "private.o"]);
        prefix
    }

    fn setup(&self, build: &str, options: &[&str]) -> Output {
        self.write("src/meson.build", build);
        let _ = fs::remove_dir_all(self.0.join("build"));
        Command::new(env!("CARGO_BIN_EXE_meson"))
            .current_dir(&self.0)
            .env("PKG_CONFIG", self.0.join("pkg-config"))
            .env_remove("PKG_CONFIG_PATH")
            .args(["setup", "build", "src"])
            .args(options)
            .output()
            .unwrap()
    }

    fn succeeds(&self, build: &str, options: &[&str]) -> String {
        let output = self.setup(build, options);
        let text = text(&output);
        assert!(output.status.success(), "{options:?}: {text}");
        text
    }

    /// The exit status of a program, built with the project and run where it is.
    fn builds_and_runs(&self, program: &str) -> Option<i32> {
        let output = Command::new("ninja").arg("-C").arg(self.0.join("build")).output().unwrap();
        assert!(output.status.success(), "{}", text(&output));
        Command::new(self.0.join("build").join(program)).status().unwrap().code()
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

fn package_path(prefix: &Path) -> String {
    format!("-Dpkg_config_path={}/pc", prefix.display())
}

#[test]
fn a_package_is_found_and_its_flags_keep_their_words() {
    let p = Project::new("flags");
    let path = package_path(&p.package());
    let build = "project('p', 'c')\nfoo = dependency('foo')\nexecutable('main', 'main.c', dependencies: foo)\n";
    p.write("src/main.c", "#include <foo.h>\nint foo(void);\nint main(void) { return sizeof(NAME) == 4 && FROM_HEADER ? foo() : 1; }\n");
    p.succeeds(build, &[&path]);
    // The program finds the library again without any help.
    assert_eq!(p.builds_and_runs("main"), Some(11));
    assert!(text(&p.setup(build, &[])).contains("Dependency 'foo' not found"));
}

#[test]
fn static_takes_the_static_libraries() {
    let p = Project::new("static");
    let path = package_path(&p.package());
    let build = |arguments: &str| format!("project('p', 'c')\nexecutable('main', 'main.c', dependencies: dependency('foo'{arguments}))\n");
    p.succeeds(&build(", static: true"), &[&path]);
    assert_eq!(p.builds_and_runs("main"), Some(22));
    p.succeeds(&build(""), &[&path, "-Dprefer_static=true"]);
    assert_eq!(p.builds_and_runs("main"), Some(22));
    p.succeeds(&build(", static: false"), &[&path, "-Dprefer_static=true"]);
    assert_eq!(p.builds_and_runs("main"), Some(11));

    // One lookup does not decide for the next.
    p.succeeds("project('p', 'c')\na = dependency('foo', static: true)\nexecutable('main', 'main.c', dependencies: dependency('foo'))\n", &[&path]);
    assert_eq!(p.builds_and_runs("main"), Some(11));
}

#[test]
fn methods_and_variables() {
    let p = Project::new("variables");
    let prefix = p.package();
    let path = package_path(&prefix);
    let output = p.succeeds(
        "project('p', 'c')\nfoo = dependency('foo')\nmessage('<' + foo.get_variable('data') + '>')\nmessage('<' + foo.get_variable(pkgconfig: 'data', pkgconfig_define: ['prefix', '/else']) + '>')\nmessage('<' + foo.get_variable(pkgconfig: 'none', default_value: 'default') + '>')\nmessage('config tool:', dependency('foo', method: 'config-tool', required: false).found())\nmessage('frameworks:', dependency('appleframeworks', modules: 'Foundation', required: false).found())\n",
        &[&path],
    );
    for line in [format!("<{}/data>", prefix.display()), "</else/data>".into(), "<default>".into(), "config tool: false".into(), format!("frameworks: {}", cfg!(target_os = "macos"))] {
        assert!(output.contains(&line), "{line}: {output}");
    }
    let output = p.setup("project('p', 'c')\ndependency('foo', method: 'magic', required: false)\n", &[&path]);
    assert!(!output.status.success() && text(&output).contains("must be one of auto, builtin"), "{}", text(&output));
}

#[test]
fn programs_run_where_they_were_built() {
    let p = Project::new("run");
    let dirs = format!("'{}/lib'", p.package().display());
    p.write("src/helper.c", "int foo(void);\nint helper(void) { return foo() + 1; }\n");
    p.write("src/nested.c", "int helper(void);\nint main(void) { return helper(); }\n");
    p.succeeds(&format!("project('p', 'c')\nfoo = meson.get_compiler('c').find_library('foo', dirs: {dirs})\nhelper = static_library('helper', 'helper.c', dependencies: foo)\nexecutable('main', 'nested.c', link_with: helper)\n"), &[]);
    assert_eq!(p.builds_and_runs("main"), Some(12));

    p.write("src/lib/own.c", "int foo(void) { return 33; }\n");
    p.write("src/lib/meson.build", "own = shared_library('own', 'own.c')\n");
    p.succeeds("project('p', 'c')\nsubdir('lib')\nexecutable('main', 'main.c', link_with: own)\n", &[]);
    assert_eq!(p.builds_and_runs("main"), Some(33));
}

#[test]
fn names_can_hold_blanks() {
    let p = Project::new("blank $names");
    p.write("src/a dir/in put.txt", "#define VALUE 5\n");
    p.write("src/a dir/listed", "");
    p.write("src/a dir/make.sh", "cp \"$1\" \"$2\" && echo 'gen\\ erated.h: ../src/a\\ dir/listed' > \"$3\"\n");
    p.write("src/a dir/li b.c", "int part(void) { return 2; }\n");
    p.write("src/a dir/sh.c", "int other(void) { return 3; }\n");
    p.write("src/a dir/ma in.c", "#include \"gen erated.h\"\nint part(void);\nint other(void);\nint main(void) { return VALUE * 10 + part() + other(); }\n");
    p.write("src/a dir/meson.build", "part = static_library('pa rt', 'li b.c')\nother = shared_library('oth er', 'sh.c')\n");
    let build = "project('p', 'c')\nsubdir('a dir')\nheader = custom_target('h', input: 'a dir/in put.txt', output: 'gen erated.h', depfile: 'gen erated.d', command: ['sh', files('a dir/make.sh'), '@INPUT@', '@OUTPUT@', '@DEPFILE@'])\nexecutable('ma in', 'a dir/ma in.c', header, link_with: [part, other])\n";
    p.succeeds(build, &[]);
    assert_eq!(p.builds_and_runs("ma in"), Some(55));
    // A changed header is noticed through the depfile of the compiler.
    let ninja = |args: &[&str]| {
        let output = Command::new("ninja").arg("-C").arg(p.0.join("build")).args(args).output().unwrap();
        text(&output)
    };
    assert!(ninja(&["-n"]).contains("no work to do"), "{}", ninja(&["-n", "-d", "explain"]));
    p.write("src/a dir/in put.txt", "#define VALUE 6\n");
    let changed = fs::File::options().write(true).open(p.0.join("src/a dir/in put.txt")).unwrap();
    changed.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(2)).unwrap();
    assert_eq!(p.builds_and_runs("ma in"), Some(65));
}
