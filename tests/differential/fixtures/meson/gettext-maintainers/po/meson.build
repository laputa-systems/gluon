i18n = import('i18n')
result = i18n.gettext('probe', languages: ['de', 'fr'], args: ['--keyword=foo'], msgfmt_args: ['--check'], data_dirs: ['data'], install: false)
alias_target('returned-pot', result[1])
alias_target('returned-update', result[2])
