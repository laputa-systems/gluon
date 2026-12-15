#![cfg(unix)]

#[cfg(target_os = "linux")]
use std::ffi::OsString;
use std::fs;
#[cfg(target_os = "linux")]
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "gluon-tool-lookup-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn script(path: &Path, text: &str, mode: u32) {
    fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn meson_resolves_ninja_and_python_without_which() {
    let fixture = Fixture::new();
    let source = fixture.0.join("source");
    // Darwin filesystems may reject raw non-UTF-8 names. Linux exercises
    // a real directory with those bytes; every target retains a first entry.
    #[cfg(target_os = "linux")]
    let first = fixture.0.join(OsString::from_vec(b"first-\xff".to_vec()));
    #[cfg(not(target_os = "linux"))]
    let first = fixture.0.join("first");
    let second = fixture.0.join("second");
    let third = fixture.0.join("third");
    for dir in [&source, &first, &second, &third] {
        fs::create_dir(dir).unwrap();
        assert!(!dir.join("which").exists());
    }
    fs::create_dir(first.join("ninja")).unwrap();
    script(&second.join("ninja"), "exit 97", 0o644);
    script(&second.join("samu"), "exit 0", 0o755);
    script(&third.join("samu"), "exit 0", 0o755);

    script(&first.join("python3"), "exit 97", 0o644);
    let interpreter = second.join("python-real");
    script(&interpreter, "printf 'Python 3.15\\n'", 0o755);
    symlink("python-real", second.join("python3")).unwrap();
    script(&third.join("python3"), "exit 96", 0o755);
    let expected = second.join("python3");
    fs::write(source.join("meson.build"), format!(
        "project('lookup')\npy = import('python')\nmessage('PATH_RESULT=' + py.find_installation().full_path())\nmessage('EXPLICIT_RESULT=' + py.find_installation('{}').full_path())\n",
        interpreter.display()
    )).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_meson"))
        .current_dir(&fixture.0)
        .args(["setup", "out", "source"])
        .env_clear()
        .env("PATH", std::env::join_paths([first, second, third]).unwrap())
        .output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stderr.contains("Found ninja at: samu"), "{stderr}");
    let messages = format!("{stdout}\n{stderr}");
    assert!(messages.contains(&format!("PATH_RESULT={}", expected.display())), "{messages}");
    assert!(messages.contains(&format!("EXPLICIT_RESULT={}", interpreter.display())), "{messages}");
}
