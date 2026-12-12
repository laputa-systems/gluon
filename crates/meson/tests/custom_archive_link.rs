use std::path::PathBuf;
use std::process::Command;

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        // Best-effort cleanup must not mask a failed assertion.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn custom_archive_link_with_subdir_and_nested_static_library() {
    let temp_dir = TempDir(std::env::temp_dir().join(format!(
        "gluon-custom-archive-{}",
        std::process::id()
    )));
    match std::fs::remove_dir_all(&temp_dir.0) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("remove stale test directory: {error}"),
    }
    let dir = &temp_dir.0;
    std::fs::create_dir_all(dir.join("archive")).unwrap();
    std::fs::create_dir_all(dir.join("direct")).unwrap();
    std::fs::write(dir.join("archive/base.c"), "int base(void) { return 41; }\n").unwrap();
    std::fs::write(dir.join("archive/extra.c"), "int extra(void) { return 1; }\n").unwrap();
    std::fs::write(dir.join("direct/direct.c"), "int direct(void) { return 7; }\n").unwrap();
    std::fs::write(dir.join("wrapper.c"), "int base(void); int extra(void); int wrapped(void) { return base() + extra(); }\n").unwrap();
    std::fs::write(dir.join("main.c"), "int wrapped(void); int direct(void); int main(void) { return wrapped() == 42 && direct() == 7 ? 0 : 1; }\n").unwrap();
    std::fs::write(
        dir.join("meson.build"),
        "project('custom archive', 'c')\nsubdir('archive')\nbase_dep = declare_dependency(link_with: archive[0])\nwrapper = static_library('wrapper', 'wrapper.c', dependencies: base_dep)\nsubdir('direct')\nexecutable('app', 'main.c', link_with: [wrapper, direct, archive[0], archive[1]])\n",
    ).unwrap();
    std::fs::write(
        dir.join("direct/meson.build"),
        "direct = custom_target('direct', input: 'direct.c', output: 'libdirect.a', command: ['sh', '-c', 'cc -c \"$1\" -o \"$2.o\" && ar rcs \"$2\" \"$2.o\"', 'sh', '@INPUT@', '@OUTPUT@'])\n",
    ).unwrap();
    std::fs::write(
        dir.join("archive/meson.build"),
        "archive = custom_target('archive', input: ['base.c', 'extra.c'], output: ['libbase.a', 'libextra.a', 'archive.stamp'], command: ['sh', '-c', 'cc -c \"$1\" -o \"$2.o\" && cc -c \"$3\" -o \"$4.o\" && ar rcs \"$2\" \"$2.o\" && ar rcs \"$4\" \"$4.o\" && touch \"$5\"', 'sh', '@INPUT0@', '@OUTPUT0@', '@INPUT1@', '@OUTPUT1@', '@OUTPUT2@'])\n",
    ).unwrap();

    let setup = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "setup_child", "--nocapture"])
        .env("GLUON_TEST_SOURCE", &dir)
        .output().unwrap();
    assert!(setup.status.success(), "{}", String::from_utf8_lossy(&setup.stderr));
    let ninja = "ninja";
    let build = dir.join("build");
    let manifest = std::fs::read_to_string(build.join("build.ninja")).unwrap();
    assert!(manifest.contains("archive/libbase.a"), "missing custom archive in Ninja manifest:\n{manifest}");
    assert!(manifest.contains("archive/libextra.a"), "missing second indexed archive in Ninja manifest:\n{manifest}");
    assert!(manifest.contains("archive/archive.stamp"), "missing indexed custom target output dependency:\n{manifest}");
    assert!(manifest.contains("direct/libdirect.a"), "missing full custom target output in Ninja manifest:\n{manifest}");
    let app_edge = manifest.lines().find(|line| line.starts_with("build app:")).unwrap();
    assert!(app_edge.contains("archive/libbase.a"), "custom archive is not a Ninja dependency: {app_edge}");
    assert!(app_edge.contains("archive/libextra.a"), "second indexed archive is not a Ninja dependency: {app_edge}");
    assert!(app_edge.contains("direct/libdirect.a"), "full custom target is not a Ninja dependency: {app_edge}");
    let output = Command::new(ninja).arg("-C").arg(&build).output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(Command::new(build.join("app")).status().unwrap().success());
}

#[test]
fn setup_child() {
    if let Some(dir) = std::env::var_os("GLUON_TEST_SOURCE") {
        let dir = PathBuf::from(dir);
        if let Some(executable) = std::env::var_os("GLUON_TEST_MESON") {
            let build_dir = dir.join("build");
            let build_dir = build_dir.to_string_lossy().into_owned();
            let source_dir = dir.to_string_lossy().into_owned();
            let status = Command::new(executable)
                .args(["setup", &build_dir, &source_dir])
                .status()
                .unwrap();
            assert!(status.success(), "Meson setup failed: {status}");
        } else {
            let code = meson::Cli::parse_args_from(vec![
                "meson".into(), "setup".into(), dir.join("build").to_string_lossy().into_owned(),
                dir.to_string_lossy().into_owned(),
            ]).run();
            assert_eq!(code, 0);
        }
    }
}
