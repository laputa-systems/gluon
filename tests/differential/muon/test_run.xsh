error ControlError = Failed
type ResultLine = {code: Int, output: Str}

proc run_case(xsh: Path, argv: List[Str], root: Path, work: Path) -> Result[ResultLine, Error] {
  let out = fp"{work}/stdout"
  let err = fp"{work}/stderr"
  let script = fp"{root}/tests/differential/muon/run.xsh"
  let native_argv = [xsh, script, p"--", @[fp"{arg}" for arg in argv]]
  let status = process.run(process.command_argv(xsh, native_argv,
                                                cwd: root, stdout: out, stderr: err, timeout: 120s))?
  Ok(ResultLine(status.shell_code()?, out.read_text()? + err.read_text()?))
}

proc controls() {
  guard args.len() >= 2 else { return Err(ControlError.Failed("expected XSH binary and reference arguments")) }
  let xsh = fp"{args[0]}".resolve()?
  let root = p".".resolve()?
  let temp = fs.tempdir_in(fp"{root}/.work/tmp")?
  defer { temp.close() }
  let work = temp.host_path()?
  let references = args[1..]
  let normal = run_case(xsh, references, root, work)?
  if normal.code != 2 or normal.output.find("MATCH fixture:") == null or normal.output.find("KNOWN DIFFERENCE") == null or normal.output.find("INCOMPLETE gluon:") == null {
    return Err(ControlError.Failed(f"reference-only control failed: {normal.output}"))
  }
  let changed = run_case(xsh, [@references, "--inject-mismatch"], root, work)?
  if changed.code != 1 or changed.output.find("MISMATCH fixture:") == null {
    return Err(ControlError.Failed(f"mismatch control failed: {changed.output}"))
  }
  let absent = fp"{work}/missing"
  let missing = run_case(xsh, ["--meson", absent.display(), "--muon", absent.display(), "--ninja", absent.display(), "--muon-source", absent.display(), "--muon-sha256", "0", "--reference-only"], root, work)?
  if missing.code != 2 or missing.output.find("INCOMPLETE:") == null or missing.output.find("MATCH fixture:") != null {
    return Err(ControlError.Failed(f"missing tool control failed: {missing.output}"))
  }
  let bad_hash = run_case(xsh, [@references, "--muon-sha256", "0"], root, work)?
  if bad_hash.code != 2 or bad_hash.output.find("muon executable checksum mismatch") == null or bad_hash.output.find("MATCH fixture:") != null {
    return Err(ControlError.Failed(f"invalid checksum control failed: {bad_hash.output}"))
  }
  print "reference-only, injected mismatch, missing-tool and invalid-checksum controls passed"
  Ok()
}

match controls() {
  Ok(_) => {}
  Err(failure) => {
    eprint f"FAIL: {failure.message}"
    exit 1
  }
}
