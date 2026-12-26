project('subproject-paths', 'c')

owner = 'parent'
cat = [find_program('sh'), '-c', 'cat "$0" >"$1"', '@INPUT@', '@OUTPUT@']

configure_file(input: 'configured.h.in', output: 'configured.h', configuration: {'OWNER': owner})
header = custom_target('header', input: 'generated.txt', output: 'generated.h', command: cat)
source = custom_target('source', input: files('made.txt'), output: 'made.c', command: cat)
processor = generator(find_program('sh'), output: '@BASENAME@.c', arguments: ['-c', 'cat "$0" >"$1"', '@INPUT@', '@OUTPUT@'])
library = static_library('library', 'library.c')
program = executable(
  'program',
  'main.c',
  header,
  source,
  processor.process('processed.def'),
  link_with: library,
  include_directories: 'include',
)
test('program', program)
test('objects', executable('objects', objects: program.extract_all_objects(recursive: true), link_with: library))

subdir('deep')
test('uses', executable('uses', 'uses.c', processor.process(deeper), dependencies: used))
test('tool', find_program('tool.sh'))
test('reads', find_program('cat'), args: files('owner.txt'))
test('workdir', find_program('cat'), args: 'owner.txt', workdir: meson.current_source_dir())

# What a definition file reads at setup, seen through a test's arguments.
fs = import('fs')
test(
  'setup',
  find_program('echo'),
  args: [
    fs.read('owner.txt').strip(),
    run_command('cat', 'owner.txt', check: true).stdout().strip(),
    run_command('tool.sh', check: true).stdout().strip(),
    run_command('sh', '-c', 'cat "$MESON_SOURCE_ROOT/$MESON_SUBDIR/owner.txt"', check: true).stdout().strip(),
    meson.get_compiler('c').compiles(probe[0], name: 'probe').to_string(),
    fs.is_file('only-in-parent.txt').to_string(),
    find_program('only-in-parent.sh', required: false).found().to_string(),
    fs.relative_to(meson.current_source_dir(), meson.global_source_root()),
    fs.relative_to(meson.current_build_dir(), meson.global_build_root()),
    fs.relative_to(meson.project_source_root(), meson.global_source_root()),
    fs.relative_to(meson.project_build_root(), meson.global_build_root()),
  ],
)
install_data('owner.txt', install_dir: 'share' / owner)
subproject('inner')
subproject('other')
