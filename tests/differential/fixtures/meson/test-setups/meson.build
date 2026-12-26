project('setups')

probe = find_program('probe.sh')
add_test_setup('normal', is_default: true, exclude_suites: 'slow', env: 'MODE=normal')
add_test_setup('wrapped', exe_wrapper: [find_program('env'), 'MODE=wrapped'])
add_test_setup('patient', timeout_multiplier: 10, env: {'MODE': 'patient'})
test('quick', probe, args: 'x')
test('slow', probe, suite: 'slow')
test('late', find_program('sh'), args: ['-c', 'sleep 1.5'], timeout: 1, suite: 'slow')
