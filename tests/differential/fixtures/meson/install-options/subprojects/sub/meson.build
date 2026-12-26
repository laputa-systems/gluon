project('sub', 'c')

# Every kind of install statement reads from this subproject's own directory.
executable('sub-program', files('sub.c'), install: true)
install_data('s.txt')
install_data(files('s.txt'), install_dir: 'share/sub-files')
install_headers('s.h')
install_man('man/s.3')
install_subdir('tree', install_dir: 'share/sub-tree')
install_emptydir('share/sub-empty')
install_symlink('sub-link', pointing_to: 's.txt', install_dir: 'share/sub')
configure_file(input: 's.txt', output: 'copied', copy: true, install: true, install_dir: 'share/sub')
custom_target(
  'sub-generated',
  output: 'sub-generated.txt',
  command: ['touch', '@OUTPUT@'],
  install: true,
  install_dir: 'share/sub',
)
meson.add_install_script('sh', '-c', 'mkdir -p "$MESON_INSTALL_DESTDIR_PREFIX" && touch "$MESON_INSTALL_DESTDIR_PREFIX/sub-script"')
subdir('more')
subproject('nest')
shared_file = files('s.txt')
