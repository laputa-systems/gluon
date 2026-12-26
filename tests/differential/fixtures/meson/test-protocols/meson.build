project('protocols')

sh = find_program('sh')
foreach name, output : {
  'good': '1..2\nok 1 - one\nok 2 # SKIP later',
  'bad': '1..2\nok 1\nnot ok 2 - two',
  'todo': '1..2\nok 1\nnot ok 2 # TODO',
  'todo passes': '1..1\nok 1 # TODO',
  'all skipped': '1..0 # SKIP no display',
  'silent': '',
  'too few': '1..3\nok 1',
  'plan last': 'ok 1\nok 2\n1..2',
  'bail out': '1..2\nok 1\nBail out! no database',
  'version 13': 'TAP version 13\n1..1\nok 1\n  ---\n  key: value\n  ...',
  'unknown lines': '1..1\nhello\nok 1',
}
  test('tap ' + name, sh, args: ['-c', 'printf "%s\n" "$0"', output], protocol: 'tap')
endforeach
test('tap exit', sh, args: ['-c', 'echo 1..1; echo ok 1; exit 2'], protocol: 'tap')
test('tap should fail', sh, args: ['-c', 'echo 1..1; echo not ok 1'], protocol: 'tap', should_fail: true)
foreach name, output : {
  'good': 'test a::b ... ok\ntest c ... ignored\ntest result: ok.',
  'bad': 'test a ... ok\ntest b ... FAILED',
  'silent': 'running 0 tests',
}
  test('rust ' + name, sh, args: ['-c', 'printf "%s\n" "$0"', output], protocol: 'rust')
endforeach
test('gtest', sh, args: ['-c', 'echo "$0 $*"'], protocol: 'gtest')
