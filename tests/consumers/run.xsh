##! Sets up, builds and installs real projects with the pinned Meson and Ninja and with Gluon,
##! then compares what each pair installed. README.md beside this file says how to run it.

error CheckError = Invalid
type Edit = {file: Str, old: Str, new: Str, why: Str}
type Project = {name: Str, version: Str, url: Str, sha256: Str, options: List[Str], edits: List[Edit]}
type Tools = {label: Str, meson: Path, ninja: Path}
type Step = {ok: Bool, code: Int, log: Path}
# `stage` is the first step that failed, or "installed".
type Outcome = {stage: Str, code: Int, log: Path, tests: Map[Str]}
type TestResult = {name: Str, result: Str}
type Verdict = {result: Str, detail: List[Str]}

const setup_limit = 600s
const build_limit = 3600s

# The end of the archive's name, which names its compression.
pure extension(url: Str) -> Str {
  if url.ends_with(".tar.xz") {
    ".tar.xz"
  } else if url.ends_with(".tar.bz2") {
    ".tar.bz2"
  } else {
    ".tar.gz"
  }
}

pure octal(mode: Int) -> Str {
  f"{mode / 512 % 8}{mode / 64 % 8}{mode / 8 % 8}{mode % 8}"
}

pure last_lines(text: Str, count: Int) -> List[Str] {
  let lines = [line for line in text.split("\n") if line.trim() != ""]
  if lines.len() > count { lines[lines.len() - count..] } else { lines }
}

# Only the first few differences are printed; the count says how many there are.
pure shortened(found: List[Str], count: Int) -> List[Str] {
  if found.len() > count { found[..count] + [f"and {found.len() - count} more"] } else { found }
}

proc step(tools: Tools, program: Path, argv: List[Str], cwd: Path, log: Path, limit: Duration, destination: Str = "") -> Result[Step, Error] {
  let search = env.get_or("PATH", "")?
  let variables = {LC_ALL: "C.UTF-8", TZ: "UTC", PYTHONDONTWRITEBYTECODE: "1", NINJA: tools.ninja.display(),
                   PATH: f"{tools.meson.parent()}:{tools.ninja.parent()}:{search}", DESTDIR: destination}
  let command = process.command_argv(program, [program.display()] + argv, cwd: cwd, env: variables,
                                     stdin: b"", stdout: log, stderr: log, stderr_append: true, timeout: limit)
  match process.run(command) {
    Ok(status) => {
      let code = status.shell_code()?
      Ok(Step(ok: code == 0, code: code, log: log))
    }
    Err(ProcessError.Timeout {..}) => Ok(Step(ok: false, code: 124, log: log))
    Err(failure) => Err(failure)
  }
}

# The result of each test by name. Tests that share a name are numbered.
proc test_results(log: Path) -> Result[Map[Str], Error] {
  var results: Map[Str] = {}
  if !log.exists()? { return Ok(results) }
  for line in log.read_text()?.lines() {
    let ran = json.decode(line)?.require(TestResult)?
    var name = f"test {ran.name}"
    var number = 1
    while name in results {
      number += 1
      name = f"test {ran.name} #{number}"
    }
    results[name] = ran.result
  }
  Ok(results)
}

# Both pairs of tools use the same build directory in turn, so that a path that a project
# writes into a generated file is the same in both.
proc install(tools: Tools, project: Project, source: Path, area: Path) -> Result[Outcome, Error] {
  let build = fp"{area}/build"
  build.remove()?
  let root = fp"{area}/{tools.label}"
  let logs = fp"{area}/logs"
  logs.mkdir(parents: true)?
  let setup_argv = ["setup", "--prefix=/usr", "--libdir=lib", "--sysconfdir=/etc", "--wrap-mode=nodownload"] +
    project.options + [build.display(), source.display()]
  let configured = step(tools, tools.meson, setup_argv, area, fp"{logs}/{tools.label}-setup.log", setup_limit)?
  return Ok(Outcome(stage: "setup", code: configured.code, log: configured.log, tests: {})) if !configured.ok
  let built = step(tools, tools.ninja, ["-C", build.display()], area, fp"{logs}/{tools.label}-build.log", build_limit)?
  return Ok(Outcome(stage: "build", code: built.code, log: built.log, tests: {})) if !built.ok
  let placed = step(tools, tools.meson, ["install", "-C", build.display(), "--no-rebuild"], area,
                    fp"{logs}/{tools.label}-install.log", setup_limit, destination: root.display())?
  return Ok(Outcome(stage: "install", code: placed.code, log: placed.log, tests: {})) if !placed.ok
  # A project's tests may fail here with either tool, so their results are compared, not the status.
  let _ = step(tools, tools.meson, ["test", "-C", build.display(), "--no-rebuild"], area,
               fp"{logs}/{tools.label}-test.log", build_limit)?
  Ok(Outcome(stage: "installed", code: 0, log: placed.log, tests: test_results(fp"{build}/meson-logs/testlog.json")?))
}

