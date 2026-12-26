project('test selection')

ok = find_program('true')
test('plain', ok)
test('fast', ok, suite: 'fast')
test('both', ok, suite: ['fast', 'net'], priority: 10)
test('net', ok, suite: 'net', priority: -5)
test('shared', ok)
subproject('other')
