project('install-options', 'c', version: '1.0', default_options: ['libdir=lib', 'install_umask=022'])

# Targets, whose tag comes from what they are.
executable('program', 'main.c', install: true)
executable('helper', 'main.c', install: true, install_dir: 'libexec/helpers')
shared_library('versioned', 'lib.c', version: '1.2.3', install: true)
static_library('archive', 'lib.c', install: true)
library('tagged', 'lib.c', install: true, install_tag: 'custom')

touch = ['touch', '@OUTPUT@']
custom_target(
  'one-directory-each',
  output: ['made.h', 'made.txt'],
  command: touch,
  install: true,
  install_dir: [get_option('includedir'), get_option('datadir')],
)
custom_target(
  'one-output-only',
  output: ['kept.h', 'not-installed.txt'],
  command: touch,
  install: true,
  install_dir: ['include', false],
  install_tag: ['devel', false],
)
custom_target(
  'one-tag-each',
  output: ['first.out', 'second.out'],
  command: touch,
  install: true,
  install_dir: 'lib',
  install_tag: ['custom', 'runtime'],
  install_mode: 'rwxr-x---',
)
custom_target('translation', output: 'x.mo', command: touch, install: true, install_dir: get_option('localedir') / 'de')
custom_target('unbuilt', output: 'unbuilt.txt', command: touch, install: true, install_dir: 'share', build_by_default: false)

install_headers('a.h', 'inc/b.h')
install_headers('inc/b.h', subdir: 'prefix', preserve_path: true, install_tag: 'custom')

# Data, whose tag comes from where it goes.
install_data('data.txt')
install_data('data.txt', install_dir: get_option('bindir'), rename: 'tool', install_mode: 'rwxr-xr-x')
install_data(files('sub1/one.txt'), 'tool.sh', install_dir: 'lib/data')
install_data('data.txt', install_dir: 'lib/pkgconfig', rename: 'data.pc')
install_data('data.txt', install_dir: 'share/installed-tests/m')
install_data('data.txt', install_dir: 'share/systemtap')
install_data('data.txt', install_dir: 'share/tagged', install_tag: 'custom')
install_data('sub1/one.txt', install_dir: 'share/kept', preserve_path: true)

install_man('m.1', 'n.5')
install_man('l.de.1', locale: 'de')
install_man('m.1', install_dir: 'share/custom', install_tag: 'custom')

install_subdir('tree', install_dir: 'share')
install_subdir(
  'tree',
  install_dir: 'include',
  strip_directory: true,
  exclude_files: 'deep/z.txt',
  install_mode: 'rw-r-----',
)
install_subdir('tree', install_dir: 'lib/tagged', install_tag: 'custom', exclude_directories: 'deep')

install_emptydir('share/empty', install_mode: 'rwx------')
install_emptydir('bin/empty')
install_symlink('link', pointing_to: 'program', install_dir: 'bin')
install_symlink('tagged-link', pointing_to: '../x', install_dir: 'share', install_tag: 'custom')

configure_file(input: 'data.txt', output: 'copied.txt', copy: true, install: true, install_dir: 'share')
configure_file(
  input: 'data.txt',
  output: 'copied.pc',
  copy: true,
  install: true,
  install_dir: 'lib/pkgconfig',
  install_tag: 'custom',
)
configure_file(input: 'data.txt', output: 'copied-program', copy: true, install: true, install_dir: 'bin')

leave = 'mkdir -p "$MESON_INSTALL_DESTDIR_PREFIX" && touch "$MESON_INSTALL_DESTDIR_PREFIX/'
meson.add_install_script('sh', '-c', leave + 'script"')
meson.add_install_script('sh', '-c', leave + 'runtime-script"', install_tag: 'runtime')

subdir('sub1')
sub = subproject('sub')
subproject('nest')
subproject('broken', required: false)

# A file belongs to the project that named it, whoever installs it.
install_data(sub.get_variable('shared_file'), install_dir: 'share/from-sub')
