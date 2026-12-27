tool = executable('tool', '../main.c')
versioned = shared_library('versioned', 'value.c', version: '1.2.3')
both = both_libraries('both', 'value.c',
  c_args: '-DVALUE=0',
  c_static_args: '-DSTATIC_VALUE=2',
  c_shared_args: '-DSHARED_VALUE=3',
)
made = custom_target('made', output: ['one', 'two'], command: ['touch', '@OUTPUT@'])
same_name = executable('versioned', '../expect.c', link_with: versioned, c_args: '-DEXPECTED=1')
