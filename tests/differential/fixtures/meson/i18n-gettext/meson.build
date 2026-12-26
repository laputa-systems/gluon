project('i18n-gettext', default_options: 'localedir=share/languages')

# Stands in for msgfmt, so that the fixture needs no gettext: it writes its options and input.
meson.override_find_program('msgfmt', find_program('msgfmt.sh'))
i18n = import('i18n')
subdir('po')
subdir('named')
