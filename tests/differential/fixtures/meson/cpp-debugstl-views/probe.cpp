#include <cstdio>
#include <type_traits>
#include <vector>
#ifndef EXPECT_DEBUG
#error missing fixture expectation
#endif
#if EXPECT_DEBUG
#if !defined(_GLIBCXX_DEBUG) || _GLIBCXX_DEBUG != 1
#error cpp_debugstl=true must define the macro
#endif
#ifdef __GLIBCXX__
static_assert(std::is_same<std::vector<int>, std::__debug::vector<int>>::value,
              "debug STL must select the debug vector ABI");
#endif
#else
#ifdef _GLIBCXX_DEBUG
#error debug STL leaked into a non-debug target
#endif
#endif
extern "C" int c_control(void);
int main() {
#ifdef __GLIBCXX__
    const char *library = "libstdc++";
#else
    const char *library = "other";
#endif
    std::printf("%d %zu %s\n", EXPECT_DEBUG, sizeof(std::vector<int>), library);
    return c_control();
}
