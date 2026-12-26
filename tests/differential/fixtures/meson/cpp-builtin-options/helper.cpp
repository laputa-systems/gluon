#include <vector>
#include <type_traits>
#if !defined(_GLIBCXX_DEBUG) || _GLIBCXX_DEBUG != 1
#error cpp_debugstl=true ignored
#endif
#ifdef __GLIBCXX__
static_assert(std::is_same<std::vector<int>, std::__debug::vector<int>>::value,
              "debug STL must select the debug vector ABI");
#endif
#if defined(__GXX_RTTI) || defined(__cpp_rtti)
#error cpp_rtti=false ignored
#endif
#if defined(__EXCEPTIONS) || defined(__cpp_exceptions)
#error cpp_eh=none ignored
#endif
#if !defined(FROM_CPP_OPTION) || defined(FROM_C_OPTION)
#error wrong C++ option arguments
#endif
extern "C" int helper(void) { return 0; }
