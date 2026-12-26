project('extract-unknown-source', 'c')
library = static_library('library', 'known.c')
executable('main', 'main.c', objects: library.extract_objects('main.c'))
