project('run-targets', 'c')

# Each run target checks what it gets, so the exit status says whether it is right.
check = find_program('check.sh')
tool = executable('tool', 'main.c', build_by_default: false)
libs = both_libraries('libs', 'libs.c', build_by_default: false)
made = custom_target('made', output: 'made.txt', command: ['touch', '@OUTPUT@'])

shown = run_target('show', command: [check, 'arguments', files('two words'), tool, made],
  depends: libs, env: {'EXTRA': 'a b'})
run_target('by-name', command: ['check.sh', 'fails'])
run_target('stamp', command: ['touch', 'stamp.txt'])
alias_target('pair', libs)
alias_target('everything', shown, [made, tool])
subdir('sub')
subproject('child')

# Runs after the targets above, in the order of test-commands.
test('built by name', check, args: ['built', meson.current_build_dir()])
