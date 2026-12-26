project('extract-objects', 'c', 'cpp')

subdir('lib')

# The C++ objects need the C++ linker, though these targets have only C sources.
test('every', executable('every', 'main.c', objects: cpp.extract_all_objects(recursive: false)))
test('named', executable('named', 'main.c', objects: [cpp.extract_objects('text.cc'), cpp.extract_objects(length, made)]))
archive = static_library('archive', objects: cpp.extract_all_objects(recursive: false))
test('archive', executable('through-archive', 'main.c', link_with: archive))
# Only one of the library's sources: `other` defines the rest itself.
test('one', executable('one', 'main.c', 'other.c', objects: cpp.extract_objects('text.cc')))
test('generated', executable('generated', 'plain.c', made))
