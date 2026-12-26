project('child', meson_version: '>=1.1')
data = configuration_data()
data.set('CHILD', get_option('probe'))
configure_file(input: 'value.in', output: 'value.txt', configuration: data)
