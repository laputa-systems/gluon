project('args-options', 'c', 'cpp', default_options: ['cpp_args=-DFIRST=1 -DSECOND="2 3"', 'cpp_link_args=[\'-lm\', "-lc"]'])

# An option for compiler or linker arguments takes words as a command line does, or an array.
answers = []
foreach option : ['c_args', 'c_link_args', 'cpp_args', 'cpp_link_args']
  answers += '@0@: @1@'.format(option, get_option(option))
endforeach
foreach language : ['c', 'cpp']
  answers += '@0@: @1@ @2@'.format(language, meson.get_compiler(language).get_define('FIRST'),
    meson.get_compiler(language).get_define('SECOND'))
endforeach

configure_file(output: 'answers.txt', command: [find_program('printf'), '%s\n', answers], capture: true, install: true, install_dir: 'share')
executable('app', 'main.c')
