project('source-paths', 'c')

shared = files('shared.c')
subdir('sub')

custom_target(
  'paths',
  input: 'shared.c',
  output: 'paths.txt',
  command: ['echo', '@INPUT@', '@INPUT0@', files('shared.c'), '@SOURCE_ROOT@', '@BUILD_ROOT@', '@CURRENT_SOURCE_DIR@'],
  capture: true,
  install: true,
  install_dir: 'share',
)
