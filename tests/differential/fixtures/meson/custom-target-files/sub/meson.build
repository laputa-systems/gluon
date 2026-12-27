program = executable('program', '../main.c')
shared = shared_library('shared', 'value.c', version: '1.2.3')
both = both_libraries('both', 'value.c', c_static_args: '-DSTATIC')
made = custom_target('made', output: ['made1', 'made2'], command: [record, '@OUTPUT0@', '@OUTPUT1@', '@OUTPUT1@'])
