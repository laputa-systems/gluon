project('inner', 'c')

compiler = meson.get_compiler('c')
answers = [
  'inner cflags: ' + compiler.get_define('FROM_CFLAGS'),
  'inner links: @0@'.format(compiler.links(
    '#include <fenv.h>\nint main(void) { fenv_t env; fegetenv(&env); return fesetenv(&env); }')),
]