# What is compared for one installed path. Compiled files hold object names and build paths
# that may differ between two correct builds, so they are described by what they link to.
proc describe(file: Path, kind: Str) -> Result[Str, Error] {
  if kind == "symlink" { return Ok(f"to {file.readlink()?}") }
  if kind != "file" { return Ok("") }
  let head = file.read_prefix(8)?
  if head.starts_with(b"\x7fELF") {
    let found = elf.inspect(file)?
    let needed = found.needed.join(",")
    return Ok(f"{found.type} soname={found.soname} needs={needed} rpath={found.rpath} runpath={found.runpath}")
  }
  if head.starts_with(b"!<arch>") { return Ok("archive") }
  Ok(f"sha256={hash.sha256(file)?.hex()}")
}

proc snapshot(root: Path) -> Result[Map[Str], Error] {
  var entries: Map[Str] = {}
  for entry in fs.walk(root, gitignore: false, hidden: true)? {
    let name = entry.path.relative_to(root).display()
    let described = describe(entry.path, entry.kind)?
    let mode = if entry.kind == "symlink" { "" } else { f" {octal(entry.mode)}" }
    entries[name] = f"{entry.kind}{mode} {described}".trim()
  }
  Ok(entries)
}

pure differences(reference: Map[Str], gluon: Map[Str]) -> List[Str] {
  collect {
    for {key, value} in reference {
      if key not in gluon {
        yield f"missing: {key}"
      } else {
        let actual = gluon.get(key) ?? ""
        yield f"differs: {key}: Meson has {value}; Gluon has {actual}" when actual != value
      }
    }
    for {key} in gluon {
      yield f"only with Gluon: {key}" when key not in reference
    }
  }
}

proc not_run(reason: Str) -> Verdict {
  Verdict(result: "NOT RUN", detail: [reason])
}

# Returns null when the archive is ready to use, or the reason why it isn't.
proc missing_archive(project: Project, archive_file: Path, fetch: Bool) -> Result[Str?, Error] {
  if !archive_file.exists()? and fetch {
    let partial = fp"{archive_file}.partial"
    let url = project.url
    let got = run.capture --text --timeout=600s curl -fsSL --retry 2 -o $partial $url
    return Ok(f"download failed: {got.stderr.trim()}") if !got.status.ok
    partial.rename(to: archive_file)?
  }
  return Ok(f"{archive_file} is missing (--fetch downloads it)") if !archive_file.exists()?
  let digest = hash.sha256(archive_file)?.hex()
  return Ok(f"{archive_file} has sha256 {digest}, not {project.sha256}") if digest != project.sha256
  Ok(null)
}

proc unpack(project: Project, archive_file: Path, here: Path, source: Path) -> Result[Unit, Error] {
  if project.url.ends_with(".tar.xz") {
    archive.extract(archive_file, source, .Tar, compression: .Xz, strip_components: 1)?
  } else if project.url.ends_with(".tar.bz2") {
    archive.extract(archive_file, source, .Tar, compression: .Bzip2, strip_components: 1)?
  } else {
    archive.extract(archive_file, source, .Tar, compression: .Gzip, strip_components: 1)?
  }
  let overlay = fp"{here}/overlay/{project.name}"
  if overlay.exists()? {
    let _ = fs.copy_tree(overlay, source, overwrite: true)?
  }
  for edit in project.edits {
    let file = fp"{source}/{edit.file}"
    let parts = file.read_text()?.split(edit.old)
    return Err(CheckError.Invalid(f"{project.name}: {edit.file} has {parts.len() - 1} places to edit, not 1")) if parts.len() != 2
    file.write(parts.join(edit.new))?
  }
  Ok()
}

proc check(project: Project, reference: Tools, gluon: Tools, here: Path, archives: Path, work: Path, fetch: Bool) -> Result[Verdict, Error] {
  let archive_file = fp"{archives}/{project.name}-{project.version}{extension(project.url)}"
  let unavailable = missing_archive(project, archive_file, fetch)?
  if unavailable != null { return Ok(not_run(unavailable)) }
  let area = fp"{work}/{project.name}"
  area.remove()?
  area.mkdir(parents: true)?
  let source = fp"{area}/source"
  unpack(project, archive_file, here, source)?
  let expected = install(reference, project, source, area)?
  let actual = install(gluon, project, source, area)?
  if expected.stage != "installed" and expected.stage == actual.stage {
    let reason = last_lines(expected.log.read_text()?, 2).join(" | ")
    return Ok(not_run(f"{expected.stage} fails here with the pinned Meson and Ninja too: {reason}"))
  }
  if expected.stage != actual.stage {
    let failed = if actual.stage == "installed" { expected } else { actual }
    let who = if actual.stage == "installed" { "Meson" } else { "Gluon" }
    let reason = [f"Meson: {expected.stage}; Gluon: {actual.stage}", f"{who}'s {failed.stage} exits {failed.code}, log {failed.log}"]
    return Ok(Verdict(result: "FAIL", detail: reason + last_lines(failed.log.read_text()?, 6)))
  }
  let wanted = snapshot(fp"{area}/{reference.label}")?
  if wanted.len() == 0 { return Ok(not_run("the pinned Meson installs nothing")) }
  let found = differences(wanted, snapshot(fp"{area}/{gluon.label}")?) + differences(expected.tests, actual.tests)
  if found.len() > 0 { return Ok(Verdict(result: "FAIL", detail: [f"{found.len()} differences in {wanted.len()} installed paths and {expected.tests.len()} tests"] + shortened(found, 20))) }
  Ok(Verdict(result: "PASS", detail: [f"{wanted.len()} installed paths, {expected.tests.len()} tests"]))
}

