#include <string>
extern "C" int length(const char *);
extern "C" int made(int);
extern "C" int text(int count) { return made(length(std::string(count, 'x').c_str())); }
