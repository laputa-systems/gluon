project('install-failure', default_options: ['install_umask=022'])

install_data('data.txt', install_dir: 'share')
meson.add_install_script('sh', '-c', 'exit 3', skip_if_destdir: false)
meson.add_install_script('sh', '-c', 'touch "$MESON_INSTALL_DESTDIR_PREFIX/after-the-failure"')
