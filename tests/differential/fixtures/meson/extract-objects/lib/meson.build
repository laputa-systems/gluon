length = files('length.c')
made = custom_target('made.cc', input: 'made.cc.in', output: 'made.cc', command: [find_program('cp'), '@INPUT@', '@OUTPUT@'])
cpp = library('cpp', 'text.cc', length, made)
