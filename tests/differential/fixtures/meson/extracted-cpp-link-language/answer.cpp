#include <string>
extern "C" int answer(void) {
    return std::string("gluon").size() == 5 ? 42 : 1;
}
