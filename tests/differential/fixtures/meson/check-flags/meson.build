project('check-flags', 'c', 'cpp')

# CFLAGS, LDFLAGS and the like are arguments of every check, and CFLAGS is for linking too.
answers = []
foreach language : ['c', 'cpp']
  compiler = meson.get_compiler(language)
  found = {
    'cppflags': compiler.compute_int('FROM_CPPFLAGS'),
    'cflags': compiler.get_define('FROM_CFLAGS'),
    'cxxflags': compiler.has_define('FROM_CXXFLAGS'),
    'compiles': compiler.compiles('int size[FROM_CFLAGS];'),
    'replaced': compiler.get_define('REPLACED', args: '-DREPLACED=5'),
    'optimizes': compiler.has_define('__OPTIMIZE__'),
    'links_library': compiler.links(
      '#include <fenv.h>\nint main(void) { fenv_t env; fegetenv(&env); return fesetenv(&env); }'),
    'argument': compiler.has_argument('-Wall'),
    'link_argument': compiler.has_link_argument('-lm'),
  }
  foreach name, answer : found
    answers += '@0@ @1@: @2@'.format(language, name, answer)
  endforeach
endforeach
answers += subproject('inner').get_variable('answers')

configure_file(output: 'answers.txt', command: [find_program('printf'), '%s\n', answers], capture: true, install: true, install_dir: 'share')

# Only links with the --coverage from CFLAGS.
executable('app', 'main.c')
