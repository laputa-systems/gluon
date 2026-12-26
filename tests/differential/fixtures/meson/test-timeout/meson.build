project('test timeout')

sh = find_program('sh')
test('hangs', sh, args: ['-c', 'echo started; exec sleep 60'], timeout: 1)
test('ignores SIGTERM', sh, args: ['-c', 'trap "" TERM; echo started; while :; do sleep 0.1; done'], timeout: 1)
# No output here: Meson stops reading when the process exits, so it can lose the last lines.
test('cleans up', sh, args: ['-c', 'exec 2>/dev/null; trap "exit 3" TERM; while :; do sleep 0.1; done'], timeout: 1)
test('child holds the output', sh, args: ['-c', 'sleep 60 & echo left'], timeout: 1)
test('hang that should fail', sh, args: ['-c', 'exec sleep 60'], timeout: 1, should_fail: true)
test('no limit', sh, args: ['-c', 'sleep 1.5'], timeout: 0)
test('in time', sh, args: ['-c', 'sleep 1.5'], timeout: 30)
