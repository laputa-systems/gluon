project('a different name')

ok = find_program('true')
test('shared', ok)
test('fast', ok, suite: 'fast')
test('broken', find_program('false'), suite: 'broken')
