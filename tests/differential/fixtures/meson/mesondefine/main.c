#include "config.h"
#ifndef ENABLED
#error expected enabled
#endif
#ifdef DISABLED
#error expected disabled
#endif
#ifdef MISSING
#error expected missing
#endif
_Static_assert(NUMBER == 42, "number");
int main(void) { return TEXT[0] != 'm'; }
