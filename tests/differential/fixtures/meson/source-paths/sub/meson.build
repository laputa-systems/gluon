app = executable('app', 'main.c', shared)

custom_target(
  'names',
  output: 'names.txt',
  command: [app],
  capture: true,
  install: true,
  install_dir: 'share',
)

custom_target(
  'sub-paths',
  input: 'main.c',
  output: 'sub-paths.txt',
  command: ['echo', '@INPUT@', files('main.c'), '@SOURCE_ROOT@', '@CURRENT_SOURCE_DIR@'],
  capture: true,
  install: true,
  install_dir: 'share',
)
