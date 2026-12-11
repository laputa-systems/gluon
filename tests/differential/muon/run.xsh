error OracleError = Invalid
type Run = {code: Int, output: Str}
type Observation = {before: Str, after: Str, generated: Str, rebuild: Int}
type Setup = {build: Path, run: Run}
type Options = {values: Map[Str], reference_only: Bool, inject_mismatch: Bool}

pure parse_options(argv: List[Str]) -> Result[Options, Error] {
  var values: Map[Str] = {}
  var reference_only = false
  var inject_mismatch = false
  var index = 0
  while index < argv.len() {
    let name = argv[index]
    if name == "--reference-only" {
      reference_only = true
      index += 1
    } else if name == "--inject-mismatch" {
      inject_mismatch = true
      index += 1
    } else {
      if index + 1 >= argv.len() { return Err(OracleError.Invalid(f"missing value for {name}")) }
      if !(name in ["--meson", "--muon", "--muon-sha256", "--muon-source", "--meson-wheel", "--ninja", "--gluon", "--gluon-revision"]) { return Err(OracleError.Invalid(f"unknown option {name}")) }
      values = values.set(name, argv[index + 1])
      index += 2
    }
  }
  Ok(Options(values, reference_only:, inject_mismatch:))
}

proc invoke(program: Path, argv: List[Str], cwd: Path, work: Path, ninja: Path) -> Result[Run, Error] {
  let out = fp"{work}/stdout"
  let err = fp"{work}/stderr"
  let search = env.get_or("PATH", "")?
  let variables = {LC_ALL: "C", TZ: "UTC", NINJA: ninja.display(), NINJA_STATUS: "oracle-edge %f/%t ", PATH: f"{ninja.parent()}:{search}"}
  let status = process.run(process.command_argv(program, argv, cwd:, env: variables,
                                                stdout: out, stderr: err, timeout: 120s))?
  Ok(Run(status.shell_code()?, out.read_text()? + err.read_text()?))
}

proc setup(tool: Path, kind: Str, src: Path, parent: Path, options: List[Str], work: Path, ninja: Path) -> Result[Setup, Error] {
  parent.mkdir()
  let build = fp"{parent}/{if kind == "gluon" { "builddir" } else { "build" }}"
  let argv = if kind == "muon" {
    [tool.display(), "setup", @options, build.display()]
  } else if kind == "gluon" {
    [tool.display(), "setup", src.display(), @options]
  } else {
    [tool.display(), "setup", build.display(), src.display(), @options]
  }
  let result = invoke(tool, argv, if kind == "muon" { src } else { parent }, work, ninja)?
  Ok(Setup(build, result))
}

proc edges(result: Run) -> Int {
  [line for line in result.output.split("\n") if line.starts_with("oracle-edge ")].len()
}

proc run_build(ninja: Path, dir: Path, work: Path) -> Result[Run, Error] {
  invoke(ninja, [ninja.display(), "-C", dir.display()], dir.parent(), work, ninja)
}

proc version_check(name: Str, tool: Path, version_args: List[Str], expected: Str, root: Path, work: Path, ninja: Path) {
  let result = invoke(tool, [tool.display(), @version_args], root, work, ninja)?
  if result.code != 0 or result.output.split("\n")[0] != expected { return Err(OracleError.Invalid(f"{name} version check failed: {result.output}")) }
  print f"{name}: {tool} sha256={hash.sha256(tool)?.hex()} version={expected}"
  Ok()
}

pure describe(observed: Observation) -> Str {
  f"before={observed.before.trim()} after={observed.after.trim()} custom={observed.generated.trim()} rebuild={observed.rebuild}"
}

proc observe(kind: Str, tool: Path, ninja: Path, here: Path, work: Path) -> Result[Observation, Error] {
  let source = fp"{work}/{kind}-source"
  let _ = fs.copy_tree(fp"{here}/fixture", source)?
  let configured = setup(tool, kind, source, fp"{work}/{kind}", ["-Danswer=41"], work, ninja)?
  if configured.run.code != 0 { return Err(OracleError.Invalid(f"{kind} setup failed ({configured.run.code}):\n{configured.run.output}")) }
  let initial = run_build(ninja, configured.build, work)?
  if initial.code != 0 { return Err(OracleError.Invalid(f"{kind} build failed: {initial.output}")) }
  let idle = run_build(ninja, configured.build, work)?
  if idle.code != 0 or edges(idle) != 0 { return Err(OracleError.Invalid(f"{kind} no-op failed: {idle.output}")) }
  let probe = fp"{configured.build}/probe"
  let first = invoke(probe, [probe.display()], configured.build, work, ninja)?
  if first.code != 0 { return Err(OracleError.Invalid(f"{kind} probe failed: {first.output}")) }
  let generated = fp"{configured.build}/generated.txt".read_text()?
  fp"{source}/value.h".write("#define DELTA 2\n")
  let rebuilt = run_build(ninja, configured.build, work)?
  if rebuilt.code != 0 or edges(rebuilt) == 0 { return Err(OracleError.Invalid(f"{kind} rebuild failed: {rebuilt.output}")) }
  let second = invoke(probe, [probe.display()], configured.build, work, ninja)?
  if second.code != 0 { return Err(OracleError.Invalid(f"{kind} rebuilt probe failed: {second.output}")) }
  let final = run_build(ninja, configured.build, work)?
  if final.code != 0 or edges(final) != 0 { return Err(OracleError.Invalid(f"{kind} final no-op failed: {final.output}")) }
  print f"{kind}: setup=0 build=0 initial_edges={edges(initial)} noop={edges(idle)} header_rebuild_edges={edges(rebuilt)} final_noop={edges(final)} before={first.output.trim()} after={second.output.trim()} custom={generated.trim()}"
  Ok(Observation(before: first.output, after: second.output, generated:, rebuild: edges(rebuilt)))
}

