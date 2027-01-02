use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct TempDir(PathBuf);
impl Drop for TempDir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

#[test]
fn dependency_reads_pc_without_invoking_pkg_config() {
    let root = TempDir(std::env::temp_dir().join(format!("gluon-pc-reader-{}", std::process::id())));
    let pc = root.0.join("pc"); let src = root.0.join("src"); let bin = root.0.join("bin");
    for dir in [&pc, &src, &bin] { fs::create_dir_all(dir).unwrap(); }
    fs::write(pc.join("root.pc"), "prefix=/opt/example\ncustom=${prefix}/share\nName: root\nDescription: fixture\nVersion: 1.2\nRequires.private: private >= 2\nCflags: -DROOT\nLibs: -lroot\nLibs.private: -lhidden\n").unwrap();
    fs::write(pc.join("private.pc"), "Name: private\nDescription: fixture\nVersion: 2\nCflags: -DPRIVATE\nLibs: -lprivate\n").unwrap();
    fs::write(src.join("meson.build"), "project('pc-reader', 'c')\ns = dependency('root', method: 'pkg-config', static: true, version: ['>=1.0', '<2'])\nassert(s.get_variable(pkgconfig: 'custom') == '/opt/example/share')\nassert(dependency('root', method: 'pkg-config', static: true, version: '>=1.1').found())\nassert(not dependency('root', method: 'pkg-config', static: true, version: '>9', required: false).found())\nassert(s.get_pkgconfig_variable('custom') == '/opt/example/share')\nexecutable('app', 'main.c', dependencies: s)\n").unwrap();
    fs::write(src.join("main.c"), "int main(void) { return 0; }\n").unwrap();
    // Prove both traps are executable and fail before placing them on PATH.
    // Each writes its own sentinel and a diagnostic if Gluon invokes it.
    for name in ["pkg-config", "pkgconf"] {
        let trap = bin.join(name);
        let sentinel = root.0.join(format!("called-{name}"));
        fs::write(&trap, format!("#!/bin/sh\necho 'unexpected {name} invocation' >&2\necho called > '{}'\nexit 97\n", sentinel.display())).unwrap();
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&trap, fs::Permissions::from_mode(0o755)).unwrap(); }
        let control = Command::new(&trap).output().unwrap();
        assert_eq!(control.status.code(), Some(97));
        assert!(String::from_utf8_lossy(&control.stderr).contains("unexpected"));
        assert!(sentinel.is_file());
        fs::remove_file(sentinel).unwrap();
    }
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();
    let build = root.0.join("build");
    let output = Command::new(env!("CARGO_BIN_EXE_meson")).arg("setup").arg(&build).arg(&src)
        .env("PATH", path).env("PKG_CONFIG_PATH", "").env("PKG_CONFIG_LIBDIR", &pc).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    for name in ["pkg-config", "pkgconf"] {
        assert!(!root.0.join(format!("called-{name}")).exists(), "{name} was invoked");
    }
    let manifest = fs::read_to_string(build.join("build.ninja")).unwrap();
    for flag in ["-DROOT", "-DPRIVATE", "-lroot", "-lhidden", "-lprivate"] { assert!(manifest.contains(flag), "{flag}: {manifest}"); }
}
