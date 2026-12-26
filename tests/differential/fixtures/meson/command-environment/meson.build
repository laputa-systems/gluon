project('command-environment')

# A command that gets an environment object keeps the rest of its environment.
shell = find_program('sh')
script = ' '.join([
  'case $PATH in /first:/second:/*:/last) echo "PATH extended" ;; *) echo "PATH replaced" ;; esac;',
  'echo "$SET $NEW ${HOME-no HOME}"',
])

changes = environment()
changes.prepend('PATH', '/first', '/second')
changes.append('PATH', '/last')
changes.set('SET', 'a', 'b', separator: ';')
changes.append('SET', 'c')
changes.prepend('NEW', 'value')
changes.unset('HOME')

run = run_command(shell, '-c', script, env: changes, check: true)
configure_file(output: 'run.txt', configuration: {'RUN': run.stdout()}, input: 'run.in', install: true, install_dir: 'share')
custom_target(output: 'target.txt', capture: true, command: [shell, '-c', script], env: changes,
  install: true, install_dir: 'share')
custom_target(output: 'dict.txt', capture: true, command: [shell, '-c', 'echo "$ONE $TWO"'], env: {'ONE': '1', 'TWO': 'x y'},
  install: true, install_dir: 'share')
custom_target(output: 'list.txt', capture: true, command: [shell, '-c', 'echo "$ONE $TWO"'], env: ['ONE=1', 'TWO=2=3'],
  install: true, install_dir: 'share')
run_target('show', command: [shell, '-c', 'case $PATH in /first:/second:/*:/last) ;; *) exit 1 ;; esac'], env: changes)
