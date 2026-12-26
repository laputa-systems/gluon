#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn gettext_warns_and_creates_no_targets_without_msgfmt() {
    let fixture = Fixture(std::env::temp_dir().join(format!("gluon-gettext-missing-{}", std::process::id())));
    fs::create_dir(&fixture.0).unwrap();
    let tools = fixture.0.join("tools");
    let source = fixture.0.join("source");
    let build = fixture.0.join("out");
    fs::create_dir(&tools).unwrap();
    fs::create_dir(&source).unwrap();
    // The PATH contains only a setup-time Ninja stand-in, never a real msgfmt.
    let ninja = tools.join("samu");
    fs::write(&ninja, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(ninja, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(source.join("LINGUAS"), "de\n").unwrap();
    fs::write(source.join("de.po"), "synthetic translation input\n").unwrap();
    fs::write(source.join("meson.build"), "project('gettext')\ni18n = import('i18n')\ni18n.gettext('probe')\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_meson"))
        .args(["setup"])
        .arg(&build)
        .arg(&source)
        .env_clear()
        .env("PATH", &tools)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let printed = [output.stdout, output.stderr].concat();
    assert!(String::from_utf8_lossy(&printed).contains("Gettext not found, all translation (po) targets will be ignored."));
    let ninja = fs::read_to_string(build.join("build.ninja")).unwrap();
    assert!(!ninja.contains("probe.mo"));
    assert!(!ninja.contains("probe.pot"));
    assert!(!ninja.contains("probe-update-po"));
}

#[test]
fn gettext_refuses_path_like_locale_and_domain_before_generating_outputs() {
    let fixture = Fixture(std::env::temp_dir().join(format!("gluon-gettext-paths-{}", std::process::id())));
    fs::create_dir(&fixture.0).unwrap();
    let tools = fixture.0.join("tools");
    let source = fixture.0.join("source");
    fs::create_dir(&tools).unwrap();
    fs::create_dir(&source).unwrap();
    for tool in ["samu", "msgfmt"] {
        let path = tools.join(tool);
        fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::write(source.join("de.po"), "synthetic input\n").unwrap();
    let definitions = [
        "i18n.gettext('probe', languages: ['../de'])",
        "i18n.gettext('probe', languages: ['.'])",
        "i18n.gettext('probe', languages: ['..'])",
        "i18n.gettext('probe', languages: [''])",
        "i18n.gettext('probe', languages: ['/de'])",
        "i18n.gettext('../probe', languages: ['de'])",
        "i18n.gettext('probe')",
    ];
    for (index, definition) in definitions.iter().enumerate() {
        fs::write(source.join("LINGUAS"), "../de\n").unwrap();
        fs::write(source.join("meson.build"), format!("project('gettext')\ni18n = import('i18n')\n{definition}\n")).unwrap();
        let build = fixture.0.join(format!("out-{index}"));
        let output = Command::new(env!("CARGO_BIN_EXE_meson"))
            .arg("setup")
            .arg(&build)
            .arg(&source)
            .env_clear()
            .env("PATH", &tools)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{definition}: {output:?}");
        let printed = [output.stdout, output.stderr].concat();
        assert!(String::from_utf8_lossy(&printed).contains("unsupported locale or domain name"), "{definition}: {printed:?}");
        assert!(!build.join("build.ninja").exists(), "{definition} generated a build graph");
        assert!(!source.join("probe.mo").exists());
    }
}
