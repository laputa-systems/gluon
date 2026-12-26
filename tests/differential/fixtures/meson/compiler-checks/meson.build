project('compiler-checks', 'c', 'cpp', default_options: ['c_std=c11', 'cpp_std=c++17'])

# Writes what each check answers to a file, which is installed and compared with Meson's.
answers = []
include = include_directories('include')
headers = declare_dependency(include_directories: include, compile_args: '-DFROM_DEPENDENCY=5')
nested = declare_dependency(dependencies: headers)
local = '#include "local.h"'

foreach language : ['c', 'cpp']
  compiler = meson.get_compiler(language)
  maths = declare_dependency(dependencies: compiler.find_library('m', required: false))
  found = {
    # A builtin is found by its name without __builtin_, but not behind a header that lacks it.
    'builtin': compiler.has_function('popcountll'),
    'builtin_full_name': compiler.has_function('__builtin_expect'),
    'builtin_not_in_header': compiler.has_function('popcountll', prefix: '#include <string.h>'),
    'unknown_function': compiler.has_function('no_such_function'),
    'function': compiler.has_function('strlen'),
    'function_in_header': compiler.has_function('strlen', prefix: ['#include <stdio.h>', '#include <string.h>']),
    'function_in_library': compiler.has_function('fesetenv', dependencies: maths),
    'function_without_library': compiler.has_function('fesetenv'),
    'function_in_local_header': compiler.has_function('local_function', prefix: local, dependencies: nested),
    'links_without_library': compiler.links('extern "C" int fesetenv(const void *); int main() { return fesetenv(0); }'),
    'links_with_library': compiler.links(
      '#include <fenv.h>\nint main(void) { fenv_t env; fegetenv(&env); return fesetenv(&env); }', dependencies: maths),
    'links_include': compiler.links(local + '\nint main(void) { return LOCAL; }', include_directories: include),
    'compiles_include': compiler.compiles(local + '\nint use = LOCAL + FROM_DEPENDENCY;', dependencies: nested),
    'type': compiler.has_type('struct local', prefix: local, include_directories: include),
    'type_without_header': compiler.has_type('struct local'),
    'type_incomplete': compiler.has_type('struct unfinished', prefix: local, dependencies: headers),
    'type_array': compiler.has_type('const int[2]'),
    'member': compiler.has_member('struct local', 'wide', prefix: local, dependencies: headers),
    'members': compiler.has_members('struct local', 'wide', 'narrow', prefix: local, dependencies: headers),
    'member_missing': compiler.has_member('struct local', 'other', prefix: local, dependencies: headers),
    'size': compiler.sizeof('struct local', prefix: local, dependencies: headers),
    'size_unknown': compiler.sizeof('struct local'),
    'alignment': compiler.alignment('struct local', prefix: local, args: '-I' + meson.current_source_dir() / 'include'),
    'int': compiler.compute_int('LOCAL + FROM_DEPENDENCY', prefix: local, dependencies: headers),
    'define': compiler.get_define('LOCAL', prefix: local, dependencies: headers),
    'define_from_dependency': compiler.get_define('FROM_DEPENDENCY', dependencies: headers),
    'has_define': compiler.has_define('LOCAL', prefix: local, include_directories: include),
    'symbol': compiler.has_header_symbol('local.h', 'LOCAL', dependencies: nested),
    'header': compiler.has_header('local.h', dependencies: nested),
    # The language standard is an argument of every check, unless it is asked to leave it out.
    'standard': compiler.get_define('__STDC_VERSION__') + compiler.get_define('__cplusplus'),
    'standard_left_out': compiler.compute_int('__STRICT_ANSI__ + 0', no_builtin_args: true),
    'other_language_c': compiler.has_argument('-Wzero-as-null-pointer-constant'),
    'other_language_cpp': compiler.has_argument('-Wstrict-prototypes'),
    'other_language_rtti': compiler.has_argument('-fno-rtti'),
    'warning_in_args': compiler.compiles('int main(void) { int unused; return 0; }', args: '-Werror=unused-variable'),
    'warning_in_dependency': compiler.compiles(
      'int main(void) { int unused; return 0; }', dependencies: declare_dependency(compile_args: ['-Wall', '-Werror'])),
    'taken_back': compiler.get_define('FROM_DEPENDENCY', args: '-DFROM_DEPENDENCY=6', dependencies: headers),
    'optimized': compiler.has_define('__OPTIMIZE__', args: '-O2'),
    'not_optimized': compiler.has_define('__OPTIMIZE__'),
    'strings_together': compiler.get_define('STRINGS', prefix: '#define STRINGS "a" "b"'),
    'strings_adjacent': compiler.get_define('STRINGS', prefix: '#define STRINGS "a""b"'),
    'defined_empty': compiler.has_define('EMPTY', prefix: '#define EMPTY'),
    'file': compiler.compiles(files('sources/uses_neighbour.c')),
    'file_links': compiler.links(files('sources/uses_neighbour.c')),
    'large_files': compiler.get_define('_FILE_OFFSET_BITS'),
    'implicit_function': compiler.compiles('int main(void) { return undeclared(); }'),
    'attributes': compiler.get_supported_function_attributes('noreturn', 'counted_by', ['ifunc', 'section'], 'dllexport', 'optimize'),
    'attribute_in_cpp': compiler.has_function_attribute('alias'),
    'underscore_prefix': compiler.symbols_have_underscore_prefix(),
    'link_argument': compiler.has_link_argument('-lm'),
    'link_argument_unknown': compiler.has_link_argument('-Wl,--no-such-argument'),
    'link_argument_warning': compiler.has_link_argument('-Wl,-z,no-such-keyword'),
    'link_arguments': compiler.has_multi_link_arguments('-L/no/such/directory', '-lm'),
    'link_supported': compiler.get_supported_link_arguments('-Wl,--as-needed', '-Wl,-dead_strip', '-lno-such-library'),
    'supported': compiler.get_supported_arguments('-Wall', '-Wno-such-warning', '-Wjump-misses-init'),
  }
  foreach name, answer : found
    answers += '@0@ @1@: @2@'.format(language, name, answer)
  endforeach
  ran = compiler.run(local + '\n#include <stdio.h>\nint main(void) { printf("%d", LOCAL); return 3; }', dependencies: nested)
  answers += '@0@ run: @1@ @2@ @3@'.format(language, ran.compiled(), ran.returncode(), ran.stdout())
  broken = compiler.run('no code')
  answers += '@0@ run without a program: @1@ @2@ @3@'.format(language, broken.compiled(), broken.returncode(), broken.stdout())
endforeach

# A define can't be looked up when the code in front of it doesn't work.
answers += 'broken define: @0@'.format(subproject('broken-define', required: false).found())

configure_file(output: 'answers.txt', command: [find_program('printf'), '%s\n', answers], capture: true, install: true, install_dir: 'share')
