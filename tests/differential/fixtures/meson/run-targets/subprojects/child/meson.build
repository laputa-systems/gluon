project('child')
run_target('show', command: ['echo', 'child'])
alias_target('alias', custom_target('child', output: 'child.txt', command: ['touch', '@OUTPUT@']))
