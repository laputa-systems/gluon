project('extracted-cpp-link-language', 'c', 'cpp')

add_project_link_arguments('-L.', language: 'c')
add_project_link_arguments('-L..', language: 'cpp')

cpp_lib = static_library('cpp_impl', 'answer.cpp')
c_lib = static_library('c_impl', 'answer.c')
executable('cpp_extract', 'main.c', objects: cpp_lib.extract_all_objects(recursive: false))
executable('cpp_link', 'main.c', link_with: cpp_lib)
executable('c_extract', 'main.c', objects: c_lib.extract_all_objects(recursive: false))
executable('cpp_own', 'main.cpp', objects: c_lib.extract_all_objects(recursive: false))
shared_library('cpp_shared', 'share.c', objects: cpp_lib.extract_all_objects(recursive: true))

wrapped = static_library('wrapped', 'wrap.c', objects: cpp_lib.extract_all_objects(recursive: false))
executable('c_nonrecursive', 'wrap-main.c', objects: wrapped.extract_all_objects(recursive: false))
executable('cpp_nested', 'main.c', objects: wrapped.extract_all_objects(recursive: true), build_by_default: false)
whole = static_library('whole', 'wrap.c', link_whole: cpp_lib)
executable('cpp_whole', 'main.c', objects: whole.extract_all_objects(recursive: true), build_by_default: false)