proc pinned(pins: Str, name: Str) -> Result[Str, Error] {
  for line in pins.split("\n") {
    let parts = line.split("=")
    return Ok(parts[1].trim()) if parts[0] == name
  }
  Err(CheckError.Invalid(f"tests/upstream/PINS has no {name}"))
}

proc version_of(tool: Path) -> Result[Str, Error] {
  let text = run.text --timeout=60s $tool --version
  Ok(text.trim())
}

# An installed Gluon reports the pinned versions too, so the version alone doesn't show that a
# reference is upstream's program: Meson is a script, and Ninja lists its tools.
proc is_upstream(tool: Path, name: Str) -> Result[Bool, Error] {
  if name == "meson" { return Ok(tool.read_prefix(2)? == b"#!") }
  let listed = run.capture --text --timeout=60s $tool -t list
  Ok(listed.stdout.starts_with("ninja subtools:"))
}

proc execute(reference: Tools, gluon: Tools, archives: Path, work: Path, projects_file: Path, fetch: Bool, names: List[Str]) -> Result[Int, Error] {
  let here = projects_file.parent()
  let pins = p"tests/upstream/PINS".read_text()?
  for wanted in [{tool: reference.meson, name: "meson", version: pinned(pins, "MESON_VERSION")?}, {tool: reference.ninja, name: "ninja", version: pinned(pins, "NINJA_VERSION")?}] {
    let version = version_of(wanted.tool)?
    return Err(CheckError.Invalid(f"{wanted.tool} is version {version}, and the pinned version is {wanted.version}")) if version != wanted.version
    return Err(CheckError.Invalid(f"{wanted.tool} isn't upstream's {wanted.name}; is it an installed Gluon?")) if !is_upstream(wanted.tool, wanted.name)?
  }
  for pair in [{ours: gluon.meson, theirs: reference.meson}, {ours: gluon.ninja, theirs: reference.ninja}] {
    return Err(CheckError.Invalid(f"{pair.ours} is the reference tool")) if hash.sha256(pair.ours)?.hex() == hash.sha256(pair.theirs)?.hex()
    print f"{pair.ours} sha256={hash.sha256(pair.ours)?.hex()}"
  }
  let projects = json.read(projects_file)?.require_exact(List[Project])?
  let known = [project.name for project in projects]
  let listed = known.join(", ")
  for name in names {
    return Err(CheckError.Invalid(f"no project is called {name}; projects are {listed}")) if name not in known
  }
  archives.mkdir(parents: true)?
  work.mkdir(parents: true)?
  var totals: Map[Int] = {PASS: 0, FAIL: 0, "NOT RUN": 0}
  for project in projects {
    if names.len() > 0 and project.name not in names { continue }
    let started = time.monotonic()?
    let verdict = match check(project, reference, gluon, here, archives, work, fetch) {
      Ok(found) => found
      Err(failure) => Verdict(result: "FAIL", detail: [f"the check stopped: {failure.message}"])
    }
    print f"{verdict.result} {project.name} {project.version}: {verdict.detail[0]} ({(time.monotonic()? - started) / 1000000000} s)"
    for line in verdict.detail[1..] { print f"    {line}" }
    totals[verdict.result] = (totals.get(verdict.result) ?? 0) + 1
  }
  let passed = totals.get("PASS") ?? 0
  let failed = totals.get("FAIL") ?? 0
  let skipped = totals.get("NOT RUN") ?? 0
  print f"{passed} passed, {failed} failed, {skipped} not run"
  Ok(if failed > 0 { 1 } else if skipped > 0 { 2 } else { 0 })
}

cli main(meson: Path, ninja: Path, gluon: Path, only = "", archives = p".work/consumers/archives", work = p".work/consumers/work", projects = p"tests/consumers/projects.json", fetch = false) {
  let reference = Tools(label: "reference", meson: meson.resolve()?, ninja: ninja.resolve()?)
  let ours = Tools(label: "gluon", meson: fp"{gluon}/meson".resolve()?, ninja: fp"{gluon}/ninja".resolve()?)
  archives.mkdir(parents: true)?
  work.mkdir(parents: true)?
  match execute(reference, ours, archives.resolve()?, work.resolve()?, projects.resolve()?, fetch, [name for name in only.split(",") if name != ""]) {
    Ok(status) => { exit status }
    Err(failure) => {
      eprint f"NOT RUN: {failure.message}"
      exit 2
    }
  }
}
