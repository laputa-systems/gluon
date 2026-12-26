project('no rebuild', 'c')

test('stale', executable('stale', 'main.c'))
test('unbuilt', executable('unbuilt', 'main.c', build_by_default: false))
test('broken', executable('broken', 'broken.c'))
