use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ninja"))
        .arg("-j1")
        .args(args)
        .env_remove("NINJA_STATUS")
        .current_dir(dir)
        .output()
        .unwrap()
}

fn build(dir: &Path, args: &[&str]) {
    let output = run(dir, args);
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn scratch(name: &str) -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir =
        std::env::temp_dir().join(format!("gluon-{name}-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir
}

fn write_source(path: &Path, contents: &str, seconds: u64) {
    fs::write(path, contents).unwrap();
    File::open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)))
        .unwrap();
}

#[test]
fn keep_going_blocks_failed_edge_dependents() {
    for limit in ["0", "2"] {
        let dir = scratch("failed-dependency");
        fs::write(
            dir.join("build.ninja"),
            "rule fail\n  command = printf partial > bad; exit 1\nrule copy\n  command = cp $in $out\nrule good\n  command = printf good > $out\nbuild bad: fail\nbuild consumed: copy bad\nbuild alias: phony bad\nbuild transitive: copy alias\nbuild good: good\ndefault consumed transitive good\n",
        )
        .unwrap();
        let result = run(&dir, &["-j2", "-k", limit]);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert_eq!(fs::read_to_string(dir.join("bad")).unwrap(), "partial");
        assert_eq!(fs::read_to_string(dir.join("good")).unwrap(), "good");
        assert!(!dir.join("consumed").exists(), "{result:?}");
        assert!(!dir.join("transitive").exists(), "{result:?}");
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn failed_dyndep_producer_does_not_block_independent_dyndep() {
    let dir = scratch("failed-dyndep");
    fs::write(
        dir.join("build.ninja"),
        "rule fail\n  command = printf partial > $out; exit 1\nrule copy\n  command = cp $in $out\nrule touch\n  command = touch $out\nbuild bad.dd: fail\nbuild blocked: touch || bad.dd\n  dyndep = bad.dd\nbuild good.dd: copy template.dd\nbuild good: touch || good.dd\n  dyndep = good.dd\ndefault blocked good\n",
    )
    .unwrap();
    fs::write(dir.join("template.dd"), "ninja_dyndep_version = 1\nbuild good: dyndep\n").unwrap();
    let result = run(&dir, &["-j2", "-k", "0"]);
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert!(!dir.join("blocked").exists(), "{result:?}");
    assert!(dir.join("good").is_file(), "{result:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clean_edge_does_not_hold_the_only_jobserver_token() {
    let dir = scratch("jobserver");
    let fifo = dir.join("fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    fs::write(
        dir.join("build.ninja"),
        "rule copy\n  command = cp $in $out\nbuild clean.o: copy clean.c\nbuild dirty.o: copy dirty.c\n",
    )
    .unwrap();
    fs::write(dir.join("clean.c"), "already built").unwrap();
    fs::write(dir.join("dirty.c"), "needs building").unwrap();
    build(&dir, &["clean.o"]);

    let output = Command::new(env!("CARGO_BIN_EXE_ninja"))
        .args(["clean.o", "dirty.o"])
        .current_dir(&dir)
        .env("MAKEFLAGS", format!("--jobserver-auth=fifo:{}", fifo.display()))
        .env_remove("NINJA_STATUS")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("cp clean.c clean.o"));
    assert_eq!(fs::read_to_string(dir.join("dirty.o")).unwrap(), "needs building");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn recorded_header_changes_rebuild_the_output() {
    let dir = scratch("depfile-header");
    fs::write(
        dir.join("build.ninja"),
        "rule copy\n  command = cp -p header out && printf 'out: header\\n' > out.d\n  depfile = out.d\n  deps = gcc\nbuild out: copy\n",
    )
    .unwrap();
    write_source(&dir.join("header"), "first", 1_700_000_000);
    build(&dir, &[]);
    assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "first");
    let idle = run(&dir, &[]);
    assert!(idle.status.success(), "{idle:?}");
    assert_eq!(idle.stdout, b"ninja: no work to do.\n");

    write_source(&dir.join("header"), "second", 1_700_000_001);
    build(&dir, &[]);
    assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "second");
    let idle = run(&dir, &[]);
    assert!(idle.status.success(), "{idle:?}");
    assert_eq!(idle.stdout, b"ninja: no work to do.\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gcc_depfile_preserves_utf8_and_escaped_hash_headers() {
    let dir = scratch("depfile-utf8-hash");
    fs::write(
        dir.join("build.ninja"),
        "rule compile\n  command = cc -MMD -MF app.d app.c -o app\n  depfile = app.d\n  deps = gcc\nbuild app: compile app.c\n",
    )
    .unwrap();
    fs::write(
        dir.join("app.c"),
        "#include \"café.h\"\n#include \"name#part.h\"\nint main(void) { return A + B; }\n",
    )
    .unwrap();
    write_source(&dir.join("café.h"), "#define A 1\n", 1_700_000_000);
    write_source(&dir.join("name#part.h"), "#define B 2\n", 1_700_000_000);
    build(&dir, &[]);
    assert_eq!(Command::new(dir.join("app")).status().unwrap().code(), Some(3));
    let idle = run(&dir, &[]);
    assert!(idle.status.success(), "{idle:?}");
    assert_eq!(idle.stdout, b"ninja: no work to do.\n");

    for (header, definition, expected) in [
        ("café.h", "#define A 4\n", 6),
        ("name#part.h", "#define B 5\n", 9),
    ] {
        let newer = fs::metadata(dir.join("app"))
            .unwrap()
            .modified()
            .unwrap()
            + Duration::from_millis(2);
        fs::write(dir.join(header), definition).unwrap();
        File::open(dir.join(header))
            .unwrap()
            .set_times(FileTimes::new().set_modified(newer))
            .unwrap();
        // The next command must start in a later tick of the file clock.
        let delay = newer.duration_since(SystemTime::now()).unwrap_or_default();
        std::thread::sleep(delay + Duration::from_millis(20));
        build(&dir, &[]);
        assert_eq!(Command::new(dir.join("app")).status().unwrap().code(), Some(expected));
        let idle = run(&dir, &[]);
        assert!(idle.status.success(), "{idle:?}");
        assert_eq!(idle.stdout, b"ninja: no work to do.\n");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_dependency_record_rebuilds_the_output() {
    for missing in ["absent", "truncated", "other-output"] {
        let dir = scratch("missing-dependency-record");
        fs::write(
            dir.join("build.ninja"),
            "rule compile\n  command = cc -MMD -MF app.d app.c -o app\n  depfile = app.d\n  deps = gcc\nrule other\n  command = touch other; printf 'other: app.c\\n' > other.d\n  depfile = other.d\n  deps = gcc\nbuild other: other\nbuild app: compile app.c\ndefault app\n",
        )
        .unwrap();
        fs::write(dir.join("app.c"), "#include \"value.h\"\nint main(void) { return VALUE; }\n").unwrap();
        fs::write(dir.join("value.h"), "#define VALUE 0\n").unwrap();
        build(&dir, &["other"]);
        let other_log = fs::read(dir.join(".ninja_deps")).unwrap();
        build(&dir, &[]);
        assert_eq!(Command::new(dir.join("app")).status().unwrap().code(), Some(0));
        let idle = run(&dir, &[]);
        assert!(idle.status.success(), "{idle:?}");
        assert_eq!(idle.stdout, b"ninja: no work to do.\n");
        let complete_log = fs::read(dir.join(".ninja_deps")).unwrap();
        match missing {
            "absent" => fs::remove_file(dir.join(".ninja_deps")).unwrap(),
            "truncated" => fs::write(dir.join(".ninja_deps"), &complete_log[..complete_log.len() - 1]).unwrap(),
            "other-output" => fs::write(dir.join(".ninja_deps"), &other_log).unwrap(),
            _ => unreachable!(),
        }
        fs::write(dir.join("value.h"), "#define VALUE 7\n").unwrap();
        let rebuilt = run(&dir, &[]);
        assert!(rebuilt.status.success(), "{rebuilt:?}");
        assert_ne!(rebuilt.stdout, b"ninja: no work to do.\n");
        assert_eq!(Command::new(dir.join("app")).status().unwrap().code(), Some(7));
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn secondary_outputs_without_dependency_records_stay_idle() {
    for outputs in ["primary | secondary", "primary secondary"] {
        let dir = scratch("secondary-output-deps");
        fs::write(
            dir.join("build.ninja"),
            format!("rule generate\n  command = touch primary secondary; printf 'primary: input\\n' > primary.d\n  depfile = primary.d\n  deps = gcc\nbuild {outputs}: generate input\n"),
        )
        .unwrap();
        fs::write(dir.join("input"), "input").unwrap();
        build(&dir, &[]);
        let idle = run(&dir, &[]);
        assert!(idle.status.success(), "{idle:?}");
        assert_eq!(idle.stdout, b"ninja: no work to do.\n", "{outputs}");
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn gcc_depfile_the_command_never_writes_stays_idle() {
    // nasm -MF without -MD, as dav1d's x86 generator runs it, writes no depfile.
    let dir = scratch("gcc-unwritten-depfile");
    fs::write(
        dir.join("build.ninja"),
        "rule generate\n  command = cp input output\n  depfile = output.d\n  deps = gcc\nbuild output: generate input\n",
    )
    .unwrap();
    write_source(&dir.join("input"), "input", 1);
    build(&dir, &[]);
    let idle = run(&dir, &[]);
    assert!(idle.status.success(), "{idle:?}");
    assert_eq!(idle.stdout, b"ninja: no work to do.\n");
    // The build and immediate write can land on the same filesystem clock tick.
    // Explicitly establish a newer input rather than requiring elapsed wall time.
    let output_time = fs::metadata(dir.join("output")).unwrap().modified().unwrap();
    let newer = output_time + Duration::from_millis(2);
    fs::write(dir.join("input"), "changed").unwrap();
    File::open(dir.join("input"))
        .unwrap()
        .set_times(FileTimes::new().set_modified(newer))
        .unwrap();
    assert!(fs::metadata(dir.join("input")).unwrap().modified().unwrap() > output_time);
    // The next command must start in a later tick of the file clock.
    let delay = newer.duration_since(SystemTime::now()).unwrap_or_default();
    std::thread::sleep(delay + Duration::from_millis(20));
    let rebuilt = run(&dir, &[]);
    assert!(rebuilt.status.success(), "{rebuilt:?}");
    assert_ne!(rebuilt.stdout, b"ninja: no work to do.\n");
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "changed");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn msvc_without_depfile_stays_idle() {
    let dir = scratch("msvc-no-depfile");
    fs::write(
        dir.join("build.ninja"),
        "rule generate\n  command = touch output\n  deps = msvc\nbuild output: generate input\n",
    )
    .unwrap();
    fs::write(dir.join("input"), "input").unwrap();
    build(&dir, &[]);
    let idle = run(&dir, &[]);
    assert!(idle.status.success(), "{idle:?}");
    assert_eq!(idle.stdout, b"ninja: no work to do.\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ordinary_inputs_rebuild_and_restat_stays_idle_after_observing_them() {
    let dir = scratch("incremental");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp -p input $out
rule stable
  command = test -f $out || cp -p baseline $out; printf 'run\n' >> stable-runs
  restat = 1
rule downstream
  command = cp -p $in $out && printf 'run\n' >> downstream-runs
build direct: copy input
build implicit: copy | input
build ordered: copy || input
build alias: phony input
build through-alias: copy alias
build stamp: stable restat-input
build result: downstream stamp
default direct implicit ordered through-alias result
",
    )
    .unwrap();
    write_source(&dir.join("input"), "first", 1_700_000_000);
    write_source(&dir.join("baseline"), "unchanged", 1_700_000_000);
    write_source(&dir.join("restat-input"), "first", 1_700_000_000);

    build(&dir, &[]);
    write_source(&dir.join("input"), "second", 1_700_000_001);
    std::thread::sleep(Duration::from_millis(25));
    fs::write(dir.join("restat-input"), "second").unwrap();
    build(&dir, &[]);
    build(&dir, &[]);

    for output in ["direct", "implicit", "through-alias"] {
        assert_eq!(fs::read_to_string(dir.join(output)).unwrap(), "second", "{output}");
    }
    assert_eq!(fs::read_to_string(dir.join("ordered")).unwrap(), "first");
    assert_eq!(fs::read_to_string(dir.join("stable-runs")).unwrap(), "run\nrun\n");
    assert_eq!(fs::read_to_string(dir.join("downstream-runs")).unwrap(), "run\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn restat_is_on_for_any_value_but_an_empty_one() {
    for (value, runs) in [("0", "run\nrun\n"), ("", "run\nrun\nrun\n")] {
        let dir = scratch("restat-value");
        let manifest = format!("rule stable\n  command = test -f out || touch out; echo run >> runs\n  restat = {value}\nbuild out: stable input\n");
        fs::write(dir.join("build.ninja"), manifest).unwrap();
        fs::write(dir.join("input"), "first").unwrap();
        build(&dir, &[]);
        std::thread::sleep(Duration::from_millis(25));
        fs::write(dir.join("input"), "second").unwrap();
        build(&dir, &[]);
        build(&dir, &[]);
        assert_eq!(fs::read_to_string(dir.join("runs")).unwrap(), runs, "restat = {value:?}");
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn stale_generated_dyndep_cannot_supply_a_missing_manifest_input() {
    let dir = scratch("stale-dyndep");
    let manifest = r"rule write_dd
  command = cp first.dd deps.dd
rule generate
  command = touch primary additional
rule consume
  command = test -f additional && touch $out
build deps.dd: write_dd first.dd new.dd
build primary: generate || deps.dd
  dyndep = deps.dd
build output: consume | additional || deps.dd
  dyndep = deps.dd
default output
";
    let old = "ninja_dyndep_version = 1\nbuild primary | additional: dyndep\nbuild output: dyndep\n";
    let new = "ninja_dyndep_version = 1\nbuild primary: dyndep\nbuild output: dyndep\n";
    fs::write(dir.join("build.ninja"), manifest).unwrap();
    fs::write(dir.join("first.dd"), old).unwrap();
    fs::write(dir.join("new.dd"), new).unwrap();
    build(&dir, &["deps.dd"]);
    build(&dir, &[]);
    fs::remove_file(dir.join("additional")).unwrap();
    fs::remove_file(dir.join("output")).unwrap();

    fs::write(
        dir.join("build.ninja"),
        manifest.replace("cp first.dd", "cp new.dd"),
    )
    .unwrap();
    for flags in [&["-n"][..], &[]] {
        let result = run(&dir, flags);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert_eq!(fs::read_to_string(dir.join("deps.dd")).unwrap(), old);
        assert!(!dir.join("additional").exists());
        assert!(!dir.join("output").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dirty_prerequisite_makes_generated_dyndep_unavailable() {
    let dir = scratch("stale-dyndep-prerequisite");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp $in $out
rule generate
  command = touch primary additional
rule consume
  command = test -f additional && touch $out
build input.dd: copy template.dd
build deps.dd: copy input.dd
build primary: generate || deps.dd
  dyndep = deps.dd
build output: consume | additional || deps.dd
  dyndep = deps.dd
default output
",
    )
    .unwrap();
    let old = "ninja_dyndep_version = 1\nbuild primary | additional: dyndep\nbuild output: dyndep\n";
    fs::write(dir.join("template.dd"), old).unwrap();
    build(&dir, &["deps.dd"]);
    build(&dir, &[]);
    fs::remove_file(dir.join("additional")).unwrap();
    fs::remove_file(dir.join("output")).unwrap();
    std::thread::sleep(Duration::from_millis(25));
    fs::write(
        dir.join("template.dd"),
        "ninja_dyndep_version = 1\nbuild primary: dyndep\nbuild output: dyndep\n",
    )
    .unwrap();

    for flags in [&["-n"][..], &[]] {
        let result = run(&dir, flags);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert_eq!(fs::read_to_string(dir.join("input.dd")).unwrap(), old);
        assert_eq!(fs::read_to_string(dir.join("deps.dd")).unwrap(), old);
        assert!(!dir.join("output").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nested_dyndep_inputs_participate_in_metadata_readiness() {
    let dir = scratch("nested-dyndep");
    fs::write(
        dir.join("build.ninja"),
        r#"rule copy
  command = cp $in $out
rule select
  command = cp "$$(cat trigger)" $out
rule generate
  command = touch primary additional
rule consume
  command = test -f additional && touch $out
build scan.dd: copy scanner.dd
build trigger: copy trigger-source
build deps.dd: select first.dd new.dd || scan.dd
  dyndep = scan.dd
build primary: generate || deps.dd
  dyndep = deps.dd
build output: consume | additional || deps.dd
  dyndep = deps.dd
default output
"#,
    )
    .unwrap();
    let old = "ninja_dyndep_version = 1\nbuild primary | additional: dyndep\nbuild output: dyndep\n";
    fs::write(dir.join("first.dd"), old).unwrap();
    fs::write(
        dir.join("new.dd"),
        "ninja_dyndep_version = 1\nbuild primary: dyndep\nbuild output: dyndep\n",
    )
    .unwrap();
    fs::write(
        dir.join("scanner.dd"),
        "ninja_dyndep_version = 1\nbuild deps.dd: dyndep | trigger\n",
    )
    .unwrap();
    fs::write(dir.join("trigger-source"), "first.dd").unwrap();
    build(&dir, &["trigger", "deps.dd"]);
    build(&dir, &[]);
    fs::remove_file(dir.join("additional")).unwrap();
    fs::remove_file(dir.join("output")).unwrap();
    std::thread::sleep(Duration::from_millis(25));
    fs::write(dir.join("trigger-source"), "new.dd").unwrap();

    for flags in [&["-n"][..], &[]] {
        let result = run(&dir, flags);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert_eq!(fs::read_to_string(dir.join("trigger")).unwrap(), "first.dd");
        assert_eq!(fs::read_to_string(dir.join("deps.dd")).unwrap(), old);
        assert!(!dir.join("output").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn current_dyndep_from_generator_is_usable_without_a_build_log() {
    let dir = scratch("ready-dyndep-no-log");
    fs::write(
        dir.join("build.ninja"),
        r"rule meta
  command = cp template.dd deps.dd && touch metadata-ran
  generator = 0
rule generate
  command = touch primary additional
rule consume
  command = test -f additional && touch $out
build deps.dd: meta template.dd
build primary: generate || deps.dd
  dyndep = deps.dd
build output: consume | additional || deps.dd
  dyndep = deps.dd
default output
",
    )
    .unwrap();
    let metadata =
        "ninja_dyndep_version = 1\nbuild primary | additional: dyndep\nbuild output: dyndep\n";
    fs::write(dir.join("template.dd"), metadata).unwrap();
    fs::write(dir.join("deps.dd"), metadata).unwrap();

    build(&dir, &["-n"]);
    assert!(!dir.join("output").exists());
    build(&dir, &[]);
    assert!(dir.join("output").is_file());
    assert!(!dir.join("metadata-ran").exists());
    build(&dir, &["-t", "clean"]);
    assert!(dir.join("deps.dd").is_file());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dry_run_reports_work_without_changing_files() {
    let dir = scratch("dry-run");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp -p $in $out
  description = Copy $out
  rspfile = $out.rsp
  rspfile_content = $in
build output: copy input
",
    )
    .unwrap();
    write_source(&dir.join("input"), "first", 1_700_000_000);
    let cold = run(&dir, &["-n"]);
    assert!(cold.status.success(), "{cold:?}");
    assert_eq!(cold.stdout, b"[1/1] Copy output\n");
    let verbose = run(&dir, &["-n", "-v"]);
    assert!(verbose.status.success(), "{verbose:?}");
    assert_eq!(verbose.stdout, b"[1/1] cp -p input output\n");
    let quiet = run(&dir, &["-n", "--quiet"]);
    assert!(quiet.status.success(), "{quiet:?}");
    assert!(quiet.stdout.is_empty(), "{quiet:?}");
    for path in ["output", "output.rsp", ".ninja_log", ".ninja_deps"] {
        assert!(!dir.join(path).exists(), "{path}");
    }

    build(&dir, &[]);
    let build_log = fs::read(dir.join(".ninja_log")).unwrap();
    let clean = run(&dir, &["-n"]);
    assert!(clean.status.success(), "{clean:?}");
    assert_eq!(clean.stdout, b"ninja: no work to do.\n");

    write_source(&dir.join("input"), "second", 1_700_000_001);
    let changed = run(&dir, &["-n"]);
    assert!(changed.status.success(), "{changed:?}");
    assert_eq!(changed.stdout, b"[1/1] Copy output\n");
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "first");
    assert_eq!(fs::read(dir.join(".ninja_log")).unwrap(), build_log);
    assert!(!dir.join("output.rsp").exists());
    assert!(!dir.join(".ninja_deps").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dry_run_cannot_load_newly_generated_dyndep_metadata() {
    let dir = scratch("dry-run-generated-dyndep");
    fs::write(
        dir.join("build.ninja"),
        r"rule prepare
  command = cp meta.src deps.dd
rule produce
  command = touch $out
build deps.dd: prepare meta.src
build output: produce || deps.dd
  dyndep = deps.dd
default output
",
    )
    .unwrap();
    fs::write(
        dir.join("meta.src"),
        "ninja_dyndep_version = 1\nbuild output: dyndep\n",
    )
    .unwrap();

    let result = run(&dir, &["-n"]);
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.starts_with("[1/2] cp meta.src deps.dd\n"), "{result:?}");
    assert!(
        stdout.contains("loading 'deps.dd'"),
        "{result:?}"
    );
    for path in ["output", "deps.dd", ".ninja_log", ".ninja_deps"] {
        assert!(!dir.join(path).exists(), "{path}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dry_run_stops_after_previewing_manifest_regeneration() {
    let dir = scratch("dry-run-manifest");
    let manifest = r"rule regenerate
  command = cp template build.ninja
  generator = 1
rule produce
  command = touch $out
build build.ninja: regenerate template
build output: produce
default output
";
    write_source(&dir.join("build.ninja"), manifest, 1_700_000_000);
    write_source(&dir.join("template"), manifest, 1_700_000_001);
    let result = run(&dir, &["-n"]);
    assert!(result.status.success(), "{result:?}");
    assert_eq!(result.stdout, b"[1/1] cp template build.ninja\n");
    assert_eq!(
        fs::metadata(dir.join("build.ninja")).unwrap().modified().unwrap(),
        UNIX_EPOCH + Duration::from_secs(1_700_000_000)
    );
    assert!(!dir.join("output").exists());
    assert!(!dir.join(".ninja_log").exists());
    fs::remove_dir_all(dir).unwrap();
}

fn ran(output: &Output) -> Vec<String> {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| Some(line.strip_prefix('[')?.split_once("] ")?.1.to_string()))
        .collect()
}

#[test]
fn a_target_with_a_dyndep_file_may_make_another_dyndep_file() {
    let dir = scratch("dyndep-chain");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp $in $out
build tool.dd: copy tool.dd.in
build tool: copy source || tool.dd
  dyndep = tool.dd
build scan: copy tool
build output.dd: copy output.dd.in | scan
build output: copy source || output.dd
  dyndep = output.dd
",
    )
    .unwrap();
    fs::write(dir.join("source"), "source\n").unwrap();
    fs::write(dir.join("tool.dd.in"), "ninja_dyndep_version = 1\nbuild tool: dyndep\n").unwrap();
    fs::write(dir.join("output.dd.in"), "ninja_dyndep_version = 1\nbuild output: dyndep\n").unwrap();

    let result = run(&dir, &[]);
    assert_eq!(ran(&result).len(), 5, "{result:?}");
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "source\n");
    assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inputs_from_a_dyndep_file_are_built_first() {
    for made in [false, true] {
        let dir = scratch(if made { "dyndep-order-made" } else { "dyndep-order-given" });
        let (rule, dd) = if made { ("build deps.dd: copy given.dd\n", "deps.dd") } else { ("", "given.dd") };
        fs::write(
            dir.join("build.ninja"),
            format!(
                r"rule copy
  command = cp $in $out
rule slow
  command = sleep 0.1 && cp $in $out
rule read
  command = cat 'mod dir/found' source > $out
{rule}build output: read source || {dd}
  dyndep = {dd}
build mod$ dir/found: slow module
build reader: copy output
default reader
"
            ),
        )
        .unwrap();
        fs::write(dir.join("given.dd"), "ninja_dyndep_version = 1\nbuild output: dyndep | mod$ dir/found\n").unwrap();
        fs::write(dir.join("source"), "source\n").unwrap();
        fs::write(dir.join("module"), "one\n").unwrap();
        for jobs in ["-j1", "-j4"] {
            for module in ["two\n", "three\n"] {
                std::thread::sleep(std::time::Duration::from_millis(20));
                fs::write(dir.join("module"), module).unwrap();
                build(&dir, &[jobs]);
                assert_eq!(fs::read_to_string(dir.join("reader")).unwrap(), format!("{module}source\n"));
                assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn an_output_from_a_new_dyndep_file_rebuilds_a_reader_that_was_current() {
    let dir = scratch("dyndep-output-reader");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp $in $out
rule compile
  command = cp source object && cp source module
rule read
  command = cat module > $out && echo '$out: module' > $out.d
  depfile = $out.d
build deps.dd: copy given.dd
build object: compile source || deps.dd
  dyndep = deps.dd
build reader: read || deps.dd
",
    )
    .unwrap();
    fs::write(dir.join("given.dd"), "ninja_dyndep_version = 1\nbuild object | module: dyndep\n").unwrap();
    fs::write(dir.join("source"), "one\n").unwrap();
    build(&dir, &["object"]);
    build(&dir, &[]);
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(dir.join("source"), "two\n").unwrap();
    build(&dir, &["-j1"]);
    assert_eq!(fs::read_to_string(dir.join("reader")).unwrap(), "two\n");
    assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_dyndep_file_must_mention_each_edge_bound_to_it() {
    let dir = scratch("dyndep-not-mentioned");
    fs::write(
        dir.join("build.ninja"),
        "rule touch\n  command = touch $out\nbuild a: touch || deps.dd\n  dyndep = deps.dd\nbuild b: touch || deps.dd\n  dyndep = deps.dd\n",
    )
    .unwrap();
    fs::write(dir.join("deps.dd"), "ninja_dyndep_version = 1\nbuild a: dyndep\n").unwrap();
    let result = run(&dir, &[]);
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    let message = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    assert!(message.contains("'b' not mentioned in its dyndep file 'deps.dd'"), "{message}");
    assert!(!dir.join("a").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_depfile_may_name_an_output_that_a_dyndep_file_adds() {
    let dir = scratch("dyndep-depfile-output");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp $in $out
rule compile
  command = touch object module && echo 'object module: source header' > object.d
  depfile = object.d
build deps.dd: copy given.dd
build object: compile source || deps.dd
  dyndep = deps.dd
",
    )
    .unwrap();
    fs::write(dir.join("given.dd"), "ninja_dyndep_version = 1\nbuild object | module: dyndep\n").unwrap();
    fs::write(dir.join("source"), "source\n").unwrap();
    fs::write(dir.join("header"), "header\n").unwrap();
    assert_eq!(ran(&run(&dir, &[])).len(), 2);
    assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
    std::thread::sleep(Duration::from_millis(20));
    fs::write(dir.join("header"), "edited\n").unwrap();
    assert_eq!(ran(&run(&dir, &[])).len(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_spelling_of_a_path_is_the_same_file() {
    let dir = scratch("path-spelling");
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp $in $out
rule read
  command = cat header $in > $out
rule check
  command = cp source checked
build header: copy source
build explicit: read ./header
build implicit: read extra | sub/../header
build order: read extra || .//header |@ ./checked
build checked: check source
build ./last: copy explicit
default ./last implicit order
",
    )
    .unwrap();
    fs::write(dir.join("extra"), "extra\n").unwrap();
    for contents in ["one\n", "two\n"] {
        std::thread::sleep(Duration::from_millis(20));
        fs::write(dir.join("source"), contents).unwrap();
        build(&dir, &["./last"]);
        assert_eq!(fs::read_to_string(dir.join("last")).unwrap(), contents.repeat(2));
        build(&dir, &[]);
        assert_eq!(fs::read_to_string(dir.join("implicit")).unwrap(), format!("{contents}extra\n"));
        assert_eq!(fs::read_to_string(dir.join("checked")).unwrap(), contents);
        assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_manifest_named_with_a_leading_dot_is_still_regenerated() {
    let dir = scratch("manifest-spelling");
    let manifest = "rule copy\n  command = cp $in $out\nbuild build.ninja: copy template\nbuild output: copy source\n";
    fs::write(dir.join("build.ninja"), manifest).unwrap();
    fs::write(dir.join("source"), "old\n").unwrap();
    fs::write(dir.join("other"), "new\n").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    fs::write(dir.join("template"), manifest.replace("copy source", "copy other")).unwrap();
    build(&dir, &["-f", "./build.ninja"]);
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "new\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn included_files_are_found_from_the_directory_of_the_build() {
    let dir = scratch("include-path");
    fs::create_dir(dir.join("sub")).unwrap();
    let rule = "rule echo\n  command = echo $text > $out\n";
    fs::write(dir.join("build.ninja"), "subninja sub/targets.ninja\n").unwrap();
    fs::write(dir.join("sub/targets.ninja"), format!("{rule}include values.ninja\nbuild output: echo\n")).unwrap();
    fs::write(dir.join("values.ninja"), "text = here\n").unwrap();
    fs::write(dir.join("sub/values.ninja"), "text = beside the file\n").unwrap();
    build(&dir, &[]);
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "here\n");
    build(&dir, &["-f", "sub/targets.ninja"]);
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "here\n");
    fs::remove_file(dir.join("values.ninja")).unwrap();
    assert_eq!(run(&dir, &[]).status.code(), Some(1));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_manifest_that_contradicts_itself_is_refused() {
    let dir = scratch("manifest-conflicts");
    let rule = "rule copy\n  command = cp $in $out\n";
    fs::write(dir.join("one"), "one\n").unwrap();
    fs::write(dir.join("two"), "two\n").unwrap();
    for (rest, line, message) in [
        ("build out: copy one\nbuild out: copy two\n", 4, "multiple rules generate out"),
        ("build out: copy one\nbuild other | ./out: copy two\n", 4, "multiple rules generate out"),
        ("build out ./out: copy one\n", 3, "out is defined as an output multiple times"),
        ("rule copy\n  command = cat $in $in > $out\nbuild out: copy one\n", 3, "duplicate rule 'copy'"),
        ("pool link\n  depth = 1\npool link\n  depth = 9\nbuild out: copy one\n", 5, "duplicate pool 'link'"),
        ("build out: copy one\n  pool = lnik\n", 3, "unknown pool name 'lnik'"),
        ("rule empty\n  description = none\nbuild out: empty one\n", 3, "rule 'empty' has no command"),
    ] {
        fs::write(dir.join("build.ninja"), format!("{rule}{rest}")).unwrap();
        let result = run(&dir, &[]);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        let text = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
        assert!(text.contains(message) && text.contains(&format!("line {line}:")), "{text}");
        assert!(!dir.join("out").exists(), "{message}");
    }
    // A subninja has its own rules.
    fs::write(dir.join("sub.ninja"), "rule copy\n  command = cat $in $in > $out\nbuild sub: copy one\n").unwrap();
    fs::write(dir.join("build.ninja"), format!("{rule}subninja sub.ninja\nbuild out: copy one\n")).unwrap();
    build(&dir, &[]);
    assert_eq!(fs::read_to_string(dir.join("sub")).unwrap(), "one\none\n");
    assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "one\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn build_records_are_kept_in_builddir() {
    let dir = scratch("builddir");
    fs::write(
        dir.join("build.ninja"),
        "root = out\nbuilddir = $root/state\nrule compile\n  command = cp source $out && echo '$out: source' > $out.d\n  depfile = $out.d\n  deps = gcc\nbuild output: compile\n",
    )
    .unwrap();
    fs::write(dir.join("source"), "one\n").unwrap();
    build(&dir, &["-n"]);
    assert!(!dir.join("out").exists());
    build(&dir, &[]);
    for record in [".ninja_log", ".ninja_deps"] {
        assert!(dir.join("out/state").join(record).exists(), "{record}");
        assert!(!dir.join(record).exists(), "{record}");
    }
    assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
    std::thread::sleep(Duration::from_millis(20));
    fs::write(dir.join("source"), "two\n").unwrap();
    build(&dir, &[]);
    assert_eq!(fs::read_to_string(dir.join("output")).unwrap(), "two\n");
    fs::remove_dir_all(dir.join("out")).unwrap();
    assert_eq!(ran(&run(&dir, &[])).len(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failure_after_a_dyndep_file_is_loaded_stops_only_what_needs_it() {
    for needs_failed in [false, true] {
        let dir = scratch(if needs_failed { "dyndep-failure-needed" } else { "dyndep-failure-apart" });
        let manifest = |fail: &str| {
            format!(
                r"rule run
  command = $command
rule copy
  command = cp $in $out
build failing: run
  command = sleep 0.3; {fail}
build deps.dd: copy given.dd
build module: run source | {}
  command = cat source > module
build output: run other || deps.dd
  command = cat module other > output
  dyndep = deps.dd
build last: copy output
build blocked: copy failing
",
                if needs_failed { "failing" } else { "" }
            )
        };
        fs::write(dir.join("build.ninja"), manifest("exit 1")).unwrap();
        fs::write(dir.join("given.dd"), "ninja_dyndep_version = 1\nbuild output: dyndep | module\n").unwrap();
        fs::write(dir.join("source"), "source\n").unwrap();
        fs::write(dir.join("other"), "other\n").unwrap();
        let result = run(&dir, &["-j4", "-k", "0"]);
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert_eq!(dir.join("last").exists(), !needs_failed);
        assert!(dir.join("deps.dd").exists() && !dir.join("blocked").exists());
        fs::write(dir.join("build.ninja"), manifest("touch failing")).unwrap();
        build(&dir, &["-j4"]);
        assert_eq!(fs::read_to_string(dir.join("last")).unwrap(), "source\nother\n");
        assert!(dir.join("blocked").exists());
        assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_dyndep_file_may_add_an_input_that_was_found_current() {
    let dir = scratch("dyndep-current-input");
    fs::write(
        dir.join("build.ninja"),
        r"rule copy
  command = cp $in $out
rule read
  command = cat module other > $out
build module: copy source
build reader: copy module
build deps.dd: copy given.dd
build output: read other || deps.dd
  dyndep = deps.dd
build last: copy output
",
    )
    .unwrap();
    fs::write(dir.join("source"), "one\n").unwrap();
    fs::write(dir.join("other"), "other\n").unwrap();
    fs::write(dir.join("given.dd"), "ninja_dyndep_version = 1\nbuild output: dyndep\n").unwrap();
    build(&dir, &["module"]);
    build(&dir, &[]);
    std::thread::sleep(Duration::from_millis(20));
    fs::write(dir.join("given.dd"), "ninja_dyndep_version = 1\nbuild output: dyndep | module\n").unwrap();
    // `module` was made before `output`, so only the dyndep file is new.
    assert_eq!(ran(&run(&dir, &[])).len(), 1);
    assert_eq!(ran(&run(&dir, &[])), Vec::<String>::new());
    std::thread::sleep(Duration::from_millis(20));
    fs::write(dir.join("source"), "two\n").unwrap();
    build(&dir, &["last"]);
    assert_eq!(fs::read_to_string(dir.join("last")).unwrap(), "two\nother\n");
    fs::remove_dir_all(dir).unwrap();
}
