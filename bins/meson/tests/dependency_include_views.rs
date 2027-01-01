use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn split_pkgconfig_include_views_compile_and_check_correctly() {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let path = std::env::temp_dir().join(format!("gluon-split-pkgconfig-{}-{nonce}", std::process::id()));
    fs::create_dir(&path).unwrap();
    // Only clean up a directory we successfully created.
    let root = TempDir(path);
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/differential/fixtures/meson/dependency-include-type");
    let build = root.0.join("build");
    let path = std::env::join_paths(std::iter::once(source.join("bin"))
        .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();

    // Exercise the real split provider spelling deterministically, regardless
    // of the installed pkgconf version. The paired reference fixture uses
    // attached spelling because pinned upstream orphans split -I on conversion.
    let flags = success(Command::new("pkg-config").args(["--cflags", "glu70-split"])
        .env("PATH", &path).env("GLUON_TEST_PKGCONFIG_SPLIT", "1").output().unwrap());
    assert_eq!(flags.split_whitespace().filter(|arg| *arg == "-isystem").count(), 2, "{flags}");
    success(Command::new(env!("CARGO_BIN_EXE_meson")).arg("setup").arg(&build).arg(&source)
        .env("PATH", &path).env("PKG_CONFIG_PATH", source.join("pc"))
        .env("PKG_CONFIG_LIBDIR", source.join("pc")).output().unwrap());
    success(Command::new("ninja").arg("-C").arg(&build).output().unwrap());
    // The same full checker runs all 26 targets' positive/negative controls,
    // actual warning diagnostics, header choice, metadata and include argv.
    success(Command::new("python3").arg(source.join("check.py")).arg(&build).output().unwrap());
}
