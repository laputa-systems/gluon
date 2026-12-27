##! Checks run.xsh with a small project and altered copies of the reference tools: each kind of
##! difference has to fail, and each missing input has to be reported as not run.

error ControlError = Failed
type Ran = {code: Int, output: Str}

const build_file = """project('small', 'c')
install_data('data.txt', install_dir: 'share')
test('small', executable('small', 'main.c', install: true))
"""

proc write_program(file: Path, text: Str) -> Result[Unit, Error] {
  file.write(text)?
  file.chmod(0o755)?
  Ok()
}

# A `meson` that runs the reference and, after `command`, `after`. $DESTDIR is the installed tree.
proc altered_tools(dir: Path, meson: Path, ninja: Path, command: Str, after: Str) -> Result[Unit, Error] {
  dir.mkdir(parents: true)?
  write_program(fp"{dir}/meson", f"#!/bin/sh\n{meson} \"$@\" || exit $?\nif [ \"$1\" = {command} ]; then :; {after}; fi\n")?
  write_program(fp"{dir}/ninja", f"#!/bin/sh\nexec {ninja} \"$@\"\n")
}

proc manifest(sha256: Str, options: Str) -> Str {
  f"""[{{"name": "small", "version": "1", "url": "https://localhost.invalid/small-1.tar.gz", "sha256": "{sha256}", "edits": [], "options": [{options}]}}]"""
}

proc controls(xsh: Path, meson: Path, ninja: Path, work: Path) -> Result[Unit, Error] {
  let source = fp"{work}/small-1"
  source.mkdir()?
  fp"{source}/meson.build".write(build_file)?
  fp"{source}/data.txt".write("data\n")?
  fp"{source}/main.c".write("int main(void) { return 0; }\n")?
  let archives = fp"{work}/archives"
  archives.mkdir()?
  let packed = fp"{archives}/small-1.tar.gz"
  run tar -C $work -czf $packed small-1
  let digest = hash.sha256(packed)?.hex()
  let empty = fp"{work}/empty"
  empty.mkdir()?
  let other_result = "sed -i s/OK/FAIL/ \"$3/meson-logs/testlog.json\""
  let cases = [
    {name: "same", after: ":", sha256: digest, options: "", archives: archives, code: 0, says: "PASS small 1: 6 installed paths, 1 tests"},
    {name: "changed content", after: "echo other > \"$DESTDIR/usr/share/data.txt\"", sha256: digest, options: "", archives: archives, code: 1, says: "differs: usr/share/data.txt"},
    {name: "changed mode", after: "chmod 600 \"$DESTDIR/usr/share/data.txt\"", sha256: digest, options: "", archives: archives, code: 1, says: "differs: usr/share/data.txt"},
    {name: "missing file", after: "rm \"$DESTDIR/usr/bin/small\"", sha256: digest, options: "", archives: archives, code: 1, says: "missing: usr/bin/small"},
    {name: "added file", after: "touch \"$DESTDIR/usr/more\"", sha256: digest, options: "", archives: archives, code: 1, says: "only with Gluon: usr/more"},
    {name: "other test result", after: other_result, sha256: digest, options: "", archives: archives, code: 1, says: "differs: test small"},
    {name: "failed install", after: "exit 3", sha256: digest, options: "", archives: archives, code: 1, says: "Meson: installed; Gluon: install"},
    {name: "missing archive", after: ":", sha256: digest, options: "", archives: empty, code: 2, says: "NOT RUN small 1: "},
    {name: "other archive", after: ":", sha256: "0", options: "", archives: archives, code: 2, says: "NOT RUN small 1: "},
    {name: "no setup with either", after: ":", sha256: digest, options: "\"-Dunknown=1\"", archives: archives, code: 2, says: "NOT RUN small 1: setup fails here"},
  ]
  for case in cases {
    let tools = fp"{work}/tools"
    tools.remove()?
    altered_tools(tools, meson, ninja, if case.after == other_result { "test" } else { "install" }, case.after)?
    let projects = fp"{work}/projects.json"
    projects.write(manifest(case.sha256, case.options))?
    let kept = case.archives
    let scratch = fp"{work}/scratch"
    let ran = run.capture --text --timeout=120s $xsh tests/consumers/run.xsh -- $meson $ninja $tools --projects $projects --archives $kept --work $scratch
    let code = ran.status.exit_code()?
    if code != case.code or ran.stdout.find(case.says) == null {
      return Err(ControlError.Failed(f"{case.name}: exit {code}, expected {case.code} and \"{case.says}\":\n{ran.stdout}{ran.stderr}"))
    }
    print f"ok {case.name}: exit {code}"
  }
  # A Gluon that serves as its own reference would agree with itself.
  let disguised = fp"{work}/disguised"
  disguised.mkdir()?
  write_program(fp"{disguised}/ninja", "#!/bin/sh\n[ \"$1\" = --version ] && echo " + "$(" + f"{ninja} --version)\n")?
  let tools = fp"{work}/tools"
  let false_ninja = fp"{disguised}/ninja"
  let ran = run.capture --text --timeout=120s $xsh tests/consumers/run.xsh -- $meson $false_ninja $tools
  let code = ran.status.exit_code()?
  if code != 2 or ran.stderr.find("isn't upstream's ninja") == null {
    return Err(ControlError.Failed(f"disguised reference: exit {code}, expected 2:\n{ran.stdout}{ran.stderr}"))
  }
  print f"ok disguised reference: exit {code}"
  Ok()
}

cli main(xsh: Path, meson: Path, ninja: Path) {
  tempdir work {
    match controls(xsh.resolve()?, meson.resolve()?, ninja.resolve()?, work) {
      Ok(_) => print "every control passed"
      Err(failure) => {
        eprint f"FAIL: {failure.message}"
        exit 1
      }
    }
  }
}
