project('generated-header-directories', 'c')

# The headers are in the build tree's api/gen, which only their targets' commands fill, and
# are included from its parent directory.
api = include_directories('api')
subdir('api')
subdir('use')