proc execute() -> Result[Int, Error] {
  let options = parse_options(args)?
  let values = options.values
  let root = p".".resolve()?
  let here = fp"{root}/tests/differential/muon"
  let scratch = fp"{root}/.work/tmp"
  scratch.mkdir()
  let temp = fs.tempdir_in(scratch)?
  defer { temp.close() }
  let work = temp.host_path()?
  let meson = fp"{values.get("--meson") ?? ""}".resolve()?
  let muon = fp"{values.get("--muon") ?? ""}".resolve()?
  let ninja = fp"{values.get("--ninja") ?? ""}".resolve()?
  let source = fp"{values.get("--muon-source") ?? ""}".resolve()?
  let gluon_name = values.get("--gluon") ?? ""
  if (gluon_name == "" and !options.reference_only) or (gluon_name != "" and options.reference_only) { return Err(OracleError.Invalid("provide --gluon or --reference-only")) }
  version_check("meson", meson, ["--version"], "1.12.1", root, work, ninja)
  version_check("muon", muon, ["version"], "muon 0.7.0", root, work, ninja)
  version_check("ninja", ninja, ["--version"], "1.13.2", root, work, ninja)
  if hash.sha256(muon)?.hex() != (values.get("--muon-sha256") ?? "") { return Err(OracleError.Invalid("muon executable checksum mismatch")) }
  let source_hash = hash.sha256(source)?.hex()
  if source_hash != "573a3137e2a478e84e71dbbaf874623f7bc9848cf3367c948016ed284e8d637c" { return Err(OracleError.Invalid("muon source checksum mismatch")) }
  print f"muon source: {source} sha256={source_hash} (caller asserts executable was built from this archive)"
  let wheel_name = values.get("--meson-wheel") ?? ""
  if wheel_name != "" {
    let wheel = fp"{wheel_name}".resolve()?
    let sum = hash.sha256(wheel)?.hex()
    if sum != "930bc7542cbd9f57009e182fd014eba48cf1a0180a7b9006d2d32d8f168d8b02" { return Err(OracleError.Invalid("meson wheel checksum mismatch")) }
    print f"meson wheel: {wheel} sha256={sum} (caller asserts executable uses it)"
  }
  if gluon_name != "" {
    let git = process.which("git")?
    let revision = invoke(git, ["git", "rev-parse", "HEAD"], root, work, ninja)?
    if revision.code != 0 or revision.output.trim() != (values.get("--gluon-revision") ?? "") { return Err(OracleError.Invalid("gluon revision assertion does not match checkout")) }
    let gluon = fp"{gluon_name}".resolve()?
    let digest = hash.sha256(gluon)?.hex()
    if digest == hash.sha256(meson)?.hex() or digest == hash.sha256(muon)?.hex() { return Err(OracleError.Invalid("gluon equals a reference")) }
    print f"gluon: {gluon} sha256={digest} asserted_checkout={revision.output.trim()}"
  }
  let reference = observe("meson", meson, ninja, here, work)?
  let actual = observe("muon", muon, ninja, here, work)?
  let candidate = if options.inject_mismatch { Observation(before: "injected mismatch", after: actual.after, generated: actual.generated, rebuild: actual.rebuild) } else { actual }
  if reference.before != "42\n" or reference.after != "43\n" or reference.generated != "generated\n" { return Err(OracleError.Invalid("unexpected Meson fixture output")) }
  if candidate != reference {
    print f"MISMATCH fixture: meson({describe(reference)}) muon({describe(candidate)})"
    return Ok(1)
  }
  print "MATCH fixture: option, custom output, dependency propagation and idle rebuild"
  let difference = fp"{work}/difference"
  let _ = fs.copy_tree(fp"{here}/difference", difference)?
  let ref_diff = setup(meson, "meson", difference, fp"{work}/difference-meson", [], work, ninja)?
  let muon_diff = setup(muon, "muon", difference, fp"{work}/difference-muon", [], work, ninja)?
  if ref_diff.run.code != 0 or muon_diff.run.code == 0 or muon_diff.run.output.find("target declared with no linkable sources") == null { return Err(OracleError.Invalid(f"difference probe unexpected: meson={ref_diff.run.output} muon={muon_diff.run.output}")) }
  print "KNOWN DIFFERENCE empty target sources: Meson accepts, Muon rejects (documented)"
  if gluon_name == "" {
    print "INCOMPLETE gluon: no same-revision executable supplied"
    return Ok(2)
  }
  let observed = observe("gluon", fp"{gluon_name}".resolve()?, ninja, here, work)?
  if observed != reference {
    print f"MISMATCH fixture: meson({describe(reference)}) gluon({describe(observed)})"
    return Ok(1)
  }
  print "MATCH gluon fixture (source revision asserted by caller)"
  Ok(0)
}

match execute() {
  Ok(status) => { exit status }
  Err(failure) => {
    eprint f"INCOMPLETE: {failure.message}"
    exit 2
  }
}
