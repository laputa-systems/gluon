project('both-libraries-static', 'c', default_options: ['default_both_libraries=static'])

both = both_libraries('value', 'value.c', c_static_args: '-DVALUE=0', c_shared_args: '-DVALUE=1')
assert(both.full_path() == both.get_static_lib().full_path())
test('linked', executable('linked', 'main.c', link_with: both))
test('linked whole', executable('whole', 'main.c', dependencies: declare_dependency(link_with: both).as_link_whole()))
