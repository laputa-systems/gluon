sub = subproject('sub').get_variable('dep')
test('use', executable('use', 'main.c', value_h, include_directories: api, dependencies: sub))
