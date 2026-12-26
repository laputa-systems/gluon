project('broken', 'c')

executable('broken-program', files('broken.c'), install: true)
install_data('b.txt')
configure_file(input: 'b.txt', output: 'copied', copy: true, install: true, install_dir: 'share/broken')
meson.add_install_script('sh', '-c', 'exit 9')
error('the parent does not require this subproject')
