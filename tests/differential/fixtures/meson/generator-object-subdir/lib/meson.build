objgen = generator(find_program('cc'),
  output: '@BASENAME@.obj',
  depfile: '@BASENAME@.obj.d',
  arguments: ['-c', '-MD', '-MF', '@DEPFILE@', '@EXTRA_ARGS@', '@INPUT@', '-o', '@OUTPUT@'])
lib = static_library('value', 'wrap.c', objgen.process('value.c', extra_args: '-DVALUE=41'))
