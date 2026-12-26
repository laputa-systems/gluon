project('gtest junit', 'c')

sh = find_program('sh')
test('passing', sh, args: ['-c', 'exit 0'], suite: 'alpha')
test('failing', sh, args: ['-c', 'exit 1'], suite: 'alpha')
test('skipping', sh, args: ['-c', 'exit 77'], suite: 'beta')
test('tap', sh, args: ['-c', 'printf "1..2\nok 1 first\nnot ok 2 second\n"'],
  protocol: 'tap', suite: 'beta')
test('unit', find_program('unit.sh'), protocol: 'gtest', suite: 'core')
