project('child', 'cpp')
generated = configure_file(input: 'probe.in', output: 'probe.cpp', copy: true)
executable('child-default', generated, cpp_args: ['-DEXPECT=0'])
executable('child-on', generated, override_options: ['cpp_debugstl=true'], cpp_args: ['-DEXPECT=1'])
