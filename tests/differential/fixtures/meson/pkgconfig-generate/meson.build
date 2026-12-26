project('pkgconfig-generate', 'c', version: '2.3.4')

zlib = dependency('zlib', version: '>=1.2')

pub = library(
  'pub',
  'lib.c',
  version: '2.3.4',
  soversion: '2',
  dependencies: zlib,
  install: true,
)

helper = static_library('helper', 'helper.c', install: true)
priv = static_library('priv', 'priv.c', link_with: helper, install: true)

shared_only = shared_library(
  'pub2',
  'pub2.c',
  dependencies: zlib,
  install: true,
)

pkg = import('pkgconfig')
pkg.generate(
  pub,
  name: 'pkgconfig-generate',
  description: 'pkgconfig.generate keyword coverage',
  url: 'https://example.invalid/pkgconfig-generate',
  version: '2.3.4',
  subdirs: ['sub'],
  variables: {'answer': '42', 'flavor': 'vanilla'},
  libraries: pub,
  libraries_private: priv,
  requires: ['base >= 1.0'],
  conflicts: ['oldpkg'],
)

pkg.generate(
  shared_only,
  name: 'pkgconfig-generate-shared-only',
  description: 'shared_library does not expose its dependencies',
  version: '2.3.4',
  libraries: shared_only,
)

# A partial pkg-config dependency retains its package requirement and version.
pkg.generate(
  name: 'pkgconfig-generate-partial',
  description: 'partial dependency keeps its pkgconfig origin',
  version: '2.3.4',
  requires_private: zlib.partial_dependency(includes: true),
)

# A partial dependency links nothing here, and is still required privately.
headers = zlib.partial_dependency(includes: true, compile_args: true)
partial = library('partial', 'pub2.c', dependencies: headers, install: true)
pkg.generate(partial, name: 'pkgconfig-generate-headers', description: 'partial dependency')

nested = declare_dependency(dependencies: zlib, link_with: priv).partial_dependency(links: true)
through = library('through', 'pub2.c', dependencies: nested, install: true)
pkg.generate(through, name: 'pkgconfig-generate-nested', description: 'partial dependency of a declared one')
