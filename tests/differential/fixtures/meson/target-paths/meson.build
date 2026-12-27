project('target-paths', 'c')

subdir('sub')

# Both libraries together answer as the shared one.
assert(both.full_path() == both.get_shared_lib().full_path())
assert(both.found())
assert(both.name() == 'both')
assert(tool.outdir() == 'sub')

test('paths of targets in a subdirectory', find_program('check.sh'),
  args: [
    tool.full_path(),
    versioned.full_path(),
    both.full_path(),
    both.get_static_lib().full_path(),
    made.full_path(),
    made[1].full_path(),
  ],
  env: ['TOOL=@0@'.format(tool.full_path())],
  depends: [tool, versioned, both, both.get_static_lib(), made],
)

# Only linking the whole library brings in the object that nothing refers to.
registered = declare_dependency(link_with: static_library('registered', 'registered.c'))
test('a dependency linked whole',
  executable('whole', 'whole.c', dependencies: registered.as_link_whole()))

# Both kinds of library have one name, and so has a program that links one of them.
foreach library, value : {'shared': both.get_shared_lib(), 'static': both.get_static_lib()}
  test(library + ' library',
    executable(library, 'expect.c', link_with: value, c_args: '-DEXPECTED=' + {'shared': '3', 'static': '2'}[library]))
endforeach
test('program with the name of its library', same_name)

executable('objects', 'main.c', objects: both.extract_all_objects(recursive: true))
