# The languages are in LINGUAS.
translations = i18n.gettext('listed')
i18n.gettext('listed-elsewhere', install_dir: 'lib/other')
custom_target('all.txt', input: translations[0], output: 'all.txt', capture: true,
              command: [find_program('cat'), '@INPUT@'], install: true, install_dir: 'share')
