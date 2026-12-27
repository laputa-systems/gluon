project('same-name-suffixes', 'c')

# A suffix of its own makes a target another one, for programs and for each kind of library.
foreach suffix, value : {'one': '1', 'two': '2'}
  arguments = ['-DVALUE=' + value]
  program = executable('same', 'main.c', c_args: arguments, name_suffix: suffix, install: true)
  shared = shared_library('same', 'value.c', c_args: arguments, name_suffix: suffix, install: true)
  static = static_library('same', 'value.c', c_args: arguments, name_suffix: suffix + 'a', install: true)
  test('program ' + suffix, program, args: value)
  test('shared ' + suffix, executable('shared-' + suffix, 'main.c', c_args: '-DLIBRARY', link_with: shared), args: value)
  test('static ' + suffix, executable('static-' + suffix, 'main.c', c_args: '-DLIBRARY', link_with: static), args: value)
endforeach
executable('same', 'main.c', c_args: '-DVALUE=3', install: true)
