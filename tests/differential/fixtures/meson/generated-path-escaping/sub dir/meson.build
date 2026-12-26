nested = custom_target('nested producer', input: 'seed file', output: 'a b', command: [cp, '@INPUT@', '@OUTPUT@'], install: true, install_dir: 'share/probe/nested')
nested_copy = custom_target('nested consumer', input: nested, output: 'copy result', command: [cp, '@INPUT@', '@OUTPUT@'], build_by_default: false)
nested_dep = custom_target('nested dependent', output: 'checked.txt', command: [checker, 'sub dir/a b', '@OUTPUT@'], depends: nested, build_by_default: false)
alias_target('nested-alias', nested_copy, nested_dep)
