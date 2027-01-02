##! Build the Linux gluon release programs against Crabc and test them. Run it with bootstrap/buildlib-tasks.
const RELEASE = ["build", "--locked", "--profile", "dist", "-Z", "build-std=std", "-Z", "build-std-features="]
const TEST = ["test", "--locked", "--quiet", "--no-fail-fast", "--workspace", "--lib", "--bins", "--tests", "-Z", "build-std=std"]

proc run_program(program: Str, arguments: List[Str]) -> Result[Unit, Error] {
  let status = process.run(process.command_argv(program, arguments))?
  exit status.shell_code()? unless status.ok
}

# Cargo for a Linux target that links the Crabc libc pinned in crabc.lock.json.
proc crabc_cargo(target: Str, options: List[Str], arguments: List[Str]) -> Result[Unit, Error] {
  let entry = f"{env.get("XSH_MODULE_PATH")?}/crabc_cargo.xsh"
  let xsh = p"/proc/self/exe".readlink()?.display()
  let pins = ["--lock", "tasks/crabc.lock.json", "--target", target, "--cache", ".work/crabc"]
  run_program(xsh, ["xsh", entry, "--", "--"] + pins + options + ["--"] + arguments)
}

# The tests run on this machine, so the target must have its architecture.
cli main(target: Str) {
  let supported = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"]
  fail f"unsupported release target: {target}" unless target in supported
  let binaries = [f"target/{target}/dist/{name}" for name in ["meson", "ninja", "gluon-build"]]
  crabc_cargo(target, [f"--binary={binary}" for binary in binaries], RELEASE)?
  for binary in binaries {
    print fp"{binary}.crabc-link.json".read_text()?
    run_program(binary, [binary, "--version"])?
  }
  # Several tests take ninja from PATH: give them the one just built, not an older install.
  let programs = fs.cwd()? / f"target/{target}/dist"
  env ({PATH: f"{programs}:{env.get("PATH")?}", GLUON_RELEASE_MESON: f"{programs}/meson"}) { crabc_cargo(target, [], TEST)? }
}
