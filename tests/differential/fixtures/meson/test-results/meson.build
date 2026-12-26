project('test results', 'c')

probe = executable('probe', 'probe.c')
helper = executable('helper', 'probe.c', build_by_default: false)
subdir('lib')
needs_lib = executable('needs-lib', 'needs-lib.c', link_with: lib)

test('pass', probe)
test('fail', probe, args: ['1'])
test('skip', probe, args: ['77'])
test('hard error', probe, args: ['99'])
test('signal', probe, args: ['abort'])
test('expected fail', probe, args: ['1'], should_fail: true)
test('unexpected pass', probe, should_fail: true)
test('expected signal', probe, args: ['abort'], expected_fail: true)
test('skip that should fail', probe, args: ['77'], should_fail: true)
test('error that should fail', probe, args: ['99'], should_fail: true)
test('exit code', probe, args: ['3'], expected_exitcode: 3)
test('wrong exit code', probe, args: ['0'], expected_exitcode: 3)
test('with:colon', probe)

# Arguments that are files, targets and programs.
test('arguments', probe, args: ['0', '', 'two words', files('check.sh'), helper, probe])
test('arguments elsewhere', probe, args: ['0', files('check.sh'), helper], workdir: meson.current_source_dir() / 'lib')

env = environment({'FIRST': '1', 'SECOND': ['a', 'b']})
env.append('SECOND', 'c', 'd')
env.prepend('SECOND', 'z', separator: ';')
env.append('THIRD', 'only')
test('environment', probe, env: env)
test('environment list', probe, env: ['FIRST=1', 'SECOND=a=b'])
test('environment dictionary', probe, env: {'FIRST': 'x'})
# Meson 1.12.1 ignores this one.
unset = environment()
unset.unset('HOME')
test('environment unset', probe, env: unset)

test('library', needs_lib)
test('library path', probe, depends: needs_lib)
test('script', find_program('check.sh'), args: [files('probe.c'), probe])
test('plain script', find_program('plain.sh'), args: ['x'])
# files() is an array, which test() flattens.
test('script from files', files('plain.sh'), args: ['x'])
test('script from an array', [files('plain.sh')], args: ['x'])

made = custom_target('made', input: 'check.sh', output: ['made.sh', 'made.txt'],
  command: [find_program('sh'), '-c', 'cp "$0" "$1" && chmod +x "$1" && : >"$2"', '@INPUT@', '@OUTPUT@'])
test('custom target', made, args: [made[1], probe])

benchmark('speed', probe, args: ['0'])
benchmark('slow', probe, args: ['1'])
