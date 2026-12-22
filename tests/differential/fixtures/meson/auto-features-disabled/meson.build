project('auto-features-disabled', 'c')
docs = get_option('docs')
tool = find_program('gluon-missing-tool', required: docs)
executable('hello', 'main.c', c_args: ['-DDISABLED=' + docs.disabled().to_string('1', '0'), '-DFOUND=' + tool.found().to_string('1', '0')])
