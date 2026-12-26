project('parallel')

busy = find_program('busy.sh')
test('together 1', busy, args: 'together')
test('together 2', busy, args: 'together')
test('alone 1', busy, args: 'alone', is_parallel: false)
test('alone 2', busy, args: 'alone', is_parallel: false)
