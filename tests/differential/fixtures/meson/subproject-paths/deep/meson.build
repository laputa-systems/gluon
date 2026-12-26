executable('deep', 'main.c')
test('deep', executable('deep-again', 'main.c'))
# A plain string belongs to this directory, whoever uses the dependency.
used = declare_dependency(sources: 'used.c', include_directories: '../include')
# Files keep this directory when another definition file uses them.
probe = files('probe.c')
deeper = files('deeper.def')
executable('names-it-twice', 'main.c', 'used.c', dependencies: used)
