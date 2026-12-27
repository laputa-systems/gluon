project('custom-target-files', 'c')

# Writes its arguments to the file that the last one names.
record = executable('record', 'record.c')
subdir('sub')
include = {'install': true, 'install_dir': 'share', 'build_by_default': true}

# The files of built targets as inputs.
foreach name, input : {
  'program': program,
  'shared': shared,
  'static': both.get_static_lib(),
  'both': both,
  'custom': made,
  'several': [program, made[1], 'one.c.in'],
  'objects': shared.extract_all_objects(recursive: false),
}
  custom_target(name, input: input, output: name + '.txt', command: [record, '@INPUT@', '@INPUT0@', '@OUTPUT@'], kwargs: include)
endforeach

# With extracted objects, an output can have any name of its own, or that of a file before them.
objects = shared.extract_all_objects(recursive: false)
custom_target(input: objects, output: 'FILENAMES.txt', command: [record, '@INPUT@', '@OUTPUT@'], kwargs: include)
custom_target(input: ['two.in', objects], output: '@BASENAME0@.objects', command: [record, '@INPUT@', '@OUTPUT@'], kwargs: include)

# Names made from the names of the inputs.
custom_target(
  input: 'one.c.in',
  output: ['@BASENAME@.names', '@PLAINNAME@.more'],
  command: [record, '@PLAINNAME@', 'x-@BASENAME@', '@OUTDIR@', '@PRIVATE_DIR@', '@OUTPUT1@', '@OUTPUT0@'],
  kwargs: include,
)
custom_target(
  input: ['one.c.in', 'two.in'],
  output: 'numbered.txt',
  command: [record, '@PLAINNAME1@', '@BASENAME0@', '@INPUT1@', 'a\\b', '@SOURCE_ROOT@', '@CURRENT_SOURCE_DIR@', '@BUILD_ROOT@', '@OUTPUT@'],
  kwargs: include,
)

# Targets without a name have that of their first output, so each is linked to its own user.
first = custom_target(output: 'first.h', command: [record, '#define FIRST 1', '@OUTPUT@'])
second = custom_target(output: 'second.h', command: [record, '#define SECOND 1', '@OUTPUT@'])
executable('uses', 'uses.c', first, second)
